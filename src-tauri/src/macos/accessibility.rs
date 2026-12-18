mod manual;
mod text;

pub(super) use manual::ManualAccess;
pub(super) use text::AxSelection;

use core_foundation::{
    array::CFArray,
    base::{Boolean, CFType, CFTypeID, CFTypeRef, TCFType},
    boolean::CFBoolean,
    dictionary::{CFDictionary, CFDictionaryRef},
    number::CFNumber,
    string::{CFString, CFStringRef},
};

use super::selection::SelectionError;

const ATTRIBUTE_UNSUPPORTED: i32 = -25205;
const NOT_IMPLEMENTED: i32 = -25208;
const API_DISABLED: i32 = -25211;
const NO_VALUE: i32 = -25212;
const PARAMETER_UNSUPPORTED: i32 = -25213;

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    static kAXTrustedCheckOptionPrompt: CFStringRef;
    fn AXIsProcessTrustedWithOptions(options: CFDictionaryRef) -> Boolean;
    fn AXUIElementCreateApplication(pid: i32) -> CFTypeRef;
    fn AXUIElementGetTypeID() -> CFTypeID;
    fn AXUIElementSetMessagingTimeout(element: CFTypeRef, seconds: f32) -> i32;
    fn AXUIElementCopyAttributeValue(
        element: CFTypeRef,
        name: CFStringRef,
        value: *mut CFTypeRef,
    ) -> i32;
    fn AXUIElementCopyParameterizedAttributeValue(
        element: CFTypeRef,
        name: CFStringRef,
        parameter: CFTypeRef,
        value: *mut CFTypeRef,
    ) -> i32;
}

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn IsSecureEventInputEnabled() -> Boolean;
}

pub fn is_trusted() -> bool {
    // SAFETY: A null options dictionary requests a check without a prompt.
    unsafe { AXIsProcessTrustedWithOptions(std::ptr::null()) != 0 }
}

/// The prompt is asynchronous. The return value reflects the current grant.
pub fn request_access() -> bool {
    // SAFETY: ApplicationServices exports this non-null, borrowed CFString constant.
    let key = unsafe { CFString::wrap_under_get_rule(kAXTrustedCheckOptionPrompt) };
    let options = CFDictionary::from_CFType_pairs(&[(key, CFBoolean::true_value())]);
    // SAFETY: The options dictionary and its key and value outlive the call.
    unsafe { AXIsProcessTrustedWithOptions(options.as_concrete_TypeRef()) != 0 }
}

pub(super) fn secure_input() -> bool {
    dispatch2::run_on_main(|_| {
        // SAFETY: This Carbon query is not thread-safe and runs only on the main thread.
        unsafe { IsSecureEventInputEnabled() != 0 }
    })
}

#[derive(PartialEq)]
pub(super) struct Element(CFType);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Control {
    #[default]
    Other,
    VirtualEditor,
    Terminal,
}

impl Element {
    fn new(value: CFType) -> Result<Self, SelectionError> {
        // SAFETY: The type identifier is a process-wide constant.
        if value.type_of() != unsafe { AXUIElementGetTypeID() } {
            return Err(SelectionError::Unavailable);
        }
        // SAFETY: The type check guarantees a live AXUIElement. The timeout is
        // local to this handle, not the process-wide accessibility timeout.
        let status = unsafe { AXUIElementSetMessagingTimeout(value.as_CFTypeRef(), 0.3) };
        if status == 0 {
            Ok(Self(value))
        } else {
            Err(SelectionError::Unavailable)
        }
    }

    fn attribute(
        &self,
        name: &'static str,
        parameter: Option<&CFType>,
    ) -> Result<Option<CFType>, SelectionError> {
        let key = CFString::from_static_string(name);
        let element = self.0.as_CFTypeRef();
        let key_ref = key.as_concrete_TypeRef();
        let mut value = std::ptr::null();
        let status = if let Some(parameter) = parameter {
            // SAFETY: The element, key and AXValue are retained through the call,
            // and the out parameter is writable storage for a CFTypeRef.
            unsafe {
                AXUIElementCopyParameterizedAttributeValue(
                    element,
                    key_ref,
                    parameter.as_CFTypeRef(),
                    &mut value,
                )
            }
        } else {
            // SAFETY: The element and key are retained, and value is writable.
            unsafe { AXUIElementCopyAttributeValue(element, key_ref, &mut value) }
        };
        match status {
            0 if !value.is_null() => {
                // SAFETY: A successful Copy operation transfers one retain to us.
                Ok(Some(unsafe { CFType::wrap_under_create_rule(value) }))
            }
            _ => missing_attribute(name, status),
        }
    }

    pub(super) fn selected_text(&self) -> Result<AxSelection, SelectionError> {
        text::read_selection(|name, parameter| self.attribute(name, parameter))
    }

    pub(super) fn control(&self) -> Control {
        // Monaco and xterm can be embedded in many different host applications.
        let Ok(Some(classes)) = self.attribute("AXDOMClassList", None) else {
            return Control::Other;
        };
        control_from_classes(classes)
    }
}

fn control_from_classes(classes: CFType) -> Control {
    let Some(list) = classes.downcast_into::<CFArray>() else {
        return Control::Other;
    };
    for entry in list.iter() {
        if entry.is_null() {
            continue;
        }
        // SAFETY: AXDOMClassList is a CFArray of CF objects. The array is
        // retained for the entire iteration. Check each object's type below.
        let value = unsafe { CFType::wrap_under_get_rule(*entry) };
        if let Some(name) = value.downcast_into::<CFString>() {
            match name.to_string().as_str() {
                "xterm-helper-textarea" => return Control::Terminal,
                "native-edit-context" | "inputarea" => return Control::VirtualEditor,
                _ => {}
            }
        }
    }
    Control::Other
}

fn string(value: CFType) -> Result<String, SelectionError> {
    value
        .downcast_into::<CFString>()
        .map(|text| text.to_string())
        .ok_or(SelectionError::Unavailable)
}

fn missing_attribute(name: &str, status: i32) -> Result<Option<CFType>, SelectionError> {
    match (name, status) {
        ("AXStringForRange", PARAMETER_UNSUPPORTED) => Ok(None),
        (_, ATTRIBUTE_UNSUPPORTED | NOT_IMPLEMENTED | NO_VALUE) => Ok(None),
        (_, API_DISABLED) => Err(SelectionError::Permission),
        _ => Err(SelectionError::Unavailable),
    }
}

fn protected(value: CFType) -> bool {
    // Some clients expose NSNumber instead of a native CFBoolean. Reject
    // unrecognized values rather than assuming they mean "not protected".
    if let Some(flag) = value.downcast::<CFBoolean>() {
        return bool::from(flag);
    }
    value
        .downcast_into::<CFNumber>()
        .and_then(|number| number.to_i32())
        != Some(0)
}

pub(super) fn application(pid: i32) -> Result<Element, SelectionError> {
    // SAFETY: pid is obtained from the active NSRunningApplication.
    let raw = unsafe { AXUIElementCreateApplication(pid) };
    if raw.is_null() {
        return Err(SelectionError::Unavailable);
    }
    // SAFETY: The non-null result follows the Create ownership rule.
    Element::new(unsafe { CFType::wrap_under_create_rule(raw) })
}

pub(super) fn focused(app: &Element) -> Result<Option<Element>, SelectionError> {
    let Some(value) = app.attribute("AXFocusedUIElement", None)? else {
        return Ok(None);
    };
    let element = Element::new(value)?;
    let subrole = element
        .attribute("AXSubrole", None)?
        .map(string)
        .transpose()?;
    if subrole.as_deref() == Some("AXSecureTextField")
        || element
            .attribute("AXContainsProtectedContent", None)?
            .is_some_and(protected)
    {
        return Err(SelectionError::Sensitive);
    }
    Ok(Some(element))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifies_embedded_controls_by_exact_dom_class() {
        for (class, expected) in [
            ("xterm-helper-textarea", Control::Terminal),
            ("xterm-helper-textarea-other", Control::Other),
            ("inputarea", Control::VirtualEditor),
            ("native-edit-context", Control::VirtualEditor),
        ] {
            let classes = CFArray::from_CFTypes(&[CFString::new(class)]);
            assert_eq!(control_from_classes(classes.into_CFType()), expected);
        }
        assert_eq!(
            control_from_classes(CFBoolean::true_value().into_CFType()),
            Control::Other
        );
    }

    #[test]
    fn missing_values_allow_other_selection_methods_but_errors_stop() {
        for name in ["AXSelectedText", "AXSelectedTextRange", "AXStringForRange"] {
            assert_eq!(missing_attribute(name, NO_VALUE), Ok(None));
        }
        assert_eq!(
            missing_attribute("AXSelectedText", ATTRIBUTE_UNSUPPORTED),
            Ok(None)
        );
        assert_eq!(
            missing_attribute("AXStringForRange", PARAMETER_UNSUPPORTED),
            Ok(None)
        );
        assert_eq!(missing_attribute("AXSubrole", NO_VALUE), Ok(None));
        assert_eq!(
            missing_attribute("AXSelectedText", API_DISABLED),
            Err(SelectionError::Permission)
        );
        assert_eq!(
            missing_attribute("AXSubrole", -25204),
            Err(SelectionError::Unavailable)
        );
    }

    #[test]
    fn respects_boolean_and_numeric_protected_attributes() {
        assert!(protected(CFBoolean::true_value().into_CFType()));
        assert!(!protected(CFBoolean::false_value().into_CFType()));
        assert!(protected(CFNumber::from(1).into_CFType()));
        assert!(!protected(CFNumber::from(0).into_CFType()));
        assert!(protected(CFString::new("unknown").into_CFType()));
    }
}
