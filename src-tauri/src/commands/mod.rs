pub mod ai;
pub mod context;
pub mod system;
pub mod toolbar;

fn require_window(window: &tauri::WebviewWindow, label: &str) -> Result<(), String> {
    if window.label() == label {
        Ok(())
    } else {
        Err("此窗口无权执行该操作。".into())
    }
}
