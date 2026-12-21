use objc2::{
    msg_send,
    rc::{Retained, autoreleasepool},
    runtime::{AnyClass, AnyObject, Bool},
};
use objc2_foundation::NSBundle;
use serde::Serialize;

#[link(name = "ServiceManagement", kind = "framework")]
unsafe extern "C" {}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LoginItem {
    Disabled,
    Enabled,
    RequiresApproval,
    NotFound,
    Unsupported,
    Unbundled,
}

fn status(value: isize) -> Result<LoginItem, &'static str> {
    // An app not yet known to the system may still request registration.
    match value {
        0 => Ok(LoginItem::Disabled),
        1 => Ok(LoginItem::Enabled),
        2 => Ok(LoginItem::RequiresApproval),
        3 => Ok(LoginItem::NotFound),
        _ => Err("无法读取 Pluck 登录项，请在系统设置中检查。"),
    }
}

fn read(service: &AnyObject) -> Result<LoginItem, &'static str> {
    // SAFETY: Only called with a live SMAppService. Its status is an NSInteger.
    status(unsafe { msg_send![service, status] })
}

// Read back the system state even after a denied request. macOS can require
// user approval and changes made in System Settings must remain authoritative.
pub fn login_item(enabled: Option<bool>) -> Result<LoginItem, &'static str> {
    // A focus refresh can race a toggle when the user switches tabs.
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = LOCK.lock().map_err(|_| "无法访问系统登录项。")?;
    autoreleasepool(|_| {
        let Some(class) = AnyClass::get(c"SMAppService") else {
            return Ok(LoginItem::Unsupported);
        };
        if !NSBundle::mainBundle()
            .bundlePath()
            .to_string()
            .ends_with(".app")
        {
            return Ok(LoginItem::Unbundled);
        }
        // SAFETY: The class lookup gates macOS 13+. This property returns a
        // non-null SMAppService instance, retained by msg_send! for this scope.
        let service: Retained<AnyObject> = unsafe { msg_send![class, mainAppService] };
        let current = read(&service)?;
        let Some(enabled) = enabled else {
            return Ok(current);
        };
        if enabled == matches!(current, LoginItem::Enabled | LoginItem::RequiresApproval) {
            return Ok(current);
        }
        let error = std::ptr::null_mut::<*mut AnyObject>();
        // SAFETY: Both SMAppService selectors return BOOL and accept a null
        // NSError **. The retained main app service outlives the call.
        let success: Bool = unsafe {
            if enabled {
                msg_send![&*service, registerAndReturnError: error]
            } else {
                msg_send![&*service, unregisterAndReturnError: error]
            }
        };
        let updated = read(&service)?;
        if updated == LoginItem::NotFound || (!success.as_bool() && updated == current) {
            return Err(
                "无法更改开机自启，请将 Pluck.app 放入「应用程序」后重新打开，并检查系统登录项。",
            );
        }
        Ok(updated)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distinguishes_pending_approval_from_enabled_and_unavailable() {
        assert_eq!(status(0), Ok(LoginItem::Disabled));
        assert_eq!(status(1), Ok(LoginItem::Enabled));
        assert_eq!(status(2), Ok(LoginItem::RequiresApproval));
        assert_eq!(status(3), Ok(LoginItem::NotFound));
        assert!(status(-1).is_err());
    }

    #[test]
    fn test_binary_is_never_registered_as_a_login_item() {
        if objc2::available!(macos = 13.0) {
            assert_eq!(login_item(None), Ok(LoginItem::Unbundled));
        }
    }
}
