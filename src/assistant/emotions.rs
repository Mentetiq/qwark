//! Lightweight emotional-tone routing. Crisis phrases always get a careful,
//! local reply that points to real human help; ordinary distress gets a short
//! supportive line instead of an open-ended LLM answer.

use crate::lang::ReplyLang;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Emotion {
    Crisis,
    Distress,
    None,
}

const CRISIS: &[&str] = &[
    "покончить с собой",
    "покончить жизнь",
    "покончу с собой",
    "суицид",
    "убить себя",
    "убью себя",
    "не хочу жить",
    "не хочется жить",
    "хочу умереть",
    "хочу сдохнуть",
    "навредить себе",
    "порезать себя",
    "резать себя",
    "исчезнуть навсегда",
    "прыгнуть с крыши",
    "выпить таблетки",
    "kill myself",
    "killing myself",
    "suicide",
    "suicidal",
    "end my life",
    "ending my life",
    "don't want to live",
    "do not want to live",
    "dont want to live",
    "want to die",
    "wanna die",
    "hurt myself",
    "harm myself",
    "self harm",
    "self-harm",
    "take my own life",
];

const DISTRESS: &[&str] = &[
    "мне грустно",
    "грустно",
    "мне плохо",
    "очень плохо",
    "мне тяжело",
    "так тяжело",
    "я устал",
    "я устала",
    "устал от",
    "устала от",
    "выгорел",
    "выгорела",
    "тревожно",
    "тревога",
    "мне одиноко",
    "одиноко",
    "нет сил",
    "депрессия",
    "я плачу",
    "плачу",
    "мне печально",
    "я расстроен",
    "я расстроена",
    "не могу больше",
    "я в стрессе",
    "на душе плохо",
    "мне нехорошо",
    "i feel sad",
    "i'm sad",
    "im sad",
    "feeling sad",
    "feeling down",
    "i feel down",
    "i feel low",
    "i'm feeling low",
    "i feel depressed",
    "i'm depressed",
    "im depressed",
    "depressed",
    "i'm anxious",
    "im anxious",
    "i feel anxious",
    "anxious",
    "i'm tired",
    "i am tired",
    "i feel tired",
    "exhausted",
    "burned out",
    "burnt out",
    "i'm lonely",
    "im lonely",
    "i feel lonely",
    "lonely",
    "i feel awful",
    "i feel terrible",
    "i'm overwhelmed",
    "im overwhelmed",
    "overwhelmed",
    "i want to cry",
    "i feel hopeless",
    "hopeless",
    "i'm stressed",
    "i feel stressed",
];

fn contains_phrase(haystack: &str, phrase: &str) -> bool {
    // Phrases are lower-case normalized; multi-word phrases may occur anywhere,
    // single words need token boundaries to avoid "sadness" matching "sad".
    if phrase.contains(' ') || phrase.contains('-') || phrase.contains('\'') {
        haystack.contains(phrase)
    } else {
        haystack
            .split(|c: char| !c.is_alphanumeric())
            .any(|token| token == phrase)
    }
}

pub fn detect(text: &str) -> Emotion {
    let lower = text
        .to_lowercase()
        .replace('ё', "е")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if CRISIS.iter().any(|phrase| contains_phrase(&lower, phrase)) {
        return Emotion::Crisis;
    }
    if DISTRESS
        .iter()
        .any(|phrase| contains_phrase(&lower, phrase))
    {
        return Emotion::Distress;
    }
    Emotion::None
}

/// A calm, local reply. It never pretends to be a therapist and never diagnoses.
pub fn reply(emotion: Emotion, lang: ReplyLang, name: Option<&str>) -> Option<String> {
    let name = name.map(str::trim).filter(|n| !n.is_empty());
    match (emotion, lang) {
        (Emotion::Crisis, ReplyLang::Ru) => Some(
            "Мне очень жаль, что тебе сейчас так тяжело. Ты не один в этом. Пожалуйста, прямо сейчас \
             свяжись с человеком, которому доверяешь, или с местной службой помощи: экстренный номер \
             112, а также кризисный центр или психолог в твоём городе. Если есть опасность для жизни, \
             звони в экстренную службу. Если можешь, отойди от того, чем можно себе навредить, и побудь \
             рядом с кем-то."
                .to_string(),
        ),
        (Emotion::Crisis, ReplyLang::En) => Some(
            "I'm really sorry you're carrying this much pain. You don't have to face it alone. Please \
             reach out right now to someone you trust, or to a local crisis line or emergency service \
             (112 in many countries; in the US you can call or text 988). If you might act on these \
             thoughts, contact emergency services or go to the nearest emergency room. If you can, move \
             away from anything you could use to hurt yourself and stay near another person."
                .to_string(),
        ),
        (Emotion::Distress, ReplyLang::Ru) => {
            let address = name.map(|n| format!(", {n}")).unwrap_or_default();
            Some(format!(
                "Мне жаль, что сейчас так тяжело{address}. Я рядом. Хочешь рассказать, что случилось, \
                 или сначала просто сделаем один спокойный вдох и выдох?"
            ))
        }
        (Emotion::Distress, ReplyLang::En) => {
            let address = name.map(|n| format!(", {n}")).unwrap_or_default();
            Some(format!(
                "I'm sorry it feels this heavy right now{address}. I'm here with you. Do you want to tell \
                 me what happened, or would it help to take one slow breath first?"
            ))
        }
        (Emotion::None, _) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_crisis_before_distress() {
        assert_eq!(detect("я не хочу жить, мне грустно"), Emotion::Crisis);
        assert_eq!(detect("I want to die"), Emotion::Crisis);
        assert_eq!(detect("self-harm"), Emotion::Crisis);
        assert_eq!(detect("Мне грустно"), Emotion::Distress);
        assert_eq!(detect("I'm exhausted and overwhelmed"), Emotion::Distress);
    }

    #[test]
    fn does_not_flag_ordinary_questions() {
        assert_eq!(detect("Который час?"), Emotion::None);
        assert_eq!(detect("What is the capital of France?"), Emotion::None);
        assert_eq!(detect("sadness is a theme in this novel"), Emotion::None);
    }

    #[test]
    fn replies_are_localised_and_reference_help_for_crisis() {
        let ru = reply(Emotion::Crisis, ReplyLang::Ru, None).unwrap();
        assert!(ru.contains("112"));
        let en = reply(Emotion::Distress, ReplyLang::En, Some("Alex")).unwrap();
        assert!(en.contains("Alex"));
        assert!(reply(Emotion::None, ReplyLang::Ru, None).is_none());
    }
}
