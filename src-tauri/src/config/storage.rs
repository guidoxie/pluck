use super::{ConfigError, Settings};
use serde::Deserialize;
use serde_json::{Map, Value};
use std::{
    fs,
    io::{ErrorKind, Write},
    path::PathBuf,
};
use tempfile::NamedTempFile;

// Preserve the on-disk format, but keep the document out of the app-wide
// change events emitted by tauri-plugin-store, even on blacklist-only edits.
const KEY: &str = "actions-v2";
const FILE: &str = "settings.json";

pub(super) struct SettingsFile {
    dir: PathBuf,
    entries: Map<String, Value>,
}

impl SettingsFile {
    pub(super) fn open(dir: PathBuf) -> Result<Self, ConfigError> {
        let entries = match fs::read(dir.join(FILE)) {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(|_| ConfigError::Store)?,
            Err(e) if e.kind() == ErrorKind::NotFound => Map::new(),
            Err(_) => return Err(ConfigError::Store),
        };
        Ok(Self { dir, entries })
    }

    pub(super) fn raw(&self) -> Option<&Value> {
        self.entries.get(KEY)
    }

    pub(super) fn settings(&self) -> Result<Settings, ConfigError> {
        match self.raw() {
            Some(value) => Settings::deserialize(value).map_err(|_| ConfigError::Store),
            None => Ok(Settings::default()),
        }
    }

    pub(super) fn replace_shortcut(&mut self, shortcut: &str) -> Result<(), ConfigError> {
        let mut next = match self.raw() {
            Some(value) => value.clone(),
            None => serde_json::to_value(Settings::default()).map_err(|_| ConfigError::Store)?,
        };
        next.as_object_mut()
            .ok_or(ConfigError::Store)?
            .insert("shortcut".into(), Value::from(shortcut));
        self.replace(next)
    }

    // Use a private temporary file in the same directory. Only publish the
    // new cache after the atomic replacement succeeds, so the caller can
    // roll back Keychain changes without a partially written settings file.
    pub(super) fn replace(&mut self, value: Value) -> Result<(), ConfigError> {
        let mut next = self.entries.clone();
        next.insert(KEY.into(), value);
        let bytes = serde_json::to_vec_pretty(&next).map_err(|_| ConfigError::Store)?;
        fs::create_dir_all(&self.dir).map_err(|_| ConfigError::Store)?;
        let mut tmp = NamedTempFile::new_in(&self.dir).map_err(|_| ConfigError::Store)?;
        tmp.write_all(&bytes).map_err(|_| ConfigError::Store)?;
        tmp.as_file().sync_all().map_err(|_| ConfigError::Store)?;
        tmp.persist(self.dir.join(FILE))
            .map_err(|_| ConfigError::Store)?;
        self.entries = next;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn legacy_settings_use_option_d_until_a_replacement_is_saved() {
        let dir = tempfile::tempdir().unwrap();
        let mut file = SettingsFile::open(dir.path().into()).unwrap();
        let mut legacy = json!(Settings::default());
        legacy.as_object_mut().unwrap().remove("shortcut");
        legacy["unknownField"] = json!("preserve me");
        legacy["blacklist"] = json!(["org.example.App"]);
        file.replace(legacy.clone()).unwrap();
        let mut saved = file.settings().unwrap();
        assert_eq!(saved.shortcut, "Option+D");
        saved.shortcut = "Control+Shift+J".into();
        file.replace_shortcut(&saved.shortcut).unwrap();
        legacy["shortcut"] = json!(saved.shortcut);
        assert_eq!(file.raw(), Some(&legacy));
        let reopened = SettingsFile::open(dir.path().into()).unwrap();
        assert_eq!(reopened.settings().unwrap(), saved);
    }

    #[test]
    fn shortcut_can_be_the_first_setting_written() {
        let dir = tempfile::tempdir().unwrap();
        let mut file = SettingsFile::open(dir.path().into()).unwrap();
        file.replace_shortcut("Option+J").unwrap();
        assert_eq!(
            file.settings().unwrap(),
            Settings {
                shortcut: "Option+J".into(),
                ..Settings::default()
            }
        );
    }

    #[test]
    fn older_services_without_effort_keep_their_ids_and_action_bindings() {
        let dir = tempfile::tempdir().unwrap();
        let mut settings = json!(Settings::default());
        settings["providers"] = json!([
            {"id": "custom", "kind": "claude", "name": "Claude", "command": "/custom/claude",
             "baseUrl": "", "model": "haiku", "hasApiKey": false},
            {"id": "api", "kind": "openai-compatible", "name": "Work", "command": "",
             "baseUrl": "https://example.org/v1", "model": "model", "hasApiKey": true}
        ]);
        settings["actions"][0]["providerId"] = json!("custom");
        settings["defaultProviderId"] = json!("api");
        fs::write(dir.path().join(FILE), json!({KEY: settings}).to_string()).unwrap();

        let file = SettingsFile::open(dir.path().into()).unwrap();
        let mut restored = file.settings().unwrap();
        restored.normalize().unwrap();
        assert!(matches!(
            restored.provider(Some("custom")),
            Ok(crate::ai::Provider::Agent { kind: crate::ai::Agent::Claude, command, model, effort })
                if command == "/custom/claude" && model == "haiku" && effort.is_empty()
        ));
        for provider in settings["providers"].as_array_mut().unwrap() {
            provider["effort"] = json!("");
        }
        assert_eq!(json!(restored), settings);
    }

    #[test]
    fn reads_existing_settings_and_preserves_unrelated_keys_on_replace() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE);
        let mut saved = Settings::default();
        saved.actions[4].script = "function transform(text) { return text.trim(); }".into();
        saved.blacklist.push("org.example.App".into());
        let original = json!({"translation": {"configured": true}, KEY: saved});
        fs::write(&path, original.to_string()).unwrap();

        let mut file = SettingsFile::open(dir.path().into()).unwrap();
        assert_eq!(file.settings().unwrap(), saved);
        saved.actions.swap(0, 4);
        file.replace(serde_json::to_value(&saved).unwrap()).unwrap();
        assert_eq!(file.settings().unwrap(), saved);
        let reopened = SettingsFile::open(dir.path().into()).unwrap();
        assert_eq!(reopened.settings().unwrap(), saved);
        assert_eq!(reopened.entries["translation"], original["translation"]);
        assert_eq!(fs::metadata(path).unwrap().permissions().mode() & 0o077, 0);
    }

    #[test]
    fn invalid_settings_cannot_silently_reset_the_blacklist() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE);
        for data in ["{", "[]", r#"{"actions-v2":null}"#, r#"{"actions-v2":{}}"#] {
            fs::write(&path, data).unwrap();
            let result = SettingsFile::open(dir.path().into()).and_then(|file| file.settings());
            assert!(matches!(result, Err(ConfigError::Store)));
            assert_eq!(fs::read_to_string(&path).unwrap(), data);
        }
    }

    #[test]
    fn failed_replace_leaves_the_last_successful_settings_in_memory() {
        let dir = tempfile::tempdir().unwrap();
        let mut file = SettingsFile::open(dir.path().into()).unwrap();
        let mut initial = file.settings().unwrap();
        initial.actions[0].label = "Saved".into();
        file.replace(serde_json::to_value(&initial).unwrap())
            .unwrap();
        // A directory in place of the target file makes the final rename fail.
        let blocked = dir.path().join("blocked");
        fs::create_dir_all(blocked.join(FILE)).unwrap();
        file.dir = blocked.clone();
        assert!(
            file.replace(serde_json::to_value(Settings::default()).unwrap())
                .is_err()
        );
        assert_eq!(file.settings().unwrap(), initial);
        assert_eq!(fs::read_dir(blocked).unwrap().count(), 1);
    }
}
