use objc2::rc::autoreleasepool;
use objc2_app_kit::NSWorkspace;
use thiserror::Error;

mod flow;

use super::{accessibility, clipboard};

#[derive(Debug, PartialEq)]
pub(crate) struct SelectionText {
    pub text: String,
    pub requires_confirmation: bool,
}

impl SelectionText {
    pub fn selected(text: String) -> Self {
        Self {
            text,
            requires_confirmation: false,
        }
    }
}

pub struct Selection {
    pub content: SelectionText,
    pub source_app: String,
    pub bundle_id: Option<String>,
}

#[derive(Debug, Error, PartialEq)]
pub enum SelectionError {
    #[error("此应用已加入黑名单，未读取选区。")]
    Blocked,
    #[error("请在“系统设置 → 隐私与安全性 → 辅助功能”中允许 Pluck 读取选区。")]
    Permission,
    #[error("请先在其他应用中选中文字，再按快捷键。")]
    Empty,
    #[error("当前应用未响应或无法读取选区，请重新选择文字后再试。")]
    Unavailable,
    #[error("当前处于安全输入状态，已停止读取。")]
    Sensitive,
    #[error("读取期间焦点已切换，请重新选择文字后再试。")]
    FocusChanged,
    #[error("剪贴板中有无法读取的格式，原内容已保留。请先保存需要的内容，再复制一段纯文本后重试。")]
    Backup,
    #[error("暂时无法读取剪贴板。请检查 Pluck 的粘贴权限，回到原应用重新选中后按划词快捷键。")]
    ClipboardUnavailable,
    #[error("剪贴板含受保护的内容，已保留原内容。请等敏感内容清除后再试。")]
    ClipboardProtected,
    #[error("macOS 已禁止 Pluck 访问剪贴板。请在系统设置中允许粘贴后重试。")]
    ClipboardDenied,
    #[error("剪贴板在读取期间有其他更新，已停止读取并保留新内容。")]
    ClipboardChanged,
    #[error("无法还原剪贴板，请检查剪贴板内容。")]
    Restore,
}

/// Capture the source in the shortcut callback, before any asynchronous work.
pub fn frontmost_pid() -> Option<i32> {
    autoreleasepool(|_| {
        NSWorkspace::sharedWorkspace()
            .frontmostApplication()
            .map(|app| app.processIdentifier())
            .filter(|pid| *pid > 0)
    })
}

fn check_pid(expected: Option<i32>, current: i32) -> Result<(), SelectionError> {
    if current <= 0 || expected != Some(current) {
        return Err(SelectionError::FocusChanged);
    }
    Ok(())
}

fn is_blocked(bundle: Option<&str>, blacklist: &[String]) -> bool {
    bundle.is_some_and(|id| {
        blacklist
            .iter()
            .any(|item| crate::config::matches_bundle_id(id, item))
    })
}

/// Run on a blocking worker, with one selection read in flight at a time.
pub fn read(expected_pid: Option<i32>, blacklist: &[String]) -> Result<Selection, SelectionError> {
    autoreleasepool(|_| {
        if !accessibility::is_trusted() {
            return Err(SelectionError::Permission);
        }
        let workspace = NSWorkspace::sharedWorkspace();
        let app = workspace
            .frontmostApplication()
            .ok_or(SelectionError::FocusChanged)?;
        let pid = app.processIdentifier();
        check_pid(expected_pid, pid)?;
        if pid as u32 == std::process::id() {
            return Err(SelectionError::Empty);
        }
        let bundle = app.bundleIdentifier().map(|id| id.to_string());
        if is_blocked(bundle.as_deref(), blacklist) {
            return Err(SelectionError::Blocked);
        }

        let check_source = || {
            if app.isTerminated() || workspace.frontmostApplication().as_ref() != Some(&app) {
                return Err(SelectionError::FocusChanged);
            }
            if accessibility::secure_input() {
                return Err(SelectionError::Sensitive);
            }
            Ok(())
        };
        check_source()?;

        let application = accessibility::application(pid)?;
        let focus = || {
            check_source()?;
            let current = accessibility::focused(&application)?;
            check_source()?;
            Ok(current)
        };
        let content = flow::acquire(
            focus,
            accessibility::Element::selected_text,
            || {
                check_source()?;
                let access = application.request_manual_access(&app)?;
                if access == accessibility::ManualAccess::Requested {
                    // Give the target a turn to publish its tree without blocking
                    // the UI or waiting seconds for a slow renderer.
                    std::thread::sleep(std::time::Duration::from_millis(50));
                }
                Ok(access)
            },
            accessibility::Element::control,
            |evidence, check_focus| clipboard::copy_selection(pid, evidence, check_focus),
        )?;
        let source_app = app
            .localizedName()
            .map(|name| name.to_string())
            .or_else(|| bundle.clone())
            .unwrap_or_default();
        Ok(Selection {
            content,
            source_app,
            bundle_id: bundle,
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blacklist_uses_exact_bundle_ids_not_names_or_prefixes() {
        let list = vec![" com.Example.App ".to_owned()];
        assert!(is_blocked(Some("com.example.app"), &list));
        assert!(!is_blocked(Some("com.example.app.beta"), &list));
        assert!(!is_blocked(Some("App"), &list));
        assert!(!is_blocked(None, &list));
    }

    #[test]
    fn queued_read_requires_the_original_frontmost_process() {
        assert_eq!(check_pid(Some(42), 42), Ok(()));
        for (expected, current) in [(Some(42), 77), (None, 77), (Some(-1), -1)] {
            assert_eq!(
                check_pid(expected, current),
                Err(SelectionError::FocusChanged)
            );
        }
    }
}
