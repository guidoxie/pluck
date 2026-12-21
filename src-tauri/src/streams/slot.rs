use std::sync::{Mutex, PoisonError};
use tokio_util::{sync::CancellationToken, task::TaskTracker};

struct Request {
    id: String,
    cancel: CancellationToken,
}

#[derive(Default)]
pub(super) struct Slot(Option<Request>);

impl Slot {
    pub fn is_active(&self, id: &str) -> bool {
        self.0.as_ref().is_some_and(|r| r.id == id)
    }

    pub fn cancel(&mut self, id: Option<&str>) {
        if let Some(request) = self.0.take_if(|r| id.is_none_or(|id| r.id == id)) {
            request.cancel.cancel();
        }
    }

    pub fn replace(&mut self, id: &str) -> Result<CancellationToken, &'static str> {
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

pub(super) fn begin(
    slot: &Mutex<Slot>,
    tasks: &TaskTracker,
    id: &str,
) -> Result<CancellationToken, &'static str> {
    let mut guard = slot.lock().unwrap_or_else(PoisonError::into_inner);
    if tasks.is_closed() {
        return Err("应用正在退出。");
    }
    guard.replace(id)
}

pub(super) fn token(
    slot: &Mutex<Slot>,
    id: &str,
    stopped: &'static str,
) -> Result<CancellationToken, &'static str> {
    slot.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .0
        .as_ref()
        .filter(|r| r.id == id)
        .map(|r| r.cancel.clone())
        .ok_or(stopped)
}

pub(super) fn cancel(slot: &Mutex<Slot>, id: Option<&str>) {
    slot.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .cancel(id);
}
