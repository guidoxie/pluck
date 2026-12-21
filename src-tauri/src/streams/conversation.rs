use crate::{
    actions::Execution,
    ai::{self, AgySessionBag, Message, TurnRecord},
    config::ActionKind,
};
use std::sync::Arc;

pub enum RetryPlan {
    Initial,
    FollowUp {
        question: String,
        messages: Vec<Message>,
    },
}

pub struct Conversation {
    pub execution: Arc<Execution>,
    initial_reply: Option<String>,
    history: Vec<TurnRecord>,
    incomplete_question: Option<String>,
    agy_sessions: AgySessionBag,
}

impl Conversation {
    pub fn new(execution: Arc<Execution>) -> Self {
        Self {
            execution,
            initial_reply: None,
            history: Vec::new(),
            incomplete_question: None,
            agy_sessions: AgySessionBag::default(),
        }
    }

    pub fn reset_turns(&mut self) {
        self.initial_reply = None;
        self.history.clear();
        self.incomplete_question = None;
    }

    pub fn finish_initial(&mut self, reply: String) {
        self.initial_reply = Some(reply);
    }

    pub fn prepare_follow_up(
        &mut self,
        question: &str,
    ) -> Result<(String, Vec<Message>), &'static str> {
        if self.execution.action.kind != ActionKind::Ai {
            return Err("本地工具动作不支持追问。");
        }
        let Some(initial) = &self.initial_reply else {
            return Err("请先完成首轮动作后再追问。");
        };
        let trimmed = question.trim();
        if trimmed.is_empty() {
            return Err("请输入追问内容。");
        }
        let owned = trimmed.to_owned();
        let messages = self.follow_up_messages(initial, &owned);
        self.incomplete_question = Some(owned.clone());
        Ok((owned, messages))
    }

    pub fn finish_follow_up(&mut self, question: String, answer: String) {
        self.incomplete_question = None;
        self.history.push(TurnRecord { question, answer });
    }

    pub fn prepare_retry(&mut self) -> RetryPlan {
        if let Some(initial) = self.initial_reply.clone() {
            if let Some(question) = self.incomplete_question.clone() {
                let messages = self.follow_up_messages(&initial, &question);
                return RetryPlan::FollowUp { question, messages };
            }
            if let Some(last) = self.history.pop() {
                let question = last.question;
                let messages = self.follow_up_messages(&initial, &question);
                self.incomplete_question = Some(question.clone());
                return RetryPlan::FollowUp { question, messages };
            }
        }
        self.reset_turns();
        RetryPlan::Initial
    }

    pub fn record_agy_session(&mut self, command: String, id: String) {
        self.agy_sessions.record(command, id);
    }

    pub fn take_agy_sessions(&mut self) -> Vec<(String, Vec<String>)> {
        self.agy_sessions.drain()
    }

    fn follow_up_messages(&self, initial: &str, question: &str) -> Vec<Message> {
        ai::build_follow_up_messages(
            &self.execution.action.system_prompt,
            &self.execution.text,
            initial,
            &self.history,
            question,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Action;

    fn ai_execution() -> Arc<Execution> {
        Arc::new(Execution {
            id: "sel-1".into(),
            text: "ephemeral".into(),
            source: "Notes".into(),
            action: Action {
                id: "translate".into(),
                label: "翻译".into(),
                kind: ActionKind::Ai,
                enabled: true,
                system_prompt: "翻译为中文".into(),
                provider_id: None,
                script: String::new(),
            },
        })
    }

    #[test]
    fn follow_up_requires_completed_initial_turn_and_ai_action() {
        let mut conv = Conversation::new(ai_execution());
        assert!(conv.prepare_follow_up("为什么").is_err());

        conv.finish_initial("短暂的".into());
        assert!(conv.prepare_follow_up("   ").is_err());
        let (q, messages) = conv.prepare_follow_up(" 给个例句 ").unwrap();
        assert_eq!(q, "给个例句");
        assert_eq!(messages.len(), 3);
    }

    #[test]
    fn stopped_or_failed_follow_up_is_retriable_and_excluded_from_next_question() {
        let mut conv = Conversation::new(ai_execution());
        conv.finish_initial("短暂的".into());

        // Turn 2 fails/stops: never calls finish_follow_up.
        let (q1, _) = conv.prepare_follow_up("第一问").unwrap();
        assert_eq!(q1, "第一问");

        // Retry re-runs 第一问 without adding it to history.
        match conv.prepare_retry() {
            RetryPlan::FollowUp { question, messages } => {
                assert_eq!(question, "第一问");
                assert_eq!(messages.len(), 3);
            }
            RetryPlan::Initial => panic!("expected follow-up retry"),
        }

        // Sending a new question excludes the incomplete 第一问.
        let (q2, messages) = conv.prepare_follow_up("第二问").unwrap();
        assert_eq!(q2, "第二问");
        assert_eq!(messages.len(), 3);
        assert!(messages.iter().all(|m| !m.content.contains("第一问")));

        // Completing 第二问 adds it to history; retrying now pops and re-runs 第二问.
        conv.finish_follow_up(q2, "回答二".into());
        let (_, messages3) = conv.prepare_follow_up("第三问").unwrap();
        assert_eq!(messages3.len(), 5);
        conv.finish_follow_up("第三问".into(), "回答三".into());

        match conv.prepare_retry() {
            RetryPlan::FollowUp { question, messages } => {
                assert_eq!(question, "第三问");
                assert_eq!(messages.len(), 5);
            }
            RetryPlan::Initial => panic!("expected follow-up retry"),
        }
    }

    #[test]
    fn groups_and_deduplicates_agy_sessions_on_drain() {
        let mut conv = Conversation::new(ai_execution());
        conv.record_agy_session("agy".into(), "id-1".into());
        conv.record_agy_session("agy".into(), "id-1".into());
        conv.record_agy_session("agy".into(), "id-2".into());
        let sessions = conv.take_agy_sessions();
        assert_eq!(
            sessions,
            vec![("agy".into(), vec!["id-1".into(), "id-2".into()])]
        );
        assert!(conv.take_agy_sessions().is_empty());
    }
}
