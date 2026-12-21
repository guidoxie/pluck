pub mod accessibility;
pub mod apps;
pub mod autostart;
mod clipboard;
pub mod credentials;
pub mod panel;
pub mod popup;
pub mod resize;
pub mod selection;

// Some package managers launch a wrapper and a separate model client.
pub(super) fn stop_agent_group(child: &tokio::process::Child) {
    if let Some(pid) = child
        .id()
        .and_then(|id| i32::try_from(id).ok())
        .filter(|id| *id > 1)
    {
        // SAFETY: the caller created a private group with this unreaped child's PID.
        // Never signal group 0 (the caller's own group) or a negative identifier.
        unsafe { libc::killpg(pid, libc::SIGKILL) };
    }
}

pub(super) fn is_executable_file(path: &std::path::Path) -> bool {
    use objc2_foundation::{NSFileManager, NSString};

    let Some(name) = path.to_str() else {
        return false;
    };
    // Check the current user's access, including ACLs, and exclude directories.
    path.is_file()
        && objc2::rc::autoreleasepool(|_| {
            NSFileManager::defaultManager().isExecutableFileAtPath(&NSString::from_str(name))
        })
}
