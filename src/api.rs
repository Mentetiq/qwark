//! HTTP API on loopback. Every handler returns JSON (or an SSE stream for chat and
//! notifications); secrets only ever leave the server as masked status.

use std::convert::Infallible;
use std::time::Duration;

use axum::extract::{DefaultBodyLimit, Path, State};
use axum::http::{HeaderName, HeaderValue, StatusCode, header};
use axum::response::sse::{Event as SseEvent, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, patch, post};
use axum::{Json, Router};
use futures_util::StreamExt;
use serde_json::{Value, json};
use tokio::sync::mpsc;
use tokio_stream::wrappers::{BroadcastStream, ReceiverStream};
use tower_http::trace::TraceLayer;

use crate::assets;
use crate::assistant;
use crate::assistant::llm::{LlmError, detect_provider};
use crate::config::OLLAMA_MODEL;
use crate::db::now_iso;
use crate::error::{AppError, AppResult};
use crate::github::GithubError;
use crate::models::{
    APP_VERSION, ActionMessage, AddMemoryRequest, AddSecretRequest, AppInfo, AutostartInfo,
    Bootstrap, ChatRequest, ClearHistoryRequest, GithubInfo, GithubRepoRequest, GithubTokenRequest,
    OnboardingRequest, PatchSettingRequest, SecretOverview, SetAutostartRequest,
};
use crate::secrets::{ACCOUNT_API_KEY, ACCOUNT_GITHUB_TOKEN, mask_key, validate_secret_input};
use crate::settings::{self, Settings};
use crate::state::{AppState, ServerEvent};
use crate::tts::TtsError;
use crate::voices;

pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/api/health", get(health))
        .route("/api/bootstrap", get(bootstrap))
        .route("/api/onboarding", post(onboarding))
        .route("/api/onboarding/reset", post(reset_onboarding))
        .route("/api/settings", patch(patch_setting))
        .route("/api/conversations", get(list_conversations))
        .route("/api/conversations/{id}", delete(delete_conversation))
        .route("/api/conversations/{id}/messages", get(list_messages))
        .route("/api/chat", post(chat))
        .route("/api/schedules", get(list_schedules))
        .route("/api/schedules/{id}", delete(delete_schedule))
        .route("/api/memories", get(list_memories).post(add_memory))
        .route("/api/memories/{id}", delete(delete_memory))
        .route(
            "/api/secrets",
            get(get_secrets).post(add_secret).delete(delete_secret),
        )
        .route("/api/secrets/test", post(test_secret))
        .route("/api/local/test", post(test_local))
        .route("/api/autostart", get(get_autostart).post(set_autostart))
        .route("/api/tts", post(tts_speak))
        .route(
            "/api/integrations/github",
            get(get_github).patch(patch_github),
        )
        .route(
            "/api/integrations/github/token",
            post(save_github_token).delete(delete_github_token),
        )
        .route("/api/integrations/github/test", post(test_github))
        .route("/api/export", get(export_data))
        .route("/api/history/clear", post(clear_history))
        .route("/api/events", get(events))
        .fallback(assets::spa_fallback)
        .layer(DefaultBodyLimit::max(256 * 1024))
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

// --------------------------------------------------------------------- helpers

fn app_info(state: &AppState) -> AppInfo {
    AppInfo {
        version: APP_VERSION.to_string(),
        data_dir: state.paths.data_dir.display().to_string(),
        db_path: state.db.path().display().to_string(),
        secret_backend: state.secrets.backend().to_string(),
        platform: std::env::consts::OS.to_string(),
        tts_available: state.tts.available(),
        system_language: crate::lang::system_language().to_string(),
    }
}

fn build_bootstrap(state: &AppState) -> AppResult<Bootstrap> {
    let settings = Settings::load(&state.db)?;
    Ok(Bootstrap {
        version: APP_VERSION.to_string(),
        onboarding_done: settings.onboarding_done(),
        settings: settings.to_json(),
        conversations: state.db.list_conversations()?,
        schedules: state.db.list_schedules(false)?,
        memories: state.db.list_memories()?,
        voices: voices::all_voices(),
        info: app_info(state),
    })
}

fn secret_overview(state: &AppState) -> SecretOverview {
    let saved_key = state
        .secrets
        .get_keys(ACCOUNT_API_KEY)
        .ok()
        .and_then(|keys| keys.into_iter().next());
    SecretOverview {
        configured: saved_key.is_some(),
        key: saved_key.as_deref().map(mask_key),
        backend: state.secrets.backend().to_string(),
        local_model: OLLAMA_MODEL.to_string(),
        local_url: state.endpoints.ollama_base_url.clone(),
    }
}

fn github_info(state: &AppState) -> AppResult<GithubInfo> {
    let settings = Settings::load(&state.db)?;
    Ok(GithubInfo {
        connected: state.github.has_token(),
        token_last4: state.github.token_last4(),
        default_repo: settings
            .str_value("integrations.github_default_repo", "")
            .to_string(),
        login: None,
    })
}

fn llm_failure(err: &LlmError) -> ActionMessage {
    ActionMessage {
        ok: false,
        message: match err {
            LlmError::Http(message) => message.clone(),
            LlmError::NoProvider(message) => format!("No provider answered: {message}"),
            LlmError::Stream(message) => format!("The stream was interrupted: {message}"),
            LlmError::UnknownProvider(id) => format!("Unknown provider: {id}"),
        },
    }
}

// ---------------------------------------------------------------------- system

async fn health() -> Json<Value> {
    Json(json!({ "status": "ok", "version": APP_VERSION }))
}

async fn bootstrap(State(state): State<AppState>) -> AppResult<Json<Bootstrap>> {
    Ok(Json(build_bootstrap(&state)?))
}

async fn onboarding(
    State(state): State<AppState>,
    Json(request): Json<OnboardingRequest>,
) -> AppResult<Json<Bootstrap>> {
    settings::complete_onboarding(&state.db, &request)?;
    tracing::info!(mode = %request.mode, language = %request.language, "onboarding completed");
    Ok(Json(build_bootstrap(&state)?))
}

async fn reset_onboarding(State(state): State<AppState>) -> AppResult<Json<Value>> {
    settings::reset_onboarding(&state.db)?;
    Ok(Json(json!({ "ok": true })))
}

async fn patch_setting(
    State(state): State<AppState>,
    Json(request): Json<PatchSettingRequest>,
) -> AppResult<Json<Value>> {
    let (settings, value) = settings::apply_setting(&state.db, &request.key, request.value)?;
    tracing::info!(key = %request.key, "setting updated");
    Ok(Json(json!({
        "key": request.key,
        "value": value,
        "settings": settings.to_json(),
    })))
}

// --------------------------------------------------------------------- history

async fn list_conversations(State(state): State<AppState>) -> AppResult<Json<Value>> {
    Ok(Json(
        json!({ "conversations": state.db.list_conversations()? }),
    ))
}

async fn delete_conversation(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<Json<Value>> {
    if !state.db.delete_conversation(&id)? {
        return Err(AppError::not_found("That conversation no longer exists."));
    }
    Ok(Json(json!({ "ok": true })))
}

async fn list_messages(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<Json<Value>> {
    if state.db.get_conversation(&id)?.is_none() {
        return Err(AppError::not_found("That conversation no longer exists."));
    }
    Ok(Json(json!({ "messages": state.db.list_messages(&id)? })))
}

async fn chat(State(state): State<AppState>, Json(request): Json<ChatRequest>) -> Response {
    let text = request.text.trim();
    if text.is_empty() {
        return AppError::validation("Write a message first.").into_response();
    }
    if text.chars().count() > 4000 {
        return AppError::validation("That message is too long (4000 characters max).")
            .into_response();
    }
    let (tx, rx) = mpsc::channel::<assistant::ChatEvent>(64);
    tokio::spawn(assistant::handle_chat(state, request, tx, None));
    let stream = ReceiverStream::new(rx).map(|event| {
        Ok::<SseEvent, Infallible>(SseEvent::default().event(event.name).data(event.data))
    });
    let mut response = Sse::new(stream)
        .keep_alive(
            KeepAlive::new()
                .interval(Duration::from_secs(15))
                .text("keep-alive"),
        )
        .into_response();
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    response.headers_mut().insert(
        HeaderName::from_static("x-accel-buffering"),
        HeaderValue::from_static("no"),
    );
    response
}

// ------------------------------------------------------------------- schedules

async fn list_schedules(State(state): State<AppState>) -> AppResult<Json<Value>> {
    Ok(Json(
        json!({ "schedules": state.db.list_schedules(false)? }),
    ))
}

async fn delete_schedule(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<Json<Value>> {
    if !state.db.delete_schedule(&id)? {
        return Err(AppError::not_found("That scheduled item no longer exists."));
    }
    Ok(Json(json!({ "ok": true })))
}

// -------------------------------------------------------------------- memories

async fn list_memories(State(state): State<AppState>) -> AppResult<Json<Value>> {
    Ok(Json(json!({ "memories": state.db.list_memories()? })))
}

fn clean_fact(raw: &str) -> AppResult<String> {
    let content = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if content.is_empty() {
        return Err(AppError::validation("Write a fact to remember first."));
    }
    if content.chars().count() > 400 {
        return Err(AppError::validation("Facts can be at most 400 characters."));
    }
    Ok(content)
}

async fn add_memory(
    State(state): State<AppState>,
    Json(request): Json<AddMemoryRequest>,
) -> AppResult<(StatusCode, Json<Value>)> {
    let content = clean_fact(&request.content)?;
    let needle = content.to_lowercase().replace('ё', "е");
    let existing = state.db.list_memories()?;
    if existing
        .iter()
        .any(|m| m.content.to_lowercase().replace('ё', "е") == needle)
    {
        return Err(AppError::Conflict(
            "That fact is already in memory.".to_string(),
        ));
    }
    if existing.len() >= 200 {
        return Err(AppError::validation(
            "Memory already holds 200 facts. Remove a few before adding more.",
        ));
    }
    let memory = state.db.add_memory(&content)?;
    Ok((StatusCode::CREATED, Json(json!({ "memory": memory }))))
}

async fn delete_memory(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<Json<Value>> {
    if !state.db.delete_memory(&id)? {
        return Err(AppError::not_found("That fact is no longer in memory."));
    }
    Ok(Json(json!({ "ok": true })))
}

// --------------------------------------------------------------------- secrets

async fn get_secrets(State(state): State<AppState>) -> AppResult<Json<SecretOverview>> {
    Ok(Json(secret_overview(&state)))
}

/// Save the single API key. Its format decides which service it belongs to; the
/// key replaces any previously saved key. Only the masked last four characters
/// are ever returned.
async fn add_secret(
    State(state): State<AppState>,
    Json(request): Json<AddSecretRequest>,
) -> AppResult<Json<SecretOverview>> {
    let key = validate_secret_input(&request.key, 512)?;
    if detect_provider(&key).is_none() {
        return Err(AppError::validation(
            "That key format is not recognised. Paste the complete API key.",
        ));
    }
    state
        .secrets
        .set_keys(ACCOUNT_API_KEY, std::slice::from_ref(&key))?;
    tracing::info!("API key stored");
    Ok(Json(secret_overview(&state)))
}

async fn delete_secret(State(state): State<AppState>) -> AppResult<Json<SecretOverview>> {
    state.secrets.delete(ACCOUNT_API_KEY)?;
    tracing::info!("API key removed");
    Ok(Json(secret_overview(&state)))
}

async fn test_secret(State(state): State<AppState>) -> AppResult<Json<ActionMessage>> {
    let keys = state.secrets.get_keys(ACCOUNT_API_KEY)?;
    let Some(key) = keys.first() else {
        return Ok(Json(ActionMessage {
            ok: false,
            message: "No key saved yet. Add one first.".to_string(),
        }));
    };
    let Some(provider) = detect_provider(key) else {
        return Ok(Json(ActionMessage {
            ok: false,
            message: "That key format is not recognised.".to_string(),
        }));
    };
    let result = state.llm.test_key(provider, key).await;
    Ok(Json(match result {
        Ok(message) => ActionMessage { ok: true, message },
        Err(err) => llm_failure(&err),
    }))
}

async fn test_local(State(state): State<AppState>) -> AppResult<Json<ActionMessage>> {
    let result = state.llm.test_key("local", "").await;
    Ok(Json(match result {
        Ok(message) => ActionMessage { ok: true, message },
        Err(err) => llm_failure(&err),
    }))
}

// ------------------------------------------------------------------------- tts

#[derive(Debug, serde::Deserialize)]
struct TtsRequest {
    text: String,
    #[serde(default)]
    voice: Option<String>,
}

fn tts_error(status: StatusCode, code: &str, message: &str) -> Response {
    (status, Json(json!({ "error": message, "code": code }))).into_response()
}

/// Synthesize a spoken reply with the local Piper voices. Returns `audio/wav`.
async fn tts_speak(State(state): State<AppState>, Json(request): Json<TtsRequest>) -> Response {
    if request.text.trim().is_empty() {
        return tts_error(
            StatusCode::UNPROCESSABLE_ENTITY,
            "tts_empty",
            "There is nothing to speak.",
        );
    }
    let voice = request
        .voice
        .filter(|voice| !voice.trim().is_empty())
        .unwrap_or_else(|| {
            Settings::load(&state.db)
                .map(|settings| settings.str_value("speech.voice", "en-ryan").to_string())
                .unwrap_or_else(|_| "en-ryan".to_string())
        });
    let engine = state.tts.clone();
    let text = request.text;
    let voice_for_task = voice.clone();
    let result =
        tokio::task::spawn_blocking(move || engine.synthesize(&voice_for_task, &text)).await;
    match result {
        Ok(Ok(wav)) => {
            let mut response = Response::new(axum::body::Body::from(wav));
            response
                .headers_mut()
                .insert(header::CONTENT_TYPE, HeaderValue::from_static("audio/wav"));
            response
                .headers_mut()
                .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
            response
        }
        Ok(Err(TtsError::InvalidText)) => tts_error(
            StatusCode::UNPROCESSABLE_ENTITY,
            "tts_empty",
            "There is nothing to speak.",
        ),
        Ok(Err(TtsError::Unavailable(detail))) => {
            tracing::warn!(voice = %voice, %detail, "tts unavailable");
            tts_error(
                StatusCode::SERVICE_UNAVAILABLE,
                "tts_unavailable",
                "Neural voice is not available on this computer.",
            )
        }
        Ok(Err(TtsError::Synth(detail))) => {
            tracing::warn!(voice = %voice, %detail, "tts synthesis failed");
            tts_error(
                StatusCode::BAD_GATEWAY,
                "tts_failed",
                "The voice could not synthesize that reply.",
            )
        }
        Err(join) => {
            tracing::error!(error = %join, "tts task panicked");
            tts_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "tts_failed",
                "Speech synthesis failed.",
            )
        }
    }
}

// ------------------------------------------------------------------- autostart

async fn get_autostart(State(state): State<AppState>) -> Json<AutostartInfo> {
    Json(state.autostart.status())
}

async fn set_autostart(
    State(state): State<AppState>,
    Json(request): Json<SetAutostartRequest>,
) -> AppResult<Json<AutostartInfo>> {
    let info = state
        .autostart
        .set_enabled(request.enabled)
        .map_err(AppError::Validation)?;
    let _ = state
        .db
        .log_audit("autostart", &json!({ "enabled": info.enabled }));
    tracing::info!(enabled = info.enabled, "autostart changed");
    Ok(Json(info))
}

// ----------------------------------------------------------------- integrations

async fn get_github(State(state): State<AppState>) -> AppResult<Json<GithubInfo>> {
    Ok(Json(github_info(&state)?))
}

async fn patch_github(
    State(state): State<AppState>,
    Json(request): Json<GithubRepoRequest>,
) -> AppResult<Json<GithubInfo>> {
    settings::apply_setting(
        &state.db,
        "integrations.github_default_repo",
        Value::String(request.default_repo),
    )?;
    Ok(Json(github_info(&state)?))
}

async fn save_github_token(
    State(state): State<AppState>,
    Json(request): Json<GithubTokenRequest>,
) -> AppResult<Json<GithubInfo>> {
    let token = validate_secret_input(&request.token, 512)?;
    state.secrets.set_keys(ACCOUNT_GITHUB_TOKEN, &[token])?;
    tracing::info!("GitHub token stored");
    Ok(Json(github_info(&state)?))
}

async fn delete_github_token(State(state): State<AppState>) -> AppResult<Json<GithubInfo>> {
    state.secrets.delete(ACCOUNT_GITHUB_TOKEN)?;
    settings::apply_setting(
        &state.db,
        "integrations.github_default_repo",
        Value::String(String::new()),
    )?;
    Ok(Json(github_info(&state)?))
}

async fn test_github(State(state): State<AppState>) -> AppResult<Json<ActionMessage>> {
    let message = match state.github.whoami().await {
        Ok(user) => {
            let _ = state.db.log_audit("github_test", &json!({ "ok": true }));
            ActionMessage {
                ok: true,
                message: format!("Connected as @{}.", user.login),
            }
        }
        Err(GithubError::NotConfigured) => ActionMessage {
            ok: false,
            message: "No GitHub token saved yet. Paste one first.".to_string(),
        },
        Err(err) => ActionMessage {
            ok: false,
            message: err.to_string(),
        },
    };
    Ok(Json(message))
}

// -------------------------------------------------------------- data & events

async fn export_data(State(state): State<AppState>) -> AppResult<Json<Value>> {
    let settings = Settings::load(&state.db)?;
    let mut conversations = Vec::new();
    for conversation in state.db.list_conversations()? {
        let messages = state.db.list_messages(&conversation.id)?;
        conversations.push(json!({
            "id": conversation.id,
            "title": conversation.title,
            "created_at": conversation.created_at,
            "updated_at": conversation.updated_at,
            "messages": messages,
        }));
    }
    // Deliberately absent: API keys, GitHub token, credential-store payloads.
    Ok(Json(json!({
        "format": "qwark-export-v1",
        "version": APP_VERSION,
        "exported_at": now_iso(),
        "settings": settings.to_json(),
        "conversations": conversations,
        "memories": state.db.list_memories()?,
        "schedules": state.db.list_schedules(true)?,
        "secrets_included": false,
    })))
}

async fn clear_history(
    State(state): State<AppState>,
    Json(request): Json<ClearHistoryRequest>,
) -> AppResult<Json<Value>> {
    if !request.confirm {
        return Err(AppError::validation("Clearing history needs confirmation."));
    }
    let removed = state.db.clear_conversations()?;
    Ok(Json(json!({ "ok": true, "removed": removed })))
}

async fn events(
    State(state): State<AppState>,
) -> Sse<impl futures_util::Stream<Item = Result<SseEvent, Infallible>>> {
    let rx = state.events.subscribe();
    let stream = BroadcastStream::new(rx).filter_map(|message| async move {
        match message {
            Ok(ServerEvent::Notification { schedule }) => {
                let data = json!({ "schedule": schedule }).to_string();
                Some(Ok::<SseEvent, Infallible>(
                    SseEvent::default().event("notification").data(data),
                ))
            }
            // A slow client missed some events; skipping is safe because the UI reloads schedules.
            Err(_) => None,
        }
    });
    Sse::new(stream).keep_alive(
        KeepAlive::new()
            .interval(Duration::from_secs(15))
            .text("keep-alive"),
    )
}
