use crate::{actions, ai::AgySessionBag, config::Action, streams::Streams};
use std::sync::{Mutex, PoisonError};
use tauri::{Manager, State, WebviewWindow};

// Register synchronously so a following cancel cannot overtake the start.
#[tauri::command]
pub fn start_action(
    window: WebviewWindow,
    streams: State<'_, Streams>,
    request_id: String,
    selection_id: String,
) -> Result<(), String> {
    super::require_window(&window, "popup")?;
    streams
        .start(window.app_handle().clone(), request_id, selection_id)
        .map_err(String::from)
}

#[tauri::command]
pub fn follow_up(
    window: WebviewWindow,
    streams: State<'_, Streams>,
    request_id: String,
    selection_id: String,
    question: String,
) -> Result<(), String> {
    super::require_window(&window, "popup")?;
    streams
        .follow_up(
            window.app_handle().clone(),
            request_id,
            selection_id,
            question,
        )
        .map_err(String::from)
}

#[tauri::command]
pub fn retry_last(
    window: WebviewWindow,
    streams: State<'_, Streams>,
    request_id: String,
    selection_id: String,
) -> Result<(), String> {
    super::require_window(&window, "popup")?;
    streams
        .retry_last(window.app_handle().clone(), request_id, selection_id)
        .map_err(String::from)
}

#[tauri::command]
pub fn cancel_action(
    window: WebviewWindow,
    streams: State<'_, Streams>,
    request_id: String,
) -> Result<(), String> {
    super::require_window(&window, "popup")?;
    streams.cancel(&request_id);
    Ok(())
}

#[tauri::command]
pub fn reserve_trial(window: WebviewWindow, request_id: String) -> Result<(), String> {
    super::require_window(&window, "settings")?;
    window.state::<Streams>().begin_trial(&request_id)?;
    Ok(())
}

#[tauri::command]
pub async fn test_action(
    window: WebviewWindow,
    request_id: String,
    action: Action,
    text: String,
) -> Result<String, String> {
    super::require_window(&window, "settings")?;
    let streams = window.state::<Streams>();
    let _task = streams.tasks.token();
    let cancel = streams.trial_token(&request_id)?;
    let output = Mutex::new(String::new());
    let agy_sessions = Mutex::new(AgySessionBag::default());
    let result = actions::run(
        window.app_handle().clone(),
        &action,
        &text,
        cancel.clone(),
        |chunk| {
            output
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push_str(chunk);
        },
        |command, session_id| {
            agy_sessions
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .record(command.to_owned(), session_id.to_owned());
        },
    )
    .await;
    let sessions = agy_sessions
        .into_inner()
        .unwrap_or_else(PoisonError::into_inner)
        .drain();
    streams.cleanup_agy(sessions);
    let stopped = cancel.is_cancelled();
    streams.cancel_trial(Some(&request_id));
    if stopped {
        return Err("试运行已停止。".into());
    }
    result?;
    Ok(output.into_inner().unwrap_or_else(PoisonError::into_inner))
}

#[tauri::command]
pub fn cancel_test_action(window: WebviewWindow, request_id: String) -> Result<(), String> {
    super::require_window(&window, "settings")?;
    window.state::<Streams>().cancel_trial(Some(&request_id));
    Ok(())
}
