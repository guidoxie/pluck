use crate::{ai, macos::credentials};
use serde::{Deserialize, Serialize};
use std::path::Path;
use tauri::{AppHandle, Manager};
use tauri_plugin_store::{Store, StoreExt};

const KEY: &str = "translation";

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("请先在设置中选择翻译服务并保存。")]
    Unconfigured,
    #[error("请填写 claude 或 Claude 的绝对路径。")]
    Command,
    #[error("请填写模型名称。")]
    Model,
    #[error("密钥不能包含空格或控制字符。")]
    Key,
    #[error("无法读写设置文件。")]
    Store,
    #[error("无法完成设置操作。")]
    Task,
    #[error(transparent)]
    Provider(#[from] ai::AiError),
    #[error(transparent)]
    Keychain(#[from] credentials::KeychainError),
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
enum Service {
    Claude,
    #[serde(rename = "openai-compatible")]
    OpenAi,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    provider: Service,
    command: String,
    base_url: String,
    model: String,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedSettings {
    #[serde(flatten)]
    settings: Settings,
    pub configured: bool,
    has_api_key: bool,
}

impl Default for SavedSettings {
    fn default() -> Self {
        Self {
            settings: Settings {
                provider: Service::Claude,
                command: "claude".into(),
                base_url: "https://api.openai.com/v1".into(),
                model: "gpt-4o-mini".into(),
            },
            configured: false,
            has_api_key: false,
        }
    }
}

#[derive(PartialEq, Debug)]
enum KeyChange {
    Keep,
    Remove,
    Set(String),
}

fn check_command(command: &str) -> Result<(), ConfigError> {
    if command == "claude" || (Path::new(command).is_absolute() && !command.contains('\0')) {
        Ok(())
    } else {
        Err(ConfigError::Command)
    }
}

impl SavedSettings {
    fn update(
        &mut self,
        input: Settings,
        api_key: Option<String>,
    ) -> Result<KeyChange, ConfigError> {
        let mut change = KeyChange::Keep;
        match input.provider {
            Service::Claude => {
                let command = input.command.trim();
                check_command(command)?;
                self.settings.command = command.into();
            }
            Service::OpenAi => {
                let base = input.base_url.trim().trim_end_matches('/');
                ai::chat_url(base)?;
                let model = input.model.trim();
                if model.is_empty() {
                    return Err(ConfigError::Model);
                }
                let key = api_key.as_deref().map(str::trim);
                if let Some(secret) = key.filter(|s| !s.is_empty()) {
                    if !secret.bytes().all(|c| c.is_ascii_graphic()) {
                        return Err(ConfigError::Key);
                    }
                    change = KeyChange::Set(secret.to_owned());
                    self.has_api_key = true;
                } else if self.has_api_key && (key.is_some() || base != self.settings.base_url) {
                    change = KeyChange::Remove;
                    self.has_api_key = false;
                }
                self.settings.base_url = base.into();
                self.settings.model = model.into();
            }
        }
        self.settings.provider = input.provider;
        self.configured = true;
        Ok(change)
    }

    fn into_provider(self) -> Result<ai::Provider, ConfigError> {
        if !self.configured {
            return Err(ConfigError::Unconfigured);
        }
        let Settings {
            provider,
            command,
            base_url,
            model,
        } = self.settings;
        Ok(match provider {
            Service::Claude => {
                check_command(&command)?;
                ai::Provider::Claude { command }
            }
            Service::OpenAi => {
                ai::chat_url(&base_url)?;
                let api_key = self
                    .has_api_key
                    .then(|| credentials::read(&base_url))
                    .transpose()?;
                ai::Provider::OpenAi {
                    base_url,
                    model,
                    api_key,
                }
            }
        })
    }
}

// Serialize transactions spanning the store and Keychain off the UI thread.
#[derive(Default)]
pub struct ConfigLock(std::sync::Mutex<()>);

async fn access<T: Send + 'static>(
    app: AppHandle,
    f: impl FnOnce(&Store<tauri::Wry>, SavedSettings) -> Result<T, ConfigError> + Send + 'static,
) -> Result<T, ConfigError> {
    tokio::task::spawn_blocking(move || {
        let lock = app.state::<ConfigLock>();
        let _guard = lock.0.lock().map_err(|_| ConfigError::Store)?;
        let store = app
            .store_builder("settings.json")
            .disable_auto_save()
            .build()
            .map_err(|_| ConfigError::Store)?;
        let saved = store
            .get(KEY)
            .map(serde_json::from_value)
            .transpose()
            .map_err(|_| ConfigError::Store)?
            .unwrap_or_default();
        f(&store, saved)
    })
    .await
    .map_err(|_| ConfigError::Task)?
}

pub async fn load(app: AppHandle) -> Result<SavedSettings, ConfigError> {
    access(app, |_, settings| Ok(settings)).await
}

pub async fn provider(app: AppHandle) -> Result<ai::Provider, ConfigError> {
    access(app, |_, settings| settings.into_provider()).await
}

pub async fn save(
    app: AppHandle,
    input: Settings,
    api_key: Option<String>,
) -> Result<SavedSettings, ConfigError> {
    access(app, move |store, previous| {
        let mut next = previous.clone();
        let change = next.update(input, api_key)?;
        let old = serde_json::to_value(previous).map_err(|_| ConfigError::Store)?;
        store.set(
            KEY,
            serde_json::to_value(&next).map_err(|_| ConfigError::Store)?,
        );
        if store.save().is_err() {
            store.set(KEY, old);
            return Err(ConfigError::Store);
        }
        let result = match change {
            KeyChange::Keep => Ok(()),
            KeyChange::Remove => credentials::replace(&next.settings.base_url, None),
            KeyChange::Set(key) => credentials::replace(&next.settings.base_url, Some(key)),
        };
        if let Err(error) = result {
            store.set(KEY, old);
            store.save().map_err(|_| ConfigError::Store)?;
            return Err(error.into());
        }
        Ok(next)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_cannot_send_a_selection() {
        assert!(matches!(
            SavedSettings::default().into_provider(),
            Err(ConfigError::Unconfigured)
        ));
    }

    #[test]
    fn only_the_active_service_changes_and_no_secret_is_serialized() {
        let mut saved = SavedSettings::default();
        let mut input = saved.settings.clone();
        input.provider = Service::OpenAi;
        input.command = "/ignored".into();
        let set = saved
            .update(input.clone(), Some("test-secret".into()))
            .unwrap();
        assert!(matches!(set, KeyChange::Set(_)));
        let public = serde_json::to_value(&saved).unwrap();
        assert!(!public.to_string().contains("test-secret"));
        assert_eq!(public["configured"], true);
        assert_eq!(public["provider"], "openai-compatible");
        assert_eq!(public["command"], "claude");
        assert_eq!(public["hasApiKey"], true);
        assert_eq!(saved.update(input.clone(), None).unwrap(), KeyChange::Keep);
        input.base_url = "http://localhost:11434/v1".into();
        assert_eq!(saved.update(input, None).unwrap(), KeyChange::Remove);
        assert!(!saved.has_api_key);
    }

    #[test]
    fn rejects_command_lines_and_relative_paths() {
        for invalid in ["claude --print", "./claude", ""] {
            assert!(check_command(invalid).is_err());
        }
        assert!(check_command("/path with spaces/claude").is_ok());
    }
}
