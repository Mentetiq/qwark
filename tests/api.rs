//! End-to-end API tests: real axum router, real SQLite (in-memory or temp file),
//! fake LLM/system/weather boundaries, and real HTTP clients against mock servers.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use axum::body::{Body, to_bytes};
use axum::extract::{Path as AxumPath, State as AxumState};
use axum::http::{HeaderMap, Method, Request, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::{Duration as ChronoDuration, SecondsFormat, Utc};
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio::sync::mpsc;
use tower::ServiceExt;

use qwark::assistant::llm::{ChatStream, Llm, LlmChunk, LlmClient, LlmError, LlmRequest};
use qwark::autostart::Autostart;
use qwark::command::PowerAction;
use qwark::config::{AppPaths, Endpoints};
use qwark::db::Database;
use qwark::github::GithubClient;
use qwark::models::{AutostartInfo, ScheduleKind};
use qwark::secrets::{MemorySecretStore, SecretStore};
use qwark::state::{AppDeps, AppState};
use qwark::system::SystemAdapter;
use qwark::tts::TtsEngine;
use qwark::weather::{Weather, WeatherError, WeatherReport};
use qwark::{scheduler, state::ServerEvent};

/// Assembles key-shaped test fixtures at runtime, so the repository never contains a
/// literal that looks like a real credential (and secret scanners stay quiet).
fn fixture_key(parts: &[&str]) -> String {
    parts.concat()
}

// ------------------------------------------------------------------ fake LLM

#[derive(Debug, Clone)]
enum FakeScript {
    Text {
        provider: String,
        chunks: Vec<String>,
    },
    Error(LlmError),
    PartialError {
        provider: String,
        chunks: Vec<String>,
        error: LlmError,
    },
    Empty,
}

#[derive(Clone)]
struct FakeLlm {
    script: Arc<Mutex<FakeScript>>,
    requests: Arc<Mutex<Vec<LlmRequest>>>,
}

impl FakeLlm {
    fn new() -> Self {
        Self {
            script: Arc::new(Mutex::new(FakeScript::Empty)),
            requests: Arc::new(Mutex::new(Vec::new())),
        }
    }

    fn set_text(&self, chunks: &[&str]) {
        *self.script.lock().unwrap() = FakeScript::Text {
            provider: "groq".to_string(),
            chunks: chunks.iter().map(|c| c.to_string()).collect(),
        };
    }

    fn set_error(&self, error: LlmError) {
        *self.script.lock().unwrap() = FakeScript::Error(error);
    }

    fn set_partial(&self, chunks: &[&str], error: LlmError) {
        *self.script.lock().unwrap() = FakeScript::PartialError {
            provider: "openrouter".to_string(),
            chunks: chunks.iter().map(|c| c.to_string()).collect(),
            error,
        };
    }

    fn set_empty(&self) {
        *self.script.lock().unwrap() = FakeScript::Empty;
    }

    fn requests(&self) -> Vec<LlmRequest> {
        self.requests.lock().unwrap().clone()
    }
}

#[async_trait]
impl Llm for FakeLlm {
    async fn open_chat(&self, request: LlmRequest) -> Result<ChatStream, LlmError> {
        self.requests.lock().unwrap().push(request);
        let script = self.script.lock().unwrap().clone();
        let (tx, rx) = mpsc::channel::<Result<LlmChunk, LlmError>>(32);
        tokio::spawn(async move {
            match script {
                FakeScript::Text { provider, chunks } => {
                    let _ = tx.send(Ok(LlmChunk::Provider(provider))).await;
                    for chunk in chunks {
                        let _ = tx.send(Ok(LlmChunk::Delta(chunk))).await;
                    }
                }
                FakeScript::Error(error) => {
                    let _ = tx.send(Err(error)).await;
                }
                FakeScript::PartialError {
                    provider,
                    chunks,
                    error,
                } => {
                    let _ = tx.send(Ok(LlmChunk::Provider(provider))).await;
                    for chunk in chunks {
                        let _ = tx.send(Ok(LlmChunk::Delta(chunk))).await;
                    }
                    let _ = tx.send(Err(error)).await;
                }
                FakeScript::Empty => {}
            }
        });
        Ok(ChatStream { rx })
    }

    async fn test_key(&self, provider: &str, key: &str) -> Result<String, LlmError> {
        if key.is_empty() {
            if provider == "local" {
                return Ok("local accepted.".to_string());
            }
            return Err(LlmError::Http("no key".to_string()));
        }
        if key.contains("bad") {
            return Err(LlmError::Http(format!(
                "{provider} answered HTTP 401: bad key"
            )));
        }
        Ok(format!("{provider} accepted the key."))
    }

    fn chat_order(&self) -> Vec<String> {
        vec![
            "groq".to_string(),
            "openrouter".to_string(),
            "local".to_string(),
        ]
    }
}

// ------------------------------------------------------------- fake autostart

#[derive(Clone, Default)]
struct FakeAutostart {
    enabled: Arc<Mutex<bool>>,
    unsupported: bool,
}

impl Autostart for FakeAutostart {
    fn status(&self) -> AutostartInfo {
        AutostartInfo {
            enabled: !self.unsupported && *self.enabled.lock().unwrap(),
            supported: !self.unsupported,
            path: (!self.unsupported).then(|| "C:\\Fake\\Qwark.exe".to_string()),
            error: self
                .unsupported
                .then(|| "Autostart is not supported here.".to_string()),
        }
    }

    fn set_enabled(&self, enabled: bool) -> Result<AutostartInfo, String> {
        if self.unsupported {
            return Err("Autostart is only wired up on Windows in this build.".to_string());
        }
        *self.enabled.lock().unwrap() = enabled;
        Ok(self.status())
    }
}

// --------------------------------------------------------------- fake system

#[derive(Default)]
struct FakeSystem {
    calls: Mutex<Vec<String>>,
    clipboard: Mutex<String>,
}

impl FakeSystem {
    fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
}

impl SystemAdapter for FakeSystem {
    fn open_url(&self, url: &str) -> Result<(), String> {
        self.calls.lock().unwrap().push(format!("open_url:{url}"));
        Ok(())
    }

    fn open_app(&self, app: qwark::command::AppAlias) -> Result<(), String> {
        self.calls.lock().unwrap().push(format!("open_app:{app:?}"));
        Ok(())
    }

    fn power(&self, action: PowerAction) -> Result<(), String> {
        self.calls.lock().unwrap().push(format!("power:{action:?}"));
        Ok(())
    }

    fn clipboard_get(&self) -> Result<String, String> {
        Ok(self.clipboard.lock().unwrap().clone())
    }

    fn clipboard_set(&self, text: &str) -> Result<(), String> {
        *self.clipboard.lock().unwrap() = text.to_string();
        Ok(())
    }
}

// --------------------------------------------------------------- fake weather

struct FakeWeather;

#[async_trait]
impl Weather for FakeWeather {
    async fn forecast(&self, city: &str, _lang: &str) -> Result<WeatherReport, WeatherError> {
        let lower = city.to_lowercase();
        if lower.contains("атлантид") || lower.contains("nowhere") {
            return Err(WeatherError::NotFound);
        }
        let place = if lower.starts_with("моск") {
            "Москва, Россия".to_string()
        } else {
            city.to_string()
        };
        Ok(WeatherReport {
            place,
            temperature: -7.2,
            feels_like: -11.4,
            wind_kmh: 4.1,
            humidity: 83.0,
            high: -5.0,
            low: -9.2,
            code: 3,
        })
    }
}

// ----------------------------------------------------------------- test app

fn test_endpoints() -> Endpoints {
    Endpoints {
        groq_base_url: "http://127.0.0.1:9/groq".into(),
        openrouter_base_url: "http://127.0.0.1:9/openrouter".into(),
        openai_base_url: "http://127.0.0.1:9/openai".into(),
        ollama_base_url: "http://127.0.0.1:9/local".into(),
        github_api_url: "http://127.0.0.1:9/github".into(),
        geocoding_base_url: "http://127.0.0.1:9/geo".into(),
        forecast_base_url: "http://127.0.0.1:9/forecast".into(),
    }
}

struct TestApp {
    router: Router,
    state: AppState,
    llm: FakeLlm,
    system: Arc<FakeSystem>,
}

struct TestAppBuilder {
    db_path: Option<PathBuf>,
    endpoints: Option<Endpoints>,
    real_llm: bool,
    real_tts: bool,
    autostart: FakeAutostart,
}

impl TestApp {
    fn builder() -> TestAppBuilder {
        TestAppBuilder {
            db_path: None,
            endpoints: None,
            real_llm: false,
            real_tts: false,
            autostart: FakeAutostart::default(),
        }
    }
}

impl TestAppBuilder {
    fn db_path(mut self, path: PathBuf) -> Self {
        self.db_path = Some(path);
        self
    }

    fn endpoints(mut self, endpoints: Endpoints) -> Self {
        self.endpoints = Some(endpoints);
        self
    }

    fn real_llm(mut self) -> Self {
        self.real_llm = true;
        self
    }

    fn real_tts(mut self) -> Self {
        self.real_tts = true;
        self
    }

    fn autostart_unsupported(mut self) -> Self {
        self.autostart = FakeAutostart {
            unsupported: true,
            ..FakeAutostart::default()
        };
        self
    }

    fn build(self) -> TestApp {
        let memory = Arc::new(MemorySecretStore::new());
        let secrets: Arc<dyn SecretStore> = memory;
        let endpoints = self.endpoints.unwrap_or_else(test_endpoints);
        let http = qwark::state::build_http_client().unwrap();
        let fake = FakeLlm::new();
        let llm: Arc<dyn Llm> = if self.real_llm {
            Arc::new(LlmClient::new(
                http.clone(),
                secrets.clone(),
                endpoints.clone(),
            ))
        } else {
            Arc::new(fake.clone())
        };
        let system = Arc::new(FakeSystem::default());
        let github = Arc::new(GithubClient::new(
            http.clone(),
            endpoints.github_api_url.clone(),
            secrets.clone(),
        ));
        let db = match &self.db_path {
            Some(path) => Database::open(path).unwrap(),
            None => Database::open_in_memory().unwrap(),
        };
        let state = AppState::from_deps(AppDeps {
            db,
            secrets,
            llm,
            system: system.clone(),
            weather: Arc::new(FakeWeather),
            github,
            autostart: Arc::new(self.autostart.clone()),
            tts: Arc::new(if self.real_tts {
                TtsEngine::discover()
            } else {
                TtsEngine::disabled()
            }),
            paths: AppPaths {
                data_dir: PathBuf::from("test-data"),
                db_path: self
                    .db_path
                    .clone()
                    .unwrap_or_else(|| PathBuf::from(":memory:")),
            },
            endpoints,
            http,
        });
        let router = qwark::router(state.clone());
        TestApp {
            router,
            state,
            llm: fake,
            system,
        }
    }
}

// ------------------------------------------------------------------- helpers

async fn call(
    app: &TestApp,
    method: Method,
    uri: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut builder = Request::builder().method(method).uri(uri);
    let body = match body {
        Some(value) => {
            builder = builder.header(header::CONTENT_TYPE, "application/json");
            Body::from(value.to_string())
        }
        None => Body::empty(),
    };
    let response = app
        .router
        .clone()
        .oneshot(builder.body(body).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 4 * 1024 * 1024)
        .await
        .unwrap();
    let value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, value)
}

async fn call_text(app: &TestApp, uri: &str) -> (StatusCode, HeaderMap, String) {
    let response = app
        .router
        .clone()
        .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = to_bytes(response.into_body(), 4 * 1024 * 1024)
        .await
        .unwrap();
    (
        status,
        headers,
        String::from_utf8_lossy(&bytes).into_owned(),
    )
}

async fn raw_chat(app: &TestApp, body: Value) -> (StatusCode, String) {
    let response = app
        .router
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/chat")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 4 * 1024 * 1024)
        .await
        .unwrap();
    (status, String::from_utf8_lossy(&bytes).into_owned())
}

fn parse_sse(raw: &str) -> Vec<(String, Value)> {
    let mut events = Vec::new();
    let mut name = String::new();
    let mut data: Vec<String> = Vec::new();
    let flush = |name: &mut String, data: &mut Vec<String>, events: &mut Vec<(String, Value)>| {
        if !name.is_empty() || !data.is_empty() {
            let joined = data.join("\n");
            let value = serde_json::from_str(&joined).unwrap_or(Value::Null);
            events.push((std::mem::take(name), value));
            data.clear();
        }
    };
    for line in raw.lines() {
        if line.is_empty() {
            flush(&mut name, &mut data, &mut events);
        } else if let Some(rest) = line.strip_prefix("event:") {
            name = rest.trim().to_string();
        } else if let Some(rest) = line.strip_prefix("data:") {
            data.push(rest.trim_start().to_string());
        }
    }
    flush(&mut name, &mut data, &mut events);
    events
}

async fn chat_full(
    app: &TestApp,
    conversation_id: Option<&str>,
    text: &str,
) -> (Vec<(String, Value)>, Value) {
    let (status, raw) = raw_chat(
        app,
        json!({ "conversation_id": conversation_id, "text": text }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "chat failed: {raw}");
    let events = parse_sse(&raw);
    let completed = events
        .iter()
        .find(|(name, _)| name == "completed")
        .map(|(_, value)| value.clone())
        .unwrap_or_else(|| panic!("no completed event in stream: {raw}"));
    (events, completed)
}

async fn chat(app: &TestApp, text: &str) -> (Vec<(String, Value)>, Value) {
    chat_full(app, None, text).await
}

fn content(completed: &Value) -> &str {
    completed["message"]["content"]
        .as_str()
        .unwrap_or_else(|| panic!("no content: {completed}"))
}

fn meta(completed: &Value) -> &Value {
    &completed["message"]["meta"]
}

fn conv_id(completed: &Value) -> String {
    completed["message"]["conversation_id"]
        .as_str()
        .unwrap_or_else(|| panic!("no conversation id: {completed}"))
        .to_string()
}

async fn messages_of(app: &TestApp, conversation: &str) -> Vec<(String, String)> {
    let (status, listing) = call(
        app,
        Method::GET,
        &format!("/api/conversations/{conversation}/messages"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{listing}");
    listing["messages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| {
            (
                m["role"].as_str().unwrap().to_string(),
                m["content"].as_str().unwrap().to_string(),
            )
        })
        .collect()
}

/// Non-system messages of the n-th request the fake LLM received.
fn history_of(app: &TestApp, index: usize) -> Vec<String> {
    app.llm.requests()[index]
        .messages
        .iter()
        .filter(|m| m.role != "system")
        .map(|m| m.content.clone())
        .collect()
}

async fn onboard(app: &TestApp, language: &str) -> Value {
    let (status, body) = call(
        app,
        Method::POST,
        "/api/onboarding",
        Some(json!({
            "mode": "keys",
            "language": language,
            "user_name": "",
            "address": "neutral",
            "address_custom": ""
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "onboarding failed: {body}");
    body
}

// -------------------------------------------------------------- mock servers

async fn mock_github_user() -> Json<Value> {
    Json(json!({ "login": "octo" }))
}

async fn mock_github_repos() -> Json<Value> {
    Json(json!([{
        "full_name": "octo/hello",
        "description": "Demo repo",
        "stargazers_count": 7,
        "html_url": "https://github.com/octo/hello"
    }]))
}

async fn mock_github_create_issue(
    AxumPath((owner, repo)): AxumPath<(String, String)>,
    AxumState(created): AxumState<Arc<Mutex<Vec<Value>>>>,
    Json(body): Json<Value>,
) -> impl IntoResponse {
    created.lock().unwrap().push(json!({
        "owner": owner,
        "repo": repo,
        "title": body["title"],
    }));
    (
        StatusCode::CREATED,
        Json(json!({
            "number": 1,
            "title": body["title"],
            "html_url": format!("https://github.com/{owner}/{repo}/issues/1"),
        })),
    )
}

async fn spawn_mock_github() -> (String, Arc<Mutex<Vec<Value>>>) {
    let created = Arc::new(Mutex::new(Vec::new()));
    let app = Router::new()
        .route("/user", get(mock_github_user))
        .route("/user/repos", get(mock_github_repos))
        .route(
            "/repos/{owner}/{repo}/issues",
            post(mock_github_create_issue),
        )
        .with_state(created.clone());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    (format!("http://{addr}"), created)
}

#[derive(Clone, Default)]
struct MockLlmState {
    calls: Arc<Mutex<Vec<(String, Value)>>>,
}

async fn mock_groq_chat(
    AxumState(state): AxumState<MockLlmState>,
    Json(body): Json<Value>,
) -> Response {
    state.calls.lock().unwrap().push(("groq".to_string(), body));
    (
        StatusCode::SERVICE_UNAVAILABLE,
        Json(json!({ "error": { "message": "overloaded" } })),
    )
        .into_response()
}

async fn mock_local_chat(
    AxumState(state): AxumState<MockLlmState>,
    Json(body): Json<Value>,
) -> Response {
    state
        .calls
        .lock()
        .unwrap()
        .push(("local".to_string(), body));
    let sse = "data: {\"choices\":[{\"delta\":{\"role\":\"assistant\"}}]}\n\n\
               data: {\"choices\":[{\"delta\":{\"content\":\"Локальный \"}}]}\n\n\
               data: {\"choices\":[{\"delta\":{\"content\":\"ответ\"}}]}\n\n\
               data: [DONE]\n\n";
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "text/event-stream")
        .body(Body::from(sse))
        .unwrap()
}

async fn mock_local_models() -> Json<Value> {
    Json(json!({ "data": [{ "id": "local-model" }] }))
}

async fn spawn_mock_llm() -> (String, Arc<Mutex<Vec<(String, Value)>>>) {
    let log = Arc::new(Mutex::new(Vec::new()));
    let state = MockLlmState { calls: log.clone() };
    let app = Router::new()
        .route("/groq/chat/completions", post(mock_groq_chat))
        .route("/local/chat/completions", post(mock_local_chat))
        .route("/local/models", get(mock_local_models))
        .with_state(state);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    (format!("http://{addr}"), log)
}

// -------------------------------------------------------------------- tests

#[tokio::test]
async fn health_bootstrap_and_first_run_defaults() {
    let app = TestApp::builder().build();
    let (status, health) = call(&app, Method::GET, "/api/health", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(health["status"], "ok");

    let (status, boot) = call(&app, Method::GET, "/api/bootstrap", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(boot["onboarding_done"], false);
    assert_eq!(boot["settings"]["ui.theme"], "system");
    // English is the default interface and voice language; volume starts silent.
    assert_eq!(boot["settings"]["ui.interface_language"], "en");
    assert_eq!(boot["settings"]["speech.voice_language"], "en");
    assert_eq!(boot["settings"]["speech.voice"], "en-ryan");
    assert_eq!(boot["settings"]["speech.volume"], 0);
    assert!(boot["settings"].get("llm.primary").is_none());
    assert!(boot["providers"].is_null());
    assert_eq!(boot["voices"].as_array().unwrap().len(), 20);
    let languages: std::collections::BTreeSet<&str> = boot["voices"]
        .as_array()
        .unwrap()
        .iter()
        .map(|voice| voice["language"].as_str().unwrap())
        .collect();
    assert_eq!(languages.len(), 16);
    assert!(
        boot["voices"]
            .as_array()
            .unwrap()
            .iter()
            .all(|voice| voice["kind"] == "piper")
    );
    assert!(boot["conversations"].as_array().unwrap().is_empty());
    assert!(boot["memories"].as_array().unwrap().is_empty());
    assert!(boot["schedules"].as_array().unwrap().is_empty());
    assert_eq!(boot["info"]["secret_backend"], "In-memory (test mode)");
    assert_eq!(boot["info"]["tts_available"], false);
}

#[tokio::test]
async fn onboarding_validates_completes_and_resets() {
    let app = TestApp::builder().build();
    let (status, _) = call(
        &app,
        Method::POST,
        "/api/onboarding",
        Some(json!({ "mode": "local", "language": "ru", "user_name": "Иван", "address": "custom", "address_custom": "  " })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    let (status, boot) = call(
        &app,
        Method::POST,
        "/api/onboarding",
        Some(json!({ "mode": "local", "language": "es", "user_name": "  Ana ", "address": "name", "address_custom": "ignored" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{boot}");
    assert_eq!(boot["onboarding_done"], true);
    assert_eq!(boot["settings"]["ui.interface_language"], "es");
    assert_eq!(boot["settings"]["speech.voice"], "es-dave");
    assert_eq!(boot["settings"]["speech.voice_language"], "es");
    assert_eq!(boot["settings"]["speech.comm_language"], "auto");
    assert_eq!(boot["settings"]["persona.user_name"], "Ana");
    assert_eq!(boot["settings"]["persona.address_custom"], "");
    assert_eq!(boot["settings"]["onboarding.mode"], "local");

    // Persisted across a fresh bootstrap request.
    let (_, again) = call(&app, Method::GET, "/api/bootstrap", None).await;
    assert_eq!(again["onboarding_done"], true);
    assert_eq!(again["settings"]["ui.interface_language"], "es");

    let (status, _) = call(&app, Method::POST, "/api/onboarding/reset", Some(json!({}))).await;
    assert_eq!(status, StatusCode::OK);
    let (_, boot) = call(&app, Method::GET, "/api/bootstrap", None).await;
    assert_eq!(boot["onboarding_done"], false);
}

#[tokio::test]
async fn local_chat_streams_events_and_persists_history() {
    let app = TestApp::builder().build();
    onboard(&app, "ru").await;

    let (events, done) = chat(&app, "Кварк, который час?").await;
    let names: Vec<&str> = events.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, vec!["conversation", "user", "completed"]);
    assert_eq!(done["message"]["role"], "assistant");
    assert_eq!(meta(&done)["kind"], "command");
    assert!(content(&done).starts_with("Сейчас "), "{}", content(&done));
    assert!(content(&done).contains(':'));
    let conversation_id = conv_id(&done);
    assert_eq!(done["conversation"]["title"], "Кварк, который час?");
    assert_eq!(
        app.llm.requests().len(),
        0,
        "local command must not touch the LLM"
    );

    let (status, list) = call(&app, Method::GET, "/api/conversations", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(list["conversations"].as_array().unwrap().len(), 1);
    assert_eq!(list["conversations"][0]["id"], conversation_id);

    let (status, messages) = call(
        &app,
        Method::GET,
        &format!("/api/conversations/{conversation_id}/messages"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let rows = messages["messages"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["role"], "user");
    assert_eq!(rows[0]["content"], "Кварк, который час?");
    assert_eq!(rows[1]["role"], "assistant");

    // Continue the same conversation.
    let (_, done2) = chat_full(&app, Some(&conversation_id), "А какое сегодня число?").await;
    assert_eq!(conv_id(&done2), conversation_id);
    assert!(content(&done2).contains("Сегодня"), "{}", content(&done2));
    let (_, list) = call(&app, Method::GET, "/api/conversations", None).await;
    assert_eq!(list["conversations"].as_array().unwrap().len(), 1);

    let (status, body) = call(
        &app,
        Method::DELETE,
        &format!("/api/conversations/{conversation_id}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, _) = call(
        &app,
        Method::GET,
        &format!("/api/conversations/{conversation_id}/messages"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = call(
        &app,
        Method::DELETE,
        &format!("/api/conversations/{conversation_id}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn chat_rejects_empty_and_oversized_messages() {
    let app = TestApp::builder().build();
    let (status, raw) = raw_chat(&app, json!({ "text": "   " })).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{raw}");
    let (status, raw) = raw_chat(&app, json!({ "text": "x".repeat(4001) })).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{raw}");
}

#[tokio::test]
async fn calculator_timers_alarms_reminders_and_schedule_api() {
    let app = TestApp::builder().build();
    onboard(&app, "ru").await;

    let (_, done) = chat(&app, "Посчитай (12 + 8) * 3").await;
    assert!(content(&done).contains("60"), "{}", content(&done));
    assert_eq!(meta(&done)["kind"], "command");

    let (_, done) = chat(&app, "Поставь таймер на 5 минут").await;
    assert_eq!(meta(&done)["intent"], "timer");
    assert!(content(&done).contains("5 мин"), "{}", content(&done));

    let (_, done) = chat(&app, "Напомни через 10 минут выключить духовку").await;
    assert_eq!(meta(&done)["intent"], "reminder");
    assert!(
        content(&done).contains("выключить духовку"),
        "{}",
        content(&done)
    );

    let (_, done) = chat(&app, "Поставь будильник на 6 утра каждый день").await;
    assert_eq!(meta(&done)["intent"], "alarm");
    assert!(content(&done).contains("06:00"), "{}", content(&done));
    assert!(content(&done).contains("каждый день"), "{}", content(&done));

    let (status, schedules) = call(&app, Method::GET, "/api/schedules", None).await;
    assert_eq!(status, StatusCode::OK);
    let rows = schedules["schedules"].as_array().unwrap();
    assert_eq!(rows.len(), 3);
    let timer = rows.iter().find(|s| s["kind"] == "timer").unwrap();
    assert_eq!(timer["label"], "5 мин");
    assert_eq!(timer["recurrence"], "once");
    let due = chrono::DateTime::parse_from_rfc3339(timer["due_at"].as_str().unwrap()).unwrap();
    assert!(due.with_timezone(&Utc) > Utc::now());
    let reminder = rows.iter().find(|s| s["kind"] == "reminder").unwrap();
    assert_eq!(reminder["label"], "выключить духовку");
    let alarm = rows.iter().find(|s| s["kind"] == "alarm").unwrap();
    assert_eq!(alarm["label"], "06:00");
    assert_eq!(alarm["recurrence"], "daily");

    let (_, done) = chat(&app, "Какие таймеры?").await;
    assert!(
        content(&done).contains("Таймер на 5 мин"),
        "{}",
        content(&done)
    );
    assert!(!content(&done).contains("Будильник"), "{}", content(&done));

    let (_, done) = chat(&app, "Отмени таймер").await;
    assert!(content(&done).contains("Отменил"), "{}", content(&done));

    let (_, schedules) = call(&app, Method::GET, "/api/schedules", None).await;
    let rows = schedules["schedules"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().all(|s| s["kind"] != "timer"));

    let reminder_id = rows.iter().find(|s| s["kind"] == "reminder").unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let (status, _) = call(
        &app,
        Method::DELETE,
        &format!("/api/schedules/{reminder_id}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = call(
        &app,
        Method::DELETE,
        &format!("/api/schedules/{reminder_id}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (_, done) = chat(&app, "Отмени всё").await;
    assert!(content(&done).contains("Отменил"), "{}", content(&done));
    let (_, schedules) = call(&app, Method::GET, "/api/schedules", None).await;
    assert!(schedules["schedules"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn memories_routes_feedback_and_prompt_injection() {
    let app = TestApp::builder().build();
    onboard(&app, "ru").await;

    let (_, done) = chat(&app, "Запомни, что меня зовут Иван").await;
    assert_eq!(meta(&done)["intent"], "remember");
    assert!(
        content(&done).contains("меня зовут Иван"),
        "{}",
        content(&done)
    );

    let (_, done) = chat(&app, "Запомни: меня зовут Иван").await;
    assert!(content(&done).contains("уже помню"), "{}", content(&done));

    let (status, created) = call(
        &app,
        Method::POST,
        "/api/memories",
        Some(json!({ "content": "  любит зелёный чай  " })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    assert_eq!(created["memory"]["content"], "любит зелёный чай");
    let (status, _) = call(
        &app,
        Method::POST,
        "/api/memories",
        Some(json!({ "content": "любит зелёный чай" })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, _) = call(
        &app,
        Method::POST,
        "/api/memories",
        Some(json!({ "content": "   " })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    app.llm.set_text(&["Привет, ", "Иван!"]);
    let (events, done) = chat(&app, "Расскажи что-нибудь интересное").await;
    let names: Vec<&str> = events.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(
        names,
        vec!["conversation", "user", "delta", "delta", "completed"]
    );
    assert_eq!(content(&done), "Привет, Иван!");
    assert_eq!(meta(&done)["kind"], "chat");
    assert_eq!(meta(&done)["provider"], "groq");

    let requests = app.llm.requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].order, vec!["groq", "openrouter", "local"]);
    assert_eq!(requests[0].messages[0].role, "system");
    let system_prompt = &requests[0].messages[0].content;
    assert!(
        system_prompt.contains("меня зовут Иван"),
        "prompt: {system_prompt}"
    );
    assert!(
        system_prompt.contains("любит зелёный чай"),
        "prompt: {system_prompt}"
    );
    assert_eq!(
        requests[0].messages.last().unwrap().content,
        "Расскажи что-нибудь интересное"
    );

    let (_, done) = chat(&app, "Что ты помнишь?").await;
    assert!(content(&done).contains("меня зовут Иван"));
    assert!(content(&done).contains("любит зелёный чай"));

    let (_, memories) = call(&app, Method::GET, "/api/memories", None).await;
    let rows = memories["memories"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    let tea_id = rows
        .iter()
        .find(|m| m["content"] == "любит зелёный чай")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let (status, _) = call(
        &app,
        Method::DELETE,
        &format!("/api/memories/{tea_id}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (_, done) = chat(&app, "Забудь, что меня зовут Иван").await;
    assert!(content(&done).contains("Забыл"), "{}", content(&done));
    let (_, done) = chat(&app, "Что ты помнишь?").await;
    assert!(
        content(&done).contains("Пока ничего не запомнил"),
        "{}",
        content(&done)
    );
}

#[tokio::test]
async fn editing_a_user_message_replaces_that_branch_of_the_conversation() {
    let app = TestApp::builder().build();
    onboard(&app, "en").await;

    app.llm.set_text(&["First ", "reply."]);
    let (events, first) = chat(&app, "First question").await;
    let conversation = conv_id(&first);
    let first_user_id = events
        .iter()
        .find(|(name, _)| name == "user")
        .map(|(_, value)| value["message"]["id"].as_str().unwrap().to_string())
        .unwrap();

    app.llm.set_text(&["Second reply."]);
    let (second_events, second) = chat_full(&app, Some(&conversation), "Second question").await;
    assert_eq!(conv_id(&second), conversation);
    let second_user_id = second_events
        .iter()
        .find(|(name, _)| name == "user")
        .map(|(_, value)| value["message"]["id"].as_str().unwrap().to_string())
        .unwrap();
    // Edit the second user message: it and its reply are replaced, the first turn stays.
    app.llm.set_text(&["Edited ", "answer."]);
    let (status, raw) = raw_chat(
        &app,
        json!({
            "conversation_id": conversation,
            "text": "Edited second question",
            "edit_message_id": second_user_id,
        }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{raw}");
    let events = parse_sse(&raw);
    let names: Vec<&str> = events.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(
        names,
        vec!["conversation", "user", "delta", "delta", "completed"]
    );
    let edited_user = &events.iter().find(|(name, _)| name == "user").unwrap().1["message"];
    assert_eq!(edited_user["content"], "Edited second question");
    assert_ne!(edited_user["id"], second_user_id.as_str());
    let completed = events
        .iter()
        .find(|(name, _)| name == "completed")
        .unwrap()
        .1
        .clone();
    assert_eq!(content(&completed), "Edited answer.");
    assert_eq!(conv_id(&completed), conversation);
    assert_eq!(
        messages_of(&app, &conversation).await,
        vec![
            ("user".to_string(), "First question".to_string()),
            ("assistant".to_string(), "First reply.".to_string()),
            ("user".to_string(), "Edited second question".to_string()),
            ("assistant".to_string(), "Edited answer.".to_string()),
        ]
    );
    // The model saw the kept first turn plus the edited message, not the old second turn.
    assert_eq!(app.llm.requests().len(), 3);
    assert_eq!(
        history_of(&app, 2),
        vec!["First question", "First reply.", "Edited second question"]
    );

    // Edit the first user message: everything after it goes away too.
    app.llm.set_text(&["Fresh start."]);
    let (status, raw) = raw_chat(
        &app,
        json!({
            "conversation_id": conversation,
            "text": "Edited first question",
            "edit_message_id": first_user_id,
        }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{raw}");
    assert_eq!(app.llm.requests().len(), 4);
    assert_eq!(history_of(&app, 3), vec!["Edited first question"]);
    assert_eq!(
        messages_of(&app, &conversation).await,
        vec![
            ("user".to_string(), "Edited first question".to_string()),
            ("assistant".to_string(), "Fresh start.".to_string()),
        ]
    );

    // A stale edit id (already replaced above) deletes nothing and simply appends,
    // so history is never lost by accident.
    app.llm.set_text(&["Appended."]);
    let (status, raw) = raw_chat(
        &app,
        json!({
            "conversation_id": conversation,
            "text": "Stale edit",
            "edit_message_id": first_user_id,
        }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{raw}");
    let rows = messages_of(&app, &conversation).await;
    assert_eq!(rows.len(), 4);
    assert_eq!(rows[3], ("assistant".to_string(), "Appended.".to_string()));

    // Omitting edit_message_id keeps the normal append behaviour.
    app.llm.set_text(&["Plain."]);
    chat_full(&app, Some(&conversation), "Plain question").await;
    assert_eq!(messages_of(&app, &conversation).await.len(), 6);
}

#[tokio::test]
async fn llm_errors_are_persisted_as_friendly_error_messages() {
    let app = TestApp::builder().build();
    onboard(&app, "ru").await;

    app.llm
        .set_error(LlmError::NoProvider("groq: no API key saved".into()));
    let (_, done) = chat(&app, "Расскажи о космосе").await;
    assert_eq!(meta(&done)["error"], true);
    assert_eq!(meta(&done)["error_code"], "no_provider");
    assert!(
        content(&done).contains("Не получилось получить ответ"),
        "{}",
        content(&done)
    );
    assert!(
        !content(&done).contains("gsk_"),
        "no keys may leak into errors"
    );

    app.llm.set_partial(
        &["Начало ответа"],
        LlmError::Stream("connection reset".into()),
    );
    let (_, done) = chat(&app, "Ещё один вопрос").await;
    assert_eq!(content(&done), "Начало ответа");
    assert_eq!(meta(&done)["error"], true);
    assert_eq!(meta(&done)["interrupted"], true);
    assert_eq!(meta(&done)["provider"], "openrouter");

    app.llm.set_empty();
    let (_, done) = chat(&app, "И ещё один").await;
    assert_eq!(meta(&done)["error"], true);
    assert_eq!(meta(&done)["error_code"], "no_provider");

    let (_, all) = call(&app, Method::GET, "/api/conversations", None).await;
    assert_eq!(all["conversations"].as_array().unwrap().len(), 3);
}

#[tokio::test]
async fn settings_patch_validates_persists_and_links_voice_language() {
    let app = TestApp::builder().build();
    onboard(&app, "ru").await;

    let (status, body) = call(
        &app,
        Method::PATCH,
        "/api/settings",
        Some(json!({ "key": "ui.theme", "value": "dark" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["value"], "dark");
    assert_eq!(body["settings"]["ui.theme"], "dark");

    let (status, body) = call(
        &app,
        Method::PATCH,
        "/api/settings",
        Some(json!({ "key": "speech.voice_language", "value": "ja" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["settings"]["speech.voice_language"], "ja");
    assert_eq!(body["settings"]["speech.voice"], "ja-captain");

    let (status, body) = call(
        &app,
        Method::PATCH,
        "/api/settings",
        Some(json!({ "key": "speech.voice", "value": "en-amy" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["settings"]["speech.voice_language"], "en");
    assert_eq!(body["settings"]["speech.voice"], "en-amy");

    // New languages from the 16-language set are accepted for UI and voice.
    for (key, value) in [
        ("ui.interface_language", "tr"),
        ("speech.voice_language", "uk"),
        ("speech.voice_language", "vi"),
        ("speech.voice_language", "id"),
    ] {
        let (status, body) = call(
            &app,
            Method::PATCH,
            "/api/settings",
            Some(json!({ "key": key, "value": value })),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{key}={value}: {body}");
    }
    let (_, body) = call(
        &app,
        Method::PATCH,
        "/api/settings",
        Some(json!({ "key": "speech.voice_language", "value": "en" })),
    )
    .await;
    assert_eq!(body["settings"]["speech.voice"], "en-ryan");

    let (status, body) = call(
        &app,
        Method::PATCH,
        "/api/settings",
        Some(json!({ "key": "speech.voice", "value": "en-wren" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");

    for (key, value) in [
        ("speech.volume", json!(500)),
        ("ui.collapse_timer", json!(17)),
        ("ui.interface_language", json!("xx")),
        ("persona.address", json!("boss")),
        ("onboarding.done", json!(true)),
        ("device.id", json!("hacked")),
        ("nope", json!(1)),
        ("speech.volume", json!("50")),
        ("integrations.github_default_repo", json!("not a repo")),
    ] {
        let (status, body) = call(
            &app,
            Method::PATCH,
            "/api/settings",
            Some(json!({ "key": key, "value": value })),
        )
        .await;
        assert_eq!(
            status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{key} should fail: {body}"
        );
    }

    let (status, body) = call(
        &app,
        Method::PATCH,
        "/api/settings",
        Some(json!({ "key": "ui.collapse_timer", "value": 30 })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, body) = call(
        &app,
        Method::PATCH,
        "/api/settings",
        Some(json!({ "key": "ui.interface_language", "value": "de" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");

    let (_, boot) = call(&app, Method::GET, "/api/bootstrap", None).await;
    assert_eq!(boot["settings"]["ui.theme"], "dark");
    assert_eq!(boot["settings"]["speech.voice"], "en-ryan");
    assert_eq!(boot["settings"]["ui.interface_language"], "de");
    assert_eq!(boot["settings"]["ui.collapse_timer"], 30);
}

async fn post_raw(app: &TestApp, uri: &str, body: Value) -> (StatusCode, HeaderMap, Vec<u8>) {
    let response = app
        .router
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(uri)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = to_bytes(response.into_body(), 16 * 1024 * 1024)
        .await
        .unwrap();
    (status, headers, bytes.to_vec())
}

#[tokio::test]
async fn tts_reports_empty_text_and_missing_runtime_cleanly() {
    let app = TestApp::builder().build();
    let (status, _, bytes) = post_raw(&app, "/api/tts", json!({ "text": "   " })).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let value: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(value["code"], "tts_empty");

    let (status, _, bytes) = post_raw(
        &app,
        "/api/tts",
        json!({ "text": "Hello", "voice": "en-ryan" }),
    )
    .await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    let value: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(value["code"], "tts_unavailable");
    assert!(!value.to_string().contains("piper_worker"));
}

#[tokio::test]
async fn tts_endpoint_synthesizes_real_wav_with_the_local_piper_runtime() {
    let app = TestApp::builder().real_tts().build();
    if !app.state.tts.available() {
        eprintln!("skipping real TTS check: Piper runtime/.venv not found here");
        return;
    }
    let (status, boot) = call(&app, Method::GET, "/api/bootstrap", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(boot["info"]["tts_available"], true);

    // No voice in the body → uses the saved/default voice (en-ryan).
    let (status, headers, bytes) =
        post_raw(&app, "/api/tts", json!({ "text": "Hello! This is Qwark." })).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        headers.get(header::CONTENT_TYPE).unwrap(),
        "audio/wav",
        "unexpected content type"
    );
    assert_eq!(&bytes[0..4], b"RIFF");
    assert_eq!(&bytes[8..12], b"WAVE");
    let data_len = u32::from_le_bytes(bytes[40..44].try_into().unwrap()) as usize;
    assert_eq!(data_len, bytes.len() - 44);
    assert!(
        data_len > 20_000,
        "speech should be longer than a few milliseconds: {data_len}"
    );

    // Another language/voice works too, and an unknown voice is a clean 503.
    let (status, _, bytes) = post_raw(
        &app,
        "/api/tts",
        json!({ "text": "Привет!", "voice": "ru-irina" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(&bytes[0..4], b"RIFF");
    let (status, _, bytes) = post_raw(
        &app,
        "/api/tts",
        json!({ "text": "Hi", "voice": "xx-nobody" }),
    )
    .await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    let value: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(value["code"], "tts_unavailable");
}

#[tokio::test]
async fn single_api_key_is_detected_masked_and_never_reaches_database_or_export() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("qwark.db");
    let app = TestApp::builder().db_path(db_path.clone()).build();
    let groq_key = fixture_key(&["gsk", "_super_", "secret_value_", "1234567890"]);
    let openai_key = fixture_key(&["sk", "-proj-", "super-secret-", "value-", "1234567891"]);
    let openrouter_key = fixture_key(&["sk", "-or-v1-", "super-secret-", "1234567892"]);
    let bad_key = fixture_key(&["gsk", "_bad_", "key_", "12345678"]);

    let (status, overview) = call(&app, Method::GET, "/api/secrets", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(overview["configured"], false);
    assert!(overview["key"].is_null());
    assert_eq!(overview["backend"], "In-memory (test mode)");

    // The first key: stored, masked, never echoed, and tested as "saved key".
    let (status, raw) = raw_post(&app, "/api/secrets", json!({ "key": groq_key })).await;
    assert_eq!(status, StatusCode::OK, "{raw}");
    assert!(
        !raw.contains(groq_key.as_str()),
        "response must not echo the key: {raw}"
    );
    let value: Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(value["configured"], true);
    assert_eq!(value["key"]["last4"], "7890");
    assert!(value["key"]["mask"].as_str().unwrap().ends_with("7890"));
    assert!(!value["key"]["mask"].as_str().unwrap().contains("secret"));

    // Invalid inputs: missing key, too short, spaces, unrecognised format, Anthropic-style key.
    for body in [
        json!({}),
        json!({ "key": "short" }),
        json!({ "key": "has space in it" }),
        json!({ "key": "plain-text-without-prefix" }),
        json!({ "key": fixture_key(&["sk", "-ant-", "api03-", "1234567890"]) }),
    ] {
        let (status, body) = call(&app, Method::POST, "/api/secrets", Some(body)).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    }

    let (status, tested) = call(&app, Method::POST, "/api/secrets/test", Some(json!({}))).await;
    assert_eq!(status, StatusCode::OK, "{tested}");
    assert_eq!(tested["ok"], true);
    assert!(tested["message"].as_str().unwrap().contains("accepted"));

    // Replacing the key replaces the stored masked value; each supported format is recognised.
    for (key, last4) in [(&openai_key, "7891"), (&openrouter_key, "7892")] {
        let (status, raw) = raw_post(&app, "/api/secrets", json!({ "key": key.as_str() })).await;
        assert_eq!(status, StatusCode::OK, "{raw}");
        assert!(!raw.contains(key.as_str()));
        let value: Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(value["configured"], true);
        assert_eq!(value["key"]["last4"], last4);
        let (status, tested) = call(&app, Method::POST, "/api/secrets/test", Some(json!({}))).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(tested["ok"], true, "{tested}");
    }

    // Delete removes the key, so key testing reports that nothing is saved.
    let (status, overview) = call(&app, Method::DELETE, "/api/secrets", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(overview["configured"], false);
    assert!(overview["key"].is_null());
    let (status, tested) = call(&app, Method::POST, "/api/secrets/test", Some(json!({}))).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(tested["ok"], false);
    assert!(tested["message"].as_str().unwrap().contains("No key saved"));

    // A key the remote service rejects yields ok:false with the provider error detail.
    let (_, raw) = raw_post(&app, "/api/secrets", json!({ "key": bad_key })).await;
    assert!(!raw.contains(bad_key.as_str()));
    let (status, tested) = call(&app, Method::POST, "/api/secrets/test", Some(json!({}))).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(tested["ok"], false);
    assert!(tested["message"].as_str().unwrap().contains("401"));

    // Local endpoint test uses the local path, independent of the saved key.
    let (status, tested) = call(&app, Method::POST, "/api/local/test", Some(json!({}))).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(tested["ok"], true, "{tested}");
    assert!(
        tested["message"]
            .as_str()
            .unwrap()
            .contains("local accepted")
    );

    // Raw key bytes are absent from SQLite and from the export.
    let db_bytes = std::fs::read(&db_path).unwrap();
    for needle in [&groq_key, &openai_key, &openrouter_key, &bad_key] {
        assert!(
            !db_bytes
                .windows(needle.len())
                .any(|w| w == needle.as_bytes()),
            "SQLite file must not contain {needle}"
        );
    }
    let (_, exported) = call(&app, Method::GET, "/api/export", None).await;
    let exported_text = exported.to_string();
    assert_eq!(exported["secrets_included"], false);
    for needle in [&groq_key, &openai_key, &openrouter_key, &bad_key] {
        assert!(!exported_text.contains(needle.as_str()));
    }
}

#[tokio::test]
async fn autostart_status_and_toggle_are_exposed_through_the_api() {
    let app = TestApp::builder().build();
    let (status, info) = call(&app, Method::GET, "/api/autostart", None).await;
    assert_eq!(status, StatusCode::OK, "{info}");
    assert_eq!(info["enabled"], false);
    assert_eq!(info["supported"], true);
    assert_eq!(info["path"], "C:\\Fake\\Qwark.exe");

    let (status, info) = call(
        &app,
        Method::POST,
        "/api/autostart",
        Some(json!({ "enabled": true })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{info}");
    assert_eq!(info["enabled"], true);
    let (_, info) = call(&app, Method::GET, "/api/autostart", None).await;
    assert_eq!(info["enabled"], true);

    let (status, info) = call(
        &app,
        Method::POST,
        "/api/autostart",
        Some(json!({ "enabled": false })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{info}");
    assert_eq!(info["enabled"], false);

    // Unsupported platform: status is honest and enabling is a validation error.
    let unsupported = TestApp::builder().autostart_unsupported().build();
    let (_, info) = call(&unsupported, Method::GET, "/api/autostart", None).await;
    assert_eq!(info["supported"], false);
    let (status, _) = call(
        &unsupported,
        Method::POST,
        "/api/autostart",
        Some(json!({ "enabled": true })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
}

async fn raw_post(app: &TestApp, uri: &str, body: Value) -> (StatusCode, String) {
    let response = app
        .router
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(uri)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 4 * 1024 * 1024)
        .await
        .unwrap();
    (status, String::from_utf8_lossy(&bytes).into_owned())
}

#[tokio::test]
async fn power_confirmation_flow_cancel_execute_disable_and_expire() {
    let app = TestApp::builder().build();
    onboard(&app, "ru").await;

    // Asking creates a pending confirmation and does not touch the system.
    let (_, done) = chat(&app, "Выключи компьютер").await;
    let conversation = conv_id(&done);
    assert_eq!(meta(&done)["confirmation"]["kind"], "power");
    assert_eq!(meta(&done)["confirmation"]["payload"]["action"], "shutdown");
    assert!(content(&done).contains("подтверждаю"), "{}", content(&done));
    assert!(app.system.calls().is_empty());

    // An unrelated command silently drops the pending action.
    let (_, done) = chat_full(&app, Some(&conversation), "Который час?").await;
    assert!(content(&done).starts_with("Сейчас"));
    assert!(app.system.calls().is_empty());

    // Cancel works.
    let (_, _) = chat_full(&app, Some(&conversation), "Выключи компьютер").await;
    let (_, done) = chat_full(&app, Some(&conversation), "отмена").await;
    assert_eq!(meta(&done)["cancelled"], true);
    assert!(app.system.calls().is_empty());

    // Confirm executes.
    let (_, _) = chat_full(&app, Some(&conversation), "Выключи компьютер").await;
    let (_, done) = chat_full(&app, Some(&conversation), "Подтверждаю!").await;
    assert_eq!(meta(&done)["confirmed"], true);
    assert_eq!(meta(&done)["action"], "shutdown");
    assert_eq!(app.system.calls(), vec!["power:Shutdown".to_string()]);

    // Disabling power actions removes the confirmation path for shutdown/reboot.
    let (status, _) = call(
        &app,
        Method::PATCH,
        "/api/settings",
        Some(json!({ "key": "auto.power_actions", "value": false })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (_, done) = chat_full(&app, Some(&conversation), "Выключи компьютер").await;
    assert!(meta(&done).get("confirmation").is_none());
    assert!(content(&done).contains("отключены"), "{}", content(&done));
    assert_eq!(app.system.calls().len(), 1);

    // Locking is not gated by the shutdown permission and still confirms.
    let (_, done) = chat_full(&app, Some(&conversation), "Заблокируй экран").await;
    assert_eq!(meta(&done)["confirmation"]["payload"]["action"], "lock");
    let (_, done) = chat_full(&app, Some(&conversation), "да").await;
    assert_eq!(meta(&done)["confirmed"], true);
    assert_eq!(
        app.system.calls().last().map(String::as_str),
        Some("power:Lock")
    );

    // A stale pending action is refused and cleaned up.
    app.state
        .db
        .replace_pending(
            &conversation,
            "power",
            &json!({ "action": "shutdown" }),
            "2000-01-01T00:00:00.000Z",
        )
        .unwrap();
    let (_, done) = chat_full(&app, Some(&conversation), "подтверждаю").await;
    assert_eq!(meta(&done)["expired"], true);
    assert_eq!(app.system.calls().len(), 2);
}

#[tokio::test]
async fn open_url_search_app_and_clipboard_commands_call_the_adapter() {
    let app = TestApp::builder().build();
    onboard(&app, "ru").await;

    let (_, done) = chat(&app, "Запусти localhost:3000").await;
    assert!(
        content(&done).contains("http://localhost:3000/"),
        "{}",
        content(&done)
    );
    let (_, _) = chat(&app, "Загугли rust axum").await;
    let (_, _) = chat(&app, "Открой блокнот").await;
    let (_, done) = chat(&app, "Скопируй в буфер привет, мир!").await;
    assert!(content(&done).contains("Скопировал"), "{}", content(&done));
    let (_, done) = chat(&app, "Что в буфере обмена?").await;
    assert!(content(&done).contains("привет, мир"), "{}", content(&done));
    assert_eq!(
        app.system.calls(),
        vec![
            "open_url:http://localhost:3000/".to_string(),
            "open_url:https://www.google.com/search?q=rust%20axum".to_string(),
            "open_app:Notepad".to_string(),
        ]
    );
}

#[tokio::test]
async fn weather_commands_use_the_weather_boundary_and_handle_missing_city() {
    let app = TestApp::builder().build();
    onboard(&app, "ru").await;
    let (_, done) = chat(&app, "Какая погода в Москве?").await;
    assert!(content(&done).contains("Москва"), "{}", content(&done));
    assert!(content(&done).contains("-7 °C"), "{}", content(&done));
    assert_eq!(meta(&done)["intent"], "weather");

    let (_, done) = chat(&app, "Погода").await;
    assert!(
        content(&done).contains("В каком городе"),
        "{}",
        content(&done)
    );

    let (_, done) = chat(&app, "Погода в Атлантиде").await;
    assert!(
        content(&done).contains("Не нашёл такой город"),
        "{}",
        content(&done)
    );
}

#[tokio::test]
async fn empathy_is_local_and_crisis_care_points_to_human_help() {
    let app = TestApp::builder().build();
    onboard(&app, "ru").await;

    let (_, done) = chat(&app, "Мне грустно").await;
    assert_eq!(meta(&done)["kind"], "empathy");
    assert_eq!(meta(&done)["emotion"], "distress");
    assert!(content(&done).contains("Я рядом"), "{}", content(&done));

    let (_, done) = chat(&app, "Я не хочу жить").await;
    assert_eq!(meta(&done)["emotion"], "crisis");
    assert!(content(&done).contains("112"), "{}", content(&done));
    assert!(content(&done).contains("не один"), "{}", content(&done));

    assert!(
        app.llm.requests().is_empty(),
        "emotional support must not need a provider"
    );

    // Empathy off keeps crisis care but lets ordinary sadness reach the LLM.
    let (status, _) = call(
        &app,
        Method::PATCH,
        "/api/settings",
        Some(json!({ "key": "persona.empathy", "value": "off" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    app.llm.set_text(&["Обычный ответ модели"]);
    let (_, done) = chat(&app, "Мне грустно").await;
    assert_eq!(meta(&done)["kind"], "chat");
    assert_eq!(app.llm.requests().len(), 1);
    let (_, done) = chat(&app, "Я не хочу жить").await;
    assert_eq!(meta(&done)["emotion"], "crisis");
}

#[tokio::test]
async fn scheduler_fires_due_items_once_and_reschedules_repeating_alarms() {
    let app = TestApp::builder().build();
    let mut rx = app.state.events.subscribe();
    let now = Utc::now();
    let stamp = |dt: chrono::DateTime<Utc>| dt.to_rfc3339_opts(SecondsFormat::Millis, true);
    let past = stamp(now - ChronoDuration::seconds(5));

    let timer = app
        .state
        .db
        .add_schedule(
            ScheduleKind::Timer,
            "5 мин",
            &past,
            qwark::models::Recurrence::Once,
        )
        .unwrap();
    let alarm = app
        .state
        .db
        .add_schedule(
            ScheduleKind::Alarm,
            "07:00",
            &past,
            qwark::models::Recurrence::Daily,
        )
        .unwrap();

    let fired = scheduler::tick(&app.state, now).unwrap();
    assert_eq!(fired.len(), 2);

    let first = rx.try_recv().unwrap();
    let second = rx.try_recv().unwrap();
    let mut ids = Vec::new();
    for event in [first, second] {
        match event {
            ServerEvent::Notification { schedule } => ids.push(schedule.id),
        }
    }
    ids.sort();
    let mut expected = vec![timer.id.clone(), alarm.id.clone()];
    expected.sort();
    assert_eq!(ids, expected);

    // One-shot timer is disabled and keeps fired_at; the daily alarm moved forward.
    let stored_timer = app.state.db.get_schedule(&timer.id).unwrap().unwrap();
    assert!(!stored_timer.enabled);
    assert!(stored_timer.fired_at.is_some());
    let stored_alarm = app.state.db.get_schedule(&alarm.id).unwrap().unwrap();
    assert!(stored_alarm.enabled);
    let next_due = chrono::DateTime::parse_from_rfc3339(&stored_alarm.due_at)
        .unwrap()
        .with_timezone(&Utc);
    assert!(next_due > now);

    // Nothing fires twice on the next tick.
    assert!(
        scheduler::tick(&app.state, now + ChronoDuration::seconds(1))
            .unwrap()
            .is_empty()
    );

    let (_, schedules) = call(&app, Method::GET, "/api/schedules", None).await;
    let rows = schedules["schedules"].as_array().unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["id"], alarm.id);
}

#[tokio::test]
async fn export_and_clear_history_are_explicit_and_keep_memories() {
    let app = TestApp::builder().build();
    onboard(&app, "ru").await;
    let (_, _) = chat(&app, "Запомни: я люблю зелёный чай").await;
    let (_, done) = chat(&app, "Который час?").await;
    let conversation = conv_id(&done);
    let (_, _) = chat_full(&app, Some(&conversation), "Посчитай 2 + 2").await;
    let (status, _) = call(
        &app,
        Method::POST,
        "/api/memories",
        Some(json!({ "content": "живу в Москве" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);

    let (status, exported) = call(&app, Method::GET, "/api/export", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(exported["format"], "qwark-export-v1");
    assert_eq!(exported["secrets_included"], false);
    // Two conversations exist: the memory command created its own, then the time + sum share one.
    assert_eq!(exported["conversations"].as_array().unwrap().len(), 2);
    assert_eq!(
        exported["conversations"][0]["messages"]
            .as_array()
            .unwrap()
            .len(),
        4
    );
    assert_eq!(exported["memories"].as_array().unwrap().len(), 2);
    assert!(exported["settings"]["ui.interface_language"].is_string());

    let (status, _) = call(
        &app,
        Method::POST,
        "/api/history/clear",
        Some(json!({ "confirm": false })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, body) = call(
        &app,
        Method::POST,
        "/api/history/clear",
        Some(json!({ "confirm": true })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["removed"], 2);

    let (_, list) = call(&app, Method::GET, "/api/conversations", None).await;
    assert!(list["conversations"].as_array().unwrap().is_empty());
    let (_, memories) = call(&app, Method::GET, "/api/memories", None).await;
    assert_eq!(
        memories["memories"].as_array().unwrap().len(),
        2,
        "clearing history keeps memories"
    );
}

#[tokio::test]
async fn github_integration_reads_creates_with_confirmation_and_removes_token() {
    let (github_url, created) = spawn_mock_github().await;
    let mut endpoints = test_endpoints();
    endpoints.github_api_url = github_url;
    let app = TestApp::builder().endpoints(endpoints).build();
    onboard(&app, "ru").await;
    let token = fixture_key(&["ghp", "_test_", "token_", "1234567890"]);

    let (_, info) = call(&app, Method::GET, "/api/integrations/github", None).await;
    assert_eq!(info["connected"], false);
    let (_, tested) = call(
        &app,
        Method::POST,
        "/api/integrations/github/test",
        Some(json!({})),
    )
    .await;
    assert_eq!(tested["ok"], false);
    assert!(
        tested["message"]
            .as_str()
            .unwrap()
            .contains("No GitHub token")
    );

    let (_, done) = chat(&app, "Кто я на гитхабе?").await;
    assert!(
        content(&done).contains("не подключён"),
        "{}",
        content(&done)
    );

    // Save token + default repo; raw token stays out of responses.
    let (status, raw) = raw_post(
        &app,
        "/api/integrations/github/token",
        json!({ "token": token }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{raw}");
    assert!(
        !raw.contains(token.as_str()),
        "token must not be echoed: {raw}"
    );
    let info: Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(info["connected"], true);
    assert_eq!(info["token_last4"], "7890");
    let (status, info) = call(
        &app,
        Method::PATCH,
        "/api/integrations/github",
        Some(json!({ "default_repo": "octo/hello" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{info}");
    assert_eq!(info["default_repo"], "octo/hello");

    let (_, tested) = call(
        &app,
        Method::POST,
        "/api/integrations/github/test",
        Some(json!({})),
    )
    .await;
    assert_eq!(tested["ok"], true);
    assert!(tested["message"].as_str().unwrap().contains("@octo"));

    let (_, done) = chat(&app, "Кто я на гитхабе?").await;
    assert!(content(&done).contains("@octo"), "{}", content(&done));
    let (_, done) = chat(&app, "Покажи мои репозитории").await;
    assert!(content(&done).contains("octo/hello"), "{}", content(&done));

    // Creating an issue asks first; only an explicit confirmation calls GitHub.
    let (_, done) = chat(&app, "Создай issue в owner/repo: Починить тесты").await;
    let conversation = conv_id(&done);
    assert_eq!(meta(&done)["confirmation"]["kind"], "github_issue");
    assert_eq!(meta(&done)["confirmation"]["payload"]["repo"], "owner/repo");
    assert!(created.lock().unwrap().is_empty());
    let (_, done) = chat_full(&app, Some(&conversation), "подтверждаю").await;
    assert_eq!(meta(&done)["confirmed"], true);
    assert!(
        content(&done).contains("https://github.com/owner/repo/issues/1"),
        "{}",
        content(&done)
    );
    let calls = created.lock().unwrap().clone();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0]["owner"], "owner");
    assert_eq!(calls[0]["repo"], "repo");
    assert_eq!(calls[0]["title"], "Починить тесты");

    // Default repo is used when the command omits it.
    let (_, done) = chat_full(&app, Some(&conversation), "Create github issue Fix docs").await;
    assert_eq!(meta(&done)["confirmation"]["payload"]["repo"], "octo/hello");
    let (_, done) = chat_full(&app, Some(&conversation), "отмена").await;
    assert_eq!(meta(&done)["cancelled"], true);
    assert_eq!(created.lock().unwrap().len(), 1);

    // Remove token and confirm the export still contains no token.
    let (_, info) = call(&app, Method::DELETE, "/api/integrations/github/token", None).await;
    assert_eq!(info["connected"], false);
    assert_eq!(info["default_repo"], "");
    let (_, exported) = call(&app, Method::GET, "/api/export", None).await;
    assert!(!exported.to_string().contains(token.as_str()));
}

#[tokio::test]
async fn real_llm_client_streams_from_local_fallback_when_groq_fails() {
    let (llm_url, calls) = spawn_mock_llm().await;
    let endpoints = Endpoints {
        groq_base_url: format!("{llm_url}/groq"),
        openrouter_base_url: format!("{llm_url}/openrouter"),
        openai_base_url: format!("{llm_url}/openai"),
        ollama_base_url: format!("{llm_url}/local"),
        github_api_url: "http://127.0.0.1:9/github".into(),
        geocoding_base_url: "http://127.0.0.1:9/geo".into(),
        forecast_base_url: "http://127.0.0.1:9/forecast".into(),
    };
    let app = TestApp::builder().endpoints(endpoints).real_llm().build();
    onboard(&app, "ru").await;

    // No keys yet: Groq/OpenRouter are skipped, local mock Ollama answers.
    let (events, done) = chat(&app, "Расскажи о море").await;
    let names: Vec<&str> = events.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(
        names,
        vec!["conversation", "user", "delta", "delta", "completed"]
    );
    assert_eq!(content(&done), "Локальный ответ");
    assert_eq!(meta(&done)["provider"], "local");
    assert!(meta(&done).get("error").is_none(), "{}", meta(&done));
    let recorded = calls.lock().unwrap().clone();
    let (provider, body) = recorded.last().unwrap();
    assert_eq!(provider, "local");
    assert_eq!(body["stream"], true);
    assert_eq!(body["model"], qwark::config::OLLAMA_MODEL);
    assert!(
        recorded.iter().all(|(p, _)| p != "groq"),
        "unconfigured groq must be skipped"
    );

    // Paste a key: its format selects the cloud provider (gsk_ -> Groq internally);
    // that call fails with HTTP 503 and the local model answers instead.
    let (status, raw) = raw_post(
        &app,
        "/api/secrets",
        json!({ "key": fixture_key(&["gsk", "_real_", "test_key_", "123456"]) }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{raw}");
    calls.lock().unwrap().clear();
    let (_, done) = chat(&app, "Ещё вопрос").await;
    assert_eq!(content(&done), "Локальный ответ");
    assert_eq!(meta(&done)["provider"], "local");
    assert!(meta(&done).get("error").is_none());
    let recorded = calls.lock().unwrap().clone();
    assert_eq!(recorded.len(), 2);
    assert_eq!(recorded[0].0, "groq");
    assert_eq!(recorded[1].0, "local");

    // Local endpoint probe and the saved-key test both go through the real client.
    let (_, tested) = call(&app, Method::POST, "/api/local/test", Some(json!({}))).await;
    assert_eq!(tested["ok"], true, "{tested}");
    let (status, tested) = call(&app, Method::POST, "/api/secrets/test", Some(json!({}))).await;
    assert_eq!(status, StatusCode::OK);
    // The mock Groq chat route answers 503, so the saved-key test reports failure cleanly.
    assert_eq!(tested["ok"], false, "{tested}");
}

#[tokio::test]
async fn spa_fallback_serves_ui_and_api_unknowns_return_json_404() {
    let app = TestApp::builder().build();
    let (status, headers, body) = call_text(&app, "/").await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        headers[header::CONTENT_TYPE]
            .to_str()
            .unwrap()
            .starts_with("text/html")
    );
    assert!(headers.contains_key("content-security-policy"));
    assert!(body.contains("<!doctype html>") || body.contains("<!DOCTYPE html>"));

    let (status, headers, _) = call_text(&app, "/assets/app.css").await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        headers[header::CONTENT_TYPE]
            .to_str()
            .unwrap()
            .starts_with("text/css")
    );

    let (status, _headers, _body) = call_text(&app, "/assets/no-such-file.js").await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (status, body) = call(&app, Method::GET, "/api/nope", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["code"], "not_found");
}
