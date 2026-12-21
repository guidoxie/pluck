#[cfg(test)]
mod agent_tests;
mod blacklist;
mod keys;
mod presets;
mod storage;
mod validation;

pub use blacklist::{disable_source_app, matches_bundle_id};
pub use validation::valid_bundle_id;

use crate::{ai, macos::credentials};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use storage::SettingsFile;
use tauri::{AppHandle, Manager};

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("请先在设置中选择默认模型服务并保存。")]
    Unconfigured,
    #[error("指定的模型服务已失效，请在设置中重新选择。")]
    MissingProvider,
    #[error("{0}")]
    Invalid(&'static str),
    #[error("无法读写设置文件。")]
    Store,
    #[error("无法完成设置操作。")]
    Task,
    #[error(transparent)]
    Provider(#[from] ai::AiError),
    #[error(transparent)]
    Keychain(#[from] credentials::KeychainError),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProviderKind {
    Claude,
    Codex,
    Pi,
    Agy,
    #[serde(rename = "openai-compatible")]
    OpenAi,
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderConfig {
    pub id: String,
    pub name: String,
    pub kind: ProviderKind,
    pub command: String,
    pub base_url: String,
    pub model: String,
    #[serde(default)]
    pub effort: String,
    pub has_api_key: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ActionKind {
    Ai,
    Tool,
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Action {
    pub id: String,
    pub label: String,
    pub kind: ActionKind,
    pub enabled: bool,
    pub system_prompt: String,
    pub provider_id: Option<String>,
    pub script: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    #[serde(default = "crate::shortcut::default_shortcut")]
    pub shortcut: String,
    pub providers: Vec<ProviderConfig>,
    pub default_provider_id: Option<String>,
    pub actions: Vec<Action>,
    pub blacklist: Vec<String>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedSettings {
    #[serde(flatten)]
    pub settings: Settings,
    pub presets: Vec<Action>,
}

impl From<Settings> for SavedSettings {
    fn from(settings: Settings) -> Self {
        Self {
            settings,
            presets: presets::actions(),
        }
    }
}

impl Settings {
    fn resolve(&self, provider_id: Option<&str>) -> Result<&ProviderConfig, ConfigError> {
        let id = provider_id
            .or(self.default_provider_id.as_deref())
            .ok_or(ConfigError::Unconfigured)?;
        self.providers
            .iter()
            .find(|provider| provider.id == id)
            .ok_or(ConfigError::MissingProvider)
    }

    pub fn has_provider(&self, provider_id: Option<&str>) -> bool {
        self.resolve(provider_id).is_ok()
    }

    fn provider(&self, provider_id: Option<&str>) -> Result<ai::Provider, ConfigError> {
        let provider = self.resolve(provider_id)?;
        provider.validate()?;
        let model = provider.model.clone();
        let kind = match provider.kind {
            ProviderKind::Claude => ai::Agent::Claude,
            ProviderKind::Codex => ai::Agent::Codex,
            ProviderKind::Pi => ai::Agent::Pi,
            ProviderKind::Agy => ai::Agent::Agy,
            ProviderKind::OpenAi => {
                return Ok(ai::Provider::OpenAi {
                    base_url: provider.base_url.clone(),
                    model,
                    api_key: provider
                        .has_api_key
                        .then(|| credentials::read(&provider.id, &provider.base_url))
                        .transpose()?,
                });
            }
        };
        Ok(ai::Provider::Agent {
            kind,
            command: provider.command.clone(),
            model,
            effort: provider.effort.clone(),
        })
    }
}

// Serialize transactions spanning the store and Keychain off the UI thread.
#[derive(Default)]
pub struct ConfigLock(std::sync::Mutex<Option<SettingsFile>>);

async fn access<T: Send + 'static>(
    app: AppHandle,
    f: impl FnOnce(&mut SettingsFile, Settings) -> Result<T, ConfigError> + Send + 'static,
) -> Result<T, ConfigError> {
    tokio::task::spawn_blocking(move || {
        let lock = app.state::<ConfigLock>();
        let mut cache = lock.0.lock().map_err(|_| ConfigError::Store)?;
        let store = match cache.as_mut() {
            Some(store) => store,
            None => {
                let dir = app.path().app_data_dir().map_err(|_| ConfigError::Store)?;
                cache.insert(SettingsFile::open(dir)?)
            }
        };
        let saved = match store.settings() {
            Ok(settings) => settings,
            Err(error) => {
                // Let a later retry reopen a repaired file instead of caching bad data.
                cache.take();
                return Err(error);
            }
        };
        f(store, saved)
    })
    .await
    .map_err(|_| ConfigError::Task)?
}

pub async fn load(app: AppHandle) -> Result<SavedSettings, ConfigError> {
    access(app, |_, settings| Ok(settings.into())).await
}

pub async fn provider(
    app: AppHandle,
    provider_id: Option<String>,
) -> Result<ai::Provider, ConfigError> {
    access(app, move |_, settings| {
        settings.provider(provider_id.as_deref())
    })
    .await
}

pub async fn set_shortcut(app: AppHandle, shortcut: String) -> Result<(), ConfigError> {
    access(app.clone(), move |store, current| {
        crate::shortcut::apply(&app, Some(&current.shortcut), &shortcut, || {
            if shortcut == current.shortcut {
                // Retrying a failed startup registration needs no disk write.
                return Ok(());
            }
            store.replace_shortcut(&shortcut)
        })
    })
    .await
}

pub type ApiKeys = HashMap<String, Option<String>>;

pub async fn save(
    app: AppHandle,
    mut input: Settings,
    api_keys: ApiKeys,
    known_blacklist: Vec<String>,
    on_saved: impl FnOnce() + Send + 'static,
) -> Result<SavedSettings, ConfigError> {
    access(app, move |store, previous| {
        // A draft opened before a shortcut change must not undo it.
        input.shortcut.clone_from(&previous.shortcut);
        blacklist::retain_additions(&mut input.blacklist, &known_blacklist, &previous.blacklist);
        input.normalize()?;
        let changes = keys::prepare(&previous, &mut input, api_keys)?;
        let next = serde_json::to_value(&input).map_err(|_| ConfigError::Store)?;
        credentials::apply(changes, || store.replace(next))?;
        // Cancel old selections before a waiting request can read the new recipient.
        on_saved();
        Ok(input.into())
    })
    .await
}

#[cfg(test)]
fn test_provider(id: &str) -> ProviderConfig {
    ProviderConfig {
        id: id.into(),
        name: format!("Service {id}"),
        kind: ProviderKind::OpenAi,
        command: String::new(),
        base_url: "https://example.org/v1".into(),
        model: format!("model-{id}"),
        effort: String::new(),
        has_api_key: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_and_explicit_bindings_are_resolved_independently() {
        let mut settings = Settings::default();
        assert!(matches!(
            settings.provider(None),
            Err(ConfigError::Unconfigured)
        ));
        settings.providers = vec![test_provider("one"), test_provider("two")];
        settings.default_provider_id = Some("one".into());
        assert!(
            matches!(settings.provider(None), Ok(ai::Provider::OpenAi { model, .. }) if model == "model-one")
        );
        assert!(
            matches!(settings.provider(Some("two")), Ok(ai::Provider::OpenAi { model, .. }) if model == "model-two")
        );

        settings.providers.pop();
        assert!(settings.has_provider(None));
        assert!(!settings.has_provider(Some("two")));
        assert!(matches!(
            settings.provider(Some("two")),
            Err(ConfigError::MissingProvider)
        ));
    }

    #[test]
    fn only_the_response_includes_the_original_presets() {
        let mut settings = Settings::default();
        settings.providers.push(test_provider("one"));
        settings.actions[0].label = "自定义".into();
        settings.actions.swap(0, 1);
        settings.actions[1].enabled = false;
        let stored = serde_json::to_value(&settings).unwrap();
        assert!(stored.get("presets").is_none());
        let restored: Settings = serde_json::from_value(stored).unwrap();
        assert_eq!(restored, settings);
        let response = serde_json::to_value(SavedSettings::from(restored)).unwrap();
        assert_eq!(response["providers"][0]["kind"], "openai-compatible");
        assert_eq!(response["providers"][0]["hasApiKey"], false);
        assert_eq!(response["actions"][1]["label"], "自定义");
        assert_eq!(response["presets"][0]["label"], "翻译");
        assert_eq!(response["presets"][0]["kind"], "ai");
        assert_eq!(response["presets"][4]["kind"], "tool");
    }
}
