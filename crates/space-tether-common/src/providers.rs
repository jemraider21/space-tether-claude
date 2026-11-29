//! Multi-provider registry and model discovery (spec §4).
//!
//! Three adapter types cover every supported backend: OpenAI-compatible
//! (OpenAI, Ollama, LM Studio, vLLM, OpenRouter, Mistral), Anthropic-compatible
//! (Claude, plus Ollama/LM Studio `/v1/messages`) and Google Gemini.

use std::time::Duration;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{paths, ron_safety, secrets};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AdapterKind {
    OpenAiCompatible,
    AnthropicCompatible,
    Gemini,
}

/// Endpoint used to list models for local servers with a richer native API.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NativeListing {
    /// Ollama `GET /api/tags` (sizes and quantization).
    Ollama,
    /// LM Studio `GET /api/v1/models`.
    LmStudio,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProviderProfile {
    pub name: String,
    pub display_name: String,
    pub kind: AdapterKind,
    /// Base URL without the `/v1` suffix, e.g. `http://localhost:11434`.
    pub base_url: String,
    pub native_listing: Option<NativeListing>,
    pub local: bool,
    /// Whether an API key is needed. Keys come from the Secret Service, or from
    /// `api_key_env` when set in the environment.
    pub requires_key: bool,
    pub api_key_env: Option<String>,
    /// Short pricing note shown in onboarding.
    pub note: Option<String>,
    pub enabled: bool,
}

impl Default for ProviderProfile {
    fn default() -> Self {
        Self {
            name: String::new(),
            display_name: String::new(),
            kind: AdapterKind::OpenAiCompatible,
            base_url: String::new(),
            native_listing: None,
            local: false,
            requires_key: true,
            api_key_env: None,
            note: None,
            enabled: true,
        }
    }
}

impl ProviderProfile {
    pub fn builtin() -> Vec<Self> {
        let p = |name: &str, display: &str, kind, url: &str| Self {
            api_key_env: Some(format!("{}_API_KEY", name.to_uppercase())),
            name: name.into(),
            display_name: display.into(),
            kind,
            base_url: url.into(),
            ..Default::default()
        };
        use AdapterKind::*;
        vec![
            Self {
                native_listing: Some(NativeListing::Ollama),
                local: true,
                requires_key: false,
                ..p(
                    "ollama",
                    "Ollama",
                    OpenAiCompatible,
                    "http://localhost:11434",
                )
            },
            Self {
                native_listing: Some(NativeListing::LmStudio),
                local: true,
                requires_key: false,
                ..p(
                    "lmstudio",
                    "LM Studio",
                    OpenAiCompatible,
                    "http://localhost:1234",
                )
            },
            Self {
                note: Some("Free, rate-limited tier via Google AI Studio".into()),
                ..p(
                    "gemini",
                    "Google Gemini",
                    Gemini,
                    "https://generativelanguage.googleapis.com",
                )
            },
            Self {
                note: Some("Free, rate-limited Experiment tier".into()),
                ..p(
                    "mistral",
                    "Mistral",
                    OpenAiCompatible,
                    "https://api.mistral.ai",
                )
            },
            Self {
                note: Some("Requires API billing or a Claude Code subscription".into()),
                ..p(
                    "anthropic",
                    "Anthropic",
                    AnthropicCompatible,
                    "https://api.anthropic.com",
                )
            },
            Self {
                note: Some("Requires API billing or a Codex subscription".into()),
                ..p(
                    "openai",
                    "OpenAI",
                    OpenAiCompatible,
                    "https://api.openai.com",
                )
            },
            p(
                "openrouter",
                "OpenRouter",
                OpenAiCompatible,
                "https://openrouter.ai/api",
            ),
        ]
    }

    /// The API key from the environment, else the Secret Service.
    pub async fn api_key(&self) -> Result<Option<String>> {
        if let Some(v) = self
            .api_key_env
            .as_deref()
            .and_then(|e| std::env::var(e).ok())
            && !v.is_empty()
        {
            return Ok(Some(v));
        }
        secrets::get(&self.name).await
    }

    fn url(&self, path: &str) -> String {
        format!("{}{}", self.base_url.trim_end_matches('/'), path)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelInfo {
    pub id: String,
    pub parameter_size: Option<String>,
    pub quantization: Option<String>,
    pub size_bytes: Option<u64>,
}

impl ModelInfo {
    fn named(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            parameter_size: None,
            quantization: None,
            size_bytes: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderModels {
    pub provider: String,
    pub models: Vec<ModelInfo>,
    /// Why discovery failed, if it did. Other providers are unaffected.
    pub error: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelCache {
    pub updated_at: i64,
    pub providers: Vec<ProviderModels>,
}

impl ModelCache {
    pub fn load() -> Option<Self> {
        let text = std::fs::read_to_string(paths::models_cache()).ok()?;
        serde_json::from_str(&text).ok()
    }

    pub fn save(&self) -> Result<()> {
        ron_safety::atomic_write(&paths::models_cache(), &serde_json::to_vec_pretty(self)?)
    }
}

fn client(local: bool) -> Result<reqwest::Client> {
    let timeout = if local {
        Duration::from_secs(2)
    } else {
        Duration::from_secs(15)
    };
    Ok(reqwest::Client::builder()
        .timeout(timeout)
        .connect_timeout(timeout)
        .user_agent(concat!("space-tether/", env!("CARGO_PKG_VERSION")))
        .build()?)
}

async fn get_json(req: reqwest::RequestBuilder) -> Result<Value> {
    Ok(req.send().await?.error_for_status()?.json().await?)
}

/// List the models a provider offers. `api_key` is required for cloud providers.
pub async fn discover(p: &ProviderProfile, api_key: Option<&str>) -> Result<Vec<ModelInfo>> {
    let http = client(p.local)?;
    match (p.native_listing, p.kind) {
        (Some(NativeListing::Ollama), _) => {
            parse_ollama(&get_json(http.get(p.url("/api/tags"))).await?)
        }
        (Some(NativeListing::LmStudio), _) => {
            match get_json(http.get(p.url("/api/v1/models"))).await {
                Ok(v) => parse_lmstudio(&v),
                Err(_) => parse_openai(&get_json(http.get(p.url("/v1/models"))).await?),
            }
        }
        (None, AdapterKind::OpenAiCompatible) => {
            let mut req = http.get(p.url("/v1/models"));
            if let Some(k) = api_key {
                req = req.bearer_auth(k);
            }
            parse_openai(&get_json(req).await?)
        }
        (None, AdapterKind::AnthropicCompatible) => {
            let mut req = http
                .get(p.url("/v1/models?limit=1000"))
                .header("anthropic-version", "2023-06-01");
            if let Some(k) = api_key {
                req = req.header("x-api-key", k);
            }
            parse_openai(&get_json(req).await?)
        }
        (None, AdapterKind::Gemini) => {
            let mut req = http.get(p.url("/v1beta/models?pageSize=1000"));
            if let Some(k) = api_key {
                req = req.header("x-goog-api-key", k);
            }
            parse_gemini(&get_json(req).await?)
        }
    }
}

/// Discover every enabled provider concurrently. Cloud providers without a
/// stored key are skipped; failures are recorded per provider.
pub async fn discover_all(providers: &[ProviderProfile]) -> ModelCache {
    let mut set = tokio::task::JoinSet::new();
    for (i, p) in providers.iter().filter(|p| p.enabled).cloned().enumerate() {
        set.spawn(async move {
            let key = if p.requires_key {
                match p.api_key().await {
                    Ok(Some(k)) => Some(k),
                    Ok(None) => {
                        return (i, p.name, Err(anyhow::anyhow!("no API key stored")));
                    }
                    Err(_) => {
                        let msg = "no API key (Secret Service unavailable)";
                        return (i, p.name, Err(anyhow::anyhow!(msg)));
                    }
                }
            } else {
                None
            };
            let res = discover(&p, key.as_deref()).await;
            (i, p.name, res)
        });
    }
    let mut out = Vec::new();
    while let Some(Ok((i, provider, res))) = set.join_next().await {
        let (models, error) = match res {
            Ok(m) => (m, None),
            Err(e) => (Vec::new(), Some(format!("{e:#}"))),
        };
        out.push((
            i,
            ProviderModels {
                provider,
                models,
                error,
            },
        ));
    }
    out.sort_by_key(|(i, _)| *i);
    ModelCache {
        updated_at: chrono::Utc::now().timestamp(),
        providers: out.into_iter().map(|(_, p)| p).collect(),
    }
}

fn array<'a>(v: &'a Value, keys: &[&str]) -> Result<&'a Vec<Value>> {
    keys.iter()
        .find_map(|k| v.get(*k).and_then(Value::as_array))
        .with_context(|| format!("response has no {} array", keys.join("/")))
}

fn str_field(v: &Value, keys: &[&str]) -> Option<String> {
    keys.iter()
        .find_map(|k| v.get(*k).and_then(Value::as_str))
        .map(str::to_string)
}

fn parse_openai(v: &Value) -> Result<Vec<ModelInfo>> {
    Ok(array(v, &["data"])?
        .iter()
        .filter_map(|m| str_field(m, &["id"]))
        .map(ModelInfo::named)
        .collect())
}

fn parse_gemini(v: &Value) -> Result<Vec<ModelInfo>> {
    Ok(array(v, &["models"])?
        .iter()
        .filter_map(|m| str_field(m, &["name"]))
        .map(|n| ModelInfo::named(n.trim_start_matches("models/")))
        .collect())
}

fn parse_ollama(v: &Value) -> Result<Vec<ModelInfo>> {
    Ok(array(v, &["models"])?
        .iter()
        .filter_map(|m| {
            let details = m.get("details").unwrap_or(&Value::Null);
            Some(ModelInfo {
                id: str_field(m, &["name", "model"])?,
                parameter_size: str_field(details, &["parameter_size"]),
                quantization: str_field(details, &["quantization_level"]),
                size_bytes: m.get("size").and_then(Value::as_u64),
            })
        })
        .collect())
}

fn parse_lmstudio(v: &Value) -> Result<Vec<ModelInfo>> {
    Ok(array(v, &["models", "data"])?
        .iter()
        .filter(|m| str_field(m, &["type"]).is_none_or(|t| t == "llm" || t == "vlm"))
        .filter_map(|m| {
            let quant = m.get("quantization").and_then(|q| {
                q.as_str()
                    .map(str::to_string)
                    .or_else(|| str_field(q, &["name"]))
            });
            Some(ModelInfo {
                id: str_field(m, &["key", "id", "name"])?,
                parameter_size: str_field(m, &["params_string", "parameter_size"]),
                quantization: quant,
                size_bytes: m.get("size_bytes").and_then(Value::as_u64),
            })
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn ollama_tags() {
        let v = json!({"models": [{"name": "qwen3:1.7b", "size": 1_200_000_000u64,
            "details": {"parameter_size": "1.7B", "quantization_level": "Q4_K_M"}}]});
        let m = parse_ollama(&v).unwrap();
        assert_eq!(m[0].id, "qwen3:1.7b");
        assert_eq!(m[0].quantization.as_deref(), Some("Q4_K_M"));
    }

    #[test]
    fn lmstudio_models() {
        let v = json!({"models": [
            {"type": "llm", "key": "phi-4-mini", "params_string": "3.8B", "quantization": {"name": "Q4_K_M"}},
            {"type": "embedding", "key": "nomic-embed"}
        ]});
        let m = parse_lmstudio(&v).unwrap();
        assert_eq!(m.len(), 1);
        assert_eq!(m[0].parameter_size.as_deref(), Some("3.8B"));
    }

    #[test]
    fn openai_and_gemini() {
        let o = parse_openai(&json!({"data": [{"id": "gpt-x"}]})).unwrap();
        assert_eq!(o[0].id, "gpt-x");
        let g = parse_gemini(&json!({"models": [{"name": "models/gemini-pro"}]})).unwrap();
        assert_eq!(g[0].id, "gemini-pro");
    }
}
