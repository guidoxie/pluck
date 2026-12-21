use super::Streams;
use crate::{
    actions::{self, Execution},
    ai::{self, Message},
};
use serde_json::json;
use std::sync::{Arc, Mutex, PoisonError};
use tauri::{AppHandle, Emitter, Manager};
use tokio_util::sync::CancellationToken;

pub(super) struct ActiveTurn {
    pub id: String,
    pub selection_id: String,
    pub cancel: CancellationToken,
    pub selected: Arc<Execution>,
}

pub(super) enum TurnPayload {
    Initial,
    FollowUp {
        question: String,
        messages: Vec<Message>,
    },
}

pub(super) fn spawn_turn(
    streams: &Streams,
    app: AppHandle,
    turn: ActiveTurn,
    payload: TurnPayload,
) {
    tauri::async_runtime::spawn(streams.tasks.track_future(async move {
        let reply = Mutex::new(String::new());
        let emit = |delta: &str| {
            reply
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push_str(delta);
            emit_chunk(&app, &turn.id, delta, &turn.cancel);
        };
        let on_session = |command: &str, session_id: &str| {
            app.state::<Streams>()
                .record_agy_session(&turn.selection_id, command, session_id);
        };
        let (result, follow_up_question) = match payload {
            TurnPayload::Initial => (
                actions::run(
                    app.clone(),
                    &turn.selected.action,
                    &turn.selected.text,
                    turn.cancel.clone(),
                    emit,
                    on_session,
                )
                .await,
                None,
            ),
            TurnPayload::FollowUp { question, messages } => (
                actions::follow_up(
                    app.clone(),
                    &turn.selected.action,
                    &messages,
                    turn.cancel.clone(),
                    emit,
                    on_session,
                )
                .await,
                Some(question),
            ),
        };
        if !turn.cancel.is_cancelled() {
            if result.is_ok() {
                let text = reply.into_inner().unwrap_or_else(PoisonError::into_inner);
                let state = app.state::<Streams>();
                match follow_up_question {
                    None => state.commit_initial(&turn.id, &turn.selection_id, text),
                    Some(question) => {
                        state.commit_follow_up(&turn.id, &turn.selection_id, question, text)
                    }
                }
            }
            emit_completion(&app, &turn.id, result);
        }
        app.state::<Streams>().cancel(&turn.id);
    }));
}

pub(super) fn cleanup_agy(streams: &Streams, sessions: Vec<(String, Vec<String>)>) {
    if sessions.is_empty() {
        return;
    }
    // tauri::async_runtime::spawn dispatches onto the registered global runtime
    // from any thread, including the macOS main thread where Handle::try_current() is Err.
    for (command, ids) in sessions {
        tauri::async_runtime::spawn(streams.tasks.track_future(ai::cleanup_agy(command, ids)));
    }
}

// Keep the event loop alive until clipboard restoration, agy cleanup, and child reaping finish.
pub fn on_exit(app: &AppHandle, event: tauri::RunEvent) {
    if let tauri::RunEvent::ExitRequested { api, code, .. } = event {
        let streams = app.state::<Streams>();
        streams.reset();
        streams.cancel_trial(None);
        streams.cancel_models(None);
        let first = streams.tasks.close();
        if !streams.tasks.is_empty() {
            api.prevent_exit();
            if first {
                let app = app.clone();
                let tasks = streams.tasks.clone();
                tauri::async_runtime::spawn(async move {
                    tasks.wait().await;
                    app.exit(code.unwrap_or_default());
                });
            }
        }
    }
}

fn emit_chunk(app: &AppHandle, id: &str, delta: &str, cancel: &CancellationToken) {
    let payload = json!({"requestId": id, "delta": delta});
    if !cancel.is_cancelled() && app.emit_to("popup", "pluck:stream-chunk", payload).is_err() {
        cancel.cancel();
    }
}

fn emit_completion(app: &AppHandle, id: &str, result: Result<(), String>) {
    let (event, payload) = match result {
        Ok(()) => ("pluck:stream-done", json!({"requestId": id})),
        Err(message) => (
            "pluck:stream-error",
            json!({"requestId": id, "message": message}),
        ),
    };
    if let Err(error) = app.emit_to("popup", event, payload) {
        eprintln!("Failed to deliver stream completion: {error}");
    }
}
