use crate::{
    agents::{self, AgentModel, DetectedAgent},
    config::{self, ProviderKind, SavedSettings, Settings},
    macos::{
        accessibility,
        apps::{self, AppInfo},
        autostart, resize,
    },
    shortcut::ShortcutStateInfo,
    windows::{self, Popup},
};
use serde::Serialize;
use tauri::{AppHandle, Manager, State, WebviewWindow};
use tauri_plugin_clipboard_manager::ClipboardExt;
use tauri_plugin_opener::OpenerExt;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsResponse {
    #[serde(flatten)]
    saved: SavedSettings,
    shortcut_active: bool,
}

#[tauri::command]
pub async fn get_settings(window: WebviewWindow) -> Result<SettingsResponse, String> {
    super::require_window(&window, "settings")?;
    let saved = config::load(window.app_handle().clone())
        .await
        .map_err(|e| e.to_string())?;
    Ok(SettingsResponse {
        saved,
        shortcut_active: window.state::<ShortcutStateInfo>().is_active(),
    })
}

#[tauri::command]
pub async fn detect_agents(window: WebviewWindow) -> Result<[DetectedAgent; 4], String> {
    super::require_window(&window, "settings")?;
    tokio::task::spawn_blocking(agents::detect)
        .await
        .map_err(|_| "无法检测智能体，请重试。".to_owned())
}

#[tauri::command]
pub async fn resolve_blacklist_apps(
    window: WebviewWindow,
    bundle_ids: Vec<String>,
) -> Result<Vec<AppInfo>, String> {
    super::require_window(&window, "settings")?;
    tokio::task::spawn_blocking(move || apps::resolve_apps(bundle_ids))
        .await
        .map_err(|_| "无法读取应用信息，请重试。".to_owned())
}

#[tauri::command]
pub async fn list_agent_models(
    window: WebviewWindow,
    request_id: String,
    kind: ProviderKind,
    command: String,
) -> Result<Vec<AgentModel>, String> {
    super::require_window(&window, "settings")?;
    let streams = window.state::<crate::streams::Streams>();
    let _task = streams.tasks.token();
    let cancel = streams.begin_models(&request_id)?;
    let result = async {
        // Do not turn a path being typed in the editor into an executable command.
        if command.starts_with('/') {
            let saved = config::load(window.app_handle().clone())
                .await
                .map_err(|e| e.to_string())?;
            if !saved
                .settings
                .providers
                .iter()
                .any(|p| p.kind == kind && p.command == command)
            {
                return Err("请先保存自定义执行路径。".into());
            }
        }
        agents::list(kind, command, cancel)
            .await
            .map_err(str::to_owned)
    }
    .await;
    streams.cancel_models(Some(&request_id));
    result
}

#[tauri::command]
pub fn cancel_agent_models(window: WebviewWindow, request_id: String) -> Result<(), String> {
    super::require_window(&window, "settings")?;
    window
        .state::<crate::streams::Streams>()
        .cancel_models(Some(&request_id));
    Ok(())
}

#[tauri::command]
pub async fn save_settings(
    window: WebviewWindow,
    settings: Settings,
    api_keys: config::ApiKeys,
    known_blacklist: Vec<String>,
) -> Result<SettingsResponse, String> {
    super::require_window(&window, "settings")?;
    let app = window.app_handle().clone();
    let saved = config::save(
        app.clone(),
        settings,
        api_keys,
        known_blacklist,
        move || {
            let streams = app.state::<crate::streams::Streams>();
            streams.reset();
            streams.cancel_trial(None);
        },
    )
    .await
    .map_err(|e| e.to_string())?;
    windows::invalidate(window.app_handle());
    Ok(SettingsResponse {
        saved,
        shortcut_active: window.state::<ShortcutStateInfo>().is_active(),
    })
}

#[tauri::command]
pub async fn set_shortcut(window: WebviewWindow, shortcut: String) -> Result<(), String> {
    super::require_window(&window, "settings")?;
    config::set_shortcut(window.app_handle().clone(), shortcut)
        .await
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn get_status() -> bool {
    accessibility::is_trusted()
}

#[tauri::command]
pub async fn login_item(
    window: WebviewWindow,
    enabled: Option<bool>,
) -> Result<autostart::LoginItem, String> {
    super::require_window(&window, "settings")?;
    tokio::task::spawn_blocking(move || autostart::login_item(enabled))
        .await
        .map_err(|_| "无法访问系统登录项。")?
        .map_err(str::to_owned)
}

#[tauri::command]
pub fn open_settings(app: AppHandle) -> Result<(), String> {
    windows::settings(&app).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn open_accessibility(app: AppHandle) -> Result<(), String> {
    app.opener()
        .open_url(
            "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility",
            None::<&str>,
        )
        .map_err(|_| "无法打开系统设置，请前往“隐私与安全性 → 辅助功能”。".into())
}

#[tauri::command]
pub fn popup_ready(window: WebviewWindow, popup: State<'_, Popup>) -> Result<(), String> {
    super::require_window(&window, "popup")?;
    popup.ready.report(true);
    Ok(())
}

#[tauri::command]
pub fn resize_popup(window: WebviewWindow, request: resize::Resize) -> Result<(), String> {
    super::require_window(&window, "popup")?;
    resize::apply(&window, request).map_err(|_| "无法调整结果卡片大小。".to_owned())
}

#[tauri::command]
pub fn set_popup_pinned(
    window: WebviewWindow,
    popup: State<'_, Popup>,
    pinned: bool,
) -> Result<(), String> {
    super::require_window(&window, "popup")?;
    popup.set_pinned(pinned);
    Ok(())
}

#[tauri::command]
pub fn hide_popup(window: WebviewWindow) -> Result<(), String> {
    super::require_window(&window, "popup")?;
    windows::hide(window.app_handle()).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn copy_result(window: WebviewWindow, text: String) -> Result<(), String> {
    super::require_window(&window, "popup")?;
    let app = window.app_handle().clone();
    let state = window.state::<ShortcutStateInfo>();
    let _guard = state.clipboard.lock().await;
    tokio::task::spawn_blocking(move || app.clipboard().write_text(text))
        .await
        .map_err(|_| "无法执行复制。")?
        .map_err(|_| "无法写入剪贴板。".into())
}
