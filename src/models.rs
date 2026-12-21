//! Domain and API types shared by the storage layer, the assistant and HTTP.

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Conversation {
    pub id: String,
    pub title: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Message {
    pub id: String,
    pub conversation_id: String,
    /// `user` or `assistant`.
    pub role: String,
    pub content: String,
    pub meta: Value,
    pub created_at: String,
}

impl Message {
    pub fn is_user(&self) -> bool {
        self.role == "user"
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Memory {
    pub id: String,
    pub content: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ScheduleKind {
    Timer,
    Alarm,
    Reminder,
}

impl ScheduleKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Timer => "timer",
            Self::Alarm => "alarm",
            Self::Reminder => "reminder",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "timer" => Some(Self::Timer),
            "alarm" => Some(Self::Alarm),
            "reminder" => Some(Self::Reminder),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Recurrence {
    Once,
    Daily,
    Weekdays,
}

impl Recurrence {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Once => "once",
            Self::Daily => "daily",
            Self::Weekdays => "weekdays",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "once" => Some(Self::Once),
            "daily" => Some(Self::Daily),
            "weekdays" => Some(Self::Weekdays),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Schedule {
    pub id: String,
    pub kind: ScheduleKind,
    pub label: String,
    /// RFC 3339 UTC timestamp.
    pub due_at: String,
    pub recurrence: Recurrence,
    pub enabled: bool,
    pub fired_at: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PendingAction {
    pub id: String,
    pub conversation_id: String,
    pub kind: String,
    pub payload: Value,
    pub created_at: String,
    pub expires_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VoiceProfile {
    pub id: String,
    pub name: String,
    pub language: String,
    /// Synthesis engine: `piper` for the bundled local neural voices.
    pub kind: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VoiceInput {
    pub value: String,
    pub label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Bootstrap {
    pub version: String,
    pub onboarding_done: bool,
    pub settings: Value,
    pub conversations: Vec<Conversation>,
    pub schedules: Vec<Schedule>,
    pub memories: Vec<Memory>,
    pub voices: Vec<VoiceProfile>,
    pub info: AppInfo,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppInfo {
    pub version: String,
    pub data_dir: String,
    pub db_path: String,
    pub secret_backend: String,
    pub platform: String,
    /// True when the local Piper runtime and voice models were found.
    pub tts_available: bool,
    /// UI language matching the Windows display language (one of the 16 codes).
    pub system_language: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct KeyStatus {
    /// Masked key, never the real value.
    pub mask: String,
    pub last4: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SecretOverview {
    /// True when a saved API key is present in the vault (not an env fallback).
    pub configured: bool,
    /// Masked saved key, never the real value.
    pub key: Option<KeyStatus>,
    pub backend: String,
    pub local_model: String,
    pub local_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AutostartInfo {
    pub enabled: bool,
    pub supported: bool,
    pub path: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SetAutostartRequest {
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GithubInfo {
    pub connected: bool,
    pub token_last4: Option<String>,
    pub default_repo: String,
    pub login: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatRequest {
    pub conversation_id: Option<String>,
    pub text: String,
    /// When set, the user message with this id (and every message after it in the
    /// same conversation) is replaced by this new user message before the reply is
    /// generated. Used by "edit and resend" on an earlier user message.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edit_message_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PatchSettingRequest {
    pub key: String,
    pub value: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OnboardingRequest {
    pub mode: String,
    pub language: String,
    #[serde(default)]
    pub user_name: String,
    #[serde(default)]
    pub address: String,
    #[serde(default)]
    pub address_custom: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AddSecretRequest {
    pub key: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AddMemoryRequest {
    pub content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClearHistoryRequest {
    pub confirm: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GithubRepoRequest {
    pub default_repo: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GithubTokenRequest {
    pub token: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActionMessage {
    pub ok: bool,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatEventConversation {
    pub conversation: Conversation,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatEventUser {
    pub message: Message,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatEventDelta {
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatEventCompleted {
    pub message: Message,
    pub conversation: Conversation,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
}
