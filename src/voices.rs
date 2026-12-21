//! Neural voice catalogue for 16 languages (20 Piper voices).
//!
//! Every entry maps a stable profile id (saved in settings) to a real Piper VITS
//! model folder under `<project>/models/`. Synthesis runs locally through the
//! `tts/piper_worker.py` worker (see `tts.rs`); the catalogue itself is pure data
//! so the API, settings validation and tests work without the engine installed.

use crate::lang::LANG_CODES;
use crate::models::VoiceProfile;

pub struct VoiceSeed {
    pub id: &'static str,
    pub name: &'static str,
    pub language: &'static str,
    /// Folder under `models/` holding the ONNX model and its `.onnx.json`.
    pub dir: &'static str,
    pub file: &'static str,
}

pub const VOICES: &[VoiceSeed] = &[
    // English (default language) — two voices.
    VoiceSeed {
        id: "en-ryan",
        name: "Ryan",
        language: "en",
        dir: "vits-piper-en_US-ryan-medium",
        file: "en_US-ryan-medium.onnx",
    },
    VoiceSeed {
        id: "en-amy",
        name: "Amy",
        language: "en",
        dir: "vits-piper-en_US-amy-medium",
        file: "en_US-amy-medium.onnx",
    },
    // Russian — four voices.
    VoiceSeed {
        id: "ru-dmitri",
        name: "Dmitri",
        language: "ru",
        dir: "vits-piper-ru_RU-dmitri-medium",
        file: "ru_RU-dmitri-medium.onnx",
    },
    VoiceSeed {
        id: "ru-irina",
        name: "Irina",
        language: "ru",
        dir: "vits-piper-ru_RU-irina-medium",
        file: "ru_RU-irina-medium.onnx",
    },
    VoiceSeed {
        id: "ru-denis",
        name: "Denis",
        language: "ru",
        dir: "vits-piper-ru_RU-denis-medium",
        file: "ru_RU-denis-medium.onnx",
    },
    VoiceSeed {
        id: "ru-ruslan",
        name: "Ruslan",
        language: "ru",
        dir: "vits-piper-ru_RU-ruslan-medium",
        file: "ru_RU-ruslan-medium.onnx",
    },
    VoiceSeed {
        id: "es-dave",
        name: "Dave",
        language: "es",
        dir: "vits-piper-es_ES-davefx-medium",
        file: "es_ES-davefx-medium.onnx",
    },
    VoiceSeed {
        id: "pt-faber",
        name: "Faber",
        language: "pt",
        dir: "vits-piper-pt_BR-faber-medium",
        file: "pt_BR-faber-medium.onnx",
    },
    VoiceSeed {
        id: "fr-tom",
        name: "Tom",
        language: "fr",
        dir: "vits-piper-fr_FR-tom-medium",
        file: "fr_FR-tom-medium.onnx",
    },
    VoiceSeed {
        id: "de-thorsten",
        name: "Thorsten",
        language: "de",
        dir: "vits-piper-de_DE-thorsten-medium",
        file: "de_DE-thorsten-medium.onnx",
    },
    VoiceSeed {
        id: "it-paola",
        name: "Paola",
        language: "it",
        dir: "vits-piper-it_IT-paola-medium",
        file: "it_IT-paola-medium.onnx",
    },
    VoiceSeed {
        id: "zh-huayan",
        name: "Huayan",
        language: "zh",
        dir: "vits-piper-zh_CN-huayan-medium",
        file: "zh_CN-huayan-medium.onnx",
    },
    VoiceSeed {
        id: "ja-captain",
        name: "Captain",
        language: "ja",
        dir: "vits-piper-ja_JP-hi_fi_captain-medium",
        file: "ja_JP-hi_fi_captain-medium.onnx",
    },
    VoiceSeed {
        id: "ko-kss",
        name: "KSS",
        language: "ko",
        dir: "vits-piper-ko_KR-kss-medium",
        file: "ko_KR-kss-medium.onnx",
    },
    VoiceSeed {
        id: "tr-dfki",
        name: "DFKI",
        language: "tr",
        dir: "vits-piper-tr_TR-dfki-medium",
        file: "tr_TR-dfki-medium.onnx",
    },
    VoiceSeed {
        id: "pl-gosia",
        name: "Gosia",
        language: "pl",
        dir: "vits-piper-pl_PL-gosia-medium",
        file: "pl_PL-gosia-medium.onnx",
    },
    VoiceSeed {
        id: "uk-lada",
        name: "Lada",
        language: "uk",
        dir: "vits-piper-uk_UA-lada-medium",
        file: "uk_UA-lada-medium.onnx",
    },
    VoiceSeed {
        id: "nl-ronnie",
        name: "Ronnie",
        language: "nl",
        dir: "vits-piper-nl_NL-ronnie-medium",
        file: "nl_NL-ronnie-medium.onnx",
    },
    VoiceSeed {
        id: "vi-vais",
        name: "Vais",
        language: "vi",
        dir: "vits-piper-vi_VN-vais1000-medium",
        file: "vi_VN-vais1000-medium.onnx",
    },
    VoiceSeed {
        id: "id-news",
        name: "News",
        language: "id",
        dir: "vits-piper-id_ID-news_tts-medium",
        file: "id_ID-news_tts-medium.onnx",
    },
];

pub fn all_voices() -> Vec<VoiceProfile> {
    VOICES
        .iter()
        .map(|seed| VoiceProfile {
            id: seed.id.to_string(),
            name: seed.name.to_string(),
            language: seed.language.to_string(),
            kind: "piper".to_string(),
        })
        .collect()
}

pub fn voice_by_id(id: &str) -> Option<VoiceProfile> {
    all_voices().into_iter().find(|voice| voice.id == id)
}

pub fn default_voice_for(language: &str) -> Option<VoiceProfile> {
    all_voices()
        .into_iter()
        .find(|voice| voice.language == language)
}

/// Model folder and ONNX file name for a profile id.
pub fn model_for(id: &str) -> Option<(&'static str, &'static str)> {
    VOICES
        .iter()
        .find(|seed| seed.id == id)
        .map(|seed| (seed.dir, seed.file))
}

pub fn is_known_language(language: &str) -> bool {
    LANG_CODES.contains(&language)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_has_a_default_voice() {
        for lang in LANG_CODES {
            let voice = default_voice_for(lang).unwrap_or_else(|| panic!("no voice for {lang}"));
            assert_eq!(voice.language, lang);
            assert!(voice_by_id(&voice.id).is_some());
        }
        assert_eq!(all_voices().len(), VOICES.len());
    }

    #[test]
    fn voice_ids_and_models_are_unique_and_complete() {
        let mut ids: Vec<&str> = VOICES.iter().map(|seed| seed.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), VOICES.len());
        for seed in VOICES {
            assert!(is_known_language(seed.language), "{}", seed.id);
            assert!(seed.dir.starts_with("vits-piper-"));
            assert!(seed.file.ends_with(".onnx"));
            assert_eq!(
                model_for(seed.id),
                Some((seed.dir, seed.file)),
                "{}",
                seed.id
            );
        }
        assert_eq!(default_voice_for("en").unwrap().id, "en-ryan");
        assert_eq!(default_voice_for("ru").unwrap().id, "ru-dmitri");
    }
}
