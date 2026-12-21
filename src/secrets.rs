//! Secret storage boundary. Real values live in the OS credential store through
//! `keyring` — Windows Credential Manager, the macOS Keychain, or the
//! freedesktop Secret Service on Linux — and the rest of the app only ever
//! receives lists of keys for outbound auth or masked status for the UI.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use keyring::Entry;

use crate::error::{AppError, AppResult};
use crate::models::KeyStatus;

pub const SERVICE: &str = "QwarkRS";
/// The single API key pasted by the user. Its issuing service is detected from the
/// key format internally; the interface never asks the user to pick a provider.
pub const ACCOUNT_API_KEY: &str = "llm/api_key";
pub const ACCOUNT_GITHUB_TOKEN: &str = "integrations/github_token";

pub trait SecretStore: Send + Sync {
    /// Raw stored value for an account (a JSON array for multi-key accounts), if any.
    fn get_raw(&self, account: &str) -> AppResult<Option<String>>;
    fn set_raw(&self, account: &str, value: &str) -> AppResult<()>;
    fn delete(&self, account: &str) -> AppResult<()>;
    fn backend(&self) -> &'static str;

    fn get_keys(&self, account: &str) -> AppResult<Vec<String>> {
        Ok(parse_keys(self.get_raw(account)?.as_deref()))
    }

    fn set_keys(&self, account: &str, keys: &[String]) -> AppResult<()> {
        if keys.is_empty() {
            self.delete(account)
        } else {
            self.set_raw(account, &serialize_keys(keys))
        }
    }
}

/// The OS credential store (Windows Credential Manager, macOS Keychain, or the
/// Secret Service on Linux). Each account holds one credential whose payload is
/// a JSON array, so one provider can rotate between several keys.
pub struct KeyringStore {
    service: String,
}

/// Human-readable name of the native credential store, shown in the UI.
pub fn keyring_backend_name() -> &'static str {
    #[cfg(windows)]
    {
        "Windows Credential Manager"
    }
    #[cfg(target_os = "macos")]
    {
        "macOS Keychain"
    }
    #[cfg(target_os = "linux")]
    {
        "Secret Service keyring"
    }
    #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
    {
        "OS keyring"
    }
}

impl KeyringStore {
    pub fn new() -> Self {
        Self {
            service: SERVICE.to_string(),
        }
    }
}

impl Default for KeyringStore {
    fn default() -> Self {
        Self::new()
    }
}

fn map_keyring_error(err: keyring::Error) -> AppError {
    AppError::SecretStore(format!("credential store error: {err}"))
}

impl SecretStore for KeyringStore {
    fn get_raw(&self, account: &str) -> AppResult<Option<String>> {
        let entry = Entry::new(&self.service, account).map_err(map_keyring_error)?;
        match entry.get_password() {
            Ok(value) => Ok(Some(value)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(err) => Err(map_keyring_error(err)),
        }
    }

    fn set_raw(&self, account: &str, value: &str) -> AppResult<()> {
        let entry = Entry::new(&self.service, account).map_err(map_keyring_error)?;
        entry.set_password(value).map_err(map_keyring_error)
    }

    fn delete(&self, account: &str) -> AppResult<()> {
        let entry = Entry::new(&self.service, account).map_err(map_keyring_error)?;
        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(err) => Err(map_keyring_error(err)),
        }
    }

    fn backend(&self) -> &'static str {
        keyring_backend_name()
    }
}

/// In-process store for tests, CI and screenshot runs only (never persisted).
#[derive(Default)]
pub struct MemorySecretStore {
    values: Mutex<HashMap<String, String>>,
}

impl MemorySecretStore {
    pub fn new() -> Self {
        Self::default()
    }
}

impl SecretStore for MemorySecretStore {
    fn get_raw(&self, account: &str) -> AppResult<Option<String>> {
        let map = self
            .values
            .lock()
            .map_err(|_| AppError::SecretStore("in-memory secret store lock poisoned".into()))?;
        Ok(map.get(account).cloned())
    }

    fn set_raw(&self, account: &str, value: &str) -> AppResult<()> {
        let mut map = self
            .values
            .lock()
            .map_err(|_| AppError::SecretStore("in-memory secret store lock poisoned".into()))?;
        map.insert(account.to_string(), value.to_string());
        Ok(())
    }

    fn delete(&self, account: &str) -> AppResult<()> {
        let mut map = self
            .values
            .lock()
            .map_err(|_| AppError::SecretStore("in-memory secret store lock poisoned".into()))?;
        map.remove(account);
        Ok(())
    }

    fn backend(&self) -> &'static str {
        "In-memory (test mode)"
    }
}

/// Build the production secret store, or the explicitly requested in-memory one.
/// The insecure switch exists for E2E/screenshot automation; it is logged loudly.
pub fn from_env() -> Arc<dyn SecretStore> {
    if std::env::var("QWARK_INSECURE_MEMORY_SECRETS")
        .ok()
        .as_deref()
        == Some("1")
    {
        tracing::warn!(
            "QWARK_INSECURE_MEMORY_SECRETS=1: using in-process secret storage; keys will not persist"
        );
        Arc::new(MemorySecretStore::new())
    } else {
        Arc::new(KeyringStore::new())
    }
}

/// Parse a stored credential: JSON array of keys, a single JSON string, or one raw key.
pub fn parse_keys(raw: Option<&str>) -> Vec<String> {
    let Some(raw) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return Vec::new();
    };
    if let Ok(keys) = serde_json::from_str::<Vec<String>>(raw) {
        return keys
            .into_iter()
            .map(|k| k.trim().to_string())
            .filter(|k| !k.is_empty())
            .collect();
    }
    if let Ok(single) = serde_json::from_str::<String>(raw) {
        let single = single.trim().to_string();
        return if single.is_empty() {
            Vec::new()
        } else {
            vec![single]
        };
    }
    vec![raw.to_string()]
}

pub fn serialize_keys(keys: &[String]) -> String {
    serde_json::to_string(keys).unwrap_or_else(|_| "[]".to_string())
}

/// Safe representation for the UI: bullets plus at most the last four characters.
pub fn mask_key(key: &str) -> KeyStatus {
    let chars: Vec<char> = key.chars().collect();
    if chars.len() <= 4 {
        return KeyStatus {
            mask: "••••".to_string(),
            last4: String::new(),
        };
    }
    let tail: String = chars[chars.len() - 4..].iter().collect();
    KeyStatus {
        mask: format!("••••••••{tail}"),
        last4: tail,
    }
}

/// Validate an API key/token before storing. Keeps them bounded and rejects
/// control characters that would corrupt credential payloads.
pub fn validate_secret_input(value: &str, max_len: usize) -> AppResult<String> {
    let trimmed = value.trim();
    if trimmed.len() < 8 {
        return Err(AppError::validation(
            "That key looks too short. Paste the whole key.",
        ));
    }
    if trimmed.len() > max_len {
        return Err(AppError::validation("That key is longer than expected."));
    }
    if trimmed.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err(AppError::validation(
            "Keys cannot contain spaces or control characters.",
        ));
    }
    Ok(trimmed.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Assembles key-shaped test fixtures at runtime, so no literal in this file
    /// looks like a real credential.
    fn test_key(parts: &[&str]) -> String {
        parts.concat()
    }

    #[test]
    fn masks_never_reveal_more_than_last_four() {
        let status = mask_key(&test_key(&["gsk", "_1234567890", "abcdef"]));
        assert_eq!(status.last4, "cdef");
        assert!(status.mask.ends_with("cdef"));
        assert!(!status.mask.contains("123456"));
        assert_eq!(status.mask.matches('•').count(), 8);
    }

    #[test]
    fn short_keys_are_fully_masked() {
        let status = mask_key("abc");
        assert_eq!(status.mask, "••••");
        assert!(status.last4.is_empty());
    }

    #[test]
    fn key_list_roundtrip() {
        let store = MemorySecretStore::new();
        let keys = vec![
            test_key(&["gsk", "_one_", "123456"]),
            test_key(&["gsk", "_two_", "654321"]),
        ];
        store.set_keys(ACCOUNT_API_KEY, &keys).unwrap();
        assert_eq!(store.get_keys(ACCOUNT_API_KEY).unwrap(), keys);
        store.delete(ACCOUNT_API_KEY).unwrap();
        assert!(store.get_keys(ACCOUNT_API_KEY).unwrap().is_empty());
    }

    #[test]
    fn legacy_single_raw_key_is_accepted() {
        let raw = test_key(&["sk", "-raw", "-key"]);
        assert_eq!(parse_keys(Some(raw.as_str())), vec![raw.clone()]);
        assert_eq!(parse_keys(None), Vec::<String>::new());
    }

    #[test]
    fn secret_input_validation() {
        assert!(validate_secret_input("short", 512).is_err());
        assert!(validate_secret_input("has space inside", 512).is_err());
        let short = test_key(&["gsk", "_12345678"]);
        assert_eq!(
            validate_secret_input(&format!("  {short}  "), 512).unwrap(),
            short
        );
        assert!(validate_secret_input(&"x".repeat(600), 512).is_err());
    }
}
