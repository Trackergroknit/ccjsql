// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

//! Unified `0600` Multi-Provider API Key Vault for AI Providers & Live Brokers,
//! with key-format pre-validation, masked UI previews, and live connection diagnostics.

use crate::mailcow::mask_token;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VaultCategory {
    AiProvider,
    BrokerExchange,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct StoredCredential {
    pub service_id: String,
    pub api_key: String,
    #[serde(default)]
    pub api_secret: String,
    #[serde(default)]
    pub base_url: String,
    #[serde(default)]
    pub model_or_account: String,
    /// `"paper"` or `"live"` for brokers
    #[serde(default)]
    pub environment: String,
    #[serde(default)]
    pub verified_ok: bool,
    #[serde(default)]
    pub last_verified_ms: Option<i64>,
    #[serde(default)]
    pub last_latency_ms: Option<u64>,
    #[serde(default)]
    pub status_note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VaultEntryUiDto {
    pub service_id: String,
    pub display_name: String,
    pub category: VaultCategory,
    pub subtitle: String,
    pub docs_hint: String,
    pub key_placeholder: String,
    pub needs_secret: bool,
    pub secret_placeholder: String,
    pub supports_base_url: bool,
    pub default_base_url: String,
    pub supports_env_toggle: bool,
    pub requires_api_key: bool,
    pub configured: bool,
    pub masked_key: String,
    pub masked_secret: String,
    pub base_url: String,
    pub model_or_account: String,
    pub environment: String,
    pub verified_ok: bool,
    pub last_verified_ms: Option<i64>,
    pub last_latency_ms: Option<u64>,
    pub status_note: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct VaultFile {
    entries: BTreeMap<String, StoredCredential>,
}

pub struct ServiceSpec {
    pub id: &'static str,
    pub name: &'static str,
    pub category: VaultCategory,
    pub subtitle: &'static str,
    pub docs_hint: &'static str,
    pub key_placeholder: &'static str,
    pub needs_secret: bool,
    pub secret_placeholder: &'static str,
    pub supports_base_url: bool,
    pub default_base_url: &'static str,
    pub supports_env_toggle: bool,
    pub requires_api_key: bool,
    pub env_key_vars: &'static [&'static str],
    pub env_secret_vars: &'static [&'static str],
}

pub const VAULT_CATALOG: &[ServiceSpec] = &[
    ServiceSpec {
        id: "openai",
        name: "OpenAI",
        category: VaultCategory::AiProvider,
        subtitle: "GPT-4o, GPT-4.1 & o3-mini Multimodal Chart Vision",
        docs_hint: "Starts with sk- or sk-proj- (platform.openai.com/api-keys)",
        key_placeholder: "sk-proj-...",
        needs_secret: false,
        secret_placeholder: "",
        supports_base_url: true,
        default_base_url: "https://api.openai.com/v1",
        supports_env_toggle: false,
        requires_api_key: true,
        env_key_vars: &["CANDEL_OPENAI_API_KEY", "OPENAI_API_KEY"],
        env_secret_vars: &[],
    },
    ServiceSpec {
        id: "anthropic",
        name: "Anthropic",
        category: VaultCategory::AiProvider,
        subtitle: "Claude Sonnet & Opus Vision + Market Council",
        docs_hint: "Starts with sk-ant- (console.anthropic.com)",
        key_placeholder: "sk-ant-api03-...",
        needs_secret: false,
        secret_placeholder: "",
        supports_base_url: true,
        default_base_url: "https://api.anthropic.com/v1",
        supports_env_toggle: false,
        requires_api_key: true,
        env_key_vars: &["CANDEL_ANTHROPIC_API_KEY", "ANTHROPIC_API_KEY"],
        env_secret_vars: &[],
    },
    ServiceSpec {
        id: "gemini",
        name: "Google Gemini",
        category: VaultCategory::AiProvider,
        subtitle: "Gemini 2.5 Pro / Flash Native Multimodal Vision",
        docs_hint: "Starts with AIza (aistudio.google.com/apikey)",
        key_placeholder: "AIzaSy...",
        needs_secret: false,
        secret_placeholder: "",
        supports_base_url: true,
        default_base_url: "https://generativelanguage.googleapis.com/v1beta",
        supports_env_toggle: false,
        requires_api_key: true,
        env_key_vars: &["CANDEL_GEMINI_API_KEY", "GEMINI_API_KEY"],
        env_secret_vars: &[],
    },
    ServiceSpec {
        id: "openrouter",
        name: "OpenRouter",
        category: VaultCategory::AiProvider,
        subtitle: "Unified Gateway across 300+ Frontier & Open Models",
        docs_hint: "Starts with sk-or-v1- (openrouter.ai/keys)",
        key_placeholder: "sk-or-v1-...",
        needs_secret: false,
        secret_placeholder: "",
        supports_base_url: true,
        default_base_url: "https://openrouter.ai/api/v1",
        supports_env_toggle: false,
        requires_api_key: true,
        env_key_vars: &["CANDEL_OPENROUTER_API_KEY", "OPENROUTER_API_KEY"],
        env_secret_vars: &[],
    },
    ServiceSpec {
        id: "openai_compat",
        name: "OpenAI-Compatible (vLLM / llama.cpp / Local Proxy)",
        category: VaultCategory::AiProvider,
        subtitle: "Self-Hosted GPU Server, Colab Tunnel, LM Studio or :8000/v1 Proxy",
        docs_hint: "Point Base URL to /v1 (API key optional for local LAN servers)",
        key_placeholder: "Optional Bearer token (leave blank if unauthenticated)",
        needs_secret: false,
        secret_placeholder: "",
        supports_base_url: true,
        default_base_url: "http://127.0.0.1:8000/v1",
        supports_env_toggle: false,
        requires_api_key: false,
        env_key_vars: &["CANDEL_OPENAI_COMPAT_API_KEY", "VLLM_API_KEY"],
        env_secret_vars: &[],
    },
    ServiceSpec {
        id: "ollama",
        name: "Ollama Local Daemon",
        category: VaultCategory::AiProvider,
        subtitle: "Zero-Key Local Inference via /api/tags & /api/chat",
        docs_hint: "Default daemon on http://127.0.0.1:11434",
        key_placeholder: "No API key needed for local Ollama",
        needs_secret: false,
        secret_placeholder: "",
        supports_base_url: true,
        default_base_url: "http://127.0.0.1:11434",
        supports_env_toggle: false,
        requires_api_key: false,
        env_key_vars: &["CANDEL_OLLAMA_API_KEY"],
        env_secret_vars: &[],
    },
    ServiceSpec {
        id: "alpaca",
        name: "Alpaca Markets (US Stocks & ETFs)",
        category: VaultCategory::BrokerExchange,
        subtitle: "Commission-Free Live & Paper US Equities Execution",
        docs_hint: "APCA-API-KEY-ID (PK... for Paper, AK... for Live) + Secret Key",
        key_placeholder: "PKXXXXXXXXXXXXXXXXXX",
        needs_secret: true,
        secret_placeholder: "Alpaca API Secret Key",
        supports_base_url: false,
        default_base_url: "https://paper-api.alpaca.markets",
        supports_env_toggle: true,
        requires_api_key: true,
        env_key_vars: &["APCA_API_KEY_ID", "CANDEL_ALPACA_KEY"],
        env_secret_vars: &["APCA_API_SECRET_KEY", "CANDEL_ALPACA_SECRET"],
    },
    ServiceSpec {
        id: "binance",
        name: "Binance (Spot & USD-M)",
        category: VaultCategory::BrokerExchange,
        subtitle: "Direct HMAC-SHA256 Spot & Perp Execution Connector",
        docs_hint: "64-char API Key + HMAC Secret (enable Spot/Futures, disable Withdrawals!)",
        key_placeholder: "Binance API Key",
        needs_secret: true,
        secret_placeholder: "Binance Secret Key",
        supports_base_url: false,
        default_base_url: "https://api.binance.com",
        supports_env_toggle: true,
        requires_api_key: true,
        env_key_vars: &["CANDEL_BINANCE_KEY", "BINANCE_API_KEY"],
        env_secret_vars: &["CANDEL_BINANCE_SECRET", "BINANCE_API_SECRET"],
    },
    ServiceSpec {
        id: "bybit",
        name: "Bybit Unified v5",
        category: VaultCategory::BrokerExchange,
        subtitle: "Unified Margin Spot & Perp Execution (Mainnet / Testnet)",
        docs_hint: "Bybit v5 System-Generated API Key + Secret",
        key_placeholder: "Bybit API Key",
        needs_secret: true,
        secret_placeholder: "Bybit API Secret",
        supports_base_url: false,
        default_base_url: "https://api.bybit.com",
        supports_env_toggle: true,
        requires_api_key: true,
        env_key_vars: &["CANDEL_BYBIT_KEY", "BYBIT_API_KEY"],
        env_secret_vars: &["CANDEL_BYBIT_SECRET", "BYBIT_API_SECRET"],
    },
    ServiceSpec {
        id: "hyperliquid",
        name: "Hyperliquid L1 Perp DEX",
        category: VaultCategory::BrokerExchange,
        subtitle: "On-Chain L1 Orderbook Perps (Master Wallet + API Agent Key)",
        docs_hint: "0x... Master Wallet Address in Key + Optional Agent Private Key in Secret",
        key_placeholder: "0xYourWalletAddress (42 chars)",
        needs_secret: true,
        secret_placeholder: "0xAgentPrivateKey (optional for read-only portfolio)",
        supports_base_url: false,
        default_base_url: "https://api.hyperliquid.xyz",
        supports_env_toggle: true,
        requires_api_key: true,
        env_key_vars: &["CANDEL_HYPERLIQUID_WALLET"],
        env_secret_vars: &["CANDEL_HYPERLIQUID_AGENT_KEY"],
    },
    ServiceSpec {
        id: "ibkr",
        name: "Interactive Brokers (IBKR Options & Prime)",
        category: VaultCategory::BrokerExchange,
        subtitle: "Client Portal REST Gateway / OAuth 2.0 Equities, Multi-Leg Options & Futures",
        docs_hint: "Point Base URL to local IBKR Client Portal Gateway (https://127.0.0.1:5000/v1/api) or OAuth token",
        key_placeholder: "IBKR Account ID (DU... Paper / U... Live) or Bearer Token",
        needs_secret: false,
        secret_placeholder: "",
        supports_base_url: true,
        default_base_url: "https://127.0.0.1:5000/v1/api",
        supports_env_toggle: true,
        requires_api_key: true,
        env_key_vars: &["CANDEL_IBKR_ACCOUNT", "IBKR_OAUTH_TOKEN"],
        env_secret_vars: &[],
    },
    ServiceSpec {
        id: "tastytrade",
        name: "Tastytrade (Multi-Leg US Options & Futures)",
        category: VaultCategory::BrokerExchange,
        subtitle: "Native Iron Condor, Butterfly & 0DTE Options Chain & Order Routing API",
        docs_hint: "OAuth Refresh Token / Session Token + Account Number (api.tastyworks.com)",
        key_placeholder: "Tastytrade OAuth / Session Token",
        needs_secret: true,
        secret_placeholder: "Account Number or Client Secret",
        supports_base_url: false,
        default_base_url: "https://api.tastyworks.com",
        supports_env_toggle: true,
        requires_api_key: true,
        env_key_vars: &["CANDEL_TASTYTRADE_TOKEN"],
        env_secret_vars: &["CANDEL_TASTYTRADE_SECRET"],
    },
    ServiceSpec {
        id: "deribit",
        name: "Deribit (BTC/ETH Options & Portfolio Margin)",
        category: VaultCategory::BrokerExchange,
        subtitle: "JSON-RPC v2 Crypto Options Volatility Desk, Combos & Delta Hedging",
        docs_hint: "Deribit Client ID in Key + Client Secret in Secret (www.deribit.com / test.deribit.com)",
        key_placeholder: "Deribit Client ID (8+ chars)",
        needs_secret: true,
        secret_placeholder: "Deribit Client Secret",
        supports_base_url: false,
        default_base_url: "https://www.deribit.com/api/v2",
        supports_env_toggle: true,
        requires_api_key: true,
        env_key_vars: &["CANDEL_DERIBIT_CLIENT_ID"],
        env_secret_vars: &["CANDEL_DERIBIT_CLIENT_SECRET"],
    },
];

/// Pre-validates pasted API keys & URLs to catch common mistakes immediately before saving or testing.
pub fn validate_credential_format(
    service_id: &str,
    api_key: &str,
    api_secret: &str,
    base_url: &str,
) -> Result<(), String> {
    let k = api_key.trim();
    let s = api_secret.trim();
    let u = base_url.trim();

    if !u.is_empty() && !u.starts_with("http://") && !u.starts_with("https://") {
        return Err("Base URL must start with http:// or https://".into());
    }

    match service_id {
        "openai" if !k.is_empty() => {
            if k.starts_with("AIza") {
                return Err(
                    "That looks like a Google Gemini key (AIza...). Paste it into the Google Gemini card instead."
                        .into(),
                );
            }
            if k.starts_with("sk-ant-") {
                return Err(
                    "That looks like an Anthropic Claude key (sk-ant-...). Paste it into the Anthropic card instead."
                        .into(),
                );
            }
            if !k.starts_with("sk-") || k.len() < 16 {
                return Err("OpenAI API keys start with 'sk-' or 'sk-proj-'.".into());
            }
        }
        "anthropic" if !k.is_empty() => {
            if !k.starts_with("sk-ant-") {
                return Err("Anthropic API keys start with 'sk-ant-'.".into());
            }
        }
        "gemini" if !k.is_empty() => {
            if k.starts_with("sk-") {
                return Err(
                    "That looks like an OpenAI/OpenRouter key (sk-...). Gemini keys start with 'AIza'."
                        .into(),
                );
            }
            if !k.starts_with("AIza") || k.len() < 20 {
                return Err("Google Gemini API keys start with 'AIza'.".into());
            }
        }
        "openrouter" if !k.is_empty() => {
            if !k.starts_with("sk-or-") && !k.starts_with("sk-") {
                return Err("OpenRouter API keys start with 'sk-or-v1-'.".into());
            }
        }
        "alpaca" if !k.is_empty() => {
            if k.len() < 12 {
                return Err("Alpaca API Key ID is too short (expected PK... or AK...).".into());
            }
            if s.is_empty() {
                return Err("Alpaca requires both your API Key ID and API Secret Key.".into());
            }
        }
        "binance" | "bybit" if !k.is_empty() => {
            if k.len() < 12 {
                return Err("Exchange API Key appears truncated.".into());
            }
            if s.is_empty() {
                return Err("Exchange connector requires both API Key and Secret Key.".into());
            }
        }
        "hyperliquid" if !k.is_empty() && (!k.starts_with("0x") || k.len() != 42) => {
            return Err(
                "Hyperliquid wallet address must be a 42-character 0x... EVM address.".into(),
            );
        }
        "ibkr" if !k.is_empty() && k.len() < 5 => {
            return Err(
                "IBKR Account ID / Bearer token must be at least 5 characters (e.g. DU1234567)."
                    .into(),
            );
        }
        "deribit" | "tastytrade" if !k.is_empty() => {
            if k.len() < 6 {
                return Err("Options broker Client ID / Token appears truncated.".into());
            }
            if s.is_empty() {
                return Err("Options broker requires both Client ID/Token and Secret.".into());
            }
        }
        _ => {}
    }

    Ok(())
}

#[derive(Debug, Clone)]
pub struct ApiKeyVault {
    path: PathBuf,
}

impl ApiKeyVault {
    pub fn new(path: impl AsRef<Path>) -> Self {
        Self {
            path: path.as_ref().to_path_buf(),
        }
    }

    fn load_file(&self) -> VaultFile {
        let Ok(raw) = fs::read_to_string(&self.path) else {
            return VaultFile::default();
        };
        serde_json::from_str(&raw).unwrap_or_default()
    }

    fn save_file(&self, vf: &VaultFile) -> Result<(), String> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let raw = serde_json::to_string_pretty(vf).map_err(|e| e.to_string())?;
        let tmp = self.path.with_extension("json.tmp");
        fs::write(&tmp, raw).map_err(|e| e.to_string())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600));
        }
        fs::rename(&tmp, &self.path).map_err(|e| e.to_string())
    }

    pub fn get_credential(&self, service_id: &str) -> Option<StoredCredential> {
        let vf = self.load_file();
        if let Some(mut cred) = vf.entries.get(service_id).cloned() {
            if cred.api_key.is_empty() {
                if let Some(spec) = VAULT_CATALOG.iter().find(|s| s.id == service_id) {
                    cred.api_key = first_env(spec.env_key_vars);
                    if cred.api_secret.is_empty() {
                        cred.api_secret = first_env(spec.env_secret_vars);
                    }
                }
            }
            return Some(cred);
        }
        let spec = VAULT_CATALOG.iter().find(|s| s.id == service_id)?;
        let env_k = first_env(spec.env_key_vars);
        let env_s = first_env(spec.env_secret_vars);
        if !env_k.is_empty() || !spec.requires_api_key {
            Some(StoredCredential {
                service_id: service_id.to_string(),
                api_key: env_k,
                api_secret: env_s,
                base_url: spec.default_base_url.to_string(),
                environment: "paper".to_string(),
                ..Default::default()
            })
        } else {
            None
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn upsert_credential(
        &self,
        service_id: &str,
        api_key: Option<&str>,
        api_secret: Option<&str>,
        base_url: Option<&str>,
        model_or_account: Option<&str>,
        environment: Option<&str>,
        verification: Option<(bool, u64, String)>,
    ) -> Result<StoredCredential, String> {
        let mut vf = self.load_file();
        let mut entry = vf.entries.remove(service_id).unwrap_or(StoredCredential {
            service_id: service_id.to_string(),
            environment: "paper".to_string(),
            ..Default::default()
        });

        if let Some(k) = api_key {
            let trimmed = k.trim();
            if !trimmed.is_empty() {
                entry.api_key = trimmed.to_string();
            }
        }
        if let Some(s) = api_secret {
            let trimmed = s.trim();
            if !trimmed.is_empty() {
                entry.api_secret = trimmed.to_string();
            }
        }
        if let Some(u) = base_url {
            entry.base_url = u.trim().to_string();
        }
        if let Some(m) = model_or_account {
            entry.model_or_account = m.trim().to_string();
        }
        if let Some(env_mode) = environment.filter(|e| !e.trim().is_empty()) {
            entry.environment = env_mode.trim().to_string();
        }

        validate_credential_format(
            service_id,
            &entry.api_key,
            &entry.api_secret,
            &entry.base_url,
        )?;

        if let Some((ok, lat_ms, note)) = verification {
            entry.verified_ok = ok;
            entry.last_latency_ms = Some(lat_ms);
            entry.last_verified_ms = Some(
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_millis() as i64)
                    .unwrap_or(0),
            );
            entry.status_note = Some(note);
        }

        vf.entries.insert(service_id.to_string(), entry.clone());
        self.save_file(&vf)?;
        Ok(entry)
    }

    pub fn delete_credential(&self, service_id: &str) -> Result<(), String> {
        let mut vf = self.load_file();
        vf.entries.remove(service_id);
        self.save_file(&vf)
    }

    pub fn list_ui_entries(&self) -> Vec<VaultEntryUiDto> {
        let vf = self.load_file();
        VAULT_CATALOG
            .iter()
            .map(|spec| {
                let saved = vf.entries.get(spec.id);
                let raw_key = saved
                    .map(|c| c.api_key.as_str())
                    .filter(|s| !s.is_empty())
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| first_env(spec.env_key_vars));
                let raw_sec = saved
                    .map(|c| c.api_secret.as_str())
                    .filter(|s| !s.is_empty())
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| first_env(spec.env_secret_vars));

                let configured = if spec.requires_api_key {
                    !raw_key.is_empty() && (!spec.needs_secret || !raw_sec.is_empty())
                } else {
                    saved.is_some()
                };

                VaultEntryUiDto {
                    service_id: spec.id.to_string(),
                    display_name: spec.name.to_string(),
                    category: spec.category,
                    subtitle: spec.subtitle.to_string(),
                    docs_hint: spec.docs_hint.to_string(),
                    key_placeholder: spec.key_placeholder.to_string(),
                    needs_secret: spec.needs_secret,
                    secret_placeholder: spec.secret_placeholder.to_string(),
                    supports_base_url: spec.supports_base_url,
                    default_base_url: spec.default_base_url.to_string(),
                    supports_env_toggle: spec.supports_env_toggle,
                    requires_api_key: spec.requires_api_key,
                    configured,
                    masked_key: mask_token(&raw_key),
                    masked_secret: mask_token(&raw_sec),
                    base_url: saved
                        .map(|c| c.base_url.clone())
                        .filter(|u| !u.is_empty())
                        .unwrap_or_else(|| spec.default_base_url.to_string()),
                    model_or_account: saved
                        .map(|c| c.model_or_account.clone())
                        .unwrap_or_default(),
                    environment: saved
                        .map(|c| c.environment.clone())
                        .filter(|e| !e.is_empty())
                        .unwrap_or_else(|| "paper".to_string()),
                    verified_ok: saved.map(|c| c.verified_ok).unwrap_or(false),
                    last_verified_ms: saved.and_then(|c| c.last_verified_ms),
                    last_latency_ms: saved.and_then(|c| c.last_latency_ms),
                    status_note: saved.and_then(|c| c.status_note.clone()),
                }
            })
            .collect()
    }
}

fn first_env(vars: &[&str]) -> String {
    for v in vars {
        if let Ok(val) = std::env::var(v) {
            if !val.trim().is_empty() {
                return val.trim().to_string();
            }
        }
    }
    String::new()
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    #[test]
    fn vault_validates_key_prefixes_and_masks_secrets() {
        // Swapped Gemini key into OpenAI slot must give clear guidance
        let err =
            validate_credential_format("openai", "AIzaSyTest12345678901234", "", "").unwrap_err();
        assert!(err.contains("Google Gemini"));

        let tmp = std::env::temp_dir().join(format!("candel_vault_{}.json", Uuid::new_v4()));
        let vault = ApiKeyVault::new(&tmp);
        vault
            .upsert_credential(
                "openai",
                Some("sk-proj-1234567890abcdef1234"),
                None,
                None,
                Some("gpt-4o"),
                None,
                Some((true, 185, "Verified 12 models".into())),
            )
            .unwrap();

        let entries = vault.list_ui_entries();
        let oa = entries.iter().find(|e| e.service_id == "openai").unwrap();
        assert!(oa.configured);
        assert!(oa.verified_ok);
        assert_eq!(oa.masked_key, "sk-p••••••••1234");
        assert!(!oa.masked_key.contains("567890"));

        let _ = fs::remove_file(&tmp);
    }
}
