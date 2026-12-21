//! Settings: defaults, validation, linked values, onboarding and persistence.
//! SQLite is the source of truth; callers load a fresh `Settings` after edits.

use std::collections::HashMap;

use serde_json::{Map, Value, json};
use uuid::Uuid;

use crate::db::Database;
use crate::error::{AppError, AppResult};
use crate::lang::{LANG_CODES, is_lang_code};
use crate::models::OnboardingRequest;
use crate::voices::{default_voice_for, voice_by_id};

pub const KEY_ONBOARDING_DONE: &str = "onboarding.done";
pub const KEY_ONBOARDING_MODE: &str = "onboarding.mode";
pub const KEY_DEVICE_ID: &str = "device.id";

#[derive(Debug, Clone)]
pub struct Settings {
    values: Map<String, Value>,
}

impl Settings {
    pub fn load(db: &Database) -> AppResult<Self> {
        let stored = db.all_settings()?;
        let mut values = defaults();
        for (key, value) in stored {
            if key == KEY_DEVICE_ID {
                if let Some(id) = value.as_str().filter(|s| !s.is_empty()) {
                    values.insert(key, Value::String(id.to_string()));
                }
                continue;
            }
            if key == KEY_ONBOARDING_DONE {
                if let Some(done) = value.as_bool() {
                    values.insert(key, Value::Bool(done));
                }
                continue;
            }
            if key == KEY_ONBOARDING_MODE {
                if matches!(value.as_str(), Some("local" | "keys")) {
                    values.insert(key, value);
                }
                continue;
            }
            if !values.contains_key(&key) || !is_editable(&key) {
                continue;
            }
            match validate_editable(&key, value) {
                Ok(clean) => {
                    values.insert(key, clean);
                }
                Err(_) => tracing::warn!(%key, "ignoring invalid stored setting"),
            }
        }
        if values
            .get(KEY_DEVICE_ID)
            .and_then(Value::as_str)
            .is_none_or(str::is_empty)
        {
            let id = Uuid::new_v4().to_string();
            db.set_setting(KEY_DEVICE_ID, &Value::String(id.clone()))?;
            values.insert(KEY_DEVICE_ID.to_string(), Value::String(id));
        }
        let mut settings = Self { values };
        settings.repair_voice_consistency();
        Ok(settings)
    }

    fn repair_voice_consistency(&mut self) {
        let lang = self.str_value("speech.voice_language", "en").to_string();
        let voice = self.str_value("speech.voice", "").to_string();
        let valid = voice_by_id(&voice).is_some_and(|v| v.language == lang);
        if !valid {
            let fallback = default_voice_for(&lang)
                .or_else(|| default_voice_for("en"))
                .map(|v| v.id)
                .unwrap_or_else(|| "en-ryan".to_string());
            self.values
                .insert("speech.voice".to_string(), Value::String(fallback));
        }
    }

    pub fn get(&self, key: &str) -> Option<&Value> {
        self.values.get(key)
    }

    pub fn str_value<'a>(&'a self, key: &str, default: &'a str) -> &'a str {
        self.values
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or(default)
    }

    pub fn bool_value(&self, key: &str, default: bool) -> bool {
        self.values
            .get(key)
            .and_then(Value::as_bool)
            .unwrap_or(default)
    }

    pub fn i64_value(&self, key: &str, default: i64) -> i64 {
        self.values
            .get(key)
            .and_then(Value::as_i64)
            .unwrap_or(default)
    }

    pub fn onboarding_done(&self) -> bool {
        self.bool_value(KEY_ONBOARDING_DONE, false)
    }

    pub fn to_json(&self) -> Value {
        Value::Object(self.values.clone())
    }
}

pub fn defaults() -> Map<String, Value> {
    let mut m = Map::new();
    let mut put = |k: &str, v: Value| {
        m.insert(k.to_string(), v);
    };
    put(KEY_ONBOARDING_DONE, json!(false));
    put(KEY_ONBOARDING_MODE, json!("local"));
    put(KEY_DEVICE_ID, json!(""));
    // Persona
    put("persona.user_name", json!(""));
    put("persona.address", json!("neutral"));
    put("persona.address_custom", json!(""));
    put("persona.greeting_policy", json!("always"));
    put("persona.empathy", json!("medium"));
    put("persona.humor", json!("light"));
    put("persona.brevity", json!("short"));
    put("persona.extra", json!(""));
    // Appearance
    put("ui.theme", json!("system"));
    put("ui.interface_language", json!("en"));
    put("ui.text_size", json!("medium"));
    put("ui.power_save", json!(false));
    put("ui.collapse_timer", json!(0));
    // Speech — English neural voice selected, but system volume starts at 0 (silent).
    put("speech.comm_language", json!("auto"));
    put("speech.recognition_language", json!("auto"));
    put("speech.voice_language", json!("en"));
    put("speech.voice", json!("en-ryan"));
    put("speech.volume", json!(0));
    put("speech.muted", json!(false));
    put("speech.input_device", json!(""));
    put("speech.mic_gain", json!(100));
    put("speech.mic_sens", json!(100));
    put("speech.mic_denoise", json!("off"));
    put("speech.chime", json!(true));
    put("speech.barge_in", json!(false));
    // Automation permissions
    put("auto.power_actions", json!(true));
    put("auto.allow_input", json!(true));
    put("auto.allow_executables", json!(true));
    // Integrations (non-secret config; token itself lives in the OS vault)
    put("integrations.github_default_repo", json!(""));
    m
}

/// Keys that may be changed through the generic settings endpoint.
pub fn is_editable(key: &str) -> bool {
    !matches!(
        key,
        KEY_ONBOARDING_DONE | KEY_ONBOARDING_MODE | KEY_DEVICE_ID
    ) && defaults().contains_key(key)
}

fn expect_bool(key: &str, value: &Value) -> AppResult<Value> {
    value
        .as_bool()
        .map(Value::Bool)
        .ok_or_else(|| AppError::validation(format!("{key} expects true or false")))
}

fn expect_string(key: &str, value: &Value, max_chars: usize, trim: bool) -> AppResult<Value> {
    let raw = value
        .as_str()
        .ok_or_else(|| AppError::validation(format!("{key} expects text")))?;
    let text = if trim { raw.trim() } else { raw };
    if text.chars().count() > max_chars {
        return Err(AppError::validation(format!(
            "{key} must be at most {max_chars} characters"
        )));
    }
    if text
        .chars()
        .any(|c| c.is_control() && c != '\n' && c != '\t')
    {
        return Err(AppError::validation(format!(
            "{key} contains control characters"
        )));
    }
    Ok(Value::String(text.to_string()))
}

fn expect_one_of(key: &str, value: &Value, allowed: &[&str]) -> AppResult<Value> {
    let text = value
        .as_str()
        .ok_or_else(|| AppError::validation(format!("{key} expects a text option")))?;
    if !allowed.contains(&text) {
        return Err(AppError::validation(format!(
            "{key} has an unsupported value: {text}"
        )));
    }
    Ok(Value::String(text.to_string()))
}

fn expect_int_range(key: &str, value: &Value, min: i64, max: i64) -> AppResult<Value> {
    let n = value
        .as_i64()
        .ok_or_else(|| AppError::validation(format!("{key} expects a whole number")))?;
    if !(min..=max).contains(&n) {
        return Err(AppError::validation(format!(
            "{key} must be between {min} and {max}"
        )));
    }
    Ok(Value::Number(n.into()))
}

fn validate_repo(value: &Value) -> AppResult<Value> {
    let text = value
        .as_str()
        .ok_or_else(|| AppError::validation("Repository must be text like owner/name"))?
        .trim();
    if text.is_empty() {
        return Ok(Value::String(String::new()));
    }
    let valid = text.len() <= 140
        && text.split_once('/').is_some_and(|(owner, repo)| {
            !owner.is_empty()
                && !repo.is_empty()
                && !repo.contains('/')
                && owner
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.')
                && repo
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.')
        });
    if !valid {
        return Err(AppError::validation("Repository must look like owner/name"));
    }
    Ok(Value::String(text.to_string()))
}

/// Validate and canonicalise a value for an editable setting key.
pub fn validate_editable(key: &str, value: Value) -> AppResult<Value> {
    match key {
        "persona.user_name" => expect_string(key, &value, 80, true),
        "persona.address" => expect_one_of(key, &value, &["neutral", "name", "ty", "vy", "custom"]),
        "persona.address_custom" => expect_string(key, &value, 80, true),
        "persona.greeting_policy" => {
            expect_one_of(key, &value, &["always", "once_day", "first", "never"])
        }
        "persona.empathy" => expect_one_of(key, &value, &["high", "medium", "off"]),
        "persona.humor" => expect_one_of(key, &value, &["light", "none", "more"]),
        "persona.brevity" => expect_one_of(key, &value, &["short", "medium", "detailed"]),
        "persona.extra" => expect_string(key, &value, 800, true),
        "ui.theme" => expect_one_of(key, &value, &["system", "light", "dark"]),
        "ui.interface_language" => {
            let code = value
                .as_str()
                .filter(|s| is_lang_code(s))
                .ok_or_else(|| AppError::validation("Unsupported interface language"))?;
            Ok(Value::String(code.to_string()))
        }
        "ui.text_size" => expect_one_of(key, &value, &["small", "medium", "large"]),
        "ui.power_save" => expect_bool(key, &value),
        "ui.collapse_timer" => {
            let n = expect_int_range(key, &value, 0, 120)?;
            if ![0, 15, 30, 60, 120].contains(&n.as_i64().unwrap_or(0)) {
                return Err(AppError::validation(
                    "Collapse timer must be 0, 15, 30, 60 or 120 seconds",
                ));
            }
            Ok(n)
        }
        "speech.comm_language" | "speech.recognition_language" => {
            let code = value
                .as_str()
                .filter(|s| *s == "auto" || is_lang_code(s))
                .ok_or_else(|| AppError::validation("Unsupported language option"))?;
            Ok(Value::String(code.to_string()))
        }
        "speech.voice_language" => {
            let code = value
                .as_str()
                .filter(|s| LANG_CODES.contains(s))
                .ok_or_else(|| AppError::validation("Unsupported voice language"))?;
            Ok(Value::String(code.to_string()))
        }
        "speech.voice" => {
            let id = value
                .as_str()
                .filter(|id| voice_by_id(id).is_some())
                .ok_or_else(|| AppError::validation("Unknown voice profile"))?;
            Ok(Value::String(id.to_string()))
        }
        "speech.volume" => expect_int_range(key, &value, 0, 100),
        "speech.muted" | "speech.chime" | "speech.barge_in" => expect_bool(key, &value),
        "speech.input_device" => expect_string(key, &value, 200, true),
        "speech.mic_gain" => expect_int_range(key, &value, 0, 300),
        "speech.mic_sens" => expect_int_range(key, &value, 30, 250),
        "speech.mic_denoise" => expect_one_of(key, &value, &["off", "low", "high"]),
        "auto.power_actions" | "auto.allow_input" | "auto.allow_executables" => {
            expect_bool(key, &value)
        }
        "integrations.github_default_repo" => validate_repo(&value),
        _ => Err(AppError::validation(format!("Unknown setting: {key}"))),
    }
}

/// Validate one setting, apply linked effects, persist, and return fresh settings
/// plus the canonical value of the requested key.
pub fn apply_setting(db: &Database, key: &str, value: Value) -> AppResult<(Settings, Value)> {
    if !is_editable(key) {
        return Err(AppError::validation(format!(
            "That setting is read-only or unknown: {key}"
        )));
    }
    let clean = validate_editable(key, value)?;
    let mut pairs: Vec<(String, Value)> = vec![(key.to_string(), clean.clone())];
    match key {
        "speech.voice_language" => {
            let lang = clean.as_str().unwrap_or("en");
            if let Some(voice) = default_voice_for(lang) {
                pairs.push(("speech.voice".to_string(), Value::String(voice.id)));
            }
        }
        "speech.voice" => {
            let id = clean.as_str().unwrap_or_default();
            if let Some(profile) = voice_by_id(id) {
                pairs.push((
                    "speech.voice_language".to_string(),
                    Value::String(profile.language),
                ));
            }
        }
        _ => {}
    }
    db.set_settings(&pairs)?;
    let settings = Settings::load(db)?;
    Ok((settings, clean))
}

/// Apply the onboarding choices atomically.
pub fn complete_onboarding(db: &Database, req: &OnboardingRequest) -> AppResult<Settings> {
    if !matches!(req.mode.as_str(), "local" | "keys") {
        return Err(AppError::validation("Choose local mode or your own keys"));
    }
    if !is_lang_code(&req.language) {
        return Err(AppError::validation("Unsupported language"));
    }
    let name = req.user_name.trim();
    if name.chars().count() > 80 {
        return Err(AppError::validation("Name must be at most 80 characters"));
    }
    let address = if req.address.trim().is_empty() {
        "neutral"
    } else {
        req.address.trim()
    };
    if !["neutral", "name", "ty", "vy", "custom"].contains(&address) {
        return Err(AppError::validation("Unsupported address style"));
    }
    let custom = req.address_custom.trim();
    if address == "custom" && custom.is_empty() {
        return Err(AppError::validation(
            "Write how Qwark should address you, or pick another style.",
        ));
    }
    if custom.chars().count() > 80 {
        return Err(AppError::validation(
            "Custom address must be at most 80 characters",
        ));
    }
    let voice = default_voice_for(&req.language)
        .map(|v| v.id)
        .unwrap_or_else(|| "en-ryan".to_string());
    let pairs: Vec<(String, Value)> = vec![
        (KEY_ONBOARDING_DONE.to_string(), json!(true)),
        (KEY_ONBOARDING_MODE.to_string(), json!(req.mode)),
        ("persona.user_name".to_string(), json!(name)),
        ("persona.address".to_string(), json!(address)),
        (
            "persona.address_custom".to_string(),
            json!(if address == "custom" { custom } else { "" }),
        ),
        ("ui.interface_language".to_string(), json!(req.language)),
        ("speech.comm_language".to_string(), json!("auto")),
        ("speech.recognition_language".to_string(), json!("auto")),
        ("speech.voice_language".to_string(), json!(req.language)),
        ("speech.voice".to_string(), json!(voice)),
    ];
    db.set_settings(&pairs)?;
    Settings::load(db)
}

pub fn reset_onboarding(db: &Database) -> AppResult<()> {
    db.set_setting(KEY_ONBOARDING_DONE, &Value::Bool(false))
}

/// On a brand-new database, start in the Windows display language when Qwark
/// has UI copy for it (and pick that language's default voice). Does nothing
/// once a language or onboarding result is stored, so later user choices win.
pub fn seed_system_language(db: &Database, language: &str) -> AppResult<bool> {
    let Some(code) = LANG_CODES.iter().find(|known| **known == language) else {
        return Ok(false);
    };
    let stored = db.all_settings()?;
    if stored.contains_key("ui.interface_language") || stored.contains_key(KEY_ONBOARDING_DONE) {
        return Ok(false);
    }
    let voice = default_voice_for(code)
        .map(|profile| profile.id)
        .unwrap_or_else(|| "en-ryan".to_string());
    db.set_settings(&[
        ("ui.interface_language".to_string(), json!(code)),
        ("speech.voice_language".to_string(), json!(code)),
        ("speech.voice".to_string(), json!(voice)),
    ])?;
    Ok(true)
}

/// Load a settings snapshot directly into a map (used by tests/export).
pub fn snapshot(db: &Database) -> AppResult<HashMap<String, Value>> {
    Ok(Settings::load(db)?.values.into_iter().collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db() -> Database {
        Database::open_in_memory().expect("in-memory database")
    }

    #[test]
    fn first_load_creates_device_id_and_defaults() {
        let db = db();
        let s = Settings::load(&db).unwrap();
        assert!(!s.onboarding_done());
        assert_eq!(s.str_value("ui.theme", "?"), "system");
        assert_eq!(s.str_value("ui.interface_language", "?"), "en");
        assert_eq!(s.str_value("speech.voice_language", "?"), "en");
        assert_eq!(s.str_value("speech.voice", "?"), "en-ryan");
        assert_eq!(s.i64_value("speech.volume", -1), 0);
        assert_eq!(s.str_value("speech.comm_language", "?"), "auto");
        let id1 = s.str_value(KEY_DEVICE_ID, "").to_string();
        let s2 = Settings::load(&db).unwrap();
        assert_eq!(id1, s2.str_value(KEY_DEVICE_ID, ""));
        assert!(Uuid::parse_str(&id1).is_ok());
    }

    #[test]
    fn editable_settings_reject_bad_values() {
        let db = db();
        let err = apply_setting(&db, "ui.theme", json!("neon")).unwrap_err();
        assert!(matches!(err, AppError::Validation(_)));
        let err = apply_setting(&db, "speech.volume", json!(101)).unwrap_err();
        assert!(matches!(err, AppError::Validation(_)));
        let err = apply_setting(&db, "ui.interface_language", json!("xx")).unwrap_err();
        assert!(matches!(err, AppError::Validation(_)));
        let err = apply_setting(&db, "onboarding.done", json!(true)).unwrap_err();
        assert!(matches!(err, AppError::Validation(_)));
        let err = apply_setting(&db, "nope", json!(1)).unwrap_err();
        assert!(matches!(err, AppError::Validation(_)));
        let err = apply_setting(&db, "integrations.github_default_repo", json!("not a repo"))
            .unwrap_err();
        assert!(matches!(err, AppError::Validation(_)));
    }

    #[test]
    fn voice_and_language_stay_consistent() {
        let db = db();
        let (s, _) = apply_setting(&db, "speech.voice_language", json!("ja")).unwrap();
        assert_eq!(s.str_value("speech.voice", ""), "ja-captain");
        let (s, _) = apply_setting(&db, "speech.voice", json!("en-amy")).unwrap();
        assert_eq!(s.str_value("speech.voice_language", ""), "en");
        assert_eq!(s.str_value("speech.voice", ""), "en-amy");
        // Every one of the 16 languages resolves to a real voice.
        for lang in LANG_CODES {
            let (s, _) = apply_setting(&db, "speech.voice_language", json!(lang)).unwrap();
            let voice = s.str_value("speech.voice", "");
            assert_eq!(voice_by_id(voice).unwrap().language, lang, "{lang}");
        }
        let err = apply_setting(&db, "speech.voice", json!("does-not-exist")).unwrap_err();
        assert!(matches!(err, AppError::Validation(_)));
    }

    #[test]
    fn text_settings_are_trimmed_and_bounded() {
        let db = db();
        let (s, value) = apply_setting(&db, "persona.user_name", json!("  Ivan  ")).unwrap();
        assert_eq!(value, json!("Ivan"));
        assert_eq!(s.str_value("persona.user_name", ""), "Ivan");
        let err = apply_setting(&db, "persona.extra", json!("x".repeat(801))).unwrap_err();
        assert!(matches!(err, AppError::Validation(_)));
    }

    #[test]
    fn onboarding_flow_validates_and_applies_choices() {
        let db = db();
        let bad = OnboardingRequest {
            mode: "local".into(),
            language: "ru".into(),
            user_name: "Иван".into(),
            address: "custom".into(),
            address_custom: "  ".into(),
        };
        assert!(complete_onboarding(&db, &bad).is_err());
        let req = OnboardingRequest {
            mode: "keys".into(),
            language: "es".into(),
            user_name: "  Ana ".into(),
            address: "name".into(),
            address_custom: "ignored".into(),
        };
        let s = complete_onboarding(&db, &req).unwrap();
        assert!(s.onboarding_done());
        assert_eq!(s.str_value("ui.interface_language", ""), "es");
        assert_eq!(s.str_value("speech.voice", ""), "es-dave");
        assert_eq!(s.str_value("speech.voice_language", ""), "es");
        assert_eq!(s.str_value("persona.user_name", ""), "Ana");
        assert_eq!(s.str_value("persona.address_custom", ""), "");
        assert_eq!(s.str_value(KEY_ONBOARDING_MODE, ""), "keys");
        reset_onboarding(&db).unwrap();
        assert!(!Settings::load(&db).unwrap().onboarding_done());
    }

    #[test]
    fn invalid_stored_values_are_ignored_on_load() {
        let db = db();
        db.set_setting("ui.theme", &json!("neon")).unwrap();
        db.set_setting("speech.voice", &json!("ghost")).unwrap();
        let s = Settings::load(&db).unwrap();
        assert_eq!(s.str_value("ui.theme", ""), "system");
        assert_eq!(s.str_value("speech.voice", ""), "en-ryan");
        // A legacy stored voice from an older build is repaired to the default.
        db.set_setting("speech.voice", &json!("ru-mira")).unwrap();
        db.set_setting("speech.voice_language", &json!("ru"))
            .unwrap();
        let s = Settings::load(&db).unwrap();
        assert_eq!(s.str_value("speech.voice", ""), "ru-dmitri");
    }

    #[test]
    fn system_language_seeds_only_a_brand_new_database() {
        let first = db();
        assert!(seed_system_language(&first, "ru").unwrap());
        let s = Settings::load(&first).unwrap();
        assert_eq!(s.str_value("ui.interface_language", ""), "ru");
        assert_eq!(s.str_value("speech.voice_language", ""), "ru");
        assert_eq!(s.str_value("speech.voice", ""), "ru-dmitri");
        // A later system language never overwrites an existing choice.
        assert!(!seed_system_language(&first, "de").unwrap());
        assert_eq!(
            Settings::load(&first)
                .unwrap()
                .str_value("ui.interface_language", ""),
            "ru"
        );
        // Unsupported codes are ignored (English stays the default).
        let fresh = db();
        assert!(!seed_system_language(&fresh, "xx").unwrap());
        assert_eq!(
            Settings::load(&fresh)
                .unwrap()
                .str_value("ui.interface_language", ""),
            "en"
        );
        // After onboarding the seed never runs again, even if the row is reset.
        let done = db();
        complete_onboarding(
            &done,
            &OnboardingRequest {
                mode: "local".into(),
                language: "es".into(),
                user_name: String::new(),
                address: "neutral".into(),
                address_custom: String::new(),
            },
        )
        .unwrap();
        assert!(!seed_system_language(&done, "ru").unwrap());
        assert_eq!(
            Settings::load(&done)
                .unwrap()
                .str_value("ui.interface_language", ""),
            "es"
        );
    }

    #[test]
    fn numeric_strings_are_not_coerced() {
        let db = db();
        let err = apply_setting(&db, "speech.volume", json!("50")).unwrap_err();
        assert!(matches!(err, AppError::Validation(_)));
    }

    #[test]
    fn repo_validation_accepts_owner_name() {
        assert!(validate_repo(&json!("owner/repo.name-1")).is_ok());
        assert!(validate_repo(&json!("owner/")).is_err());
        assert!(validate_repo(&json!("a/b/c")).is_err());
        assert!(validate_repo(&json!("")).is_ok());
    }
}
