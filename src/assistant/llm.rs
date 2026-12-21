//! OpenAI-compatible streaming client with automatic key detection and local fallback.
//!
//! The interface asks for a single API key. Its format decides which cloud protocol
//! is used (kept internal); with no key, or when the cloud call fails, the local
//! model is tried. A background task walks the chosen order: a provider that lacks
//! a key, fails to connect, returns a non-2xx status, or ends before sending any
//! content is skipped; once content started, later errors are reported and the
//! partial answer is kept.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use eventsource_stream::Eventsource;
use futures_util::StreamExt;
use reqwest::{Client, Response};
use serde_json::{Value, json};
use thiserror::Error;
use tokio::sync::mpsc;

use crate::config::{Endpoints, GROQ_MODEL, OLLAMA_MODEL, OPENAI_MODEL, OPENROUTER_MODEL};
use crate::models::ChatMessage;
use crate::secrets::{ACCOUNT_API_KEY, SecretStore};

#[derive(Debug, Error, Clone)]
pub enum LlmError {
    #[error("no provider could answer: {0}")]
    NoProvider(String),
    #[error("provider error: {0}")]
    Http(String),
    #[error("stream error: {0}")]
    Stream(String),
    #[error("unknown provider: {0}")]
    UnknownProvider(String),
}

impl LlmError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::NoProvider(_) => "no_provider",
            Self::Http(_) => "provider_http",
            Self::Stream(_) => "stream_interrupted",
            Self::UnknownProvider(_) => "unknown_provider",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LlmChunk {
    /// First successful provider, sent once before any deltas.
    Provider(String),
    Delta(String),
}

pub struct ChatStream {
    pub rx: mpsc::Receiver<Result<LlmChunk, LlmError>>,
}

#[derive(Debug, Clone)]
pub struct LlmRequest {
    /// Provider ids in fallback order, e.g. `["groq", "openrouter", "local"]`.
    pub order: Vec<String>,
    pub messages: Vec<ChatMessage>,
}

#[async_trait]
pub trait Llm: Send + Sync {
    async fn open_chat(&self, request: LlmRequest) -> Result<ChatStream, LlmError>;
    /// Test a key (or the local endpoint when `key` is empty and provider is `local`).
    async fn test_key(&self, provider: &str, key: &str) -> Result<String, LlmError>;
    /// Providers to try for a new chat, chosen from the saved key with local fallback.
    fn chat_order(&self) -> Vec<String>;
}

/// Internal provider id derived from the pasted key format. Only backend routing
/// uses this; the interface always speaks about a single "API key".
pub fn detect_provider(key: &str) -> Option<&'static str> {
    let key = key.trim();
    if key.starts_with("gsk_") {
        Some("groq")
    } else if key.starts_with("sk-or-") {
        Some("openrouter")
    } else if key.starts_with("sk-ant-") {
        // Anthropic keys look similar to OpenAI keys but use a different API.
        None
    } else if key.starts_with("sk-") {
        Some("openai")
    } else {
        None
    }
}

pub fn provider_label(provider: &str) -> &'static str {
    match provider {
        "groq" => "Groq",
        "openrouter" => "OpenRouter",
        "openai" => "OpenAI",
        "local" => "Local model",
        _ => "Service",
    }
}

#[derive(Clone)]
pub struct LlmClient {
    http: Client,
    secrets: Arc<dyn SecretStore>,
    endpoints: Endpoints,
}

enum AttemptError {
    /// Nothing was sent to the UI yet — the next provider may be tried.
    BeforeStart(String),
    /// A provider was announced or sent deltas; do not switch providers mid-answer.
    AfterStart,
}

impl LlmClient {
    pub fn new(http: Client, secrets: Arc<dyn SecretStore>, endpoints: Endpoints) -> Self {
        Self {
            http,
            secrets,
            endpoints,
        }
    }

    fn base_and_model(&self, provider: &str) -> Option<(String, &'static str)> {
        match provider {
            "groq" => Some((self.endpoints.groq_base_url.clone(), GROQ_MODEL)),
            "openrouter" => Some((self.endpoints.openrouter_base_url.clone(), OPENROUTER_MODEL)),
            "openai" => Some((self.endpoints.openai_base_url.clone(), OPENAI_MODEL)),
            "local" => Some((self.endpoints.ollama_base_url.clone(), OLLAMA_MODEL)),
            _ => None,
        }
    }

    /// Saved single key and the provider it belongs to (if the format is known).
    fn saved_key(&self) -> Option<(&'static str, String)> {
        let key = self
            .secrets
            .get_keys(ACCOUNT_API_KEY)
            .ok()?
            .into_iter()
            .next()?;
        detect_provider(&key).map(|provider| (provider, key))
    }

    fn env_keys_for(&self, provider: &str) -> Vec<String> {
        let env_name = match provider {
            "groq" => "GROQ_API_KEY",
            "openrouter" => "OPENROUTER_API_KEY",
            "openai" => "OPENAI_API_KEY",
            _ => return Vec::new(),
        };
        let Ok(value) = std::env::var(env_name) else {
            return Vec::new();
        };
        value
            .split(',')
            .map(|key| key.trim().to_string())
            .filter(|key| !key.is_empty())
            .collect()
    }

    fn keys_for(&self, provider: &str) -> Vec<String> {
        let mut keys = Vec::new();
        if let Some((saved_provider, key)) = self.saved_key()
            && saved_provider == provider
        {
            keys.push(key);
        }
        for key in self.env_keys_for(provider) {
            if !keys.contains(&key) {
                keys.push(key);
            }
        }
        keys
    }
}

#[async_trait]
impl Llm for LlmClient {
    async fn open_chat(&self, request: LlmRequest) -> Result<ChatStream, LlmError> {
        if request.order.is_empty() {
            return Err(LlmError::NoProvider("provider order is empty".to_string()));
        }
        let (tx, rx) = mpsc::channel::<Result<LlmChunk, LlmError>>(48);
        let client = self.clone();
        tokio::spawn(async move {
            let mut failures: Vec<String> = Vec::new();
            for provider in &request.order {
                match client.run_provider(provider, &request.messages, &tx).await {
                    Ok(()) => return,
                    Err(AttemptError::BeforeStart(message)) => {
                        tracing::warn!(provider = %provider, error = %message, "provider skipped");
                        failures.push(format!("{provider}: {message}"));
                    }
                    Err(AttemptError::AfterStart) => return,
                }
            }
            let details = if failures.is_empty() {
                "no providers were tried".to_string()
            } else {
                failures.join("; ")
            };
            let _ = tx.send(Err(LlmError::NoProvider(details))).await;
        });
        Ok(ChatStream { rx })
    }

    fn chat_order(&self) -> Vec<String> {
        if let Some((provider, _)) = self.saved_key() {
            return vec![provider.to_string(), "local".to_string()];
        }
        // Developer-friendly fallback when no key is saved in the vault but an
        // environment variable is set. The interface still shows "no key saved".
        for provider in ["groq", "openrouter", "openai"] {
            if !self.env_keys_for(provider).is_empty() {
                return vec![provider.to_string(), "local".to_string()];
            }
        }
        vec!["local".to_string()]
    }

    async fn test_key(&self, provider: &str, key: &str) -> Result<String, LlmError> {
        let Some((base, model)) = self.base_and_model(provider) else {
            return Err(LlmError::UnknownProvider(provider.to_string()));
        };
        if provider == "local" {
            let url = format!("{base}/models");
            let response = self
                .http
                .get(url)
                .timeout(Duration::from_secs(8))
                .send()
                .await
                .map_err(|e| {
                    LlmError::Http(format!("local model is not reachable: {}", short_error(&e)))
                })?;
            if response.status().is_success() {
                return Ok(format!("Local model is reachable. Model: {model}"));
            }
            return Err(LlmError::Http(format!(
                "local model answered HTTP {}",
                response.status().as_u16()
            )));
        }
        if key.trim().is_empty() {
            return Err(LlmError::Http("no key saved for this provider".to_string()));
        }
        let url = format!("{base}/chat/completions");
        let body = json!({
            "model": model,
            "messages": [{"role": "user", "content": "ping"}],
            "max_tokens": 1,
            "stream": false
        });
        let response = self
            .http
            .post(url)
            .bearer_auth(key)
            .json(&body)
            .timeout(Duration::from_secs(18))
            .send()
            .await
            .map_err(|e| {
                LlmError::Http(format!(
                    "could not reach {}: {}",
                    provider_label(provider),
                    short_error(&e)
                ))
            })?;
        if response.status().is_success() {
            Ok(format!("{} accepted the key.", provider_label(provider)))
        } else {
            let status = response.status().as_u16();
            let body = response.text().await.unwrap_or_default();
            Err(LlmError::Http(format!(
                "{} answered HTTP {status}: {}",
                provider_label(provider),
                sanitize_body(&body)
            )))
        }
    }
}

impl LlmClient {
    async fn run_provider(
        &self,
        provider: &str,
        messages: &[ChatMessage],
        tx: &mpsc::Sender<Result<LlmChunk, LlmError>>,
    ) -> Result<(), AttemptError> {
        let Some((base, model)) = self.base_and_model(provider) else {
            return Err(AttemptError::BeforeStart(format!(
                "unknown provider {provider}"
            )));
        };
        let keys: Vec<Option<String>> = if provider == "local" {
            vec![None]
        } else {
            let keys = self.keys_for(provider);
            if keys.is_empty() {
                return Err(AttemptError::BeforeStart("no API key saved".to_string()));
            }
            keys.into_iter().map(Some).collect()
        };

        let url = format!("{base}/chat/completions");
        let body = json!({
            "model": model,
            "messages": messages,
            "stream": true,
            "max_tokens": 280,
            "temperature": 0.5
        });

        let mut failures: Vec<String> = Vec::new();
        for key in keys {
            let mut request = self.http.post(&url).json(&body);
            if let Some(key) = key.as_deref() {
                request = request.bearer_auth(key);
                if provider == "openrouter" {
                    request = request
                        .header("HTTP-Referer", "http://localhost")
                        .header("X-Title", "Qwark");
                }
            }
            let response = match request.send().await {
                Ok(response) => response,
                Err(err) => {
                    failures.push(format!("connection failed: {}", short_error(&err)));
                    continue;
                }
            };
            if !response.status().is_success() {
                let status = response.status().as_u16();
                let body = response.text().await.unwrap_or_default();
                failures.push(format!("HTTP {status}: {}", sanitize_body(&body)));
                continue;
            }
            // This provider answered 2xx. If it fails before producing any content,
            // return a "before start" error so the outer loop can try the next one.
            let started = self.consume_stream(response, provider, tx).await;
            return match started {
                Ok(consumed) => {
                    if consumed {
                        Ok(())
                    } else {
                        // The stream closed cleanly without content: treat as a failed attempt.
                        Err(AttemptError::BeforeStart("empty response".to_string()))
                    }
                }
                Err(consume_error) => Err(consume_error),
            };
        }
        Err(AttemptError::BeforeStart(if failures.is_empty() {
            "request failed".to_string()
        } else {
            failures.join("; ")
        }))
    }

    /// Consume one provider stream. Returns `Ok(true)` when content started
    /// (provider announcement was sent), `Err(BeforeStart)` when the stream failed
    /// before sending anything usable, `Err(AfterStart)` after partial content.
    async fn consume_stream(
        &self,
        response: Response,
        provider: &str,
        tx: &mpsc::Sender<Result<LlmChunk, LlmError>>,
    ) -> Result<bool, AttemptError> {
        let mut events = response.bytes_stream().eventsource();
        let mut announced = false;
        while let Some(event) = events.next().await {
            let event = match event {
                Ok(event) => event,
                Err(err) => {
                    let message = format!("stream interrupted: {err}");
                    if announced {
                        let _ = tx.send(Err(LlmError::Stream(message))).await;
                        return Err(AttemptError::AfterStart);
                    }
                    return Err(AttemptError::BeforeStart(message));
                }
            };
            match parse_stream_data(&event.data) {
                StreamData::Done => break,
                StreamData::Ignore => continue,
                StreamData::Error(message) => {
                    if announced {
                        let _ = tx.send(Err(LlmError::Stream(message))).await;
                        return Err(AttemptError::AfterStart);
                    }
                    return Err(AttemptError::BeforeStart(message));
                }
                StreamData::Text(text) => {
                    if text.is_empty() {
                        continue;
                    }
                    if !announced {
                        if tx
                            .send(Ok(LlmChunk::Provider(provider.to_string())))
                            .await
                            .is_err()
                        {
                            return Err(AttemptError::AfterStart);
                        }
                        announced = true;
                    }
                    if tx.send(Ok(LlmChunk::Delta(text))).await.is_err() {
                        return Err(AttemptError::AfterStart);
                    }
                }
            }
        }
        Ok(announced)
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum StreamData {
    Text(String),
    Done,
    Ignore,
    Error(String),
}

/// Parse one SSE `data:` payload from an OpenAI-compatible stream.
pub fn parse_stream_data(data: &str) -> StreamData {
    let trimmed = data.trim();
    if trimmed.is_empty() {
        return StreamData::Ignore;
    }
    if trimmed == "[DONE]" {
        return StreamData::Done;
    }
    let Ok(value) = serde_json::from_str::<Value>(trimmed) else {
        return StreamData::Ignore;
    };
    if let Some(error) = value.get("error") {
        let message = error
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("provider returned an error event");
        return StreamData::Error(sanitize_body(message));
    }
    let Some(choice) = value.get("choices").and_then(|c| c.get(0)) else {
        return StreamData::Ignore;
    };
    let Some(delta) = choice.get("delta") else {
        return StreamData::Ignore;
    };
    if let Some(text) = delta.get("content").and_then(Value::as_str)
        && !text.is_empty()
    {
        return StreamData::Text(text.to_string());
    }
    StreamData::Ignore
}

fn sanitize_body(body: &str) -> String {
    let collapsed = body.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.is_empty() {
        return "empty error body".to_string();
    }
    let mut out = String::new();
    for ch in collapsed.chars().take(160) {
        out.push(ch);
    }
    if collapsed.chars().count() > 160 {
        out.push('…');
    }
    out
}

fn short_error(err: &reqwest::Error) -> String {
    if err.is_timeout() {
        "timed out".to_string()
    } else if err.is_connect() {
        "could not connect".to_string()
    } else {
        // Display never includes request headers (so no Authorization/key data).
        err.to_string()
    }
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
    fn detects_provider_from_key_format() {
        let groq = test_key(&["gsk", "_abc123"]);
        let openrouter = test_key(&["sk", "-or-v1-", "abc123"]);
        let openai_project = test_key(&["sk", "-proj-", "abc123"]);
        let openai_plain = test_key(&["sk", "-abc123"]);
        let anthropic = test_key(&["sk", "-ant-", "api03-abc"]);
        assert_eq!(detect_provider(&groq), Some("groq"));
        assert_eq!(detect_provider(&openrouter), Some("openrouter"));
        assert_eq!(detect_provider(&openai_project), Some("openai"));
        assert_eq!(detect_provider(&openai_plain), Some("openai"));
        assert_eq!(detect_provider(&anthropic), None);
        assert_eq!(detect_provider("just-some-text"), None);
        assert_eq!(detect_provider(""), None);
    }

    #[test]
    fn chat_order_follows_saved_key_with_local_fallback() {
        use crate::secrets::{ACCOUNT_API_KEY, MemorySecretStore};

        let store = Arc::new(MemorySecretStore::new());
        let endpoints = Endpoints {
            groq_base_url: "http://127.0.0.1:9/groq".into(),
            openrouter_base_url: "http://127.0.0.1:9/openrouter".into(),
            openai_base_url: "http://127.0.0.1:9/openai".into(),
            ollama_base_url: "http://127.0.0.1:9/local".into(),
            github_api_url: "http://127.0.0.1:9/github".into(),
            geocoding_base_url: "http://127.0.0.1:9/geo".into(),
            forecast_base_url: "http://127.0.0.1:9/forecast".into(),
        };
        let http = Client::builder().build().unwrap();
        let client = LlmClient::new(http, store.clone(), endpoints);

        assert_eq!(client.chat_order(), vec!["local".to_string()]);
        for (key, expected) in [
            (test_key(&["gsk", "_test_", "123456"]), "groq"),
            (test_key(&["sk", "-or-v1-", "test-123456"]), "openrouter"),
            (test_key(&["sk", "-proj-", "test-123456"]), "openai"),
        ] {
            store
                .set_keys(ACCOUNT_API_KEY, std::slice::from_ref(&key))
                .unwrap();
            assert_eq!(
                client.chat_order(),
                vec![expected.to_string(), "local".to_string()]
            );
            assert!(client.keys_for(expected).contains(&key));
            assert!(client.keys_for("local").is_empty());
        }
        // An unrecognised format does not break chat: it simply falls back to local.
        store
            .set_keys(
                ACCOUNT_API_KEY,
                &[test_key(&["sk", "-ant-", "unknown-format"])],
            )
            .unwrap();
        assert_eq!(client.chat_order(), vec!["local".to_string()]);
    }

    #[test]
    fn stream_data_shapes() {
        assert_eq!(parse_stream_data("[DONE]"), StreamData::Done);
        assert_eq!(parse_stream_data(""), StreamData::Ignore);
        assert_eq!(
            parse_stream_data(r#"{"choices":[{"delta":{"content":"Привет"}}]}"#),
            StreamData::Text("Привет".into())
        );
        assert_eq!(
            parse_stream_data(r#"{"choices":[{"delta":{"role":"assistant"}}]}"#),
            StreamData::Ignore
        );
        assert_eq!(
            parse_stream_data(r#"{"choices":[{"delta":{"content":""}}]}"#),
            StreamData::Ignore
        );
        assert!(matches!(
            parse_stream_data(r#"{"error":{"message":"rate limited"}}"#),
            StreamData::Error(_)
        ));
        assert_eq!(parse_stream_data("not json"), StreamData::Ignore);
    }

    #[test]
    fn error_body_is_bounded_and_flat() {
        let body = format!("line one\nline two {}", "x".repeat(400));
        let clean = sanitize_body(&body);
        assert!(clean.chars().count() <= 161);
        assert!(!clean.contains('\n'));
    }
}
