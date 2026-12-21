//! Chat orchestrator: persists messages, resolves confirmations, runs local
//! intents, checks emotional tone, and falls back to streamed LLM answers.

pub mod emotions;
pub mod llm;
pub mod prompt;
pub mod replies;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use chrono::{DateTime, Duration, Local, SecondsFormat, Utc};
use rand::Rng;
use serde::Serialize;
use serde_json::{Value, json};
use tokio::sync::mpsc;

use crate::assistant::emotions::Emotion;
use crate::assistant::llm::{LlmChunk, LlmError, LlmRequest};
use crate::command::datetime::{initial_alarm_utc, next_clock_time_utc, parse_utc};
use crate::command::{self, Intent, PowerAction, RandomKind, ReminderWhen, SearchEngine};
use crate::lang::{ReplyLang, reply_lang};
use crate::models::{
    ChatEventCompleted, ChatEventConversation, ChatEventUser, ChatMessage, ChatRequest,
    Conversation, Message, PendingAction, Recurrence, Schedule, ScheduleKind,
};
use crate::settings::Settings;
use crate::state::AppState;

/// How many recent turns are sent to the model as context (user + assistant).
const CONTEXT_MESSAGES: usize = 16;
const MAX_MEMORIES: usize = 200;
const CONFIRM_TTL_SECONDS: i64 = 60;

struct ReplyOutcome {
    text: String,
    meta: Value,
    /// True when the client dropped the SSE connection mid-stream.
    client_gone: bool,
}

impl ReplyOutcome {
    fn text(text: impl Into<String>, kind: &str) -> Self {
        Self {
            text: text.into(),
            meta: json!({ "kind": kind }),
            client_gone: false,
        }
    }

    fn with_meta(text: impl Into<String>, meta: Value) -> Self {
        Self {
            text: text.into(),
            meta,
            client_gone: false,
        }
    }
}

fn stamp(dt: DateTime<Utc>) -> String {
    dt.to_rfc3339_opts(SecondsFormat::Millis, true)
}

fn normalize_for_match(text: &str) -> String {
    text.to_lowercase()
        .replace('ё', "е")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn bare_norm(text: &str) -> String {
    normalize_for_match(text)
        .trim_matches(|c: char| c.is_whitespace() || "?!.,;:¿¡".contains(c))
        .to_string()
}

fn is_confirm(text: &str) -> bool {
    const WORDS: &[&str] = &[
        "подтверждаю",
        "подтверди",
        "подтвердить",
        "да",
        "выполняй",
        "согласен",
        "согласна",
        "ок",
        "окей",
        "хорошо",
        "давай",
        "confirm",
        "yes",
        "yep",
        "do it",
        "go ahead",
        "ok",
        "okay",
        "sure",
        "proceed",
    ];
    WORDS.contains(&bare_norm(text).as_str())
}

fn is_cancel(text: &str) -> bool {
    const WORDS: &[&str] = &[
        "отмена",
        "отмени",
        "нет",
        "не надо",
        "не нужно",
        "стоп",
        "cancel",
        "no",
        "nope",
        "stop",
        "never mind",
        "nevermind",
        "abort",
    ];
    WORDS.contains(&bare_norm(text).as_str())
}

fn make_title(text: &str) -> String {
    let compact = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut out: String = compact.chars().take(56).collect();
    if compact.chars().count() > 56 {
        out.push('…');
    }
    if out.is_empty() {
        "New chat".to_string()
    } else {
        out
    }
}

/// Transport-neutral chat event: the HTTP layer wraps it in SSE, while the desktop
/// shell forwards it to the webview through Tauri events.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatEvent {
    pub name: String,
    pub data: String,
}

impl ChatEvent {
    pub fn json<T: Serialize>(name: &str, payload: &T) -> Option<Self> {
        match serde_json::to_string(payload) {
            Ok(data) => Some(Self {
                name: name.to_string(),
                data,
            }),
            Err(err) => {
                tracing::error!(error = %err, event = name, "could not serialize chat event");
                None
            }
        }
    }
}

/// Channel wrapper that also observes cooperative cancellation. A cancelled chat
/// keeps whatever text was already produced and stops at the next event boundary,
/// just like a browser that pressed Stop and closed its SSE connection.
struct EventSink {
    tx: mpsc::Sender<ChatEvent>,
    cancel: Option<Arc<AtomicBool>>,
}

impl EventSink {
    fn new(tx: mpsc::Sender<ChatEvent>, cancel: Option<Arc<AtomicBool>>) -> Self {
        Self { tx, cancel }
    }

    fn is_cancelled(&self) -> bool {
        self.cancel
            .as_ref()
            .is_some_and(|flag| flag.load(Ordering::Relaxed))
    }

    async fn send<T: Serialize>(&self, event: &str, payload: &T) -> bool {
        if self.is_cancelled() {
            return false;
        }
        let Some(event) = ChatEvent::json(event, payload) else {
            return false;
        };
        self.tx.send(event).await.is_ok()
    }
}

/// Entry point for a chat turn: runs to completion on a background task and pushes
/// events into `tx`. `cancel` lets the desktop shell stop a stream while keeping
/// the partial reply (the HTTP/SSE transport simply drops the receiver instead).
pub async fn handle_chat(
    state: AppState,
    request: ChatRequest,
    tx: mpsc::Sender<ChatEvent>,
    cancel: Option<Arc<AtomicBool>>,
) {
    let sink = EventSink::new(tx, cancel);
    let text = request.text.trim().to_string();
    if text.is_empty() {
        return;
    }
    let settings = match Settings::load(&state.db) {
        Ok(settings) => settings,
        Err(err) => {
            tracing::error!(error = %err, "could not load settings for chat");
            return;
        }
    };

    let existing = request
        .conversation_id
        .as_deref()
        .and_then(|id| state.db.get_conversation(id).ok().flatten());
    // Editing an earlier user message: drop that message and the replies after it
    // in the same conversation, then continue the turn with the new text. A stale
    // or foreign id deletes nothing and simply appends, so no history is lost.
    if let (Some(edit_id), Some(current)) = (request.edit_message_id.as_deref(), existing.as_ref())
    {
        match state.db.truncate_from_user_message(&current.id, edit_id) {
            Ok(true) => {
                if let Err(err) = state.db.delete_pending_for_conversation(&current.id) {
                    tracing::warn!(error = %err, "could not clear pending actions after edit");
                }
                tracing::info!(message_id = %edit_id, "user message edited; later messages replaced");
            }
            Ok(false) => {
                tracing::warn!(message_id = %edit_id, "edit target not found; appending the message instead");
            }
            Err(err) => {
                tracing::error!(error = %err, "could not replace the edited message; appending instead");
            }
        }
    }
    let mut conversation = match existing {
        Some(conversation) => match state.db.get_conversation(&conversation.id) {
            Ok(Some(refreshed)) => refreshed,
            _ => conversation,
        },
        None => match state.db.create_conversation(&make_title(&text)) {
            Ok(conversation) => conversation,
            Err(err) => {
                tracing::error!(error = %err, "could not create conversation");
                return;
            }
        },
    };

    if !sink
        .send(
            "conversation",
            &ChatEventConversation {
                conversation: conversation.clone(),
            },
        )
        .await
    {
        return;
    }

    let user_message = match state
        .db
        .add_message(&conversation.id, "user", &text, &json!({}))
    {
        Ok(message) => message,
        Err(err) => {
            tracing::error!(error = %err, "could not save user message");
            return;
        }
    };
    if !sink
        .send(
            "user",
            &ChatEventUser {
                message: user_message.clone(),
            },
        )
        .await
    {
        return;
    }

    let outcome = process_message(
        &state,
        &settings,
        &conversation,
        &user_message,
        &text,
        &sink,
    )
    .await;
    let client_gone = outcome.client_gone || sink.is_cancelled();
    if client_gone && outcome.text.trim().is_empty() {
        return;
    }
    let content = if outcome.text.trim().is_empty() {
        // Defensive: never persist an empty assistant bubble.
        "I don't have an answer for that yet.".to_string()
    } else {
        outcome.text
    };
    match state
        .db
        .add_message(&conversation.id, "assistant", content.trim(), &outcome.meta)
    {
        Ok(message) => {
            if let Ok(Some(updated)) = state.db.get_conversation(&conversation.id) {
                conversation = updated;
            }
            if !client_gone {
                let _ = sink
                    .send(
                        "completed",
                        &ChatEventCompleted {
                            message,
                            conversation,
                        },
                    )
                    .await;
            }
        }
        Err(err) => tracing::error!(error = %err, "could not save assistant message"),
    }
}

async fn process_message(
    state: &AppState,
    settings: &Settings,
    conversation: &Conversation,
    user_message: &Message,
    text: &str,
    sink: &EventSink,
) -> ReplyOutcome {
    let lang = reply_lang(settings.str_value("speech.comm_language", "auto"), text);

    // 1. Pending confirmations take priority over ordinary intents.
    if let Some(pending) = state.db.latest_pending(&conversation.id).unwrap_or(None) {
        let expired = parse_utc(&pending.expires_at).is_none_or(|at| at <= Utc::now());
        let confirm = is_confirm(text);
        let cancel = is_cancel(text);
        if expired {
            let _ = state.db.delete_pending(&pending.id);
            if confirm || cancel {
                let mut out = ReplyOutcome::text(replies::confirm_expired(lang), "action");
                out.meta = json!({ "kind": "action", "expired": true });
                return out;
            }
            // Anything else falls through to normal routing after dropping the stale action.
        } else if cancel {
            let _ = state.db.delete_pending(&pending.id);
            return ReplyOutcome::with_meta(
                replies::confirm_cancelled(lang),
                json!({ "kind": "action", "cancelled": true }),
            );
        } else if confirm {
            let _ = state.db.delete_pending(&pending.id);
            return execute_confirmed(state, settings, &pending, lang).await;
        } else {
            // A different request implicitly drops the pending action and is processed normally.
            let _ = state.db.delete_pending(&pending.id);
        }
    }

    // 2. Deterministic commands.
    if let Some(intent) = command::parse(text) {
        return execute_intent(state, settings, conversation, intent, lang).await;
    }

    // 3. Emotional tone. Crisis care is always local; ordinary distress respects the empathy setting.
    let emotion = emotions::detect(text);
    match emotion {
        Emotion::Crisis => {
            let name = settings.str_value("persona.user_name", "");
            if let Some(text) = emotions::reply(Emotion::Crisis, lang, Some(name)) {
                return ReplyOutcome::with_meta(
                    text,
                    json!({ "kind": "empathy", "emotion": "crisis" }),
                );
            }
        }
        Emotion::Distress if settings.str_value("persona.empathy", "medium") != "off" => {
            let name = settings.str_value("persona.user_name", "");
            if let Some(text) = emotions::reply(Emotion::Distress, lang, Some(name)) {
                return ReplyOutcome::with_meta(
                    text,
                    json!({ "kind": "empathy", "emotion": "distress" }),
                );
            }
        }
        _ => {}
    }

    // 4. Open-ended question: stream from the first healthy provider.
    let _ = user_message;
    reply_with_llm(state, settings, conversation, lang, sink).await
}

fn confirmation_meta(kind: &str, payload: Value, expires_at: &str) -> Value {
    json!({
        "kind": kind,
        "payload": payload,
        "expires_at": expires_at,
    })
}

async fn execute_intent(
    state: &AppState,
    settings: &Settings,
    conversation: &Conversation,
    intent: Intent,
    lang: ReplyLang,
) -> ReplyOutcome {
    let kind = "command";
    match intent {
        Intent::Greeting => ReplyOutcome::text(prompt::greeting(settings, lang), kind),
        Intent::Help => ReplyOutcome::text(replies::help(lang), kind),
        Intent::WhoAreYou => ReplyOutcome::text(replies::who_are_you(lang), kind),
        Intent::Stop => ReplyOutcome::text(replies::stop(lang), kind),
        Intent::Farewell => ReplyOutcome::text(replies::farewell(lang), kind),
        Intent::Dismiss => ReplyOutcome::text(replies::dismiss(lang), kind),
        Intent::NothingToCancel => ReplyOutcome::text(replies::nothing_to_cancel(lang), kind),
        Intent::Time => ReplyOutcome::text(replies::time_now(lang), kind),
        Intent::Date => ReplyOutcome::text(replies::date_today(lang), kind),
        Intent::Calculate { outcome } => match outcome {
            Ok(value) => ReplyOutcome::text(replies::calc_ok(lang, value), kind),
            Err(err) => ReplyOutcome::text(replies::calc_error(lang, &err), kind),
        },
        Intent::Random { kind: random } => {
            let text = match random {
                RandomKind::Coin => {
                    let heads = rand::thread_rng().gen_bool(0.5);
                    match (lang, heads) {
                        (ReplyLang::Ru, true) => "Орёл.".to_string(),
                        (ReplyLang::Ru, false) => "Решка.".to_string(),
                        (ReplyLang::En, true) => "Heads.".to_string(),
                        (ReplyLang::En, false) => "Tails.".to_string(),
                    }
                }
                RandomKind::Die => {
                    let value: u32 = rand::thread_rng().gen_range(1..=6);
                    replies::dice(lang, value)
                }
                RandomKind::Number { min, max } => {
                    let value: i64 = rand::thread_rng().gen_range(min..=max);
                    replies::random_number(lang, value)
                }
            };
            ReplyOutcome::text(text, kind)
        }
        Intent::TimerCreate { seconds } => {
            let due = Utc::now() + Duration::seconds(seconds);
            let label = replies::duration_compact(seconds, lang);
            match state
                .db
                .add_schedule(ScheduleKind::Timer, &label, &stamp(due), Recurrence::Once)
            {
                Ok(schedule) => ReplyOutcome::with_meta(
                    replies::timer_created(lang, &label, &schedule.due_at),
                    json!({ "kind": "command", "intent": "timer", "schedule_id": schedule.id }),
                ),
                Err(err) => internal_error(lang, err),
            }
        }
        Intent::AlarmCreate {
            hour,
            minute,
            recurrence,
        } => {
            let Some(due) = initial_alarm_utc(hour, minute, recurrence, Local::now()) else {
                return ReplyOutcome::text(
                    match lang {
                        ReplyLang::Ru => "Не получилось поставить будильник на это время.",
                        ReplyLang::En => "I couldn't set an alarm for that time.",
                    },
                    kind,
                );
            };
            let label = format!("{hour:02}:{minute:02}");
            match state
                .db
                .add_schedule(ScheduleKind::Alarm, &label, &stamp(due), recurrence)
            {
                Ok(schedule) => ReplyOutcome::with_meta(
                    replies::alarm_created(lang, &label, recurrence, &schedule.due_at),
                    json!({ "kind": "command", "intent": "alarm", "schedule_id": schedule.id }),
                ),
                Err(err) => internal_error(lang, err),
            }
        }
        Intent::ReminderCreate { when, text } => {
            let due = match when {
                ReminderWhen::InSeconds(seconds) => Some(Utc::now() + Duration::seconds(seconds)),
                ReminderWhen::At {
                    hour,
                    minute,
                    tomorrow,
                } => next_clock_time_utc(hour, minute, tomorrow, Local::now()),
            };
            let Some(due) = due else {
                return ReplyOutcome::text(
                    match lang {
                        ReplyLang::Ru => "Не получилось разобрать время напоминания.",
                        ReplyLang::En => "I couldn't work out when to remind you.",
                    },
                    kind,
                );
            };
            let label = if text.trim().is_empty() {
                replies::default_reminder_label(lang).to_string()
            } else {
                text.trim().to_string()
            };
            match state.db.add_schedule(
                ScheduleKind::Reminder,
                &label,
                &stamp(due),
                Recurrence::Once,
            ) {
                Ok(schedule) => ReplyOutcome::with_meta(
                    replies::reminder_created(lang, &label, &schedule.due_at),
                    json!({ "kind": "command", "intent": "reminder", "schedule_id": schedule.id }),
                ),
                Err(err) => internal_error(lang, err),
            }
        }
        Intent::SchedulesList { kind: filter } => match state.db.list_schedules(false) {
            Ok(all) => {
                let filtered: Vec<Schedule> = all
                    .into_iter()
                    .filter(|s| filter.is_none_or(|k| s.kind == k))
                    .collect();
                ReplyOutcome::text(replies::schedules_list(lang, filter, &filtered), kind)
            }
            Err(err) => internal_error(lang, err),
        },
        Intent::ScheduleCancel { kind: filter, all } => match state.db.list_schedules(false) {
            Ok(rows) => {
                let mut matching: Vec<Schedule> = rows
                    .into_iter()
                    .filter(|s| filter.is_none_or(|k| s.kind == k))
                    .collect();
                if matching.is_empty() {
                    return ReplyOutcome::text(replies::schedule_cancelled(lang, 0, None), kind);
                }
                if all {
                    let mut removed = 0usize;
                    for schedule in &matching {
                        if state.db.delete_schedule(&schedule.id).unwrap_or(false) {
                            removed += 1;
                        }
                    }
                    ReplyOutcome::text(replies::schedule_cancelled(lang, removed, None), kind)
                } else {
                    // Most recently created matching item.
                    matching.sort_by(|a, b| a.created_at.cmp(&b.created_at));
                    let chosen = matching.pop();
                    if let Some(item) = chosen {
                        let _ = state.db.delete_schedule(&item.id);
                        ReplyOutcome::text(replies::schedule_cancelled(lang, 1, Some(&item)), kind)
                    } else {
                        ReplyOutcome::text(replies::schedule_cancelled(lang, 0, None), kind)
                    }
                }
            }
            Err(err) => internal_error(lang, err),
        },
        Intent::Remember { content } => {
            let memories = match state.db.list_memories() {
                Ok(memories) => memories,
                Err(err) => return internal_error(lang, err),
            };
            let needle = normalize_for_match(&content);
            if let Some(existing) = memories
                .iter()
                .find(|m| normalize_for_match(&m.content) == needle)
            {
                return ReplyOutcome::text(
                    replies::already_remembered(lang, &existing.content),
                    kind,
                );
            }
            if memories.len() >= MAX_MEMORIES {
                return ReplyOutcome::text(replies::memory_limit(lang), kind);
            }
            match state.db.add_memory(&content) {
                Ok(memory) => ReplyOutcome::with_meta(
                    replies::remembered(lang, &memory.content),
                    json!({ "kind": "command", "intent": "remember", "memory_id": memory.id }),
                ),
                Err(err) => internal_error(lang, err),
            }
        }
        Intent::Recall => match state.db.list_memories() {
            Ok(memories) if memories.is_empty() => {
                ReplyOutcome::text(replies::memory_empty(lang), kind)
            }
            Ok(memories) => {
                let facts: Vec<String> = memories.into_iter().map(|m| m.content).collect();
                ReplyOutcome::text(replies::memory_list(lang, &facts), kind)
            }
            Err(err) => internal_error(lang, err),
        },
        Intent::ForgetAll => match state.db.list_memories() {
            Ok(memories) if memories.is_empty() => {
                ReplyOutcome::text(replies::forgot_none(lang, true), kind)
            }
            Ok(_) => match state.db.clear_memories() {
                Ok(removed) => ReplyOutcome::text(replies::forgot_all(lang, removed), kind),
                Err(err) => internal_error(lang, err),
            },
            Err(err) => internal_error(lang, err),
        },
        Intent::Forget { query } => match state.db.list_memories() {
            Ok(memories) => {
                let needle = normalize_for_match(&query);
                let mut removed = Vec::new();
                for memory in memories {
                    if !needle.is_empty()
                        && normalize_for_match(&memory.content).contains(&needle)
                        && state.db.delete_memory(&memory.id).unwrap_or(false)
                    {
                        removed.push(memory.content);
                    }
                }
                if removed.is_empty() {
                    ReplyOutcome::text(replies::forgot_none(lang, false), kind)
                } else {
                    ReplyOutcome::text(replies::forgotten(lang, &removed), kind)
                }
            }
            Err(err) => internal_error(lang, err),
        },
        Intent::OpenUrl { url } => match state.system.open_url(&url) {
            Ok(()) => ReplyOutcome::with_meta(
                replies::opening_url(lang, &url),
                json!({ "kind": "command", "intent": "open_url" }),
            ),
            Err(detail) => action_error(lang, &detail, "open_url"),
        },
        Intent::WebSearch { engine, query } => {
            let encoded = urlencoding::encode(&query);
            let (url, label) = match engine {
                SearchEngine::Google => (
                    format!("https://www.google.com/search?q={encoded}"),
                    "Google",
                ),
                SearchEngine::Yandex => (
                    format!("https://yandex.ru/search/?text={encoded}"),
                    "Yandex",
                ),
            };
            match state.system.open_url(&url) {
                Ok(()) => ReplyOutcome::with_meta(
                    replies::searching(lang, label, &query),
                    json!({ "kind": "command", "intent": "web_search" }),
                ),
                Err(detail) => action_error(lang, &detail, "web_search"),
            }
        }
        Intent::OpenApp { app } => match state.system.open_app(app) {
            Ok(()) => ReplyOutcome::with_meta(
                replies::launching_app(lang, app.label()),
                json!({ "kind": "command", "intent": "open_app" }),
            ),
            Err(detail) => action_error(lang, &detail, "open_app"),
        },
        Intent::ClipboardGet => match state.system.clipboard_get() {
            Ok(text) => ReplyOutcome::text(replies::clapboard_get(lang, &text), kind),
            Err(detail) => action_error(lang, &detail, "clipboard_get"),
        },
        Intent::ClipboardSet { text } => match state.system.clipboard_set(&text) {
            Ok(()) => ReplyOutcome::text(replies::clipboard_set(lang), kind),
            Err(detail) => action_error(lang, &detail, "clipboard_set"),
        },
        Intent::Weather { city } => {
            let Some(city) = city.filter(|c| !c.trim().is_empty()) else {
                return ReplyOutcome::with_meta(
                    match lang {
                        ReplyLang::Ru => {
                            "В каком городе посмотреть погоду? Напиши, например: «Погода в Москве»."
                        }
                        ReplyLang::En => "Which city should I check? Try: “Weather in London”.",
                    },
                    json!({ "kind": "command", "intent": "weather" }),
                );
            };
            match state.weather.forecast(&city, lang.code()).await {
                Ok(report) => ReplyOutcome::with_meta(
                    crate::weather::describe(&report, lang),
                    json!({ "kind": "command", "intent": "weather" }),
                ),
                Err(crate::weather::WeatherError::NotFound) => ReplyOutcome::with_meta(
                    match lang {
                        ReplyLang::Ru => {
                            "Не нашёл такой город. Проверь название или напиши его по-английски."
                        }
                        ReplyLang::En => {
                            "I couldn't find that place. Check the spelling or try its English name."
                        }
                    },
                    json!({ "kind": "command", "intent": "weather" }),
                ),
                Err(err) => {
                    tracing::warn!(error = %err, "weather lookup failed");
                    ReplyOutcome::with_meta(
                        match lang {
                            ReplyLang::Ru => {
                                "Сервис погоды сейчас не отвечает. Попробуй чуть позже."
                            }
                            ReplyLang::En => {
                                "The weather service isn't answering right now. Try again in a bit."
                            }
                        },
                        json!({ "kind": "command", "intent": "weather", "error": true, "error_code": "weather_unavailable" }),
                    )
                }
            }
        }
        Intent::Github { action } => {
            execute_github(state, settings, conversation, action, lang).await
        }
        Intent::Power { action } => {
            if matches!(action, PowerAction::Shutdown | PowerAction::Reboot)
                && !settings.bool_value("auto.power_actions", true)
            {
                return ReplyOutcome::text(replies::power_disabled(lang), kind);
            }
            let expires = stamp(Utc::now() + Duration::seconds(CONFIRM_TTL_SECONDS));
            let payload = json!({ "action": action.as_str() });
            match state
                .db
                .replace_pending(&conversation.id, "power", &payload, &expires)
            {
                Ok(_) => ReplyOutcome::with_meta(
                    replies::power_confirm_prompt(lang, action),
                    json!({
                        "kind": "command",
                        "intent": "power",
                        "confirmation": confirmation_meta("power", payload, &expires),
                    }),
                ),
                Err(err) => internal_error(lang, err),
            }
        }
    }
}

async fn execute_github(
    state: &AppState,
    settings: &Settings,
    conversation: &Conversation,
    action: command::GithubAction,
    lang: ReplyLang,
) -> ReplyOutcome {
    use command::GithubAction;
    if !state.github.has_token() {
        return ReplyOutcome::with_meta(
            replies::github_not_connected(lang),
            json!({ "kind": "command", "intent": "github", "configured": false }),
        );
    }
    match action {
        GithubAction::CreateIssue { repo, title } => {
            let repo = repo.filter(|r| !r.trim().is_empty()).or_else(|| {
                let configured = settings
                    .str_value("integrations.github_default_repo", "")
                    .trim();
                (!configured.is_empty()).then(|| configured.to_string())
            });
            let Some(repo) = repo else {
                return ReplyOutcome::text(replies::github_issue_repo_missing(lang), "command");
            };
            let expires = stamp(Utc::now() + Duration::seconds(CONFIRM_TTL_SECONDS));
            let payload = json!({ "repo": repo, "title": title });
            match state
                .db
                .replace_pending(&conversation.id, "github_issue", &payload, &expires)
            {
                Ok(_) => ReplyOutcome::with_meta(
                    replies::github_issue_confirm(lang, &repo, &title),
                    json!({
                        "kind": "command",
                        "intent": "github_issue",
                        "confirmation": confirmation_meta("github_issue", payload, &expires),
                    }),
                ),
                Err(err) => internal_error(lang, err),
            }
        }
        other => {
            let result: Result<(String, &'static str), crate::github::GithubError> = match other {
                GithubAction::WhoAmI => state
                    .github
                    .whoami()
                    .await
                    .map(|u| (replies::github_whoami(lang, &u.login), "github_whoami")),
                GithubAction::Repos => state
                    .github
                    .list_repos(6)
                    .await
                    .map(|repos| (replies::github_repos(lang, &repos), "github_repos")),
                GithubAction::Issues => state
                    .github
                    .list_issues(6)
                    .await
                    .map(|issues| (replies::github_issues(lang, &issues), "github_issues")),
                GithubAction::PullRequests => state
                    .github
                    .list_pull_requests(6)
                    .await
                    .map(|prs| (replies::github_prs(lang, &prs), "github_prs")),
                GithubAction::Notifications => state.github.notifications(6).await.map(|items| {
                    (
                        replies::github_notifications(lang, &items),
                        "github_notifications",
                    )
                }),
                GithubAction::SearchRepos { query } => {
                    state.github.search_repos(&query, 5).await.map(|repos| {
                        (
                            replies::github_repo_search(lang, &query, &repos),
                            "github_search",
                        )
                    })
                }
                GithubAction::CreateIssue { .. } => {
                    return ReplyOutcome::with_meta(
                        replies::github_issue_repo_missing(lang),
                        json!({ "kind": "command", "intent": "github", "error": true }),
                    );
                }
            };
            match result {
                Ok((text, intent)) => {
                    ReplyOutcome::with_meta(text, json!({ "kind": "command", "intent": intent }))
                }
                Err(crate::github::GithubError::NotConfigured) => ReplyOutcome::with_meta(
                    replies::github_not_connected(lang),
                    json!({ "kind": "command", "intent": "github", "configured": false }),
                ),
                Err(err) => {
                    tracing::warn!(error = %err, "GitHub request failed");
                    ReplyOutcome::with_meta(
                        replies::action_failed(lang, &err.to_string()),
                        json!({ "kind": "command", "intent": "github", "error": true, "error_code": "github" }),
                    )
                }
            }
        }
    }
}

async fn execute_confirmed(
    state: &AppState,
    settings: &Settings,
    pending: &PendingAction,
    lang: ReplyLang,
) -> ReplyOutcome {
    match pending.kind.as_str() {
        "power" => {
            let Some(action) = pending
                .payload
                .get("action")
                .and_then(Value::as_str)
                .and_then(PowerAction::parse)
            else {
                return ReplyOutcome::with_meta(
                    replies::confirm_cancelled(lang),
                    json!({ "kind": "action", "error": true }),
                );
            };
            if matches!(action, PowerAction::Shutdown | PowerAction::Reboot)
                && !settings.bool_value("auto.power_actions", true)
            {
                return ReplyOutcome::with_meta(
                    replies::power_disabled(lang),
                    json!({ "kind": "action", "error": true, "error_code": "power_disabled" }),
                );
            }
            let result = state.system.power(action);
            let _ = state.db.log_audit(
                "power",
                &json!({ "action": action.as_str(), "ok": result.is_ok() }),
            );
            match result {
                Ok(()) => ReplyOutcome::with_meta(
                    replies::power_done(lang, action),
                    json!({ "kind": "action", "confirmed": true, "intent": "power", "action": action.as_str() }),
                ),
                Err(detail) => ReplyOutcome::with_meta(
                    replies::action_failed(lang, &detail),
                    json!({ "kind": "action", "confirmed": true, "intent": "power", "error": true }),
                ),
            }
        }
        "github_issue" => {
            let repo = pending
                .payload
                .get("repo")
                .and_then(Value::as_str)
                .unwrap_or("");
            let title = pending
                .payload
                .get("title")
                .and_then(Value::as_str)
                .unwrap_or("");
            if repo.is_empty() || title.is_empty() {
                return ReplyOutcome::with_meta(
                    replies::confirm_cancelled(lang),
                    json!({ "kind": "action", "error": true }),
                );
            }
            let result = state.github.create_issue(repo, title).await;
            let _ = state.db.log_audit(
                "github_issue",
                &json!({ "repo": repo, "ok": result.is_ok() }),
            );
            match result {
                Ok(created) => ReplyOutcome::with_meta(
                    replies::github_issue_created(lang, &created.title, &created.url),
                    json!({ "kind": "action", "confirmed": true, "intent": "github_issue" }),
                ),
                Err(crate::github::GithubError::NotConfigured) => ReplyOutcome::with_meta(
                    replies::github_not_connected(lang),
                    json!({ "kind": "action", "error": true }),
                ),
                Err(err) => ReplyOutcome::with_meta(
                    replies::action_failed(lang, &err.to_string()),
                    json!({ "kind": "action", "error": true, "error_code": "github" }),
                ),
            }
        }
        _ => ReplyOutcome::with_meta(
            replies::confirm_cancelled(lang),
            json!({ "kind": "action", "error": true }),
        ),
    }
}

fn internal_error(lang: ReplyLang, err: crate::error::AppError) -> ReplyOutcome {
    tracing::error!(error = %err, "command handler failed");
    ReplyOutcome::with_meta(
        match lang {
            ReplyLang::Ru => {
                "Не получилось выполнить команду: локальное хранилище ответило ошибкой. Попробуй ещё раз."
            }
            ReplyLang::En => {
                "I couldn't complete that command because the local store returned an error. Please try again."
            }
        },
        json!({ "kind": "command", "error": true, "error_code": "internal" }),
    )
}

fn action_error(lang: ReplyLang, detail: &str, intent: &str) -> ReplyOutcome {
    ReplyOutcome::with_meta(
        replies::action_failed(lang, detail),
        json!({ "kind": "command", "intent": intent, "error": true, "error_code": "action_failed" }),
    )
}

fn llm_error_message(lang: ReplyLang, error: &LlmError) -> String {
    match (lang, error) {
        (ReplyLang::Ru, LlmError::NoProvider(_)) => {
            "Не получилось получить ответ: ни ключ, ни локальная модель не ответили. Проверь ключ в «Настройки → Модели и ключи» или запусти локальную модель на этом компьютере.".to_string()
        }
        (ReplyLang::Ru, LlmError::Stream(_)) => {
            "Ответ оборвался на середине. Попробуй отправить вопрос ещё раз.".to_string()
        }
        (ReplyLang::Ru, LlmError::Http(_)) => {
            "Сервис ответил ошибкой. Попробуй ещё раз чуть позже или проверь ключ в настройках.".to_string()
        }
        (ReplyLang::Ru, LlmError::UnknownProvider(_)) => {
            "Этот способ подключения не поддерживается. Проверь ключ в настройках.".to_string()
        }
        (ReplyLang::En, LlmError::NoProvider(_)) => {
            "I couldn't get an answer from your API key or the local model. Check the key in Settings → Models & keys, or start the local model on this computer.".to_string()
        }
        (ReplyLang::En, LlmError::Stream(_)) => {
            "The answer was cut off mid-stream. Try sending your question again.".to_string()
        }
        (ReplyLang::En, LlmError::Http(_)) => {
            "The service returned an error. Try again in a moment, or check your key in settings.".to_string()
        }
        (ReplyLang::En, LlmError::UnknownProvider(_)) => {
            "That connection type isn't supported. Check your key in settings.".to_string()
        }
    }
}

async fn reply_with_llm(
    state: &AppState,
    settings: &Settings,
    conversation: &Conversation,
    lang: ReplyLang,
    sink: &EventSink,
) -> ReplyOutcome {
    let order = state.llm.chat_order();
    let memories = state.db.list_memories().unwrap_or_default();
    let history = state
        .db
        .recent_messages(&conversation.id, CONTEXT_MESSAGES)
        .unwrap_or_default();
    let mut messages = vec![ChatMessage {
        role: "system".to_string(),
        content: prompt::system_prompt(settings, &memories),
    }];
    for message in history {
        if (message.role == "user" || message.role == "assistant")
            && !message.content.trim().is_empty()
        {
            messages.push(ChatMessage {
                role: message.role,
                content: message.content,
            });
        }
    }

    let stream = match state.llm.open_chat(LlmRequest { order, messages }).await {
        Ok(stream) => stream,
        Err(err) => {
            tracing::warn!(error = %err, "could not open LLM stream");
            return ReplyOutcome::with_meta(
                llm_error_message(lang, &err),
                json!({ "kind": "chat", "error": true, "error_code": err.code() }),
            );
        }
    };

    let mut rx = stream.rx;
    let mut provider: Option<String> = None;
    let mut text = String::new();
    let mut failure: Option<LlmError> = None;
    let mut client_gone = false;
    while let Some(item) = rx.recv().await {
        match item {
            Ok(LlmChunk::Provider(id)) => provider = Some(id),
            Ok(LlmChunk::Delta(delta)) => {
                text.push_str(&delta);
                if !sink.send("delta", &json!({ "text": delta })).await {
                    client_gone = true;
                    break;
                }
            }
            Err(err) => {
                failure = Some(err);
                break;
            }
        }
    }
    // Dropping the receiver tells the provider task (if still running) to stop at its next send.
    drop(rx);

    let cleaned = text.trim().to_string();
    if client_gone || sink.is_cancelled() {
        // Client pressed Stop, closed the tab or the desktop shell cancelled: persist
        // whatever was produced so far, quietly.
        let meta = json!({
            "kind": "chat",
            "provider": provider,
            "stopped": true,
        });
        return ReplyOutcome {
            text: cleaned,
            meta,
            client_gone: true,
        };
    }
    if cleaned.is_empty() {
        let err = failure
            .unwrap_or_else(|| LlmError::NoProvider("empty response from provider".to_string()));
        tracing::warn!(error = %err, "LLM produced no content");
        return ReplyOutcome::with_meta(
            llm_error_message(lang, &err),
            json!({ "kind": "chat", "error": true, "error_code": err.code() }),
        );
    }
    match failure {
        Some(err) => ReplyOutcome::with_meta(
            cleaned,
            json!({
                "kind": "chat",
                "provider": provider,
                "error": true,
                "error_code": err.code(),
                "interrupted": true,
            }),
        ),
        None => ReplyOutcome::with_meta(cleaned, json!({ "kind": "chat", "provider": provider })),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_are_short_single_line_excerpts() {
        assert_eq!(make_title("  hello   world \n again "), "hello world again");
        let long = "x".repeat(80);
        let title = make_title(&long);
        assert_eq!(title.chars().count(), 57);
        assert!(title.ends_with('…'));
    }

    #[test]
    fn confirmation_words_are_exact_and_punctuation_tolerant() {
        assert!(is_confirm("Подтверждаю!"));
        assert!(is_confirm("  yes. "));
        assert!(is_cancel("Отмена?"));
        assert!(!is_confirm("да, но сначала..."));
        assert!(!is_cancel("нет проблем, расскажи"));
    }
}
