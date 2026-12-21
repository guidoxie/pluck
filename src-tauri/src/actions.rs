use crate::{
    ai,
    config::{self, Action, ActionKind, Settings},
    macos::selection::Selection,
    tools,
};
use serde_json::{Value, json};
use std::sync::Arc;
use tauri::AppHandle;
use tokio_util::sync::CancellationToken;

pub const STALE: &str = "选区已失效，请重新划词。";

// The toolbar only receives display metadata. Text stays in Rust until a click.
pub struct Offer {
    pub id: String,
    pub selection: Selection,
    pub settings: Settings,
}

pub enum Choice {
    Run(Arc<Execution>),
    Configure { action_id: Option<String> },
}

pub struct Execution {
    pub id: String,
    pub text: String,
    pub source: String,
    pub action: Action,
}

impl Offer {
    pub fn payload(&self) -> Value {
        let actions: Vec<_> = self
            .settings
            .actions
            .iter()
            .filter(|a| a.enabled)
            .map(|a| json!({"id": a.id, "label": a.label, "kind": a.kind}))
            .collect();
        json!({
            "selectionId": self.id, "actions": actions,
            "sourceApp": self.selection.source_app,
            "canDisableApp": self.source_bundle_id().is_some(),
        })
    }

    pub fn source_bundle_id(&self) -> Option<&str> {
        self.selection
            .bundle_id
            .as_deref()
            .filter(|id| config::valid_bundle_id(id))
    }

    pub fn choose(&self, action_id: &str) -> Result<Choice, &'static str> {
        let text = &self.selection.content.text;
        if text.trim().is_empty() {
            return Err(STALE);
        }
        let action = self
            .settings
            .actions
            .iter()
            .find(|a| a.id == action_id && a.enabled)
            .ok_or("动作不可用，请重新划词。")?;
        if action.kind == ActionKind::Ai
            && !self.settings.has_provider(action.provider_id.as_deref())
        {
            return Ok(Choice::Configure {
                action_id: action.provider_id.as_ref().map(|_| action.id.clone()),
            });
        }
        Ok(Choice::Run(Arc::new(Execution {
            id: self.id.clone(),
            text: text.clone(),
            source: self.selection.source_app.clone(),
            action: action.clone(),
        })))
    }
}

impl Execution {
    pub fn payload(&self) -> Value {
        json!({
            "selectionId": self.id, "text": self.text, "sourceApp": self.source,
            "actionId": self.action.id, "label": self.action.label, "kind": self.action.kind,
        })
    }
}

pub async fn run(
    app: AppHandle,
    action: &Action,
    text: &str,
    cancel: CancellationToken,
    emit: impl Fn(&str) + Send + Sync,
    on_session: impl Fn(&str, &str) + Send + Sync,
) -> Result<(), String> {
    action.validate().map_err(|e| e.to_string())?;
    if text.trim().is_empty() {
        return Err("请输入待处理的文本。".into());
    }
    if cancel.is_cancelled() {
        return Err("已停止。".into());
    }
    match action.kind {
        ActionKind::Ai => {
            let service = config::provider(app, action.provider_id.clone())
                .await
                .map_err(|e| e.to_string())?;
            let messages = [ai::Message::user(text)];
            ai::run_messages(
                service,
                &action.system_prompt,
                &messages,
                cancel,
                emit,
                on_session,
            )
            .await
            .map_err(|e| e.to_string())
        }
        ActionKind::Tool => {
            let output = tools::run(action.script.clone(), text.into(), cancel.clone())
                .await
                .map_err(|e| e.to_string())?;
            if !cancel.is_cancelled() {
                emit(&output);
            }
            Ok(())
        }
    }
}

pub async fn follow_up(
    app: AppHandle,
    action: &Action,
    messages: &[ai::Message],
    cancel: CancellationToken,
    emit: impl Fn(&str) + Send + Sync,
    on_session: impl Fn(&str, &str) + Send + Sync,
) -> Result<(), String> {
    if action.kind != ActionKind::Ai {
        return Err("本地工具动作不支持追问。".into());
    }
    action.validate().map_err(|e| e.to_string())?;
    if messages.is_empty() {
        return Err("请输入追问内容。".into());
    }
    if cancel.is_cancelled() {
        return Err("已停止。".into());
    }
    let service = config::provider(app, action.provider_id.clone())
        .await
        .map_err(|e| e.to_string())?;
    ai::run_messages(
        service,
        ai::FOLLOW_UP_SYSTEM_PROMPT,
        messages,
        cancel,
        emit,
        on_session,
    )
    .await
    .map_err(|e| e.to_string())
}
