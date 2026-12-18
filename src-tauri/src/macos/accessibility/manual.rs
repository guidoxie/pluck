use core_foundation::{
    base::{Boolean, CFType, CFTypeRef, TCFType},
    boolean::CFBoolean,
    number::CFNumber,
    string::{CFString, CFStringRef},
};
use objc2::rc::Retained;
use objc2_app_kit::NSRunningApplication;
use std::sync::Mutex;

use super::{API_DISABLED, Element, SelectionError};

const ATTRIBUTE: &str = "AXManualAccessibility";

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXUIElementIsAttributeSettable(
        element: CFTypeRef,
        attribute: CFStringRef,
        writable: *mut Boolean,
    ) -> i32;
    fn AXUIElementSetAttributeValue(
        element: CFTypeRef,
        attribute: CFStringRef,
        value: CFTypeRef,
    ) -> i32;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::macos) enum ManualAccess {
    Unsupported,
    Available,
    Requested,
}

// Electron exposes the opt-in flag on the application, not the focused control.
// Some clients bridge it as an NSNumber. Never treat an unknown value as false.
fn flag(value: CFType) -> Option<bool> {
    if let Some(boolean) = value.downcast::<CFBoolean>() {
        return Some(bool::from(boolean));
    }
    match value.downcast_into::<CFNumber>()?.to_i32()? {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    }
}

fn check(status: i32) -> Result<bool, SelectionError> {
    match status {
        API_DISABLED => Err(SelectionError::Permission),
        0 => Ok(true),
        _ => Ok(false),
    }
}

fn request(
    current: Option<bool>,
    already_requested: impl FnOnce() -> bool,
    writable: impl FnOnce() -> Result<bool, SelectionError>,
    enable: impl FnOnce() -> Result<bool, SelectionError>,
) -> Result<ManualAccess, SelectionError> {
    match current {
        None => Ok(ManualAccess::Unsupported),
        Some(true) => Ok(ManualAccess::Available),
        Some(false) if !already_requested() && writable()? && enable()? => {
            Ok(ManualAccess::Requested)
        }
        Some(false) => Ok(ManualAccess::Available),
    }
}

impl Element {
    pub(in crate::macos) fn request_manual_access(
        &self,
        app: &Retained<NSRunningApplication>,
    ) -> Result<ManualAccess, SelectionError> {
        let current = match self.attribute(ATTRIBUTE, None) {
            Ok(value) => value.and_then(flag),
            Err(SelectionError::Unavailable) => None,
            Err(error) => return Err(error),
        };
        // Selection reads are serialized. Repeated writes can restart Electron's
        // delayed activation. Compare running applications, not reusable PIDs.
        static REQUESTED: Mutex<Vec<Retained<NSRunningApplication>>> = Mutex::new(Vec::new());
        let seen = || {
            let mut requested = REQUESTED
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            requested.retain(|process| !process.isTerminated());
            requested.contains(app)
        };
        let result = request(
            current,
            seen,
            || self.manual_writable(),
            || self.enable_manual(),
        )?;
        if result == ManualAccess::Requested {
            REQUESTED
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .push(app.clone());
        }
        Ok(result)
    }

    fn manual_writable(&self) -> Result<bool, SelectionError> {
        let key = CFString::from_static_string(ATTRIBUTE);
        let mut writable = 0;
        // SAFETY: This is a live application AX element, the key is retained
        // and the out parameter points to writable Boolean storage.
        let status = unsafe {
            AXUIElementIsAttributeSettable(
                self.0.as_CFTypeRef(),
                key.as_concrete_TypeRef(),
                &mut writable,
            )
        };
        Ok(check(status)? && writable != 0)
    }

    fn enable_manual(&self) -> Result<bool, SelectionError> {
        let key = CFString::from_static_string(ATTRIBUTE);
        // SAFETY: App and attribute are retained through the call. The
        // application exposes a writable Boolean and we only request true.
        let status = unsafe {
            AXUIElementSetAttributeValue(
                self.0.as_CFTypeRef(),
                key.as_concrete_TypeRef(),
                CFBoolean::true_value().as_CFTypeRef(),
            )
        };
        check(status)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_requests_activation_for_an_explicitly_disabled_writable_flag() {
        use ManualAccess::{Available, Requested, Unsupported};
        for (current, seen, writable, expected) in [
            (None, false, true, Unsupported),
            (Some(true), false, true, Available),
            (Some(false), true, true, Available),
            (Some(false), false, false, Available),
            (Some(false), false, true, Requested),
        ] {
            let mut wrote = false;
            let status = request(
                current,
                || seen,
                || Ok(writable),
                || {
                    wrote = true;
                    Ok(true)
                },
            )
            .unwrap();
            assert_eq!(status, expected);
            assert_eq!(wrote, expected == Requested);
        }
        assert_eq!(
            request(Some(false), || false, || Ok(true), || Ok(false)),
            Ok(Available)
        );
        assert_eq!(
            request(
                Some(false),
                || false,
                || Err(SelectionError::Permission),
                || unreachable!()
            ),
            Err(SelectionError::Permission)
        );
    }

    #[test]
    fn checks_the_actual_flag_instead_of_assuming_support() {
        assert_eq!(flag(CFBoolean::true_value().into_CFType()), Some(true));
        assert_eq!(flag(CFBoolean::false_value().into_CFType()), Some(false));
        assert_eq!(flag(CFNumber::from(0).into_CFType()), Some(false));
        assert_eq!(flag(CFNumber::from(1).into_CFType()), Some(true));
        assert_eq!(flag(CFNumber::from(2).into_CFType()), None);
        assert_eq!(flag(CFString::new("false").into_CFType()), None);
        assert_eq!(check(API_DISABLED), Err(SelectionError::Permission));
        assert_eq!(check(super::super::ATTRIBUTE_UNSUPPORTED), Ok(false));
    }
}
