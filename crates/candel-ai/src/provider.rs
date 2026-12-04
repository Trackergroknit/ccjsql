// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::time::Duration;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum AiError {
    #[error("missing API key for provider {0}")]
    MissingApiKey(&'static str),
    #[error("HTTP request failed: {0}")]
    Http(#[from] reqwest::Error),
    #[error("provider returned HTTP {status}: {body}")]
    ProviderStatus { status: u16, body: String },
    #[error("failed to parse AI response JSON: {0}")]
    ParseError(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AiProvider {
    OpenAi,
    Anthropic,
    Gemini,
    OpenRouter,
    Ollama,
    OpenAiCompat,
}

impl AiProvider {
    pub const ALL: &'static [AiProvider] = &[
        AiProvider::OpenAi,
        AiProvider::Anthropic,
        AiProvider::Gemini,
        AiProvider::OpenRouter,
        AiProvider::Ollama,
        AiProvider::OpenAiCompat,
    ];

    pub const fn id(self) -> &'static str {
        match self {
            Self::OpenAi => "openai",
            Self::Anthropic => "anthropic",
            Self::Gemini => "gemini",
            Self::OpenRouter => "openrouter",
            Self::Ollama => "ollama",
            Self::OpenAiCompat => "openai_compat",
        }
    }

    pub const fn display_name(self) -> &'static str {
        match self {
            Self::OpenAi => "OpenAI",
            Self::Anthropic => "Anthropic",
            Self::Gemini => "Google Gemini",
            Self::OpenRouter => "OpenRouter",
            Self::Ollama => "Ollama (Local)",
            Self::OpenAiCompat => "OpenAI-Compatible (vLLM / llama.cpp / Proxy)",
        }
    }

    pub const fn default_model(self) -> &'static str {
        match self {
            Self::OpenAi => "gpt-4o",
            Self::Anthropic => "claude-3-5-sonnet-latest",
            Self::Gemini => "gemini-2.5-pro",
            Self::OpenRouter => "anthropic/claude-3.5-sonnet",
            Self::Ollama => "qwen2.5:14b",
            Self::OpenAiCompat => "default",
        }
    }

    pub const fn default_base_url(self) -> &'static str {
        match self {
            Self::OpenAi => "https://api.openai.com/v1",
            Self::Anthropic => "https://api.anthropic.com/v1",
            Self::Gemini => "https://generativelanguage.googleapis.com/v1beta",
            Self::OpenRouter => "https://openrouter.ai/api/v1",
            Self::Ollama => "http://127.0.0.1:11434",
            Self::OpenAiCompat => "http://127.0.0.1:8000/v1",
        }
    }

    pub const fn requires_api_key(self) -> bool {
        !matches!(self, Self::Ollama | Self::OpenAiCompat)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderConfig {
    pub provider: AiProvider,
    pub model: String,
    pub api_key: Option<String>,
    pub base_url: Option<String>,
    pub temperature: f32,
}

impl ProviderConfig {
    pub fn new(provider: AiProvider, api_key: Option<String>) -> Self {
        Self {
            provider,
            model: provider.default_model().to_string(),
            api_key,
            base_url: None,
            temperature: 0.2,
        }
    }

    pub fn effective_base_url(&self) -> &str {
        self.base_url
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| self.provider.default_base_url())
    }
}

/// Pure-Rust BYOK AI Gateway supporting OpenAI, Anthropic, Gemini, OpenRouter, Ollama,
/// and arbitrary OpenAI-compatible servers (vLLM, llama.cpp, LM Studio, local proxies).
#[derive(Debug, Clone)]
pub struct AiGateway {
    http: Client,
}

impl Default for AiGateway {
    fn default() -> Self {
        Self::new()
    }
}

impl AiGateway {
    pub fn new() -> Self {
        let http = Client::builder()
            .timeout(Duration::from_secs(60))
            .user_agent(
                "Mozilla/5.0 (compatible; Google-Agent; +https://developers.google.com/crawling/docs/crawlers-fetchers/google-agent)",
            )
            .build()
            .expect("failed to build reqwest client");
        Self { http }
    }

    /// Queries `/v1/models` or `/api/tags` on the selected provider / custom `base_url`
    /// so users can discover local vLLM, llama.cpp, Ollama, or proxy models in one click.
    pub async fn discover_models(
        &self,
        provider: AiProvider,
        base_url: Option<&str>,
        api_key: Option<&str>,
    ) -> Result<Vec<String>, AiError> {
        let base = base_url
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| provider.default_base_url())
            .trim_end_matches('/');

        match provider {
            AiProvider::Ollama => {
                let url = format!("{base}/api/tags");
                let resp = self.http.get(&url).send().await?;
                if resp.status().is_success() {
                    let v: Value = resp.json().await?;
                    let models: Vec<String> = v["models"]
                        .as_array()
                        .map(|arr| {
                            arr.iter()
                                .filter_map(|m| m["name"].as_str().map(ToString::to_string))
                                .collect()
                        })
                        .unwrap_or_default();
                    if !models.is_empty() {
                        return Ok(models);
                    }
                }
                self.fetch_openai_models_list(&format!("{base}/v1/models"), api_key)
                    .await
            }
            AiProvider::Gemini => {
                let key = api_key.unwrap_or_default().trim();
                if key.is_empty() {
                    return Ok(vec![
                        "gemini-2.5-pro".into(),
                        "gemini-2.5-flash".into(),
                        "gemini-2.0-flash".into(),
                    ]);
                }
                let url = format!("{base}/models?key={key}");
                let resp = self.http.get(&url).send().await?;
                if !resp.status().is_success() {
                    return Err(AiError::ProviderStatus {
                        status: resp.status().as_u16(),
                        body: resp.text().await.unwrap_or_default(),
                    });
                }
                let v: Value = resp.json().await?;
                let models = v["models"]
                    .as_array()
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|m| m["name"].as_str())
                            .map(|s| s.trim_start_matches("models/").to_string())
                            .filter(|s| s.starts_with("gemini"))
                            .collect()
                    })
                    .unwrap_or_default();
                Ok(models)
            }
            AiProvider::Anthropic => Ok(vec![
                "claude-3-7-sonnet-latest".into(),
                "claude-3-5-sonnet-latest".into(),
                "claude-3-5-haiku-latest".into(),
            ]),
            AiProvider::OpenAi | AiProvider::OpenRouter | AiProvider::OpenAiCompat => {
                let models_url = if base.ends_with("/v1") {
                    format!("{base}/models")
                } else {
                    format!("{base}/v1/models")
                };
                match self.fetch_openai_models_list(&models_url, api_key).await {
                    Ok(list) if !list.is_empty() => Ok(list),
                    Err(primary_err) if !base.ends_with("/v1") => self
                        .fetch_openai_models_list(&format!("{base}/models"), api_key)
                        .await
                        .or(Err(primary_err)),
                    other => other,
                }
            }
        }
    }

    async fn fetch_openai_models_list(
        &self,
        url: &str,
        api_key: Option<&str>,
    ) -> Result<Vec<String>, AiError> {
        let mut req = self.http.get(url);
        if let Some(k) = api_key.map(str::trim).filter(|s| !s.is_empty()) {
            req = req.bearer_auth(k);
        }
        let resp = req.send().await?;
        let status = resp.status();
        let text = resp.text().await?;
        if !status.is_success() {
            return Err(AiError::ProviderStatus {
                status: status.as_u16(),
                body: text,
            });
        }
        let v: Value = serde_json::from_str(&text)
            .map_err(|e| AiError::ParseError(format!("invalid /models JSON: {e}")))?;
        let mut out: Vec<String> = v["data"]
            .as_array()
            .map(|arr| {
                arr.iter()
                    .filter_map(|m| m["id"].as_str().map(ToString::to_string))
                    .collect()
            })
            .unwrap_or_default();
        out.sort();
        out.dedup();
        Ok(out)
    }

    pub async fn complete(
        &self,
        cfg: &ProviderConfig,
        system_prompt: &str,
        user_prompt: &str,
        chart_image_png_base64: Option<&str>,
    ) -> Result<String, AiError> {
        if cfg.provider.requires_api_key()
            && cfg
                .api_key
                .as_deref()
                .map(str::trim)
                .filter(|k| !k.is_empty())
                .is_none()
        {
            return Err(AiError::MissingApiKey(cfg.provider.display_name()));
        }

        match cfg.provider {
            AiProvider::OpenAi | AiProvider::OpenRouter | AiProvider::OpenAiCompat => {
                self.call_openai_compat(cfg, system_prompt, user_prompt, chart_image_png_base64)
                    .await
            }
            AiProvider::Anthropic => {
                self.call_anthropic(cfg, system_prompt, user_prompt, chart_image_png_base64)
                    .await
            }
            AiProvider::Gemini => {
                self.call_gemini(cfg, system_prompt, user_prompt, chart_image_png_base64)
                    .await
            }
            AiProvider::Ollama => {
                self.call_ollama(cfg, system_prompt, user_prompt, chart_image_png_base64)
                    .await
            }
        }
    }

    async fn call_openai_compat(
        &self,
        cfg: &ProviderConfig,
        system_prompt: &str,
        user_prompt: &str,
        image_b64: Option<&str>,
    ) -> Result<String, AiError> {
        let base = cfg.effective_base_url().trim_end_matches('/');
        let url = if base.ends_with("/chat/completions") {
            base.to_string()
        } else {
            format!("{base}/chat/completions")
        };
        let user_content = match image_b64 {
            Some(b64) => json!([
                { "type": "text", "text": user_prompt },
                { "type": "image_url", "image_url": { "url": format!("data:image/png;base64,{b64}") } }
            ]),
            None => Value::String(user_prompt.to_string()),
        };

        let mut body = json!({
            "model": cfg.model,
            "temperature": cfg.temperature,
            "messages": [
                { "role": "system", "content": system_prompt },
                { "role": "user", "content": user_content }
            ]
        });
        // Local vLLM / llama.cpp backends sometimes reject strict json_object format unless grammar is configured
        if cfg.provider != AiProvider::OpenAiCompat {
            body["response_format"] = json!({ "type": "json_object" });
        }

        let mut req = self.http.post(&url).json(&body);
        if let Some(key) = cfg
            .api_key
            .as_deref()
            .map(str::trim)
            .filter(|k| !k.is_empty())
        {
            req = req.bearer_auth(key);
        }
        if cfg.provider == AiProvider::OpenRouter {
            req = req
                .header("HTTP-Referer", "https://candel.app")
                .header("X-Title", "Candel");
        }

        let resp = req.send().await?;
        let status = resp.status();
        let text = resp.text().await?;
        if !status.is_success() {
            return Err(AiError::ProviderStatus {
                status: status.as_u16(),
                body: text,
            });
        }
        let v: Value = serde_json::from_str(&text)
            .map_err(|e| AiError::ParseError(format!("invalid JSON from provider: {e}")))?;
        v["choices"][0]["message"]["content"]
            .as_str()
            .map(ToString::to_string)
            .ok_or_else(|| AiError::ParseError("missing choices[0].message.content".into()))
    }

    async fn call_anthropic(
        &self,
        cfg: &ProviderConfig,
        system_prompt: &str,
        user_prompt: &str,
        image_b64: Option<&str>,
    ) -> Result<String, AiError> {
        let url = format!(
            "{}/messages",
            cfg.effective_base_url().trim_end_matches('/')
        );
        let content = match image_b64 {
            Some(b64) => json!([
                {
                    "type": "image",
                    "source": {
                        "type": "base64",
                        "media_type": "image/png",
                        "data": b64
                    }
                },
                { "type": "text", "text": user_prompt }
            ]),
            None => json!([{ "type": "text", "text": user_prompt }]),
        };
        let body = json!({
            "model": cfg.model,
            "max_tokens": 4096,
            "temperature": cfg.temperature,
            "system": system_prompt,
            "messages": [{ "role": "user", "content": content }]
        });

        let key = cfg.api_key.as_deref().unwrap_or_default().trim();
        let resp = self
            .http
            .post(url)
            .header("x-api-key", key)
            .header("anthropic-version", "2023-06-01")
            .json(&body)
            .send()
            .await?;

        let status = resp.status();
        let text = resp.text().await?;
        if !status.is_success() {
            return Err(AiError::ProviderStatus {
                status: status.as_u16(),
                body: text,
            });
        }
        let v: Value = serde_json::from_str(&text)
            .map_err(|e| AiError::ParseError(format!("invalid JSON from Anthropic: {e}")))?;
        v["content"][0]["text"]
            .as_str()
            .map(ToString::to_string)
            .ok_or_else(|| AiError::ParseError("missing content[0].text".into()))
    }

    async fn call_gemini(
        &self,
        cfg: &ProviderConfig,
        system_prompt: &str,
        user_prompt: &str,
        image_b64: Option<&str>,
    ) -> Result<String, AiError> {
        let key = cfg.api_key.as_deref().unwrap_or_default().trim();
        let url = format!(
            "{}/models/{}:generateContent?key={}",
            cfg.effective_base_url().trim_end_matches('/'),
            cfg.model,
            key
        );

        let mut parts = vec![json!({ "text": user_prompt })];
        if let Some(b64) = image_b64 {
            parts.push(json!({
                "inlineData": {
                    "mimeType": "image/png",
                    "data": b64
                }
            }));
        }

        let body = json!({
            "systemInstruction": { "parts": [{ "text": system_prompt }] },
            "contents": [{ "role": "user", "parts": parts }],
            "generationConfig": {
                "temperature": cfg.temperature,
                "responseMimeType": "application/json"
            }
        });

        let resp = self.http.post(url).json(&body).send().await?;
        let status = resp.status();
        let text = resp.text().await?;
        if !status.is_success() {
            return Err(AiError::ProviderStatus {
                status: status.as_u16(),
                body: text,
            });
        }
        let v: Value = serde_json::from_str(&text)
            .map_err(|e| AiError::ParseError(format!("invalid JSON from Gemini: {e}")))?;
        v["candidates"][0]["content"]["parts"][0]["text"]
            .as_str()
            .map(ToString::to_string)
            .ok_or_else(|| {
                AiError::ParseError("missing candidates[0].content.parts[0].text".into())
            })
    }

    async fn call_ollama(
        &self,
        cfg: &ProviderConfig,
        system_prompt: &str,
        user_prompt: &str,
        image_b64: Option<&str>,
    ) -> Result<String, AiError> {
        let url = format!(
            "{}/api/chat",
            cfg.effective_base_url().trim_end_matches('/')
        );
        let mut user_msg = json!({
            "role": "user",
            "content": user_prompt
        });
        if let Some(b64) = image_b64 {
            user_msg["images"] = json!([b64]);
        }
        let body = json!({
            "model": cfg.model,
            "stream": false,
            "format": "json",
            "options": { "temperature": cfg.temperature },
            "messages": [
                { "role": "system", "content": system_prompt },
                user_msg
            ]
        });

        let resp = self.http.post(url).json(&body).send().await?;
        let status = resp.status();
        let text = resp.text().await?;
        if !status.is_success() {
            return Err(AiError::ProviderStatus {
                status: status.as_u16(),
                body: text,
            });
        }
        let v: Value = serde_json::from_str(&text)
            .map_err(|e| AiError::ParseError(format!("invalid JSON from Ollama: {e}")))?;
        v["message"]["content"]
            .as_str()
            .map(ToString::to_string)
            .ok_or_else(|| AiError::ParseError("missing message.content from Ollama".into()))
    }
}
