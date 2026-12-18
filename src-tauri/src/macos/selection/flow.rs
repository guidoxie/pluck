use super::{SelectionError, SelectionText};
use crate::macos::{
    accessibility::{AxSelection, Control, ManualAccess},
    clipboard::Evidence,
};

type Result<T> = std::result::Result<T, SelectionError>;

// The same sequence applies to every app. The native callbacks handle source,
// permission and protected-control checks whenever focus is sampled.
pub(super) fn acquire<F: PartialEq>(
    focus: impl Fn() -> Result<Option<F>>,
    inspect: impl Fn(&F) -> Result<AxSelection>,
    enable: impl FnOnce() -> Result<ManualAccess>,
    control: impl Fn(&F) -> Control,
    copy: impl FnOnce(Evidence, &dyn Fn() -> Result<()>) -> Result<SelectionText>,
) -> Result<SelectionText> {
    let probe = |element: &Option<F>| match element {
        Some(element) => inspect(element),
        None => Ok(AxSelection::Unknown),
    };

    let mut focused = focus()?;
    let mut selection = probe(&focused)?;
    let mut manual = ManualAccess::Unsupported;
    if !matches!(selection, AxSelection::Text(_)) {
        if focus()? != focused {
            return Err(SelectionError::FocusChanged);
        }
        manual = enable()?;
        if manual == ManualAccess::Requested {
            let refreshed = focus()?;
            // A previously unavailable tree can now expose a control, but
            // never follow a switch from one existing control to another.
            if focused.is_some() && refreshed != focused {
                return Err(SelectionError::FocusChanged);
            }
            focused = refreshed;
            selection = probe(&focused)?;
        }
    }

    let check_focus = || {
        if focus()? != focused {
            return Err(SelectionError::FocusChanged);
        }
        Ok(())
    };

    let content = match selection {
        AxSelection::Text(text) => SelectionText::selected(text),
        other => {
            let kind = focused.as_ref().map(control).unwrap_or_default();
            let evidence = match (other, kind) {
                (AxSelection::Range(length), _) => Evidence::Range(length),
                (_, Control::Terminal) => Evidence::Terminal,
                // A reliable insertion point is an empty selection. A virtual
                // editor can have a selection outside its hidden input.
                (AxSelection::Caret, Control::Other) if manual == ManualAccess::Unsupported => {
                    return Err(SelectionError::Empty);
                }
                _ => Evidence::Unknown,
            };
            check_focus()?;
            copy(evidence, &check_focus)?
        }
    };
    check_focus()?;
    if content.text.trim().is_empty() {
        return Err(SelectionError::Empty);
    }
    Ok(content)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn direct_and_ranged_text_never_enable_access_or_copy() {
        let result = acquire(
            || Ok(Some(1)),
            |_| Ok(AxSelection::Text("  let x = 1;\n".into())),
            || unreachable!(),
            |_| unreachable!(),
            |_, _| unreachable!(),
        )
        .unwrap();
        assert_eq!(result.text, "  let x = 1;\n");
        assert!(!result.requires_confirmation);
    }

    #[test]
    fn enabling_refreshes_the_tree_once_and_can_avoid_copying() {
        let enabled = Cell::new(false);
        let result = acquire(
            || Ok(enabled.get().then_some(1)),
            |_| Ok(AxSelection::Text("selected".into())),
            || {
                assert!(!enabled.replace(true));
                Ok(ManualAccess::Requested)
            },
            |_| unreachable!(),
            |_, _| unreachable!(),
        )
        .unwrap();
        assert_eq!(result.text, "selected");
    }

    #[test]
    fn direct_retry_and_clipboard_are_ordered_and_bounded() {
        let probes = Cell::new(0);
        let result = acquire(
            || Ok(Some(1)),
            |_| {
                probes.set(probes.get() + 1);
                Ok(AxSelection::Caret)
            },
            || {
                assert_eq!(probes.get(), 1);
                Ok(ManualAccess::Requested)
            },
            |_| Control::Other,
            |evidence, check| {
                assert_eq!(probes.get(), 2);
                assert_eq!(evidence, Evidence::Unknown);
                check()?;
                Ok(SelectionText {
                    text: "review".into(),
                    requires_confirmation: true,
                })
            },
        )
        .unwrap();
        assert!(result.requires_confirmation);
    }

    #[test]
    fn a_virtual_caret_is_not_proof_of_an_empty_selection() {
        for (control, manual, expected) in [
            (
                Control::VirtualEditor,
                ManualAccess::Unsupported,
                Evidence::Unknown,
            ),
            (
                Control::Terminal,
                ManualAccess::Unsupported,
                Evidence::Terminal,
            ),
            (Control::Other, ManualAccess::Available, Evidence::Unknown),
        ] {
            let result = acquire(
                || Ok(Some(1)),
                |_| Ok(AxSelection::Caret),
                || Ok(manual),
                |_| control,
                |evidence, _| {
                    assert_eq!(evidence, expected);
                    Ok(SelectionText {
                        text: "sample".into(),
                        requires_confirmation: true,
                    })
                },
            )
            .unwrap();
            assert!(result.requires_confirmation);
        }
    }

    #[test]
    fn never_follows_a_changed_or_protected_control() {
        for sensitive in [false, true] {
            let changed = Cell::new(false);
            let result = acquire(
                || match (changed.get(), sensitive) {
                    (true, true) => Err(SelectionError::Sensitive),
                    (true, false) => Ok(Some(2)),
                    (false, _) => Ok(Some(1)),
                },
                |_| Ok(AxSelection::Unknown),
                || {
                    changed.set(true);
                    Ok(ManualAccess::Requested)
                },
                |_| unreachable!(),
                |_, _| unreachable!(),
            );
            assert_eq!(
                result,
                Err(if sensitive {
                    SelectionError::Sensitive
                } else {
                    SelectionError::FocusChanged
                })
            );
        }
    }

    #[test]
    fn a_native_caret_and_hard_errors_are_not_copy_requests() {
        assert_eq!(
            acquire(
                || Ok(Some(1)),
                |_| Ok(AxSelection::Caret),
                || Ok(ManualAccess::Unsupported),
                |_| Control::Other,
                |_, _| unreachable!()
            ),
            Err(SelectionError::Empty)
        );
        for failure in [
            SelectionError::Sensitive,
            SelectionError::Permission,
            SelectionError::Unavailable,
        ] {
            let failure = Cell::new(Some(failure));
            assert!(
                acquire(
                    || Ok(Some(1)),
                    |_| Err(failure.take().unwrap()),
                    || unreachable!(),
                    |_| unreachable!(),
                    |_, _| unreachable!(),
                )
                .is_err()
            );
        }
    }

    #[test]
    fn routes_unavailable_text_by_evidence_and_rejects_blank_copies() {
        for (range, control, evidence) in [
            (None, Control::Other, Evidence::Unknown),
            (None, Control::Terminal, Evidence::Terminal),
            (Some(3), Control::Other, Evidence::Range(3)),
        ] {
            assert_eq!(
                acquire(
                    || Ok(Some(1)),
                    |_| Ok(range.map_or(AxSelection::Unknown, AxSelection::Range)),
                    || Ok(ManualAccess::Unsupported),
                    |_| control,
                    |kind, _| {
                        assert_eq!(kind, evidence);
                        Ok(SelectionText::selected(" \n".into()))
                    }
                ),
                Err(SelectionError::Empty)
            );
        }
    }
}
