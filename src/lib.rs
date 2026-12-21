//! Qwark Rust rebuild — local-first desktop companion.
//!
//! Layers: `db` (SQLite) → `settings` / `secrets` → `command` (deterministic
//! intents) → `assistant` (orchestrator + LLM fallback) → `api` (axum) → embedded
//! `web/` UI. Native actions sit behind the `SystemAdapter` trait.

pub mod api;
pub mod assets;
pub mod assistant;
pub mod autostart;
pub mod command;
pub mod config;
pub mod db;
pub mod error;
pub mod github;
pub mod lang;
pub mod models;
pub mod scheduler;
pub mod secrets;
pub mod settings;
pub mod state;
pub mod system;
pub mod tts;
pub mod voices;
pub mod weather;

pub use api::router;
pub use state::AppState;
