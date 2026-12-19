use crate::actions::{self, Choice, Execution, Offer, STALE};
use serde_json::json;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use tauri::{AppHandle, Emitter, Manager};
use tokio_util::{sync::CancellationToken, task::TaskTracker};

struct Request {
    id: String,
    cancel: CancellationToken,
}

#[derive(Default)]
struct Slot(Option<Request>);

impl Slot {
    fn cancel(&mut self, id: Option<&str>) {
        if let Some(request) = self.0.take_if(|r| id.is_none_or(|id| r.id == id)) {
            request.cancel.cancel();
        }
    }

    fn replace(&mut self, id: &str) -> Result<CancellationToken, &'static str> {
        if id.is_empty() || id.len() > 128 {
            return Err("请求标识无效。");
        }
        self.cancel(None);
        let cancel = CancellationToken::new();
        self.0 = Some(Request {
            id: id.into(),
            cancel: cancel.clone(),
        });
        Ok(cancel)
    }
}

enum Stage {
    Offering(Box<Offer>),
    Selected(Arc<Execution>),
}

#[derive(Default)]
struct Card {
    stage: Option<Stage>,
    request: Slot,
}

impl Card {
    fn offer(&self, id: &str) -> Result<&Offer, &'static str> {
        match &self.stage {
            Some(Stage::Offering(offer)) if offer.id == id => Ok(offer),
            _ => Err(STALE),
        }
    }
}

#[derive(Default)]
pub struct Streams {
    card: Mutex<Card>,
    trial: Mutex<Slot>,
    models: Mutex<Slot>,
    pub tasks: TaskTracker,
}

impl Streams {
    fn card(&self) -> MutexGuard<'_, Card> {
        self.card.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn reset(&self) {
        let mut card = self.card();
        card.request.cancel(None);
        card.stage = None;
    }

    pub fn offer(&self, offer: Offer) {
        let mut card = self.card();
        card.request.cancel(None);
        card.stage = Some(Stage::Offering(Box::new(offer)));
    }

    pub fn clear_offer(&self) -> bool {
        let mut card = self.card();
        if matches!(card.stage, Some(Stage::Offering(_))) {
            card.stage = None;
            true
        } else {
            false
        }
    }

    pub fn pending(&self, id: &str) -> bool {
        self.card().offer(id).is_ok()
    }

    pub fn offered_bundle_id(&self, id: &str) -> Result<String, &'static str> {
        self.card()
            .offer(id)?
            .source_bundle_id()
            .map(str::to_owned)
            .ok_or("无法识别来源应用的标识。")
    }

    pub fn choose(&self, id: &str, action: &str) -> Result<Choice, &'static str> {
        let mut card = self.card();
        let selected = card.offer(id)?.choose(action)?;
        card.stage = match &selected {
            Choice::Run(execution) => Some(Stage::Selected(execution.clone())),
            Choice::Configure { .. } => None,
        };
        Ok(selected)
    }

    pub fn cancel(&self, id: &str) {
        self.card().request.cancel(Some(id));
    }

    fn begin(
        &self,
        id: &str,
        selection_id: &str,
    ) -> Result<(CancellationToken, Arc<Execution>), &'static str> {
        let mut card = self.card();
        let Some(Stage::Selected(selected)) = &card.stage else {
            return Err(STALE);
        };
        if self.tasks.is_closed() || selected.id != selection_id {
            return Err(STALE);
        }
        let selected = selected.clone();
        Ok((card.request.replace(id)?, selected))
    }

    pub fn start(
        &self,
        app: AppHandle,
        id: String,
        selection_id: String,
    ) -> Result<(), &'static str> {
        let (cancel, selected) = self.begin(&id, &selection_id)?;
        tauri::async_runtime::spawn(self.tasks.track_future(async move {
            let result = actions::run(
                app.clone(),
                &selected.action,
                &selected.text,
                cancel.clone(),
                |delta| {
                    let payload = json!({"requestId": id, "delta": delta});
                    if !cancel.is_cancelled()
                        && app.emit_to("popup", "pluck:stream-chunk", payload).is_err()
                    {
                        cancel.cancel();
                    }
                },
            )
            .await;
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

    pub fn begin_trial(&self, id: &str) -> Result<CancellationToken, &'static str> {
        let mut trial = self.trial.lock().unwrap_or_else(PoisonError::into_inner);
        if self.tasks.is_closed() {
            return Err("应用正在退出。");
        }
        trial.replace(id)
    }

    // test_action is asynchronous. If Stop, window close, a settings save
    // or a newer trial won the race, do not start a request with the sample.
    pub fn trial_token(&self, id: &str) -> Result<CancellationToken, &'static str> {
        self.trial
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .0
            .as_ref()
            .filter(|r| r.id == id)
            .map(|r| r.cancel.clone())
            .ok_or("试运行已停止。")
    }

    pub fn cancel_trial(&self, id: Option<&str>) {
        self.trial
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .cancel(id);
    }

    pub fn begin_models(&self, id: &str) -> Result<CancellationToken, &'static str> {
        let mut slot = self.models.lock().unwrap_or_else(PoisonError::into_inner);
        if self.tasks.is_closed() {
            return Err("应用正在退出。");
        }
        slot.replace(id)
    }

    pub fn cancel_models(&self, id: Option<&str>) {
        self.models
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .cancel(id);
    }
}

// Keep the event loop alive until clipboard restoration and child reaping finish.
pub fn on_exit(app: &AppHandle, event: tauri::RunEvent) {
    if let tauri::RunEvent::ExitRequested { api, code, .. } = event {
        let streams = app.state::<Streams>();
        let first = streams.tasks.close();
        streams.reset();
        streams.cancel_trial(None);
        streams.cancel_models(None);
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
mod tests;
