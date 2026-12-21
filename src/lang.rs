//! Language codes, system-language detection and lightweight detection for reply routing.
//!
//! UI translations live in `web/assets/i18n.js` (16 languages, English default).
//! The server only needs to know which of the two reply languages
//! (Russian/English) to use for deterministic commands and empathy lines, plus
//! the 16 codes accepted by settings.

pub const LANG_CODES: [&str; 16] = [
    "en", "ru", "es", "pt", "fr", "de", "it", "zh", "ja", "ko", "tr", "pl", "uk", "nl", "vi", "id",
];

pub fn is_lang_code(code: &str) -> bool {
    LANG_CODES.contains(&code)
}

/// Map a Windows/BCP-47 locale name such as `ru-RU` or `zh-Hans-CN` to one of
/// Qwark's 16 UI languages (English when unsupported).
pub fn language_from_locale(locale: &str) -> &'static str {
    let primary = locale
        .split(['-', '_'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    match primary.as_str() {
        "ru" => "ru",
        "es" => "es",
        "pt" => "pt",
        "fr" => "fr",
        "de" => "de",
        "it" => "it",
        "zh" => "zh",
        "ja" => "ja",
        "ko" => "ko",
        "tr" => "tr",
        "pl" => "pl",
        "uk" => "uk",
        "nl" => "nl",
        "vi" => "vi",
        "id" => "id",
        _ => "en",
    }
}

/// Map a Windows LANGID (primary language id in the low 10 bits) to a UI language.
pub fn language_from_lcid(lcid: u32) -> &'static str {
    match lcid & 0x03ff {
        0x19 => "ru",
        0x0a => "es",
        0x16 => "pt",
        0x0c => "fr",
        0x07 => "de",
        0x10 => "it",
        0x04 => "zh",
        0x11 => "ja",
        0x12 => "ko",
        0x1f => "tr",
        0x15 => "pl",
        0x22 => "uk",
        0x13 => "nl",
        0x2a => "vi",
        0x21 => "id",
        _ => "en",
    }
}

/// The Windows display language when Qwark has UI copy for it, otherwise English.
/// `QWARK_SYSTEM_LANGUAGE` overrides the detection (tests, unusual setups).
pub fn system_language() -> &'static str {
    if let Ok(code) = std::env::var("QWARK_SYSTEM_LANGUAGE") {
        let normalized = code.trim().to_ascii_lowercase();
        if is_lang_code(&normalized) {
            return LANG_CODES
                .iter()
                .find(|known| **known == normalized)
                .copied()
                .unwrap_or("en");
        }
    }
    detect_system_language()
}

#[cfg(windows)]
fn detect_system_language() -> &'static str {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetUserDefaultUILanguage() -> u16;
        fn GetUserDefaultLocaleName(name: *mut u16, len: i32) -> i32;
    }
    let lcid = unsafe { GetUserDefaultUILanguage() } as u32;
    let from_lcid = language_from_lcid(lcid);
    // Unknown LANGIDs (for example a rare regional variant) fall back to the
    // user locale name before giving up with English.
    if from_lcid != "en" || (lcid & 0x03ff) == 0x09 {
        return from_lcid;
    }
    let mut buffer = [0u16; 85];
    let len = unsafe { GetUserDefaultLocaleName(buffer.as_mut_ptr(), buffer.len() as i32) };
    if len <= 1 {
        return "en";
    }
    let name = String::from_utf16_lossy(&buffer[..(len as usize - 1)]);
    language_from_locale(&name)
}

#[cfg(not(windows))]
fn detect_system_language() -> &'static str {
    "en"
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplyLang {
    Ru,
    En,
}

impl ReplyLang {
    pub fn code(self) -> &'static str {
        match self {
            Self::Ru => "ru",
            Self::En => "en",
        }
    }
}

pub fn has_cyrillic(text: &str) -> bool {
    text.chars().any(|c| ('\u{0400}'..='\u{04FF}').contains(&c))
}

/// Best-effort script-based detection used when `speech.comm_language = auto`.
pub fn detect_script_language(text: &str) -> &'static str {
    if has_cyrillic(text) {
        "ru"
    } else if text.chars().any(|c| ('\u{3040}'..='\u{30FF}').contains(&c)) {
        "ja"
    } else if text.chars().any(|c| ('\u{AC00}'..='\u{D7AF}').contains(&c)) {
        "ko"
    } else if text.chars().any(|c| ('\u{4E00}'..='\u{9FFF}').contains(&c)) {
        "zh"
    } else {
        "en"
    }
}

/// Which reply language deterministic handlers should use.
pub fn reply_lang(comm_language: &str, user_text: &str) -> ReplyLang {
    match comm_language {
        "ru" => ReplyLang::Ru,
        "auto" => {
            if has_cyrillic(user_text) {
                ReplyLang::Ru
            } else {
                ReplyLang::En
            }
        }
        _ => ReplyLang::En,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn script_detection_basics() {
        assert_eq!(detect_script_language("Который час?"), "ru");
        assert_eq!(detect_script_language("What time is it?"), "en");
        assert_eq!(detect_script_language("今何時ですか"), "ja");
        assert_eq!(detect_script_language("지금 몇 시야"), "ko");
        assert_eq!(detect_script_language("现在几点"), "zh");
    }

    #[test]
    fn reply_language_respects_fixed_and_auto() {
        assert_eq!(reply_lang("ru", "what time is it"), ReplyLang::Ru);
        assert_eq!(reply_lang("auto", "which time"), ReplyLang::En);
        assert_eq!(reply_lang("auto", "который час"), ReplyLang::Ru);
        assert_eq!(reply_lang("es", "qué hora es"), ReplyLang::En);
    }

    #[test]
    fn system_language_maps_locales_and_lcids() {
        assert_eq!(language_from_locale("ru-RU"), "ru");
        assert_eq!(language_from_locale("en_GB"), "en");
        assert_eq!(language_from_locale("zh-Hans-CN"), "zh");
        assert_eq!(language_from_locale("pt-BR"), "pt");
        assert_eq!(language_from_locale("pl-PL"), "pl");
        assert_eq!(language_from_locale("vi-VN"), "vi");
        assert_eq!(language_from_locale("xx-YY"), "en");
        assert_eq!(language_from_locale(""), "en");
        assert_eq!(language_from_lcid(0x0419), "ru");
        assert_eq!(language_from_lcid(0x0409), "en");
        assert_eq!(language_from_lcid(0x041F), "tr");
        assert_eq!(language_from_lcid(0x0422), "uk");
        assert_eq!(language_from_lcid(0x0407), "de");
        assert_eq!(language_from_lcid(0x0411), "ja");
        assert_eq!(language_from_lcid(0x9999), "en");
    }
}
