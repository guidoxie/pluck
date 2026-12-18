use crate::{ai, config, macos::selection::SelectionText};
use serde_json::json;
use std::sync::{Mutex, MutexGuard, PoisonError};
use tauri::{AppHandle, Emitter, Manager};
use tokio_util::{sync::CancellationToken, task::TaskTracker};

struct Request {
    id: String,
    cancel: CancellationToken,
}

#[derive(Default)]
struct Card {
    selection: Option<SelectionText>,
    request: Option<Request>,
}

impl Card {
    fn cancel(&mut self, id: Option<&str>) {
        if let Some(request) = self.request.take_if(|r| id.is_none_or(|id| r.id == id)) {
            request.cancel.cancel();
        }
    }
}

#[derive(Default)]
pub struct Streams {
    card: Mutex<Card>,
    pub tasks: TaskTracker,
}

impl Streams {
    fn card(&self) -> MutexGuard<'_, Card> {
        self.card.lock().unwrap_or_else(PoisonError::into_inner)
    }

    // An IPC request that arrives after the card closed or changed must not
    // start sending the previous selection, even when its JS listener raced.
    pub fn select(&self, selection: Option<SelectionText>) {
        let mut card = self.card();
        card.cancel(None);
        card.selection = selection;
    }

    pub fn cancel(&self, id: &str) {
        self.card().cancel(Some(id));
    }

    fn begin(
        &self,
        id: &str,
        text: &str,
        confirmed: bool,
    ) -> Result<CancellationToken, &'static str> {
        let mut card = self.card();
        let selection = card
            .selection
            .as_ref()
            .filter(|s| s.text == text)
            .ok_or("选区已失效，请重新划词。")?;
        if self.tasks.is_closed() || text.trim().is_empty() {
            return Err("选区已失效，请重新划词。");
        }
        if selection.requires_confirmation && !confirmed {
            return Err("请先确认要翻译的内容。");
        }
        if id.is_empty() || id.len() > 128 {
            return Err("请求标识无效。");
        }
        card.cancel(None);
        let cancel = CancellationToken::new();
        card.request = Some(Request {
            id: id.into(),
            cancel: cancel.clone(),
        });
        Ok(cancel)
    }

    pub fn start(
        &self,
        app: AppHandle,
        id: String,
        text: String,
        confirmed: bool,
    ) -> Result<(), &'static str> {
        let cancel = self.begin(&id, &text, confirmed)?;
        tauri::async_runtime::spawn(self.tasks.track_future(async move {
            let result = match config::provider(app.clone()).await {
                Ok(provider) => ai::translate(provider, &text, cancel.clone(), |delta| {
                    let payload = json!({"requestId": id, "delta": delta});
                    if app.emit_to("popup", "pluck:stream-chunk", payload).is_err() {
                        cancel.cancel();
                    }
                })
                .await
                .map_err(|e| e.to_string()),
                Err(error) => Err(error.to_string()),
            };
            if !cancel.is_cancelled() {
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
            app.state::<Streams>().cancel(&id);
        }));
        Ok(())
    }
}

// Keep the event loop alive until clipboard restoration and child reaping finish.
pub fn on_exit(app: &AppHandle, event: tauri::RunEvent) {
    if let tauri::RunEvent::ExitRequested { api, code, .. } = event {
        let streams = app.state::<Streams>();
        let first = streams.tasks.close();
        streams.select(None);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uncertain_copies_cannot_start_without_confirmation() {
        let streams = Streams::default();
        streams.select(Some(SelectionText {
            text: "line\n".into(),
            requires_confirmation: true,
        }));
        assert!(streams.begin("a", "line\n", false).is_err());
        assert!(streams.begin("b", "different", true).is_err());
        assert!(streams.begin("c", "line\n", true).is_ok());
        streams.select(None);
        assert!(streams.begin("d", "line\n", true).is_err());
    }

    #[test]
    fn retry_cancels_previous_and_late_stop_ignores_new_request() {
        let streams = Streams::default();
        streams.select(Some(SelectionText::selected("one".into())));
        let first = streams.begin("1", "one", false).unwrap();
        let next = streams.begin("2", "one", false).unwrap();
        assert!(first.is_cancelled());
        streams.cancel("1");
        assert!(!next.is_cancelled());
        streams.cancel("2");
        assert!(next.is_cancelled());
    }

    #[test]
    fn hide_and_replacement_reject_late_commands() {
        let streams = Streams::default();
        streams.select(Some(SelectionText::selected("old".into())));
        let first = streams.begin("a", "old", false).unwrap();
        streams.select(Some(SelectionText::selected("new".into())));
        assert!(first.is_cancelled());
        assert!(streams.begin("b", "old", false).is_err());
        let current = streams.begin("c", "new", false).unwrap();
        streams.select(None);
        assert!(current.is_cancelled());
        assert!(streams.begin("d", "new", false).is_err());
    }
}
