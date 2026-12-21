//! Shared application state and the notification event type.

use std::sync::Arc;

use reqwest::Client;
use serde::{Deserialize, Serialize};
use tokio::sync::broadcast;

use crate::assistant::llm::{Llm, LlmClient};
use crate::autostart::{Autostart, RealAutostart};
use crate::config::{AppPaths, Endpoints};
use crate::db::Database;
use crate::error::{AppError, AppResult};
use crate::github::GithubClient;
use crate::models::{APP_VERSION, Schedule};
use crate::secrets::SecretStore;
use crate::system::{RealSystem, SystemAdapter};
use crate::tts::TtsEngine;
use crate::weather::{OpenMeteo, Weather};

/// Events pushed to the browser over `GET /api/events`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerEvent {
    Notification { schedule: Schedule },
}

#[derive(Clone)]
pub struct AppState {
    pub db: Database,
    pub secrets: Arc<dyn SecretStore>,
    pub llm: Arc<dyn Llm>,
    pub system: Arc<dyn SystemAdapter>,
    pub weather: Arc<dyn Weather>,
    pub github: Arc<GithubClient>,
    pub autostart: Arc<dyn Autostart>,
    pub tts: Arc<TtsEngine>,
    pub events: broadcast::Sender<ServerEvent>,
    pub paths: AppPaths,
    pub endpoints: Endpoints,
    pub http: Client,
}

pub struct AppDeps {
    pub db: Database,
    pub secrets: Arc<dyn SecretStore>,
    pub llm: Arc<dyn Llm>,
    pub system: Arc<dyn SystemAdapter>,
    pub weather: Arc<dyn Weather>,
    pub github: Arc<GithubClient>,
    pub autostart: Arc<dyn Autostart>,
    pub tts: Arc<TtsEngine>,
    pub paths: AppPaths,
    pub endpoints: Endpoints,
    pub http: Client,
}

impl AppState {
    pub fn from_deps(deps: AppDeps) -> Self {
        let (events, _) = broadcast::channel(64);
        Self {
            db: deps.db,
            secrets: deps.secrets,
            llm: deps.llm,
            system: deps.system,
            weather: deps.weather,
            github: deps.github,
            autostart: deps.autostart,
            tts: deps.tts,
            events,
            paths: deps.paths,
            endpoints: deps.endpoints,
            http: deps.http,
        }
    }

    /// Production wiring: SQLite on disk, real OS integrations, real HTTP client.
    pub fn production(
        paths: AppPaths,
        secrets: Arc<dyn SecretStore>,
        endpoints: Endpoints,
    ) -> AppResult<Self> {
        let db = Database::open(&paths.db_path)?;
        // First launch on a fresh database follows the Windows display language.
        if let Err(err) = crate::settings::seed_system_language(&db, crate::lang::system_language())
        {
            tracing::warn!(error = %err, "could not seed the system language");
        }
        let http = build_http_client()?;
        let llm: Arc<dyn Llm> = Arc::new(LlmClient::new(
            http.clone(),
            secrets.clone(),
            endpoints.clone(),
        ));
        let github = Arc::new(GithubClient::new(
            http.clone(),
            endpoints.github_api_url.clone(),
            secrets.clone(),
        ));
        let weather: Arc<dyn Weather> = Arc::new(OpenMeteo::new(http.clone(), endpoints.clone()));
        Ok(Self::from_deps(AppDeps {
            db,
            secrets,
            llm,
            system: Arc::new(RealSystem),
            weather,
            github,
            autostart: Arc::new(RealAutostart),
            tts: Arc::new(TtsEngine::discover()),
            paths,
            endpoints,
            http,
        }))
    }
}

/// One HTTP client shared by all outbound calls; short connect timeout, no
/// whole-request timeout so streamed LLM answers are not cut off.
pub fn build_http_client() -> AppResult<Client> {
    Client::builder()
        .connect_timeout(std::time::Duration::from_secs(6))
        .user_agent(format!("Qwark/{}", APP_VERSION))
        .build()
        .map_err(|e| AppError::internal(format!("could not initialize HTTP client: {e}")))
}
