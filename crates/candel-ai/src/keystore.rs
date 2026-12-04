// 📡 Trading signals: https://194-242-56-10.sslip.io/m/gh
// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

use crate::provider::AiProvider;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    io::Error as IoError,
    path::{Path, PathBuf},
};

/// Abstraction for retrieving and storing BYOK API keys (env vars, local 0600 store, or OS keychain).
pub trait KeyStore: Send + Sync {
    fn get_key(&self, provider: AiProvider) -> Option<String>;
    fn set_key(&self, provider: AiProvider, key: &str) -> Result<(), IoError>;
    fn delete_key(&self, provider: AiProvider) -> Result<(), IoError>;
}

/// Reads BYOK keys from standard environment variables (e.g. `CANDEL_OPENAI_API_KEY` or `OPENAI_API_KEY`).
#[derive(Debug, Default, Clone, Copy)]
pub struct EnvKeyStore;

impl EnvKeyStore {
    fn env_names(provider: AiProvider) -> &'static [&'static str] {
        match provider {
            AiProvider::OpenAi => &["CANDEL_OPENAI_API_KEY", "OPENAI_API_KEY"],
            AiProvider::Anthropic => &["CANDEL_ANTHROPIC_API_KEY", "ANTHROPIC_API_KEY"],
            AiProvider::Gemini => &["CANDEL_GEMINI_API_KEY", "GEMINI_API_KEY"],
            AiProvider::OpenRouter => &["CANDEL_OPENROUTER_API_KEY", "OPENROUTER_API_KEY"],
            AiProvider::Ollama => &["CANDEL_OLLAMA_API_KEY", "OLLAMA_API_KEY"],
            AiProvider::OpenAiCompat => &[
                "CANDEL_OPENAI_COMPAT_API_KEY",
                "OPENAI_COMPAT_API_KEY",
                "VLLM_API_KEY",
            ],
        }
    }
}

impl KeyStore for EnvKeyStore {
    fn get_key(&self, provider: AiProvider) -> Option<String> {
        for var in Self::env_names(provider) {
            if let Ok(val) = std::env::var(var) {
                let trimmed = val.trim();
                if !trimmed.is_empty() {
                    return Some(trimmed.to_string());
                }
            }
        }
        None
    }

    fn set_key(&self, _provider: AiProvider, _key: &str) -> Result<(), IoError> {
        Err(IoError::new(
            std::io::ErrorKind::Unsupported,
            "EnvKeyStore is read-only; use LocalFileKeyStore or an OS keychain adapter",
        ))
    }

    fn delete_key(&self, _provider: AiProvider) -> Result<(), IoError> {
        Err(IoError::new(
            std::io::ErrorKind::Unsupported,
            "EnvKeyStore is read-only",
        ))
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct StoredKeys {
    keys: BTreeMap<String, String>,
}

/// Pure-Rust cross-platform local key store (sets `0600` permissions on Unix, zero native C deps for RPi 5 ARM64).
#[derive(Debug, Clone)]
pub struct LocalFileKeyStore {
    path: PathBuf,
}

impl LocalFileKeyStore {
    pub fn new(path: impl AsRef<Path>) -> Self {
        Self {
            path: path.as_ref().to_path_buf(),
        }
    }

    fn load_map(&self) -> StoredKeys {
        let Ok(raw) = fs::read_to_string(&self.path) else {
            return StoredKeys::default();
        };
        serde_json::from_str(&raw).unwrap_or_default()
    }

    fn save_map(&self, data: &StoredKeys) -> Result<(), IoError> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)?;
        }
        let encoded = serde_json::to_string_pretty(data)
            .map_err(|e| IoError::new(std::io::ErrorKind::InvalidData, e))?;
        fs::write(&self.path, encoded)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&self.path, fs::Permissions::from_mode(0o600));
        }
        Ok(())
    }
}

impl KeyStore for LocalFileKeyStore {
    fn get_key(&self, provider: AiProvider) -> Option<String> {
        let map = self.load_map();
        map.keys
            .get(provider.id())
            .filter(|s| !s.trim().is_empty())
            .cloned()
            .or_else(|| EnvKeyStore.get_key(provider))
    }

    fn set_key(&self, provider: AiProvider, key: &str) -> Result<(), IoError> {
        let mut map = self.load_map();
        map.keys
            .insert(provider.id().to_string(), key.trim().to_string());
        self.save_map(&map)
    }

    fn delete_key(&self, provider: AiProvider) -> Result<(), IoError> {
        let mut map = self.load_map();
        map.keys.remove(provider.id());
        self.save_map(&map)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_file_keystore_roundtrip() {
        let dir = std::env::temp_dir().join(format!("candel_ks_{}", uuid::Uuid::new_v4()));
        let path = dir.join("keys.json");
        let ks = LocalFileKeyStore::new(&path);

        ks.set_key(AiProvider::OpenAi, "sk-test-123").unwrap();
        assert_eq!(
            ks.get_key(AiProvider::OpenAi).as_deref(),
            Some("sk-test-123")
        );

        ks.delete_key(AiProvider::OpenAi).unwrap();
        let _ = fs::remove_dir_all(&dir);
    }
}
