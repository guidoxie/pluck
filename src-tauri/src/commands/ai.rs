use crate::streams::Streams;
use tauri::{Manager, State, WebviewWindow};

// Register synchronously so a following cancel cannot overtake the start.
#[tauri::command]
pub fn start_ai_stream(
    window: WebviewWindow,
    streams: State<'_, Streams>,
    request_id: String,
    text: String,
    confirmed: bool,
) -> Result<(), String> {
    super::require_window(&window, "popup")?;
    streams
        .start(window.app_handle().clone(), request_id, text, confirmed)
        .map_err(String::from)
}

#[tauri::command]
pub fn cancel_ai_stream(
    window: WebviewWindow,
    streams: State<'_, Streams>,
    request_id: String,
) -> Result<(), String> {
    super::require_window(&window, "popup")?;
    streams.cancel(&request_id);
    Ok(())
}
