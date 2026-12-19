use super::{ApiKeys, ConfigError, ProviderKind, Settings};
use crate::macos::credentials::Change;

// Derive hasApiKey exclusively from persisted state and explicit changes.
// A copied or forged hasApiKey from the WebView must never grant key access.
pub(super) fn prepare(
    previous: &Settings,
    next: &mut Settings,
    mut api_keys: ApiKeys,
) -> Result<Vec<Change>, ConfigError> {
    let mut changes = Vec::new();
    for provider in &mut next.providers {
        let id = &provider.id;
        let old = previous.providers.iter().find(|saved| saved.id == *id);
        if old.is_some_and(|saved| saved.kind != provider.kind) {
            return Err(ConfigError::Invalid("请为不同类型的模型服务创建新配置。"));
        }
        provider.has_api_key = false;
        if provider.kind != ProviderKind::OpenAi {
            continue;
        }
        let saved = old.filter(|saved| saved.has_api_key);
        match api_keys.remove(id) {
            Some(Some(key)) => {
                if key.is_empty() || !key.bytes().all(|c| c.is_ascii_graphic()) {
                    return Err(ConfigError::Invalid("密钥不能为空或包含空格、控制字符。"));
                }
                changes.push(Change::set(id, &provider.base_url, key)?);
                provider.has_api_key = true;
            }
            Some(None) => {
                if saved.is_some() {
                    changes.push(Change::remove(id));
                }
            }
            None => {
                if saved.is_some_and(|s| s.base_url != provider.base_url) {
                    return Err(ConfigError::Invalid(
                        "服务地址已更改，请重新填写密钥或明确移除旧密钥。",
                    ));
                }
                provider.has_api_key = saved.is_some();
            }
        }
    }
    if !api_keys.is_empty() {
        return Err(ConfigError::Invalid(
            "密钥对应的模型服务不存在或不支持接口密钥。",
        ));
    }
    for old in &previous.providers {
        if old.has_api_key && !next.providers.iter().any(|current| current.id == old.id) {
            changes.push(Change::remove(&old.id));
        }
    }
    Ok(changes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::test_provider;

    fn two_providers() -> Settings {
        let mut first = test_provider("one");
        first.has_api_key = true;
        Settings {
            providers: vec![first, test_provider("two")],
            ..Settings::default()
        }
    }

    #[test]
    fn same_endpoint_services_do_not_inherit_keys_from_each_other_or_the_ui() {
        let previous = two_providers();
        let mut next = previous.clone();
        next.providers[0].has_api_key = false;
        next.providers[1].has_api_key = true;
        next.providers.reverse();
        let changes = prepare(&previous, &mut next, ApiKeys::new()).unwrap();
        assert!(changes.is_empty());
        assert!(!next.providers[0].has_api_key);
        assert!(next.providers[1].has_api_key);
    }

    #[test]
    fn explicit_changes_set_and_clear_keys_without_storing_them_in_settings() {
        let previous = two_providers();
        let mut next = previous.clone();
        let keys = ApiKeys::from([
            ("one".into(), None),
            ("two".into(), Some("test-secret".into())),
        ]);
        let changes = prepare(&previous, &mut next, keys).unwrap();
        assert_eq!(changes.len(), 2);
        assert!(!next.providers[0].has_api_key);
        assert!(next.providers[1].has_api_key);
        assert!(
            !serde_json::to_string(&next)
                .unwrap()
                .contains("test-secret")
        );
    }

    #[test]
    fn changed_endpoint_needs_an_explicit_decision_and_deletion_removes_the_key() {
        let previous = two_providers();
        let mut next = previous.clone();
        next.providers[0].base_url = "http://localhost:11434/v1".into();
        assert!(prepare(&previous, &mut next, ApiKeys::new()).is_err());
        for key in [None, Some("new-key".to_owned())] {
            let set = key.is_some();
            let keys = ApiKeys::from([("one".into(), key)]);
            assert_eq!(prepare(&previous, &mut next, keys).unwrap().len(), 1);
            assert_eq!(next.providers[0].has_api_key, set);
        }
        next.providers.clear();
        assert_eq!(
            prepare(&previous, &mut next, ApiKeys::new()).unwrap().len(),
            1
        );
    }

    #[test]
    fn rejects_bad_secrets_and_unknown_recipients() {
        let previous = two_providers();
        let mut next = previous.clone();
        for (id, key) in [
            ("one", ""),
            ("one", "bad key"),
            ("one", "bad\nkey"),
            ("missing", "secret"),
        ] {
            let keys = ApiKeys::from([(id.into(), Some(key.into()))]);
            assert!(prepare(&previous, &mut next, keys).is_err());
        }
    }

    #[test]
    fn agents_cannot_claim_api_keys_or_change_the_kind_of_a_saved_service() {
        let previous = two_providers();
        for kind in [ProviderKind::Claude, ProviderKind::Codex, ProviderKind::Pi] {
            let mut agent = previous.clone();
            agent.providers[1].kind = kind;
            assert!(prepare(&previous, &mut agent, ApiKeys::new()).is_err());
            let mut next = agent.clone();
            let keys = ApiKeys::from([("two".into(), Some("secret".into()))]);
            assert!(prepare(&agent, &mut next, keys).is_err());
            next.providers[1].has_api_key = true;
            assert!(
                prepare(&agent, &mut next, ApiKeys::new())
                    .unwrap()
                    .is_empty()
            );
            assert!(!next.providers[1].has_api_key);
            next.providers[1].kind = ProviderKind::Claude;
            if kind != ProviderKind::Claude {
                assert!(prepare(&agent, &mut next, ApiKeys::new()).is_err());
            }
        }
    }
}
