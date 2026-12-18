use super::{ConfigError, Settings, access, valid_bundle_id};
use serde_json::Value;
use std::collections::HashSet;
use tauri::AppHandle;

pub fn matches_bundle_id(first: &str, second: &str) -> bool {
    first.trim().eq_ignore_ascii_case(second.trim())
}

pub(super) fn bundle_key(id: &str) -> String {
    id.trim().to_ascii_lowercase()
}

// The toolbar may have saved a new entry before the editor received the event.
// Only entries already seen by the editor can be deliberately removed there.
pub(super) fn retain_additions(draft: &mut Vec<String>, known: &[String], current: &[String]) {
    let known: HashSet<_> = known.iter().map(|id| bundle_key(id)).collect();
    draft.extend(
        current
            .iter()
            .filter(|id| !known.contains(&bundle_key(id)))
            .cloned(),
    );
}

fn append(mut saved: Value, id: &str) -> Result<Option<Value>, ConfigError> {
    if !valid_bundle_id(id) {
        return Err(ConfigError::Invalid("无法识别来源应用的标识。"));
    }
    let list = saved
        .get_mut("blacklist")
        .and_then(Value::as_array_mut)
        .ok_or(ConfigError::Store)?;
    if list
        .iter()
        .filter_map(Value::as_str)
        .any(|item| matches_bundle_id(id, item))
    {
        return Ok(None);
    }
    list.push(Value::from(id));
    Ok(Some(saved))
}

pub async fn disable_source_app(
    app: AppHandle,
    source: impl FnOnce() -> Result<String, &'static str> + Send + 'static,
) -> Result<String, ConfigError> {
    access(app, move |store, settings: Settings| {
        // Recheck the active offer after waiting for any settings save.
        let id = source().map_err(ConfigError::Invalid)?;
        let saved = match store.raw() {
            Some(value) => value.clone(),
            None => serde_json::to_value(settings).map_err(|_| ConfigError::Store)?,
        };
        if let Some(next) = append(saved, &id)? {
            store.replace(next)?;
        }
        Ok(id)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn matching_and_deduplication_use_the_same_exact_bundle_ids() {
        let first = " com.Example.Editor ";
        for (second, matches) in [
            ("COM.example.editor", true),
            ("  com.Example.Editor\n", true),
            ("com.example.editor.beta", false),
            ("Editor", false),
        ] {
            assert_eq!(matches_bundle_id(first, second), matches);
            assert_eq!(bundle_key(first) == bundle_key(second), matches);
        }
    }

    #[test]
    fn disabling_only_appends_to_the_latest_stored_list() {
        let saved = json!({
            "providers": [{"id":"one","hasApiKey":true}],
            "actions": [{"label":"Edited"}],
            "unknown": {"keep":true},
            "blacklist": ["com.apple.Mail"]
        });
        let mut next = append(saved.clone(), "org.Example").unwrap().unwrap();
        assert_eq!(next["blacklist"], json!(["com.apple.Mail", "org.Example"]));
        assert!(append(next.clone(), "org.example").unwrap().is_none());
        next["blacklist"] = saved["blacklist"].clone();
        assert_eq!(next, saved);
        assert!(append(saved, "com.*").is_err());
        assert!(append(json!({}), "org.example").is_err());
    }

    #[test]
    fn a_save_preserves_new_entries_but_honors_edits_and_removals_of_known_ones() {
        let mut settings = Settings::default();
        settings
            .blacklist
            .extend(["org.Draft".into(), "org.same".into()]);
        retain_additions(
            &mut settings.blacklist,
            &["org.OLD".into()],
            &["org.old".into(), "org.New".into(), "org.SAME".into()],
        );
        settings.normalize().unwrap();
        assert_eq!(settings.blacklist, ["org.Draft", "org.same", "org.New"]);
        let mut empty = Vec::new();
        retain_additions(&mut empty, &[], &["org.New".into()]);
        assert_eq!(empty, ["org.New"]);
    }
}
