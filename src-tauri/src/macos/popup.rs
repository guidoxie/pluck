use objc2_app_kit::{NSWindow, NSWindowCollectionBehavior as Behavior};
use tauri::WebviewWindow;

pub fn allow_fullscreen(popup: &WebviewWindow) -> tauri::Result<()> {
    dispatch2::run_on_main(|_| {
        let ptr = popup.ns_window()?.cast::<NSWindow>();
        // SAFETY: Tauri owns the live NSWindow. Borrow it only during setup
        // on the AppKit main thread, before the hidden popup is first shown.
        let window = unsafe { ptr.as_ref() }.ok_or(tauri::Error::WindowNotFound)?;
        window.setCollectionBehavior(popup_behavior(
            window.collectionBehavior(),
            objc2::available!(macos = 13.0),
        ));
        Ok(())
    })
}

pub(super) fn popup_behavior(mut behavior: Behavior, supports_join_all_apps: bool) -> Behavior {
    // The window level controls stacking within a Space. Membership in a
    // full-screen Space is separate and AppKit's role flags are exclusive.
    behavior.remove(
        Behavior::MoveToActiveSpace | Behavior::FullScreenPrimary | Behavior::FullScreenNone,
    );
    behavior.insert(Behavior::CanJoinAllSpaces | Behavior::FullScreenAuxiliary);
    if supports_join_all_apps {
        behavior.remove(Behavior::Primary | Behavior::Auxiliary);
        behavior.insert(Behavior::CanJoinAllApplications);
    }
    behavior
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joins_fullscreen_spaces_on_both_sides_of_macos_13() {
        let base = Behavior::CanJoinAllSpaces | Behavior::FullScreenAuxiliary;
        assert_eq!(popup_behavior(Behavior::Default, false), base);
        assert_eq!(
            popup_behavior(Behavior::Default, true),
            base | Behavior::CanJoinAllApplications
        );
    }

    #[test]
    fn replaces_conflicting_roles_but_keeps_unrelated_flags() {
        let extra = Behavior::IgnoresCycle | Behavior::Transient;
        for incompatible in [
            Behavior::FullScreenNone | Behavior::Auxiliary,
            Behavior::FullScreenPrimary | Behavior::Primary,
        ] {
            let original = extra | incompatible | Behavior::MoveToActiveSpace;
            let updated = popup_behavior(original, true);
            assert!(updated.contains(extra));
            assert!(!updated.intersects(incompatible | Behavior::MoveToActiveSpace));
            assert_eq!(popup_behavior(updated, true), updated);
        }
    }
}
