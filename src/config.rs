//! Local paths and service endpoints. Everything is overridable for tests.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};

use crate::models::APP_VERSION;

pub const DEFAULT_HOST: IpAddr = IpAddr::V4(Ipv4Addr::LOCALHOST);
pub const DEFAULT_PORT: u16 = 7842;
pub const DEFAULT_GROQ_BASE_URL: &str = "https://api.groq.com/openai/v1";
pub const DEFAULT_OPENROUTER_BASE_URL: &str = "https://openrouter.ai/api/v1";
pub const DEFAULT_OPENAI_BASE_URL: &str = "https://api.openai.com/v1";
pub const DEFAULT_OLLAMA_BASE_URL: &str = "http://127.0.0.1:11434/v1";
pub const DEFAULT_GITHUB_API_URL: &str = "https://api.github.com";
pub const DEFAULT_GEO_BASE_URL: &str = "https://geocoding-api.open-meteo.com/v1";
pub const DEFAULT_FORECAST_BASE_URL: &str = "https://api.open-meteo.com/v1";

pub const GROQ_MODEL: &str = "llama-3.3-70b-versatile";
pub const OPENROUTER_MODEL: &str = "meta-llama/llama-3.3-70b-instruct:free";
pub const OLLAMA_MODEL: &str = "qwen3:4b-instruct-2507-q4_K_M";
pub const OPENAI_MODEL: &str = "gpt-4o-mini";

#[derive(Debug, Clone)]
pub struct AppPaths {
    pub data_dir: PathBuf,
    pub db_path: PathBuf,
}

impl AppPaths {
    /// Resolve the data directory: explicit `--data-dir`, then `QWARK_RS_DATA_DIR`,
    /// then the platform default:
    ///
    /// - Windows: `%LOCALAPPDATA%\QwarkRS`
    /// - macOS: `~/Library/Application Support/QwarkRS`
    /// - Linux and other Unix: `$XDG_DATA_HOME/qwark-rs`, else `~/.local/share/QwarkRS`
    pub fn resolve(explicit: Option<&Path>) -> Self {
        let data_dir = if let Some(dir) = explicit {
            dir.to_path_buf()
        } else if let Some(env_dir) =
            std::env::var_os("QWARK_RS_DATA_DIR").filter(|v| !v.is_empty())
        {
            PathBuf::from(env_dir)
        } else {
            default_data_dir()
        };
        Self::from_dir(data_dir)
    }

    pub fn from_dir(data_dir: PathBuf) -> Self {
        let db_path = data_dir.join("qwark.db");
        Self { data_dir, db_path }
    }
}

#[cfg(target_os = "macos")]
fn default_data_dir() -> PathBuf {
    if let Some(home) = std::env::var_os("HOME").filter(|v| !v.is_empty()) {
        return PathBuf::from(home)
            .join("Library")
            .join("Application Support")
            .join("QwarkRS");
    }
    PathBuf::from(".qwark-rs-data")
}

#[cfg(not(target_os = "macos"))]
fn default_data_dir() -> PathBuf {
    if let Some(local) = std::env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty()) {
        return PathBuf::from(local).join("QwarkRS");
    }
    if let Some(xdg) = std::env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()) {
        return PathBuf::from(xdg).join("qwark-rs");
    }
    if let Some(home) = std::env::var_os("HOME").filter(|v| !v.is_empty()) {
        return PathBuf::from(home)
            .join(".local")
            .join("share")
            .join("QwarkRS");
    }
    PathBuf::from(".qwark-rs-data")
}

#[derive(Debug, Clone)]
pub struct Endpoints {
    pub groq_base_url: String,
    pub openrouter_base_url: String,
    pub openai_base_url: String,
    pub ollama_base_url: String,
    pub github_api_url: String,
    pub geocoding_base_url: String,
    pub forecast_base_url: String,
}

fn env_or(name: &str, default: &str) -> String {
    std::env::var(name)
        .ok()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| default.to_string())
        .trim_end_matches('/')
        .to_string()
}

impl Endpoints {
    pub fn from_env() -> Self {
        Self {
            groq_base_url: env_or("QWARK_GROQ_BASE_URL", DEFAULT_GROQ_BASE_URL),
            openrouter_base_url: env_or("QWARK_OPENROUTER_BASE_URL", DEFAULT_OPENROUTER_BASE_URL),
            openai_base_url: env_or("QWARK_OPENAI_BASE_URL", DEFAULT_OPENAI_BASE_URL),
            ollama_base_url: env_or("QWARK_OLLAMA_BASE_URL", DEFAULT_OLLAMA_BASE_URL),
            github_api_url: env_or("QWARK_GITHUB_API_URL", DEFAULT_GITHUB_API_URL),
            geocoding_base_url: env_or("QWARK_GEO_BASE_URL", DEFAULT_GEO_BASE_URL),
            forecast_base_url: env_or("QWARK_FORECAST_BASE_URL", DEFAULT_FORECAST_BASE_URL),
        }
    }
}

/// Bind address; loopback by default. Non-loopback hosts are rejected by `main` unless
/// the operator explicitly passed `--host`, because the API has no login screen.
pub fn socket_addr(host: IpAddr, port: u16) -> SocketAddr {
    SocketAddr::new(host, port)
}

pub fn version_line() -> String {
    format!("Qwark {APP_VERSION}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_join_database_in_data_dir() {
        let paths = AppPaths::from_dir(PathBuf::from("some-dir"));
        assert_eq!(paths.db_path, PathBuf::from("some-dir").join("qwark.db"));
    }

    #[test]
    fn explicit_data_dir_wins() {
        let explicit = PathBuf::from("explicit-dir");
        let paths = AppPaths::resolve(Some(&explicit));
        assert_eq!(paths.data_dir, explicit);
    }
}
