use crate::{config, streams::Streams, windows};
use serde_json::json;
use tauri::{Emitter, Manager, WebviewWindow};

#[tauri::command]
pub async fn disable_source_app(window: WebviewWindow, selection_id: String) -> Result<(), String> {
    super::require_window(&window, "toolbar")?;
    let app = window.app_handle();
    let handle = app.clone();
    let id = selection_id.clone();
    let bundle_id = config::disable_source_app(app.clone(), move || {
        handle.state::<Streams>().offered_bundle_id(&id)
    })
    .await
    .map_err(|e| e.to_string())?;
    app.emit_to(
        "settings",
        "pluck:app-disabled",
        json!({ "bundleId": bundle_id }),
    )
    .map_err(|_| "已禁用此应用，但无法通知设置窗口。请重试。".to_owned())?;
    windows::dismiss_offer(app, &selection_id);
    Ok(())
}
