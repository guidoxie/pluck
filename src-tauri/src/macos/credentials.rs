use security_framework::passwords::{
    delete_generic_password, get_generic_password, set_generic_password,
};
use serde::{Deserialize, Serialize};

const SERVICE: &str = "com.code2mato.pluck";
const NOT_FOUND: i32 = -25300; // errSecItemNotFound

#[derive(Debug, thiserror::Error)]
#[error("无法访问匹配的钥匙串密钥，请在设置中重新输入或清除密钥。")]
pub struct KeychainError;

// The unqualified M1 account is never read or modified.
fn account(provider_id: &str) -> String {
    format!("openai-compatible:{provider_id}")
}

// Settings can be edited outside Pluck. Check both the provider and destination
// stored with the key, even when the Keychain lookup succeeded.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Credential {
    provider_id: String,
    base_url: String,
    key: String,
}

pub fn read(provider_id: &str, base_url: &str) -> Result<String, KeychainError> {
    let bytes = lookup(&account(provider_id))?.ok_or(KeychainError)?;
    decode(&bytes, provider_id, base_url)
}

fn decode(bytes: &[u8], provider_id: &str, base_url: &str) -> Result<String, KeychainError> {
    let credential: Credential = serde_json::from_slice(bytes).map_err(|_| KeychainError)?;
    (credential.provider_id == provider_id && credential.base_url == base_url)
        .then_some(credential.key)
        .ok_or(KeychainError)
}

pub struct Change {
    account: String,
    data: Option<Vec<u8>>,
}

impl Change {
    pub fn set(provider_id: &str, base_url: &str, key: String) -> Result<Self, KeychainError> {
        let credential = Credential {
            provider_id: provider_id.into(),
            base_url: base_url.into(),
            key,
        };
        let data = serde_json::to_vec(&credential).map_err(|_| KeychainError)?;
        Ok(Self {
            account: account(provider_id),
            data: Some(data),
        })
    }

    pub fn remove(provider_id: &str) -> Self {
        Self {
            account: account(provider_id),
            data: None,
        }
    }
}

fn lookup(account: &str) -> Result<Option<Vec<u8>>, KeychainError> {
    match get_generic_password(SERVICE, account) {
        Ok(data) => Ok(Some(data)),
        Err(e) if e.code() == NOT_FOUND => Ok(None),
        Err(_) => Err(KeychainError),
    }
}

fn write(change: &Change) -> Result<(), KeychainError> {
    if let Some(data) = &change.data {
        set_generic_password(SERVICE, &change.account, data).map_err(|_| KeychainError)
    } else {
        match delete_generic_password(SERVICE, &change.account) {
            Err(e) if e.code() != NOT_FOUND => Err(KeychainError),
            _ => Ok(()),
        }
    }
}

pub fn apply<E: From<KeychainError>>(
    changes: Vec<Change>,
    save: impl FnOnce() -> Result<(), E>,
) -> Result<(), E> {
    transact(changes, lookup, write, save)
}

// Only touch accounts being modified. Keep their original bytes in memory
// until all updates and the settings file have been saved.
fn transact<E: From<KeychainError>>(
    changes: Vec<Change>,
    get: impl Fn(&str) -> Result<Option<Vec<u8>>, KeychainError>,
    put: impl Fn(&Change) -> Result<(), KeychainError>,
    save: impl FnOnce() -> Result<(), E>,
) -> Result<(), E> {
    let mut undo = Vec::new();
    let result = (|| {
        for change in changes {
            let data = get(&change.account)?;
            if data != change.data {
                put(&change)?;
                undo.push(Change {
                    account: change.account,
                    data,
                });
            }
        }
        save()
    })();
    if result.is_err() {
        let mut rollback = Ok(());
        for change in undo.iter().rev() {
            if let Err(error) = put(change) {
                rollback = Err(error);
            }
        }
        rollback?;
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::RefCell, collections::HashMap};

    #[test]
    fn never_reuses_a_secret_with_another_service_or_endpoint() {
        let change = Change::set("a", "https://one/v1", "example".into()).unwrap();
        assert_ne!(change.account, "openai-compatible");
        assert_ne!(change.account, account("b"));
        let data = change.data.unwrap();
        assert_eq!(decode(&data, "a", "https://one/v1").unwrap(), "example");
        assert!(decode(&data, "a", "https://two/v1").is_err());
        assert!(decode(&data, "b", "https://one/v1").is_err());
        let legacy = br#"{"baseUrl":"https://one/v1","key":"example"}"#;
        assert!(decode(legacy, "a", "https://one/v1").is_err());
    }

    #[test]
    fn restores_all_prior_keys_on_keychain_or_file_failure() {
        for fail_keychain in [true, false] {
            let old = HashMap::from([(account("one"), vec![1]), (account("two"), vec![2])]);
            let state = RefCell::new(old.clone());
            let changes = vec![
                Change::remove("one"),
                Change::set("new", "https://one", "third".into()).unwrap(),
                Change::set("two", "https://two", "replacement".into()).unwrap(),
            ];
            let result = transact(
                changes,
                |id| Ok(state.borrow().get(id).cloned()),
                |change| {
                    if fail_keychain && change.account == account("two") {
                        return Err(KeychainError);
                    }
                    if let Some(bytes) = &change.data {
                        state
                            .borrow_mut()
                            .insert(change.account.clone(), bytes.clone());
                    } else {
                        state.borrow_mut().remove(&change.account);
                    }
                    Ok(())
                },
                || {
                    assert!(!fail_keychain);
                    Err(KeychainError)
                },
            );
            assert!(result.is_err());
            assert_eq!(state.into_inner(), old);
        }
    }
}
