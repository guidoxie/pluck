use super::{Action, ActionKind, ConfigError, ProviderConfig, ProviderKind, Settings, presets};
use crate::{agents, ai};
use std::collections::HashSet;

fn valid_id(id: &str) -> bool {
    (1..=128).contains(&id.len())
        && id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
}

pub fn valid_bundle_id(id: &str) -> bool {
    id.split('.').all(valid_id)
}

impl ProviderConfig {
    pub(super) fn validate(&self) -> Result<(), ConfigError> {
        if !valid_id(&self.id) {
            return Err(ConfigError::Invalid("模型服务标识无效。"));
        }
        if self.name.trim().is_empty() || self.name.contains(char::is_control) {
            return Err(ConfigError::Invalid("请填写模型服务名称。"));
        }
        if self.model.contains(char::is_control) {
            return Err(ConfigError::Invalid("模型名称不能包含控制字符。"));
        }
        match self.kind {
            ProviderKind::Claude | ProviderKind::Codex | ProviderKind::Pi | ProviderKind::Agy => {
                if !agents::valid_command(self.kind, &self.command) {
                    return Err(ConfigError::Invalid(
                        "请填写对应智能体的命令名或可执行文件的绝对路径。",
                    ));
                }
                if self.model.trim_start().starts_with('-') {
                    return Err(ConfigError::Invalid("智能体的模型名称不能以 - 开头。"));
                }
                if !agents::valid_effort(self.kind, &self.effort) {
                    return Err(ConfigError::Invalid("请选择有效的推理强度。"));
                }
            }
            ProviderKind::OpenAi => {
                ai::chat_url(&self.base_url)?;
                if self.model.trim().is_empty() {
                    return Err(ConfigError::Invalid("请填写模型名称。"));
                }
                if !self.effort.is_empty() {
                    return Err(ConfigError::Invalid(
                        "OpenAI 兼容接口暂不支持设置推理强度。",
                    ));
                }
            }
        }
        Ok(())
    }
}

impl Action {
    pub fn validate(&self) -> Result<(), ConfigError> {
        if !valid_id(&self.id) {
            return Err(ConfigError::Invalid("动作标识无效。"));
        }
        if self.label.trim().is_empty() || self.label.contains(char::is_control) {
            return Err(ConfigError::Invalid("请填写动作名称。"));
        }
        match self.kind {
            ActionKind::Ai => {
                // Preserve broken bindings so deleting a provider never reroutes an action.
                if self.provider_id.as_deref().is_some_and(|id| !valid_id(id)) {
                    return Err(ConfigError::MissingProvider);
                }
                if self.system_prompt.trim().is_empty() || self.system_prompt.contains('\0') {
                    return Err(ConfigError::Invalid("请填写有效的系统提示词。"));
                }
                if !self.script.is_empty() {
                    return Err(ConfigError::Invalid("AI 动作不能包含本地脚本。"));
                }
            }
            ActionKind::Tool => {
                if self.provider_id.is_some() || !self.system_prompt.is_empty() {
                    return Err(ConfigError::Invalid(
                        "本地工具不能指定模型服务或系统提示词。",
                    ));
                }
                if self.script.trim().is_empty() || self.script.contains('\0') {
                    return Err(ConfigError::Invalid("请填写本地工具脚本。"));
                }
            }
        }
        Ok(())
    }
}

impl Settings {
    pub(super) fn normalize(&mut self) -> Result<(), ConfigError> {
        let mut ids = HashSet::new();
        let mut names = HashSet::new();
        for provider in &mut self.providers {
            provider.name = provider.name.trim().to_owned();
            provider.command = provider.command.trim().to_owned();
            provider.base_url = provider.base_url.trim().trim_end_matches('/').to_owned();
            provider.model = provider.model.trim().to_owned();
            provider.validate()?;
            if !ids.insert(&provider.id) || !names.insert(&provider.name) {
                return Err(ConfigError::Invalid("模型服务的标识或名称重复。"));
            }
        }
        if self.default_provider_id.is_some() && !self.has_provider(None) {
            return Err(ConfigError::MissingProvider);
        }

        let mut action_ids = HashSet::new();
        for action in &mut self.actions {
            action.label = action.label.trim().to_owned();
            action.validate()?;
            if !action_ids.insert(&action.id) {
                return Err(ConfigError::Invalid("动作标识重复。"));
            }
        }
        for preset in presets::actions() {
            if !self
                .actions
                .iter()
                .any(|a| a.id == preset.id && a.kind == preset.kind)
            {
                return Err(ConfigError::Invalid("不能删除预置动作或更改其类型。"));
            }
        }

        let mut seen = HashSet::new();
        for id in &mut self.blacklist {
            *id = id.trim().to_owned();
            if !valid_bundle_id(id) {
                return Err(ConfigError::Invalid(
                    "请使用有效的应用标识，例如 com.apple.Safari。",
                ));
            }
        }
        self.blacklist
            .retain(|id| seen.insert(super::blacklist::bundle_key(id)));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::test_provider;

    #[test]
    fn agents_accept_only_their_own_command_or_an_absolute_path_and_optional_model() {
        let mut provider = test_provider("one");
        for (kind, command) in [
            (ProviderKind::Claude, "claude"),
            (ProviderKind::Codex, "codex"),
            (ProviderKind::Pi, "pi"),
            (ProviderKind::Agy, "agy"),
        ] {
            provider.kind = kind;
            provider.model.clear();
            for invalid in ["claude --print", "./codex", "", "/bi\0n/claude", "gemini"] {
                provider.command = invalid.into();
                assert!(provider.validate().is_err());
            }
            for name in ["claude", "codex", "pi", "agy"] {
                provider.command = name.into();
                assert_eq!(provider.validate().is_ok(), name == command);
            }
            provider.command = "/path with spaces/agent".into();
            provider.validate().unwrap();
            for invalid in ["--help", " -v", "a\nb"] {
                provider.model = invalid.into();
                assert!(provider.validate().is_err());
            }
        }
    }

    #[test]
    fn effort_is_optional_and_limited_to_agent_presets() {
        let mut provider = test_provider("one");
        for effort in [
            "", "low", "medium", "high", "xhigh", "max", "ultra", "off", "minimal", "none", "auto",
            "--help", "high\n",
        ] {
            provider.effort = effort.into();
            provider.kind = ProviderKind::OpenAi;
            assert_eq!(provider.validate().is_ok(), effort.is_empty());
            provider.kind = ProviderKind::Codex;
            provider.command = "codex".into();
            assert_eq!(
                provider.validate().is_ok(),
                matches!(
                    effort,
                    "" | "low" | "medium" | "high" | "xhigh" | "max" | "ultra" | "minimal" | "none"
                )
            );
            provider.kind = ProviderKind::Claude;
            provider.command = "claude".into();
            assert_eq!(
                provider.validate().is_ok(),
                matches!(effort, "" | "low" | "medium" | "high" | "xhigh" | "max")
            );
            provider.kind = ProviderKind::Pi;
            provider.command = "pi".into();
            assert_eq!(
                provider.validate().is_ok(),
                matches!(
                    effort,
                    "" | "off" | "minimal" | "low" | "medium" | "high" | "xhigh" | "max"
                )
            );
            provider.kind = ProviderKind::Agy;
            provider.command = "agy".into();
            assert_eq!(
                provider.validate().is_ok(),
                matches!(
                    effort,
                    "" | "none" | "low" | "medium" | "high" | "xhigh" | "max"
                )
            );
        }
    }

    #[test]
    fn invalid_or_duplicate_identifiers_and_blank_names_cannot_be_saved() {
        for id in ["", "../bad", "a:b", "a\0b", &"x".repeat(129)] {
            let mut settings = Settings::default();
            settings.actions[0].id = id.into();
            assert!(settings.normalize().is_err());
            assert!(test_provider(id).validate().is_err());
        }
        let mut settings = Settings::default();
        settings.actions.push(settings.actions[0].clone());
        assert!(settings.normalize().is_err());
        settings.actions.pop();
        settings.providers = vec![test_provider("one"), test_provider("one")];
        settings.providers[1].name = "second".into();
        assert!(settings.normalize().is_err());
        settings.providers[1].id = "two".into();
        settings.providers[1].name = " Service one ".into();
        assert!(settings.normalize().is_err());
        settings.providers[1].name = " ".into();
        assert!(settings.normalize().is_err());
    }

    #[test]
    fn empty_or_mixed_actions_and_deleted_presets_are_rejected() {
        let mut settings = Settings::default();
        let mut action = settings.actions[0].clone();
        action.system_prompt = " \n".into();
        assert!(action.validate().is_err());
        let mut tool = settings.actions[4].clone();
        tool.provider_id = Some("one".into());
        assert!(tool.validate().is_err());
        tool.provider_id = None;
        tool.script.clear();
        assert!(tool.validate().is_err());
        settings.actions.pop();
        assert!(settings.normalize().is_err());
        let mut changed = settings.actions[0].clone();
        changed.id = "json".into();
        settings.actions.push(changed);
        assert!(settings.normalize().is_err());
    }

    #[test]
    fn deleting_a_provider_keeps_an_explicit_binding_but_requires_a_valid_default() {
        let mut settings = Settings::default();
        settings.actions[0].provider_id = Some("deleted".into());
        settings.normalize().unwrap();
        assert_eq!(settings.actions[0].provider_id.as_deref(), Some("deleted"));
        settings.default_provider_id = Some("deleted".into());
        assert!(settings.normalize().is_err());
    }

    #[test]
    fn blacklist_trims_and_deduplicates_without_changing_order() {
        let mut settings = Settings {
            blacklist: vec![
                " com.apple.Mail ".into(),
                "com.apple.mail".into(),
                "org.test-2".into(),
            ],
            ..Settings::default()
        };
        settings.normalize().unwrap();
        assert_eq!(settings.blacklist, ["com.apple.Mail", "org.test-2"]);
        for invalid in [" ", ".app", "com.*", "not an id"] {
            settings.blacklist = vec![invalid.into()];
            assert!(settings.normalize().is_err());
        }
    }
}
