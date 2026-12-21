//! Rule-based parser for quick commands. Order matters: social phrases, math and
//! memory are matched before broader patterns; unknown text returns `None`.

use regex::Regex;
use std::sync::LazyLock;

use crate::command::calc;
use crate::command::datetime::{
    parse_duration_seconds, parse_duration_with_end, parse_time_of_day, parse_time_with_end,
};
use crate::command::{
    AppAlias, GithubAction, Intent, PowerAction, RandomKind, ReminderWhen, SearchEngine,
};
use crate::models::{Recurrence, ScheduleKind};

const WAKE_WORDS: &[&str] = &["кварк", "qwark", "кворк", "quark"];

fn fold_char(c: char) -> char {
    let lower = c.to_lowercase().next().unwrap_or(c);
    if lower == 'ё' { 'е' } else { lower }
}

/// Lowercase, `ё → е`, collapse whitespace. Punctuation stays in place.
pub fn normalize(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .map(fold_char)
        .collect()
}

fn trim_punct(text: &str) -> &str {
    text.trim_matches(|c: char| c.is_whitespace() || "?!.,;:。？！，；…¿¡\"'«»".contains(c))
}

fn bare_form(lower: &str) -> String {
    trim_punct(lower).to_string()
}

fn has_any(haystack: &str, needles: &[&str]) -> bool {
    needles.iter().any(|n| haystack.contains(n))
}

fn has_word(haystack: &str, needles: &[&str]) -> bool {
    haystack
        .split_whitespace()
        .any(|word| needles.contains(&trim_punct(word)))
}

/// Compare `original` against `cue` ignoring case/`ё`, treating a space in the cue
/// as any run of whitespace. Returns the untouched remainder of `original`.
fn take_after_ci<'a>(original: &'a str, cue: &str) -> Option<&'a str> {
    let mut iter = original.char_indices().peekable();
    let mut cue_chars = cue.chars().peekable();
    while let Some(pc) = cue_chars.next() {
        if pc == ' ' {
            let mut consumed = false;
            while let Some(&(_, c)) = iter.peek() {
                if c.is_whitespace() {
                    iter.next();
                    consumed = true;
                } else {
                    break;
                }
            }
            if !consumed {
                return None;
            }
            while cue_chars.peek() == Some(&' ') {
                cue_chars.next();
            }
        } else {
            let (_, oc) = iter.next()?;
            if fold_char(oc) != fold_char(pc) {
                return None;
            }
        }
    }
    let idx = iter.peek().map(|(i, _)| *i).unwrap_or(original.len());
    Some(&original[idx..])
}

fn strip_wake(text: &str) -> (String, bool) {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return (String::new(), false);
    }
    let mut token_end = 0usize;
    for (i, c) in trimmed.char_indices() {
        if c.is_whitespace() || ",:!?.-—–".contains(c) {
            break;
        }
        token_end = i + c.len_utf8();
    }
    let first = normalize(&trimmed[..token_end]);
    if WAKE_WORDS.contains(&first.as_str()) {
        let rest = trimmed[token_end..]
            .trim_start_matches(|c: char| c.is_whitespace() || ",:—–-.!?".contains(c));
        (rest.to_string(), true)
    } else {
        (trimmed.to_string(), false)
    }
}

pub fn parse(text: &str) -> Option<Intent> {
    let (original, had_wake) = strip_wake(text);
    let original = original.trim();
    if original.is_empty() {
        return had_wake.then_some(Intent::Greeting);
    }
    let lower = normalize(original);
    let bare = bare_form(&lower);

    // ---------------------------------------------------------------- social
    const GREETINGS: &[&str] = &[
        "привет",
        "здравствуй",
        "здравствуйте",
        "доброе утро",
        "добрый день",
        "добрый вечер",
        "салам",
        "салам алейкум",
        "ассаламу алейкум",
        "hello",
        "hi",
        "hey",
        "greetings",
        "good morning",
        "good afternoon",
        "good evening",
        "hello qwark",
        "hi qwark",
    ];
    if GREETINGS.contains(&bare.as_str()) {
        return Some(Intent::Greeting);
    }
    const HELP: &[&str] = &[
        "помощь",
        "справка",
        "что ты умеешь",
        "какие команды",
        "что ты можешь",
        "help",
        "what can you do",
        "commands",
        "what are your commands",
        "how do you work",
        "what do you do",
    ];
    if HELP.contains(&bare.as_str()) {
        return Some(Intent::Help);
    }
    const WHO: &[&str] = &[
        "кто ты",
        "как тебя зовут",
        "кто ты такой",
        "who are you",
        "what are you",
        "what's your name",
        "what is your name",
        "tell me about yourself",
    ];
    if WHO.contains(&bare.as_str()) {
        return Some(Intent::WhoAreYou);
    }
    const STOP: &[&str] = &[
        "стоп",
        "тихо",
        "замолчи",
        "замолкни",
        "хватит",
        "довольно",
        "достаточно",
        "перестань",
        "stop",
        "quiet",
        "be quiet",
        "silence",
        "enough",
    ];
    if STOP.contains(&bare.as_str()) {
        return Some(Intent::Stop);
    }
    const FAREWELL: &[&str] = &[
        "пока",
        "до свидания",
        "до встречи",
        "спокойной ночи",
        "отдыхай",
        "прощай",
        "bye",
        "goodbye",
        "good bye",
        "good night",
        "see you",
        "farewell",
    ];
    if FAREWELL.contains(&bare.as_str()) {
        return Some(Intent::Farewell);
    }
    const DISMISS: &[&str] = &[
        "кыш",
        "уйди",
        "спрячься",
        "исчезни",
        "сгинь",
        "брысь",
        "свободен",
        "выключись",
        "проваливай",
        "уходи",
        "отключайся",
        "go away",
        "hide",
        "dismiss",
        "disappear",
    ];
    if DISMISS.contains(&bare.as_str()) {
        return Some(Intent::Dismiss);
    }
    const NOTHING_TO_CANCEL: &[&str] = &["отмена", "отмени", "cancel", "never mind", "nevermind"];
    if NOTHING_TO_CANCEL.contains(&bare.as_str()) {
        return Some(Intent::NothingToCancel);
    }

    // ------------------------------------------------------------- time/date
    if is_date_request(&lower) {
        return Some(Intent::Date);
    }
    if is_time_request(&lower) {
        return Some(Intent::Time);
    }

    // ------------------------------------------------------------- arithmetic
    if let Some(outcome) = calc::detect_and_eval(original) {
        return Some(Intent::Calculate { outcome });
    }

    // ------------------------------------------------------------ random stuff
    if let Some(intent) = parse_random(&lower) {
        return Some(intent);
    }

    // ------------------------------------------------------------------ memory
    if let Some(intent) = parse_memory(original, &lower, &bare) {
        return Some(intent);
    }

    // -------------------------------------------------------------- schedules
    if let Some(intent) = parse_schedules(original, &lower, &bare) {
        return Some(intent);
    }

    // ------------------------------------------------------------------ system
    if let Some(action) = parse_power(&lower, &bare) {
        return Some(Intent::Power { action });
    }

    // ---------------------------------------------------------------- clipboard
    if let Some(intent) = parse_clipboard(original, &lower, &bare) {
        return Some(intent);
    }

    // ------------------------------------------------------------------ GitHub
    if let Some(action) = parse_github(original, &lower, &bare) {
        return Some(Intent::Github { action });
    }

    // ----------------------------------------------------------- web search
    if let Some(intent) = parse_web_search(original, &lower) {
        return Some(intent);
    }

    // ------------------------------------------------------------------ weather
    if let Some(intent) = parse_weather(original, &lower) {
        return Some(intent);
    }

    // ---------------------------------------------------------- URLs and apps
    if let Some(intent) = parse_open(original, &lower) {
        return Some(intent);
    }

    None
}

fn without_filler(lower: &str) -> String {
    let mut text = bare_form(lower);
    loop {
        let trimmed = text
            .strip_prefix("а ")
            .or_else(|| text.strip_prefix("и "))
            .or_else(|| text.strip_prefix("ну "))
            .or_else(|| text.strip_prefix("скажи "));
        match trimmed {
            Some(rest) => text = rest.trim().to_string(),
            None => break,
        }
    }
    text
}

fn is_time_request(lower: &str) -> bool {
    const PHRASES: &[&str] = &[
        "который час",
        "сколько времени",
        "сколько время",
        "подскажи время",
        "скажи время",
        "текущее время",
        "what time is it",
        "what's the time",
        "whats the time",
        "tell me the time",
        "current time",
        "time now",
        "what is the time",
        "que hora es",
        "qué hora es",
        "dime la hora",
        "que horas sao",
        "que horas são",
        "que horas e",
        "quelle heure est il",
        "quelle heure est-il",
        "wie spat ist es",
        "wie spät ist es",
        "wie viel uhr",
        "uhrzeit",
        "che ore sono",
        "che ora e",
        "che ora è",
        "几点",
        "现在几点",
        "几点了",
        "现在几点钟",
        "何時",
        "今何時",
        "何時ですか",
        "今何時ですか",
        "몇 시",
        "몇 시야",
        "지금 몇 시",
        "지금 몇 시야",
        "몇시",
        "지금 몇시야",
    ];
    let bare = without_filler(lower);
    PHRASES
        .iter()
        .any(|p| bare == *p || bare == format!("{p} сейчас") || bare == format!("{p} now"))
}

fn is_date_request(lower: &str) -> bool {
    const PHRASES: &[&str] = &[
        "какое сегодня число",
        "какая сегодня дата",
        "какой сегодня день",
        "какое число",
        "какая дата",
        "сегодняшняя дата",
        "what's the date",
        "what is the date",
        "what day is it",
        "today's date",
        "what date is it",
        "what is today's date",
        "que fecha es hoy",
        "qué fecha es hoy",
        "qué día es hoy",
        "que dia e hoje",
        "que data e hoje",
        "quel jour sommes nous",
        "quelle est la date",
        "welcher tag ist heute",
        "welches datum ist heute",
        "che giorno e oggi",
        "che data e oggi",
        "今天几号",
        "今天星期几",
        "今天日期",
        "今日は何日",
        "今日は何曜日",
        "何日ですか",
        "오늘 며칠",
        "오늘 무슨 요일",
        "무슨 요일이야",
    ];
    let bare = without_filler(lower);
    PHRASES.iter().any(|p| bare == *p)
}

fn parse_random(lower: &str) -> Option<Intent> {
    if has_any(
        lower,
        &[
            "подбрось монет",
            "брось монет",
            "кинь монет",
            "монетку",
            "орел или решка",
            "flip a coin",
            "toss a coin",
            "coin flip",
            "heads or tails",
        ],
    ) {
        return Some(Intent::Random {
            kind: RandomKind::Coin,
        });
    }
    if has_any(
        lower,
        &[
            "брось кубик",
            "кинь кубик",
            "брось кости",
            "кубик",
            "roll a die",
            "roll a dice",
            "roll dice",
            "roll the dice",
        ],
    ) {
        return Some(Intent::Random {
            kind: RandomKind::Die,
        });
    }
    static RE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?i)(?:случайное|рандомное)\s+число(?:\s+(?:от|из)\s+(-?\d+)\s+(?:до|по)\s+(-?\d+))?|random\s+number(?:\s+(?:from|between)\s+(-?\d+)\s+(?:to|and)\s+(-?\d+))?",
        )
        .expect("random number regex")
    });
    let caps = RE.captures(lower)?;
    let min_s = caps.get(1).or_else(|| caps.get(3));
    let max_s = caps.get(2).or_else(|| caps.get(4));
    let min: i64 = min_s.and_then(|m| m.as_str().parse().ok()).unwrap_or(1);
    let max: i64 = max_s.and_then(|m| m.as_str().parse().ok()).unwrap_or(100);
    if min > max || (max as i128 - min as i128) > 2_000_000_000 {
        return None;
    }
    Some(Intent::Random {
        kind: RandomKind::Number { min, max },
    })
}

fn clean_argument(rest: &str) -> String {
    let trimmed = rest.trim_start_matches(|c: char| c.is_whitespace() || ",:—-–".contains(c));
    let quoted = trimmed
        .trim()
        .trim_matches(|c: char| c == '"' || c == '\'' || c == '«' || c == '»')
        .trim();
    quoted.trim_end_matches(['!', '?', '.']).trim().to_string()
}

fn strip_leading_phrase<'a>(text: &'a str, phrases: &[&str]) -> &'a str {
    let leading = text.trim_start_matches(|c: char| c.is_whitespace() || ",:—-–".contains(c));
    for phrase in phrases {
        if let Some(rest) = take_after_ci(leading, phrase) {
            return rest.trim_start_matches(|c: char| c.is_whitespace() || ",:—-".contains(c));
        }
    }
    leading
}

fn parse_memory(original: &str, lower: &str, bare: &str) -> Option<Intent> {
    const RECALL: &[&str] = &[
        "что ты помнишь",
        "что помнишь",
        "что ты обо мне знаешь",
        "что обо мне знаешь",
        "что ты знаешь обо мне",
        "что в памяти",
        "список фактов",
        "мои факты",
        "what do you remember",
        "what do you know about me",
        "list memories",
        "show memories",
        "my memories",
        "remembered facts",
    ];
    if RECALL.contains(&bare) {
        return Some(Intent::Recall);
    }
    const FORGET_ALL: &[&str] = &[
        "забудь все",
        "забудь обо мне",
        "очисти память",
        "удали все факты",
        "удали всю память",
        "forget everything",
        "forget all",
        "clear memory",
        "clear memories",
        "delete all memories",
    ];
    if FORGET_ALL.contains(&bare) {
        return Some(Intent::ForgetAll);
    }
    for cue in ["забудь", "forget"] {
        if let Some(rest) = take_after_ci(original, cue) {
            let rest = rest.trim_start();
            if rest.is_empty() {
                continue;
            }
            // "забудь всё" was handled above; anything else names a fact to remove.
            let content = clean_argument(strip_leading_phrase(
                rest,
                &["что ", "that ", "обо ", "о ", "about "],
            ));
            if !content.is_empty() {
                return Some(Intent::Forget { query: content });
            }
        }
    }
    for cue in ["запомни", "запомнить", "запиши", "remember"] {
        if let Some(rest) = take_after_ci(original, cue) {
            let rest = rest.trim_start();
            if rest.is_empty() {
                continue;
            }
            let content = clean_argument(strip_leading_phrase(rest, &["что ", "that "]));
            if content.chars().count() > 400 {
                return None;
            }
            if !content.is_empty() {
                return Some(Intent::Remember { content });
            }
        }
    }
    let _ = lower;
    None
}

fn kind_from_words(text: &str) -> Option<ScheduleKind> {
    if has_any(text, &["будильник", "alarm", "wake me"]) {
        Some(ScheduleKind::Alarm)
    } else if has_any(text, &["напомин", "reminder", "remind"]) {
        Some(ScheduleKind::Reminder)
    } else if has_any(text, &["таймер", "timer"]) {
        Some(ScheduleKind::Timer)
    } else {
        None
    }
}

fn parse_schedules(original: &str, lower: &str, bare: &str) -> Option<Intent> {
    // Lists first ("какие таймеры").
    if has_any(
        lower,
        &[
            "какие таймеры",
            "мои таймеры",
            "список таймеров",
            "какие будильники",
            "мои будильники",
            "какие напоминания",
            "мои напоминания",
            "что у меня на сегодня",
            "что у меня на завтра",
            "что в расписании",
            "мое расписание",
            "моё расписание",
            "list timers",
            "my timers",
            "list alarms",
            "my alarms",
            "list reminders",
            "my reminders",
            "what's on my schedule",
            "what is on my schedule",
            "my schedule",
            "what do i have today",
            "what do i have tomorrow",
            "upcoming reminders",
            "upcoming timers",
        ],
    ) || bare == "расписание"
        || bare == "schedule"
    {
        return Some(Intent::SchedulesList {
            kind: kind_from_words(lower),
        });
    }

    // Cancel ("отмени таймер", "cancel all reminders").
    for cue in [
        "отмени",
        "отменить",
        "удали",
        "удалить",
        "cancel",
        "delete",
        "remove",
    ] {
        if let Some(rest) = take_after_ci(original, cue) {
            let rest_norm = normalize(rest);
            if rest_norm.is_empty() {
                continue;
            }
            let kind = kind_from_words(&rest_norm);
            let all = has_word(&rest_norm, &["все", "all", "everything", "every"]);
            if kind.is_some() || all {
                return Some(Intent::ScheduleCancel { kind, all });
            }
        }
    }

    // Reminders ("напомни через 10 минут …", "remind me in 5 minutes to …").
    for cue in ["напомни", "напомнить", "remind me", "remind"] {
        if let Some(rest) = take_after_ci(original, cue) {
            let rest = rest.trim_start_matches(|c: char| c.is_whitespace() || ",:—-".contains(c));
            if rest.is_empty() {
                continue;
            }
            let rest_norm = normalize(rest);
            let relative = rest_norm.starts_with("через")
                || rest_norm.starts_with("in ")
                || rest_norm.starts_with("in\t")
                || rest_norm.starts_with("for ");
            if relative
                && let Some((seconds, end)) = parse_duration_with_end(rest)
                && end <= rest.len()
            {
                let tail = strip_leading_phrase(&rest[end..], &["to ", "чтобы ", "что ", "и "]);
                let text = clean_argument(tail);
                if text.chars().count() <= 300 {
                    return Some(Intent::ReminderCreate {
                        when: ReminderWhen::InSeconds(seconds),
                        text,
                    });
                }
            }
            if let Some((hour, minute, end)) = parse_time_with_end(rest)
                && end <= rest.len()
            {
                let tomorrow = has_word(&rest_norm, &["завтра", "tomorrow"]);
                let tail = strip_leading_phrase(
                    &rest[end..],
                    &["о ", "об ", "about ", "напомнить ", "to ", "что "],
                );
                let text = clean_argument(tail);
                if text.chars().count() <= 300 {
                    return Some(Intent::ReminderCreate {
                        when: ReminderWhen::At {
                            hour,
                            minute,
                            tomorrow,
                        },
                        text,
                    });
                }
            }
        }
    }

    // Timers ("таймер на 1 час 30 минут").
    if has_any(lower, &["таймер", "timer"]) {
        if let Some(seconds) = parse_duration_seconds(original) {
            return Some(Intent::TimerCreate { seconds });
        }
        return None;
    }

    // Alarms ("будильник на 7:30", "wake me at 6 am").
    if has_any(
        lower,
        &["будильник", "разбуди", "alarm", "wake me", "wake up"],
    ) && let Some((hour, minute)) = parse_time_of_day(original)
    {
        let recurrence = if has_any(lower, &["каждый день", "ежедневно", "every day", "daily"])
        {
            Recurrence::Daily
        } else if has_any(lower, &["по будням", "по рабочим", "weekdays", "week days"])
        {
            Recurrence::Weekdays
        } else {
            Recurrence::Once
        };
        return Some(Intent::AlarmCreate {
            hour,
            minute,
            recurrence,
        });
    }
    None
}

fn parse_power(lower: &str, bare: &str) -> Option<PowerAction> {
    const SHUTDOWN: &[&str] = &[
        "выключи компьютер",
        "выключи пк",
        "отключи компьютер",
        "заверши работу компьютера",
        "shutdown",
        "shut down",
        "turn off the computer",
        "power off the computer",
        "shut down the computer",
    ];
    const REBOOT: &[&str] = &[
        "перезагрузи компьютер",
        "перезагрузи пк",
        "перезагрузка компьютера",
        "reboot",
        "restart the computer",
        "restart computer",
        "reboot the computer",
    ];
    const LOCK: &[&str] = &[
        "заблокируй компьютер",
        "заблокируй экран",
        "блокировка экрана",
        "lock computer",
        "lock the computer",
        "lock screen",
        "lock the screen",
    ];
    // Only imperative first words count; questions like "как выключить компьютер" stay with the LLM.
    let first = bare.split_whitespace().next().unwrap_or("");
    if SHUTDOWN.contains(&bare)
        || (matches!(
            first,
            "выключи" | "отключи" | "shutdown" | "shut" | "turn" | "power"
        ) && has_any(bare, &["комп", "пк", "computer", "pc"]))
    {
        return Some(PowerAction::Shutdown);
    }
    if REBOOT.contains(&bare)
        || (matches!(first, "перезагрузи" | "reboot" | "restart")
            && has_any(bare, &["комп", "пк", "computer", "pc"]))
    {
        return Some(PowerAction::Reboot);
    }
    if LOCK.contains(&bare)
        || (matches!(first, "заблокируй" | "lock")
            && has_any(bare, &["комп", "экран", "computer", "screen"]))
    {
        return Some(PowerAction::Lock);
    }
    let _ = lower;
    None
}

fn parse_clipboard(original: &str, lower: &str, bare: &str) -> Option<Intent> {
    const GET: &[&str] = &[
        "что в буфере",
        "что в буфере обмена",
        "прочитай буфер",
        "прочитай буфер обмена",
        "что скопировано",
        "что я скопировал",
        "what's in my clipboard",
        "what is in my clipboard",
        "read clipboard",
        "read the clipboard",
        "show clipboard",
        "show the clipboard",
    ];
    if GET.contains(&bare) || bare.starts_with("что в буфере") {
        return Some(Intent::ClipboardGet);
    }
    for cue in [
        "скопируй в буфер обмена",
        "скопируй в буфер",
        "copy to clipboard",
        "copy into clipboard",
        "put in clipboard",
    ] {
        if let Some(rest) = take_after_ci(original, cue) {
            let text = clean_argument(rest);
            if !text.is_empty() {
                return Some(Intent::ClipboardSet { text });
            }
        }
    }
    let _ = lower;
    None
}

fn parse_github(original: &str, lower: &str, bare: &str) -> Option<GithubAction> {
    let ctx = has_any(lower, &["гитхаб", "github"]);
    let mine = has_word(lower, &["мои", "моих", "my", "меня"]);

    // "кто я на гитхабе", "github whoami"
    if bare == "github whoami"
        || bare == "whoami github"
        || has_any(
            bare,
            &[
                "кто я на гитхабе",
                "кто я в гитхабе",
                "who am i on github",
                "what's my github profile",
                "мой профиль на гитхабе",
            ],
        )
    {
        return Some(GithubAction::WhoAmI);
    }

    // Create issue: needs the explicit verb, never inferred from chat text.
    static CREATE_ISSUE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?i)^(?:создай|создать|create|open)\s+(?:(?:новую|new|a|an)\s+)?(?:(?:github|гитхаб\S*)\s+)?(?:задачу|issue|заявку)(?:\s+(?:на\s+гитхабе|в\s+гитхабе|on\s+github|in\s+github))?(?:\s+(?:в|in)\s+)?(?:([A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+))?\s*[:\-—]?\s*(.+)$",
        )
        .expect("create issue regex")
    });
    if let Some(caps) = CREATE_ISSUE.captures(original.trim()) {
        let repo = caps.get(1).map(|m| m.as_str().trim().to_string());
        let title = clean_argument(caps.get(2)?.as_str());
        if !title.is_empty() && title.chars().count() <= 200 {
            return Some(GithubAction::CreateIssue { repo, title });
        }
        return None;
    }

    // "найди на гитхабе rust", "search github for axum"
    static SEARCH: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?i)^(?:найди|поищи|search|find)\s+(?:на\s+гитхабе|в\s+гитхабе|on\s+github|github(?:\s+for)?)\s+(.+)$",
        )
        .expect("github search regex")
    });
    if let Some(caps) = SEARCH.captures(original.trim()) {
        let query = clean_argument(caps.get(1)?.as_str());
        if !query.is_empty() {
            return Some(GithubAction::SearchRepos { query });
        }
    }

    if has_any(lower, &["репозитор", "repositories", "repos"])
        && (ctx || mine || has_any(lower, &["покажи", "show", "list", "список"]))
    {
        return Some(GithubAction::Repos);
    }
    let issue_words = has_word(lower, &["issues", "issue", "иссы", "ишью"])
        || (has_any(lower, &["задачи", "задач"]) && ctx);
    if issue_words && (ctx || mine || has_any(lower, &["покажи", "show", "list", "какие"]))
    {
        return Some(GithubAction::Issues);
    }
    let pr_words = has_any(
        lower,
        &[
            "пул-реквест",
            "пул реквест",
            "pull request",
            "pull requests",
        ],
    ) || has_word(lower, &["prs", "pr"]);
    if pr_words && (ctx || mine || has_any(lower, &["покажи", "show", "list"])) {
        return Some(GithubAction::PullRequests);
    }
    if (has_any(lower, &["уведомлен"]) && ctx)
        || has_any(lower, &["github notifications", "notifications on github"])
    {
        return Some(GithubAction::Notifications);
    }
    let _ = original;
    None
}

fn parse_web_search(original: &str, _lower: &str) -> Option<Intent> {
    const CUES: &[(&str, SearchEngine)] = &[
        ("поищи в яндексе", SearchEngine::Yandex),
        ("найди в яндексе", SearchEngine::Yandex),
        ("поищи в яндекс", SearchEngine::Yandex),
        ("yandex search", SearchEngine::Yandex),
        ("search yandex for", SearchEngine::Yandex),
        ("поищи в интернете", SearchEngine::Google),
        ("найди в интернете", SearchEngine::Google),
        ("поищи в гугле", SearchEngine::Google),
        ("найди в гугле", SearchEngine::Google),
        ("поищи в google", SearchEngine::Google),
        ("найди в google", SearchEngine::Google),
        ("search the web for", SearchEngine::Google),
        ("search google for", SearchEngine::Google),
        ("search for", SearchEngine::Google),
        ("загугли", SearchEngine::Google),
        ("погугли", SearchEngine::Google),
    ];
    for (cue, engine) in CUES {
        if let Some(rest) = take_after_ci(original, cue) {
            let query = clean_argument(rest);
            if !query.is_empty() {
                return Some(Intent::WebSearch {
                    engine: *engine,
                    query,
                });
            }
        }
    }
    None
}

fn parse_weather(original: &str, lower: &str) -> Option<Intent> {
    let trigger = has_any(lower, &["погод", "weather", "прогноз", "forecast"])
        || has_any(
            lower,
            &[
                "сколько градусов",
                "какая температура",
                "temperature in",
                "how hot is it",
                "how cold is it",
            ],
        );
    if !trigger {
        return None;
    }
    let city = extract_city(original);
    Some(Intent::Weather { city })
}

const CITY_STOP_WORDS: &[&str] = &[
    "сейчас",
    "завтра",
    "сегодня",
    "на",
    "now",
    "today",
    "tomorrow",
    "please",
    "пожалуйста",
];

fn clean_city(raw: &str) -> String {
    let mut city = raw
        .trim()
        .trim_matches(|c: char| c.is_whitespace() || "?!.,;:。？！，；\"'«»".contains(c))
        .to_string();
    loop {
        let lower = normalize(&city);
        let mut changed = false;
        for suffix in [
            " на завтра",
            " завтра",
            " сегодня",
            " сейчас",
            " tomorrow",
            " today",
            " now",
            " пожалуйста",
            " please",
        ] {
            if lower.ends_with(suffix) {
                let keep = city.chars().count().saturating_sub(suffix.chars().count());
                city = city
                    .chars()
                    .take(keep)
                    .collect::<String>()
                    .trim()
                    .to_string();
                changed = true;
                break;
            }
        }
        if !changed {
            break;
        }
    }
    let lower = normalize(&city);
    if lower.is_empty() || CITY_STOP_WORDS.contains(&lower.as_str()) || city.chars().count() > 60 {
        return String::new();
    }
    city
}

fn extract_city(original: &str) -> Option<String> {
    static AFTER_TRIGGER: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?i)(?:погода|прогноз|weather|forecast|температура|temperature)(?:\s+(?:сейчас|now|на\s+завтра|завтра|today|tomorrow))?\s+(?:в|во|in|for)\s+([^?!.,;]+)",
        )
        .expect("weather city regex")
    });
    static AFTER_DEGREES: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?i)(?:сколько\s+градусов|какая\s+(?:сейчас\s+)?температура|how\s+(?:hot|cold)\s+is\s+it)\s+(?:в|in)\s+([^?!.,;]+)",
        )
        .expect("weather degrees regex")
    });
    static DIRECT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)^\s*(?:погода|weather|forecast|прогноз)\s+(?:в\s+|in\s+|for\s+)?([A-Za-zА-Яа-яЁё][A-Za-zА-Яа-яЁё0-9\- ]{1,50})\s*$").expect("weather direct regex")
    });
    for re in [&*AFTER_DEGREES, &*AFTER_TRIGGER, &*DIRECT] {
        if let Some(caps) = re.captures(original.trim()) {
            let city = clean_city(caps.get(1)?.as_str());
            if !city.is_empty() {
                return Some(city);
            }
        }
    }
    None
}

fn has_open_prefix(lower: &str) -> bool {
    const VERBS: &[&str] = &[
        "открой",
        "открыть",
        "запусти",
        "запустить",
        "подними",
        "поднять",
        "вруби",
        "включи",
        "включить",
        "перейди",
        "open",
        "launch",
        "start",
        "run",
        "visit",
        "go to",
    ];
    VERBS.iter().any(|verb| {
        lower
            .strip_prefix(verb)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with(char::is_whitespace))
    })
}

fn extract_open_target(original: &str) -> Option<String> {
    for cue in [
        "откройте",
        "открой",
        "открыть",
        "запусти",
        "запустить",
        "подними",
        "поднять",
        "вруби",
        "включи",
        "включить",
        "перейди",
        "go to",
        "visit",
        "launch",
        "start",
        "open",
        "run",
    ] {
        if let Some(raw_rest) = take_after_ci(original, cue) {
            // English verbs need a word boundary ("opencode" is not "open code").
            if cue.is_ascii() && !raw_rest.is_empty() && !raw_rest.starts_with(char::is_whitespace)
            {
                continue;
            }
            let rest = raw_rest.trim();
            if rest.is_empty() {
                continue;
            }
            let target = normalize(trim_punct(rest));
            return Some(target);
        }
    }
    None
}

fn parse_localhost_url(original: &str) -> Option<String> {
    static HOST: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?i)(localhost|127\.0\.0\.1|0\.0\.0\.0|локалхост|локальный\s+сервер|local\s+server|дев\s+сервер|dev\s+server|веб\s+сервер|web\s+server|local\s+host|локальный\s+хост)(?:\s*:)?(?:\s*(?:на|on)\s+)?\s*(\d{2,5})?(/[^\s]*)?",
        )
        .expect("localhost regex")
    });
    let caps = HOST.captures(original)?;
    let port = caps
        .get(2)
        .map(|m| m.as_str().to_string())
        .filter(|p| p.parse::<u16>().is_ok_and(|n| n > 0))
        .map(|p| format!(":{p}"))
        .unwrap_or_default();
    let path = caps
        .get(3)
        .map(|m| {
            m.as_str()
                .trim_end_matches(|c: char| "?!.,;:)]}".contains(c))
                .to_string()
        })
        .filter(|p| p.starts_with('/'))
        .unwrap_or_default();
    let raw = format!("http://localhost{port}{path}");
    let parsed = url::Url::parse(&raw).ok()?;
    Some(parsed.to_string())
}

fn parse_open(original: &str, lower: &str) -> Option<Intent> {
    let open_prefix = has_open_prefix(lower);

    // Local dev servers: "запусти localhost:3000", "включи local server на 5173".
    if (open_prefix || lower.contains("localhost"))
        && has_any(
            lower,
            &[
                "localhost",
                "127.0.0.1",
                "0.0.0.0",
                "локалхост",
                "локальный сервер",
                "local server",
                "дев сервер",
                "dev server",
                "веб сервер",
                "web server",
                "local host",
                "локальный хост",
            ],
        )
        && let Some(url) = parse_localhost_url(original)
    {
        return Some(Intent::OpenUrl { url });
    }

    // Explicit URLs/domains in an open-style phrase.
    static URL_RE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?i)(https?://[^\s]+|www\.[a-z0-9-]+(?:\.[a-z0-9-]+)+(?:/[^\s]*)?|\b[a-z0-9-]+(?:\.[a-z0-9-]+)*\.(?:com|ru|org|net|io|dev|app|me|co|ai|info|xyz|tv|edu|gov)(?:/[^\s]*)?)",
        )
        .expect("url regex")
    });
    if let Some(m) = URL_RE.find(original) {
        let raw = m
            .as_str()
            .trim_end_matches(|c: char| "?!.,;:)]}".contains(c));
        let with_scheme = if raw.to_lowercase().starts_with("http://")
            || raw.to_lowercase().starts_with("https://")
        {
            raw.to_string()
        } else {
            format!("https://{raw}")
        };
        let looks_like_whole_request = lower.starts_with("http://")
            || lower.starts_with("https://")
            || normalize(raw) == normalize(trim_punct(original));
        if (open_prefix || looks_like_whole_request)
            && let Ok(parsed) = url::Url::parse(&with_scheme)
            && matches!(parsed.scheme(), "http" | "https")
            && parsed.host_str().is_some()
        {
            return Some(Intent::OpenUrl {
                url: parsed.to_string(),
            });
        }
    }

    let target = extract_open_target(original)?;
    let site_target = strip_leading_phrase(&target, &["сайт ", "site ", "страницу ", "page "]);
    let site = match normalize(trim_punct(site_target)).as_str() {
        "youtube" | "ютуб" => Some("https://www.youtube.com/"),
        "github" | "гитхаб" => Some("https://github.com/"),
        "google" | "гугл" => Some("https://www.google.com/"),
        "yandex" | "яндекс" => Some("https://ya.ru/"),
        "vk" | "вк" | "вконтакте" => Some("https://vk.com/"),
        _ => None,
    };
    if let Some(url) = site {
        return Some(Intent::OpenUrl {
            url: url.to_string(),
        });
    }

    let app_target = strip_leading_phrase(&target, &["приложение ", "app ", "программу "]);
    let app = match normalize(trim_punct(app_target)).as_str() {
        "блокнот" | "notepad" => Some(AppAlias::Notepad),
        "калькулятор" | "calculator" | "calc" => Some(AppAlias::Calculator),
        "проводник" | "explorer" | "file explorer" => Some(AppAlias::Explorer),
        "paint" | "пейнт" | "паинт" | "mspaint" => Some(AppAlias::Paint),
        "браузер" | "browser" => Some(AppAlias::Browser),
        "терминал" | "terminal" | "консоль" | "command prompt" | "cmd" => {
            Some(AppAlias::Terminal)
        }
        "диспетчер задач" | "task manager" | "taskmgr" => Some(AppAlias::TaskManager),
        "параметры" | "windows settings" | "settings" => Some(AppAlias::Settings),
        _ => None,
    };
    app.map(|app| Intent::OpenApp { app })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn intent(text: &str) -> Intent {
        parse(text).unwrap_or_else(|| panic!("expected an intent for {text:?}"))
    }

    #[test]
    fn wake_word_and_social_phrases() {
        assert_eq!(intent("Кварк"), Intent::Greeting);
        assert_eq!(intent("Кварк, привет!"), Intent::Greeting);
        assert_eq!(intent("qwark, what can you do?"), Intent::Help);
        assert_eq!(intent("Кто ты?"), Intent::WhoAreYou);
        assert_eq!(intent("кварк стоп"), Intent::Stop);
        assert_eq!(intent("до свидания"), Intent::Farewell);
        assert_eq!(intent("кыш"), Intent::Dismiss);
        assert_eq!(intent("отмена"), Intent::NothingToCancel);
        assert!(parse("кварик").is_none());
    }

    #[test]
    fn time_and_date_in_several_languages() {
        assert_eq!(intent("Кварк, который час?"), Intent::Time);
        assert_eq!(intent("What time is it?"), Intent::Time);
        assert_eq!(intent("¿Qué hora es?"), Intent::Time);
        assert_eq!(intent("现在几点？"), Intent::Time);
        assert_eq!(intent("今何時ですか"), Intent::Time);
        assert_eq!(intent("지금 몇 시야?"), Intent::Time);
        assert_eq!(intent("Какое сегодня число?"), Intent::Date);
        assert_eq!(intent("What day is it?"), Intent::Date);
        assert!(parse("расскажи, что такое время").is_none());
    }

    #[test]
    fn calculator_intents_and_errors() {
        match intent("посчитай (12 + 8) * 3") {
            Intent::Calculate { outcome: Ok(v) } => assert_eq!(v, 60.0),
            other => panic!("unexpected {other:?}"),
        }
        match intent("посчитай 10 / 0") {
            Intent::Calculate {
                outcome: Err(calc::CalcError::DivisionByZero),
            } => {}
            other => panic!("unexpected {other:?}"),
        }
        assert!(parse("what is the capital of France?").is_none());
    }

    #[test]
    fn memory_commands_keep_fresh_content() {
        assert_eq!(
            intent("Запомни, что меня зовут Иван"),
            Intent::Remember {
                content: "меня зовут Иван".into()
            }
        );
        assert_eq!(
            intent("remember: I like green tea"),
            Intent::Remember {
                content: "I like green tea".into()
            }
        );
        assert_eq!(intent("что ты помнишь?"), Intent::Recall);
        assert_eq!(intent("забудь всё"), Intent::ForgetAll);
        assert_eq!(
            intent("Забудь, что я люблю пельмени"),
            Intent::Forget {
                query: "я люблю пельмени".into()
            }
        );
        assert!(parse("запомни").is_none());
    }

    #[test]
    fn timers_alarms_and_reminders() {
        assert_eq!(
            intent("поставь таймер на 1 час 30 минут"),
            Intent::TimerCreate { seconds: 5400 }
        );
        assert_eq!(
            intent("set a timer for 5 minutes"),
            Intent::TimerCreate { seconds: 300 }
        );
        assert_eq!(
            intent("какие таймеры?"),
            Intent::SchedulesList {
                kind: Some(ScheduleKind::Timer)
            }
        );
        assert_eq!(
            intent("отмени таймер"),
            Intent::ScheduleCancel {
                kind: Some(ScheduleKind::Timer),
                all: false
            }
        );
        assert_eq!(
            intent("cancel all reminders"),
            Intent::ScheduleCancel {
                kind: Some(ScheduleKind::Reminder),
                all: true
            }
        );
        assert_eq!(
            intent("поставь будильник на 6 утра каждый день"),
            Intent::AlarmCreate {
                hour: 6,
                minute: 0,
                recurrence: Recurrence::Daily
            }
        );
        assert_eq!(
            intent("wake me at 7:30 am on weekdays"),
            Intent::AlarmCreate {
                hour: 7,
                minute: 30,
                recurrence: Recurrence::Weekdays
            }
        );
        assert_eq!(
            intent("напомни через 10 минут выключить духовку"),
            Intent::ReminderCreate {
                when: ReminderWhen::InSeconds(600),
                text: "выключить духовку".into()
            }
        );
        assert_eq!(
            intent("remind me in 5 minutes to call mom"),
            Intent::ReminderCreate {
                when: ReminderWhen::InSeconds(300),
                text: "call mom".into()
            }
        );
        assert_eq!(
            intent("напомни завтра в 9:00 позвонить маме"),
            Intent::ReminderCreate {
                when: ReminderWhen::At {
                    hour: 9,
                    minute: 0,
                    tomorrow: true
                },
                text: "позвонить маме".into()
            }
        );
    }

    #[test]
    fn open_urls_localhost_search_and_apps() {
        assert_eq!(
            intent("запусти localhost"),
            Intent::OpenUrl {
                url: "http://localhost/".into()
            }
        );
        assert_eq!(
            intent("запусти localhost:3000"),
            Intent::OpenUrl {
                url: "http://localhost:3000/".into()
            }
        );
        assert_eq!(
            intent("включи local server на 5173"),
            Intent::OpenUrl {
                url: "http://localhost:5173/".into()
            }
        );
        assert_eq!(
            intent("открой localhost:3000/api?x=1"),
            Intent::OpenUrl {
                url: "http://localhost:3000/api?x=1".into()
            }
        );
        assert_eq!(
            intent("открой сайт example.com"),
            Intent::OpenUrl {
                url: "https://example.com/".into()
            }
        );
        assert_eq!(
            intent("открой ютуб"),
            Intent::OpenUrl {
                url: "https://www.youtube.com/".into()
            }
        );
        assert_eq!(
            intent("загугли погоду в Москве"),
            Intent::WebSearch {
                engine: SearchEngine::Google,
                query: "погоду в Москве".into()
            }
        );
        assert_eq!(
            intent("поищи в яндексе rust axum"),
            Intent::WebSearch {
                engine: SearchEngine::Yandex,
                query: "rust axum".into()
            }
        );
        assert_eq!(
            intent("открой блокнот"),
            Intent::OpenApp {
                app: AppAlias::Notepad
            }
        );
        assert_eq!(
            intent("open calculator"),
            Intent::OpenApp {
                app: AppAlias::Calculator
            }
        );
        assert!(parse("открой холодильник").is_none());
    }

    #[test]
    fn weather_city_extraction() {
        assert_eq!(
            intent("Какая погода в Москве?"),
            Intent::Weather {
                city: Some("Москве".into())
            }
        );
        assert_eq!(
            intent("погода на завтра в Казани"),
            Intent::Weather {
                city: Some("Казани".into())
            }
        );
        assert_eq!(
            intent("сколько градусов в Сочи?"),
            Intent::Weather {
                city: Some("Сочи".into())
            }
        );
        assert_eq!(
            intent("what's the weather in Berlin?"),
            Intent::Weather {
                city: Some("Berlin".into())
            }
        );
        assert_eq!(
            intent("forecast for New York"),
            Intent::Weather {
                city: Some("New York".into())
            }
        );
        assert_eq!(intent("погода"), Intent::Weather { city: None });
        assert_eq!(intent("weather today"), Intent::Weather { city: None });
    }

    #[test]
    fn clipboard_commands() {
        assert_eq!(intent("что в буфере обмена?"), Intent::ClipboardGet);
        assert_eq!(
            intent("скопируй в буфер Привет, мир!"),
            Intent::ClipboardSet {
                text: "Привет, мир".into()
            }
        );
    }

    #[test]
    fn github_commands() {
        assert_eq!(
            intent("кто я на гитхабе?"),
            Intent::Github {
                action: GithubAction::WhoAmI
            }
        );
        assert_eq!(
            intent("покажи мои репозитории"),
            Intent::Github {
                action: GithubAction::Repos
            }
        );
        assert_eq!(
            intent("какие у меня issues"),
            Intent::Github {
                action: GithubAction::Issues
            }
        );
        assert_eq!(
            intent("покажи пул-реквесты"),
            Intent::Github {
                action: GithubAction::PullRequests
            }
        );
        assert_eq!(
            intent("уведомления гитхаба"),
            Intent::Github {
                action: GithubAction::Notifications
            }
        );
        assert_eq!(
            intent("найди на гитхабе rust"),
            Intent::Github {
                action: GithubAction::SearchRepos {
                    query: "rust".into()
                }
            }
        );
        assert_eq!(
            intent("создай issue в owner/repo: Исправить баг"),
            Intent::Github {
                action: GithubAction::CreateIssue {
                    repo: Some("owner/repo".into()),
                    title: "Исправить баг".into()
                }
            }
        );
        assert_eq!(
            intent("create github issue fix login"),
            Intent::Github {
                action: GithubAction::CreateIssue {
                    repo: None,
                    title: "fix login".into()
                }
            }
        );
    }

    #[test]
    fn power_actions_need_imperatives() {
        assert_eq!(
            intent("выключи компьютер"),
            Intent::Power {
                action: PowerAction::Shutdown
            }
        );
        assert_eq!(
            intent("перезагрузи компьютер"),
            Intent::Power {
                action: PowerAction::Reboot
            }
        );
        assert_eq!(
            intent("lock screen"),
            Intent::Power {
                action: PowerAction::Lock
            }
        );
        assert!(parse("как выключить компьютер").is_none());
    }

    #[test]
    fn random_commands() {
        assert_eq!(
            intent("подбрось монетку"),
            Intent::Random {
                kind: RandomKind::Coin
            }
        );
        assert_eq!(
            intent("брось кубик"),
            Intent::Random {
                kind: RandomKind::Die
            }
        );
        assert_eq!(
            intent("случайное число от 1 до 10"),
            Intent::Random {
                kind: RandomKind::Number { min: 1, max: 10 }
            }
        );
        assert!(parse("случайное число от 10 до 1").is_none());
    }
}
