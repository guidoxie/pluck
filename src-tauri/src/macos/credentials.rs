use security_framework::passwords::{
    delete_generic_password, get_generic_password, set_generic_password,
};
use serde::{Deserialize, Serialize};

const SERVICE: &str = "com.code2mato.pluck";
const ACCOUNT: &str = "openai-compatible";

#[derive(Debug, thiserror::Error)]
#[error("无法访问匹配的钥匙串密钥，请在设置中重新输入或清除密钥。")]
pub struct KeychainError;

// Bind the secret to the destination inside Keychain too. Editing the JSON
// settings file must never redirect an existing credential to a new endpoint.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Credential {
    base_url: String,
    key: String,
}

pub fn read(base_url: &str) -> Result<String, KeychainError> {
    let bytes = get_generic_password(SERVICE, ACCOUNT).map_err(|_| KeychainError)?;
    decode(&bytes, base_url)
}

fn decode(bytes: &[u8], base_url: &str) -> Result<String, KeychainError> {
    let credential: Credential = serde_json::from_slice(bytes).map_err(|_| KeychainError)?;
    (credential.base_url == base_url)
        .then_some(credential.key)
        .ok_or(KeychainError)
}

pub fn replace(base_url: &str, key: Option<String>) -> Result<(), KeychainError> {
    if let Some(key) = key {
        let credential = Credential {
            base_url: base_url.to_owned(),
            key,
        };
        let data = serde_json::to_vec(&credential).map_err(|_| KeychainError)?;
        set_generic_password(SERVICE, ACCOUNT, &data).map_err(|_| KeychainError)
    } else {
        // errSecItemNotFound also means the user already removed it manually.
        match delete_generic_password(SERVICE, ACCOUNT) {
            Err(e) if e.code() != -25300 => Err(KeychainError),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn never_reuses_a_secret_with_another_endpoint() {
        let data = br#"{"baseUrl":"https://one/v1","key":"example"}"#;
        assert_eq!(decode(data, "https://one/v1").unwrap(), "example");
        assert!(decode(data, "https://two/v1").is_err());
    }
}
