mod conversation;
mod runner;
mod slot;

pub use runner::on_exit;

use crate::{
    actions::{Choice, Execution, Offer, STALE},
    ai::Message,
};
use conversation::{Conversation, RetryPlan};
use runner::{ActiveTurn, TurnPayload};
use slot::Slot;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use tauri::AppHandle;
use tokio_util::{sync::CancellationToken, task::TaskTracker};

enum Stage {
    Offering(Box<Offer>),
    Selected(Box<Conversation>),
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

    fn selected_mut(&mut self, id: &str) -> Result<&mut Conversation, &'static str> {
        match &mut self.stage {
            Some(Stage::Selected(conv)) if conv.execution.id == id => Ok(conv),
            _ => Err(STALE),
        }
    }

    fn take_agy_sessions(&mut self) -> Vec<(String, Vec<String>)> {
        match &mut self.stage {
            Some(Stage::Selected(conv)) => conv.take_agy_sessions(),
            _ => Vec::new(),
        }
    }
}

struct FollowUpStart {
    cancel: CancellationToken,
    execution: Arc<Execution>,
    question: String,
    messages: Vec<Message>,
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

    pub fn cleanup_agy(&self, sessions: Vec<(String, Vec<String>)>) {
        runner::cleanup_agy(self, sessions);
    }

    pub(super) fn record_agy_session(
        &self,
        selection_id: &str,
        command: &str,
        conversation_id: &str,
    ) {
        let orphan = {
            let mut card = self.card();
            if !self.tasks.is_closed()
                && let Ok(conv) = card.selected_mut(selection_id)
            {
                conv.record_agy_session(command.to_owned(), conversation_id.to_owned());
                None
            } else {
                Some(vec![(command.to_owned(), vec![conversation_id.to_owned()])])
            }
        };
        if let Some(sessions) = orphan {
            self.cleanup_agy(sessions);
        }
    }

    pub fn reset(&self) {
        let sessions = {
            let mut card = self.card();
            card.request.cancel(None);
            let sessions = card.take_agy_sessions();
            card.stage = None;
            sessions
        };
        self.cleanup_agy(sessions);
    }

    pub fn offer(&self, offer: Offer) {
        let sessions = {
            let mut card = self.card();
            card.request.cancel(None);
            let sessions = card.take_agy_sessions();
            card.stage = Some(Stage::Offering(Box::new(offer)));
            sessions
        };
        self.cleanup_agy(sessions);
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
            Choice::Run(execution) => Some(Stage::Selected(Box::new(Conversation::new(
                execution.clone(),
            )))),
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
        if self.tasks.is_closed() {
            return Err(STALE);
        }
        let selected = {
            let conv = card.selected_mut(selection_id)?;
            conv.reset_turns();
            conv.execution.clone()
        };
        Ok((card.request.replace(id)?, selected))
    }

    fn begin_follow_up(
        &self,
        id: &str,
        selection_id: &str,
        question: &str,
    ) -> Result<FollowUpStart, &'static str> {
        let mut card = self.card();
        if self.tasks.is_closed() {
            return Err(STALE);
        }
        let (execution, normalized, messages) = {
            let conv = card.selected_mut(selection_id)?;
            let (normalized, messages) = conv.prepare_follow_up(question)?;
            (conv.execution.clone(), normalized, messages)
        };
        let cancel = card.request.replace(id)?;
        Ok(FollowUpStart {
            cancel,
            execution,
            question: normalized,
            messages,
        })
    }

    fn begin_retry(
        &self,
        id: &str,
        selection_id: &str,
    ) -> Result<(CancellationToken, Arc<Execution>, RetryPlan), &'static str> {
        let mut card = self.card();
        if self.tasks.is_closed() {
            return Err(STALE);
        }
        let (execution, plan) = {
            let conv = card.selected_mut(selection_id)?;
            let plan = conv.prepare_retry();
            (conv.execution.clone(), plan)
        };
        let cancel = card.request.replace(id)?;
        Ok((cancel, execution, plan))
    }

    pub(super) fn commit_initial(&self, request_id: &str, selection_id: &str, reply: String) {
        if reply.trim().is_empty() {
            return;
        }
        let mut card = self.card();
        if card.request.is_active(request_id)
            && let Ok(conv) = card.selected_mut(selection_id)
        {
            conv.finish_initial(reply);
        }
    }

    pub(super) fn commit_follow_up(
        &self,
        request_id: &str,
        selection_id: &str,
        question: String,
        answer: String,
    ) {
        if answer.trim().is_empty() {
            return;
        }
        let mut card = self.card();
        if card.request.is_active(request_id)
            && let Ok(conv) = card.selected_mut(selection_id)
        {
            conv.finish_follow_up(question, answer);
        }
    }

    pub fn start(
        &self,
        app: AppHandle,
        id: String,
        selection_id: String,
    ) -> Result<(), &'static str> {
        let (cancel, selected) = self.begin(&id, &selection_id)?;
        let turn = ActiveTurn {
            id,
            selection_id,
            cancel,
            selected,
        };
        runner::spawn_turn(self, app, turn, TurnPayload::Initial);
        Ok(())
    }

    pub fn follow_up(
        &self,
        app: AppHandle,
        id: String,
        selection_id: String,
        question: String,
    ) -> Result<(), &'static str> {
        let start = self.begin_follow_up(&id, &selection_id, &question)?;
        let turn = ActiveTurn {
            id,
            selection_id,
            cancel: start.cancel,
            selected: start.execution,
        };
        let payload = TurnPayload::FollowUp {
            question: start.question,
            messages: start.messages,
        };
        runner::spawn_turn(self, app, turn, payload);
        Ok(())
    }

    pub fn retry_last(
        &self,
        app: AppHandle,
        id: String,
        selection_id: String,
    ) -> Result<(), &'static str> {
        let (cancel, selected, plan) = self.begin_retry(&id, &selection_id)?;
        let turn = ActiveTurn {
            id,
            selection_id,
            cancel,
            selected,
        };
        let payload = match plan {
            RetryPlan::Initial => TurnPayload::Initial,
            RetryPlan::FollowUp { question, messages } => {
                TurnPayload::FollowUp { question, messages }
            }
        };
        runner::spawn_turn(self, app, turn, payload);
        Ok(())
    }

    pub fn begin_trial(&self, id: &str) -> Result<CancellationToken, &'static str> {
        slot::begin(&self.trial, &self.tasks, id)
    }

    // test_action is asynchronous. If Stop, window close, a settings save
    // or a newer trial won the race, do not start a request with the sample.
    pub fn trial_token(&self, id: &str) -> Result<CancellationToken, &'static str> {
        slot::token(&self.trial, id, "试运行已停止。")
    }

    pub fn cancel_trial(&self, id: Option<&str>) {
        slot::cancel(&self.trial, id);
    }

    pub fn begin_models(&self, id: &str) -> Result<CancellationToken, &'static str> {
        slot::begin(&self.models, &self.tasks, id)
    }

    pub fn cancel_models(&self, id: Option<&str>) {
        slot::cancel(&self.models, id);
    }
}

#[cfg(test)]
mod tests;
