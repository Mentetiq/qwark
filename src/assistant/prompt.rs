//! System-prompt and greeting composition from persona settings and memories.
//! Written fresh for this rebuild; nothing is pasted from the original prompts.

use crate::lang::ReplyLang;
use crate::models::Memory;
use crate::settings::Settings;

fn language_name(code: &str) -> &'static str {
    match code {
        "ru" => "Russian",
        "en" => "English",
        "es" => "Spanish",
        "pt" => "Brazilian Portuguese",
        "fr" => "French",
        "de" => "German",
        "it" => "Italian",
        "zh" => "Simplified Chinese",
        "ja" => "Japanese",
        "ko" => "Korean",
        "tr" => "Turkish",
        "pl" => "Polish",
        "uk" => "Ukrainian",
        "nl" => "Dutch",
        "vi" => "Vietnamese",
        "id" => "Indonesian",
        _ => "English",
    }
}

/// Build the system instruction for an open-ended LLM reply.
pub fn system_prompt(settings: &Settings, memories: &[Memory]) -> String {
    let mut parts: Vec<String> = Vec::new();
    parts.push(
        "You are Qwark, a calm, local-first computer companion. Be warm, honest and direct, and never \
         claim to be human. Your replies may be read aloud, so write plain conversational text: no \
         markdown, bullet lists, links or emoji, and keep it to a few sentences unless the user asks \
         for more."
            .to_string(),
    );

    let user_name = settings.str_value("persona.user_name", "").trim();
    let custom = settings.str_value("persona.address_custom", "").trim();
    let address = match settings.str_value("persona.address", "neutral") {
        "name" if !user_name.is_empty() => format!("Address the user by name: {user_name}."),
        "name" => "Address the user neutrally, without titles.".to_string(),
        "ty" => "Use a warm, informal tone with the user.".to_string(),
        "vy" => "Use a polite, formal tone with the user.".to_string(),
        "custom" if !custom.is_empty() => format!("Address the user as \"{custom}\"."),
        "custom" => "Address the user neutrally, without titles.".to_string(),
        _ => "Address the user neutrally, without titles.".to_string(),
    };
    parts.push(address);

    match settings.str_value("persona.empathy", "medium") {
        "high" => parts
            .push("Pay close attention to feelings and respond with gentle support.".to_string()),
        "off" => parts.push("Focus on facts and tasks rather than emotions.".to_string()),
        _ => parts.push(
            "Be attentive to the user's tone and offer support when they seem stressed."
                .to_string(),
        ),
    }
    match settings.str_value("persona.humor", "light") {
        "more" => parts.push("A little humour is welcome when it fits.".to_string()),
        "none" => parts.push("Keep the tone straightforward, without jokes.".to_string()),
        _ => parts.push("A light touch of humour is fine when natural.".to_string()),
    }
    match settings.str_value("persona.brevity", "short") {
        "detailed" => parts.push("Give useful detail when it helps, without padding.".to_string()),
        "medium" => parts.push("Answer with moderate length.".to_string()),
        _ => parts.push("Be concise and get to the point.".to_string()),
    }

    let comm = settings.str_value("speech.comm_language", "auto");
    if comm == "auto" {
        parts.push("Reply in the language the user writes in.".to_string());
    } else {
        parts.push(format!("Always reply in {}.", language_name(comm)));
    }

    let extra = settings.str_value("persona.extra", "").trim();
    if !extra.is_empty() {
        let clipped: String = extra.chars().take(800).collect();
        parts.push(format!("Extra preferences from the user: {clipped}"));
    }

    if !memories.is_empty() {
        let mut facts: Vec<String> = Vec::new();
        for memory in memories.iter().take(40) {
            let fact: String = memory
                .content
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .chars()
                .take(220)
                .collect();
            if !fact.is_empty() {
                facts.push(format!("- {fact}"));
            }
        }
        if !facts.is_empty() {
            parts.push(format!(
                "Facts the user asked you to remember (use them only when relevant):\n{}",
                facts.join("\n")
            ));
        }
    }

    parts.join(" ")
}

/// Greeting lines for explicit hellos or a bare wake word. Kept short so they
/// sound natural when spoken.
pub fn greeting(settings: &Settings, lang: ReplyLang) -> String {
    let name = settings.str_value("persona.user_name", "").trim();
    let custom = settings.str_value("persona.address_custom", "").trim();
    let address = settings.str_value("persona.address", "neutral");
    let named = match address {
        "name" if !name.is_empty() => Some(name),
        "custom" if !custom.is_empty() => Some(custom),
        _ => None,
    };
    match (lang, address, named) {
        (ReplyLang::Ru, "ty", _) => "Привет! На связи Кварк. Что делаем?".to_string(),
        (ReplyLang::Ru, "vy", Some(who)) => {
            format!("Здравствуйте, {who}! Кварк на связи. Чем могу помочь?")
        }
        (ReplyLang::Ru, "vy", None) => "Здравствуйте! Кварк на связи. Чем могу помочь?".to_string(),
        (ReplyLang::Ru, _, Some(who)) => format!("Привет, {who}! Кварк на связи. Чем помочь?"),
        (ReplyLang::Ru, _, None) => "Привет! Кварк на связи. Чем помочь?".to_string(),
        (ReplyLang::En, "ty", _) => "Hey! Qwark here. What are we up to?".to_string(),
        (ReplyLang::En, "vy", Some(who)) => format!("Hello, {who}. Qwark here. How may I help?"),
        (ReplyLang::En, "vy", None) => "Hello. Qwark here. How may I help?".to_string(),
        (ReplyLang::En, _, Some(who)) => format!("Hi, {who}! Qwark here. What can I do for you?"),
        (ReplyLang::En, _, None) => "Hi! Qwark here. What can I do for you?".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Database;
    use crate::settings::apply_setting;
    use serde_json::json;

    fn loaded() -> Settings {
        let db = Database::open_in_memory().unwrap();
        apply_setting(&db, "persona.address", json!("name")).unwrap();
        apply_setting(&db, "persona.user_name", json!("Ivan")).unwrap();
        apply_setting(&db, "persona.extra", json!("prefer metric units")).unwrap();
        Settings::load(&db).unwrap()
    }

    #[test]
    fn prompt_carries_persona_language_and_memories() {
        let settings = loaded();
        let memories = vec![Memory {
            id: "1".into(),
            content: "likes green tea".into(),
            created_at: String::new(),
            updated_at: String::new(),
        }];
        let prompt = system_prompt(&settings, &memories);
        assert!(prompt.contains("Address the user by name: Ivan."));
        assert!(prompt.contains("Reply in the language the user writes in."));
        assert!(prompt.contains("prefer metric units"));
        assert!(prompt.contains("likes green tea"));
        assert!(prompt.contains("no markdown"));
    }

    #[test]
    fn fixed_language_and_empty_memories() {
        let db = Database::open_in_memory().unwrap();
        apply_setting(&db, "speech.comm_language", json!("de")).unwrap();
        let settings = Settings::load(&db).unwrap();
        let prompt = system_prompt(&settings, &[]);
        assert!(prompt.contains("Always reply in German."));
        assert!(!prompt.contains("Facts the user asked"));
    }

    #[test]
    fn greetings_respect_address_style() {
        let settings = loaded();
        assert_eq!(
            greeting(&settings, ReplyLang::Ru),
            "Привет, Ivan! Кварк на связи. Чем помочь?"
        );
        assert!(greeting(&settings, ReplyLang::En).contains("Ivan"));
    }
}
