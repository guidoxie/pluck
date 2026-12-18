use core_foundation::base::{Boolean, CFRange, CFType, CFTypeID, CFTypeRef, TCFType};

use super::{SelectionError, string};

const AX_VALUE_CF_RANGE: u32 = 4;

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXValueGetTypeID() -> CFTypeID;
    fn AXValueGetValue(value: CFTypeRef, kind: u32, output: *mut std::ffi::c_void) -> Boolean;
    #[cfg(test)]
    fn AXValueCreate(kind: u32, data: *const std::ffi::c_void) -> CFTypeRef;
}

#[derive(Debug, PartialEq)]
pub(in crate::macos) enum AxSelection {
    Text(String),
    Range(usize),
    Caret,
    Unknown,
}

pub(super) fn read_selection(
    read: impl Fn(&'static str, Option<&CFType>) -> Result<Option<CFType>, SelectionError>,
) -> Result<AxSelection, SelectionError> {
    if let Some(value) = read("AXSelectedText", None)? {
        let text = string(value)?;
        if !text.trim().is_empty() {
            return Ok(AxSelection::Text(text));
        }
    }
    // Some editors expose only the selection range. Pass it back to the same
    // element to request just that text, without reading the entire document.
    let Some(value) = read("AXSelectedTextRange", None)? else {
        return Ok(AxSelection::Unknown);
    };
    // SAFETY: The type identifier is a process-wide constant.
    if value.type_of() != unsafe { AXValueGetTypeID() } {
        return Err(SelectionError::Unavailable);
    }
    let mut range = CFRange::init(0, 0);
    // SAFETY: value is an AXValue and the output matches kAXValueTypeCFRange.
    // AXValueGetValue rejects a different encoded type without writing to it.
    let valid = unsafe {
        AXValueGetValue(
            value.as_CFTypeRef(),
            AX_VALUE_CF_RANGE,
            (&raw mut range).cast(),
        )
    };
    if valid == 0 || range.length < 0 {
        return Err(SelectionError::Unavailable);
    }
    if range.length == 0 {
        return Ok(AxSelection::Caret);
    }
    if range.location < 0 || range.location.checked_add(range.length).is_none() {
        return Err(SelectionError::Unavailable);
    }
    let length = range.length as usize;
    if let Some(value) = read("AXStringForRange", Some(&value))? {
        let text = string(value)?;
        if !text.trim().is_empty() && text.encode_utf16().count() == length {
            return Ok(AxSelection::Text(text));
        }
    }
    Ok(AxSelection::Range(length))
}

#[cfg(test)]
mod tests {
    use super::*;
    use core_foundation::{number::CFNumber, string::CFString};

    fn selection_range(length: isize) -> CFType {
        let range = CFRange::init(7, length);
        // SAFETY: The input is a live CFRange matching kAXValueTypeCFRange.
        let raw = unsafe { AXValueCreate(AX_VALUE_CF_RANGE, (&raw const range).cast()) };
        assert!(!raw.is_null());
        // SAFETY: AXValueCreate returns a retained object and we checked for null.
        unsafe { CFType::wrap_under_create_rule(raw) }
    }

    #[test]
    fn uses_the_original_range_only_for_unsupported_selected_text() {
        let range = selection_range(2);
        let text = read_selection(|name, parameter| match name {
            "AXSelectedText" => Ok(None),
            "AXSelectedTextRange" => Ok(Some(range.clone())),
            "AXStringForRange" => {
                assert_eq!(parameter, Some(&range));
                Ok(Some(CFString::new("示例").into_CFType()))
            }
            _ => unreachable!(),
        });
        assert_eq!(text, Ok(AxSelection::Text("示例".into())));
    }

    #[test]
    fn direct_text_short_circuits_and_preserves_spaces() {
        let text = read_selection(|name, _| {
            assert_eq!(name, "AXSelectedText");
            Ok(Some(CFString::new(" hello ").into_CFType()))
        });
        assert_eq!(text, Ok(AxSelection::Text(" hello ".into())));
    }

    #[test]
    fn distinguishes_a_caret_from_an_invalid_range() {
        for (range, expected) in [
            (selection_range(0), Ok(AxSelection::Caret)),
            (
                CFNumber::from(2).into_CFType(),
                Err(SelectionError::Unavailable),
            ),
        ] {
            assert_eq!(
                read_selection(|name, _| match name {
                    "AXSelectedText" => Ok(None),
                    "AXSelectedTextRange" => Ok(Some(range.clone())),
                    _ => unreachable!(),
                }),
                expected
            );
        }
    }

    #[test]
    fn every_app_uses_the_visible_range_before_copying() {
        let text = read_selection(|name, _| match name {
            "AXSelectedText" => Ok(Some(CFString::new("").into_CFType())),
            "AXSelectedTextRange" => Ok(Some(selection_range(2))),
            "AXStringForRange" => Ok(Some(CFString::new("示例").into_CFType())),
            _ => unreachable!(),
        });
        assert_eq!(text, Ok(AxSelection::Text("示例".into())));
    }

    #[test]
    fn preserves_nonempty_range_when_text_is_unavailable_or_inconsistent() {
        for value in [None, Some(""), Some("too long")] {
            let result = read_selection(|name, _| match name {
                "AXSelectedText" => Ok(None),
                "AXSelectedTextRange" => Ok(Some(selection_range(2))),
                "AXStringForRange" => Ok(value.map(|s| CFString::new(s).into_CFType())),
                _ => unreachable!(),
            });
            assert_eq!(result, Ok(AxSelection::Range(2)));
        }
        assert_eq!(read_selection(|_, _| Ok(None)), Ok(AxSelection::Unknown));
        assert_eq!(
            read_selection(|_, _| Err(SelectionError::Permission)),
            Err(SelectionError::Permission)
        );
    }
}
