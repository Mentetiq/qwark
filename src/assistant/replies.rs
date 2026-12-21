//! Fresh, localized wording for deterministic handlers. Russian and English are
//! fully covered; the eight other UI languages fall back to English server replies.

use chrono::{DateTime, Datelike, Local, Utc};

use crate::command::calc::{CalcError, format_number};
use crate::command::datetime::parse_utc;
use crate::github::{IssueItem, NotificationItem, RepoItem};
use crate::lang::ReplyLang;
use crate::models::{Recurrence, Schedule, ScheduleKind};

pub fn help(lang: ReplyLang) -> &'static str {
    match lang {
        ReplyLang::Ru => {
            "Я Кварк. Могу отвечать на вопросы, считать, ставить таймеры, будильники и напоминания, \
             запоминать факты, подсказывать время, дату и прогноз погоды, открывать сайты и приложения, \
             искать в интернете и работать с буфером обмена. Если добавлен токен, читаю GitHub: профиль, \
             репозитории, задачи и уведомления. А ещё открываю локальные серверы вроде localhost:3000. \
             Выключение, перезагрузка и создание задач GitHub сначала спрашивают подтверждение."
        }
        ReplyLang::En => {
            "I'm Qwark. I can answer questions, do arithmetic, set timers, alarms and reminders, remember \
             facts, tell you the time, date and forecast, open sites and apps, search the web and work \
             with the clipboard. With a saved token I can also read GitHub: your profile, repositories, \
             issues and notifications. I open local dev servers like localhost:3000 too. Shutdown, reboot \
             and creating GitHub issues always ask for confirmation first."
        }
    }
}

pub fn who_are_you(lang: ReplyLang) -> &'static str {
    match lang {
        ReplyLang::Ru => {
            "Я Кварк — небольшой локальный помощник. Отвечаю текстом и голосом, а историю, память и \
             настройки храню на этом компьютере."
        }
        ReplyLang::En => {
            "I'm Qwark, a small local-first companion. I answer in text and voice, and keep your history, \
             memories and settings on this computer."
        }
    }
}

pub fn stop(lang: ReplyLang) -> &'static str {
    match lang {
        ReplyLang::Ru => "Хорошо, останавливаюсь.",
        ReplyLang::En => "Okay, stopping.",
    }
}

pub fn farewell(lang: ReplyLang) -> &'static str {
    match lang {
        ReplyLang::Ru => "До встречи! Буду рядом, если понадоблюсь.",
        ReplyLang::En => "See you! I'll be right here if you need me.",
    }
}

pub fn dismiss(lang: ReplyLang) -> &'static str {
    match lang {
        ReplyLang::Ru => "Спрячусь в угол. Позови, когда понадоблюсь.",
        ReplyLang::En => "I'll tuck myself into the corner. Call me when you need me.",
    }
}

pub fn nothing_to_cancel(lang: ReplyLang) -> &'static str {
    match lang {
        ReplyLang::Ru => "Сейчас нечего отменять.",
        ReplyLang::En => "There's nothing waiting to be cancelled.",
    }
}

pub fn time_now(lang: ReplyLang) -> String {
    let now = Local::now();
    match lang {
        ReplyLang::Ru => format!("Сейчас {}.", now.format("%H:%M")),
        ReplyLang::En => format!("It's {}.", now.format("%H:%M")),
    }
}

const WEEKDAYS_RU: [&str; 7] = [
    "понедельник",
    "вторник",
    "среда",
    "четверг",
    "пятница",
    "суббота",
    "воскресенье",
];
const MONTHS_RU: [&str; 12] = [
    "января",
    "февраля",
    "марта",
    "апреля",
    "мая",
    "июня",
    "июля",
    "августа",
    "сентября",
    "октября",
    "ноября",
    "декабря",
];
const WEEKDAYS_EN: [&str; 7] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];
const MONTHS_EN: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

pub fn date_today(lang: ReplyLang) -> String {
    let now = Local::now();
    let weekday = now.weekday().num_days_from_monday() as usize;
    let month = now.month0() as usize;
    match lang {
        ReplyLang::Ru => format!(
            "Сегодня {}, {} {} {} г.",
            WEEKDAYS_RU[weekday],
            now.day(),
            MONTHS_RU[month],
            now.year()
        ),
        ReplyLang::En => format!(
            "Today is {}, {} {} {}.",
            WEEKDAYS_EN[weekday],
            now.day(),
            MONTHS_EN[month],
            now.year()
        ),
    }
}

pub fn calc_ok(lang: ReplyLang, value: f64) -> String {
    match lang {
        ReplyLang::Ru => format!("Получается {}.", format_number(value)),
        ReplyLang::En => format!("That comes to {}.", format_number(value)),
    }
}

pub fn calc_error(lang: ReplyLang, error: &CalcError) -> String {
    match (lang, error) {
        (ReplyLang::Ru, CalcError::DivisionByZero) => "На ноль делить нельзя.".to_string(),
        (ReplyLang::Ru, CalcError::TooComplex) => "Пример слишком длинный — давай попроще.".to_string(),
        (ReplyLang::Ru, CalcError::NotFinite) => "Число получилось слишком большим, я такое не посчитаю.".to_string(),
        (ReplyLang::Ru, CalcError::Empty) => "Напиши пример, который нужно посчитать.".to_string(),
        (ReplyLang::Ru, CalcError::InvalidExpression) => {
            "Не получилось разобрать пример. Запиши его числами и знаками + − × ÷, степени через ^ и скобками.".to_string()
        }
        (ReplyLang::En, CalcError::DivisionByZero) => "You can't divide by zero.".to_string(),
        (ReplyLang::En, CalcError::TooComplex) => "That sum is too long for me — try a shorter one.".to_string(),
        (ReplyLang::En, CalcError::NotFinite) => "That number is too large for me to work out.".to_string(),
        (ReplyLang::En, CalcError::Empty) => "Write the sum you'd like me to work out.".to_string(),
        (ReplyLang::En, CalcError::InvalidExpression) => {
            "I couldn't read that sum. Try digits with + − × ÷, ^ for powers, and parentheses.".to_string()
        }
    }
}

pub fn dice(lang: ReplyLang, value: u32) -> String {
    match lang {
        ReplyLang::Ru => format!("Выпало {value}."),
        ReplyLang::En => format!("You rolled {value}."),
    }
}

pub fn random_number(lang: ReplyLang, value: i64) -> String {
    match lang {
        ReplyLang::Ru => format!("Случайное число: {value}."),
        ReplyLang::En => format!("Your random number: {value}."),
    }
}

pub fn action_failed(lang: ReplyLang, detail: &str) -> String {
    match lang {
        ReplyLang::Ru => format!("Не получилось: {detail}"),
        ReplyLang::En => format!("That didn't work: {detail}"),
    }
}

pub fn clapboard_get(lang: ReplyLang, text: &str) -> String {
    let clipped: String = text.chars().take(1800).collect();
    let suffix = if text.chars().count() > 1800 {
        "…"
    } else {
        ""
    };
    match lang {
        ReplyLang::Ru => format!("В буфере обмена:\n{clipped}{suffix}"),
        ReplyLang::En => format!("Here's what's on the clipboard:\n{clipped}{suffix}"),
    }
}

pub fn clipboard_set(lang: ReplyLang) -> &'static str {
    match lang {
        ReplyLang::Ru => "Скопировал в буфер обмена.",
        ReplyLang::En => "Copied to the clipboard.",
    }
}

pub fn opening_url(lang: ReplyLang, url: &str) -> String {
    match lang {
        ReplyLang::Ru => format!("Открываю {url}"),
        ReplyLang::En => format!("Opening {url}"),
    }
}

pub fn launching_app(lang: ReplyLang, label: &str) -> String {
    match lang {
        ReplyLang::Ru => format!("Запускаю: {label}."),
        ReplyLang::En => format!("Launching {label}."),
    }
}

pub fn searching(lang: ReplyLang, engine: &str, query: &str) -> String {
    match lang {
        ReplyLang::Ru => format!("Ищу в {engine}: «{query}»."),
        ReplyLang::En => format!("Searching {engine} for: “{query}”."),
    }
}

// ------------------------------------------------------------------ memory

pub fn remembered(lang: ReplyLang, content: &str) -> String {
    match lang {
        ReplyLang::Ru => format!("Запомнил: «{content}»."),
        ReplyLang::En => format!("Got it — I'll remember: “{content}”."),
    }
}

pub fn already_remembered(lang: ReplyLang, content: &str) -> String {
    match lang {
        ReplyLang::Ru => format!("Это я уже помню: «{content}»."),
        ReplyLang::En => format!("I already remember that: “{content}”."),
    }
}

pub fn memory_limit(lang: ReplyLang) -> &'static str {
    match lang {
        ReplyLang::Ru => {
            "В памяти уже 200 фактов — больше не поместится. Удали что-нибудь лишнее в настройках."
        }
        ReplyLang::En => {
            "Memory already holds 200 facts. Remove a few in Settings before adding more."
        }
    }
}

pub fn memory_empty(lang: ReplyLang) -> &'static str {
    match lang {
        ReplyLang::Ru => "Пока ничего не запомнил. Скажи «Запомни: …», и я сохраню это здесь.",
        ReplyLang::En => {
            "I haven't saved any facts yet. Say “Remember: …” and I'll keep it on this computer."
        }
    }
}

pub fn memory_list(lang: ReplyLang, facts: &[String]) -> String {
    let mut out = match lang {
        ReplyLang::Ru => "Вот что я помню:".to_string(),
        ReplyLang::En => "Here's what I remember:".to_string(),
    };
    for fact in facts {
        out.push_str(&format!("\n• {fact}"));
    }
    out
}

pub fn forgot_all(lang: ReplyLang, removed: usize) -> String {
    match lang {
        ReplyLang::Ru => format!("Очистил память: удалено фактов — {removed}."),
        ReplyLang::En => format!("Memory cleared — {removed} facts removed."),
    }
}

pub fn forgot_none(lang: ReplyLang, already_empty: bool) -> String {
    match (lang, already_empty) {
        (ReplyLang::Ru, true) => "Память и так пуста.".to_string(),
        (ReplyLang::Ru, false) => "Не нашёл такого факта в памяти.".to_string(),
        (ReplyLang::En, true) => "Memory is already empty.".to_string(),
        (ReplyLang::En, false) => "I couldn't find a matching fact in memory.".to_string(),
    }
}

pub fn forgotten(lang: ReplyLang, facts: &[String]) -> String {
    match lang {
        ReplyLang::Ru => format!(
            "Забыл: {}.",
            facts
                .iter()
                .map(|f| format!("«{f}»"))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        ReplyLang::En => format!(
            "Forgotten: {}.",
            facts
                .iter()
                .map(|f| format!("“{f}”"))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}

// --------------------------------------------------------------- schedules

pub fn duration_compact(seconds: i64, lang: ReplyLang) -> String {
    let seconds = seconds.max(0);
    let days = seconds / 86_400;
    let hours = (seconds % 86_400) / 3_600;
    let minutes = (seconds % 3_600) / 60;
    let secs = seconds % 60;
    let (du, hu, mu, su) = match lang {
        ReplyLang::Ru => ("д", "ч", "мин", "с"),
        ReplyLang::En => ("d", "h", "min", "s"),
    };
    let mut parts: Vec<String> = Vec::new();
    if days > 0 {
        parts.push(format!("{days} {du}"));
    }
    if hours > 0 {
        parts.push(format!("{hours} {hu}"));
    }
    if minutes > 0 {
        parts.push(format!("{minutes} {mu}"));
    }
    if secs > 0 || parts.is_empty() {
        parts.push(format!("{secs} {su}"));
    }
    parts.join(" ")
}

pub fn default_reminder_label(lang: ReplyLang) -> &'static str {
    match lang {
        ReplyLang::Ru => "Напоминание",
        ReplyLang::En => "Reminder",
    }
}

pub fn kind_label(kind: ScheduleKind, lang: ReplyLang) -> &'static str {
    match (kind, lang) {
        (ScheduleKind::Timer, ReplyLang::Ru) => "Таймер",
        (ScheduleKind::Timer, ReplyLang::En) => "Timer",
        (ScheduleKind::Alarm, ReplyLang::Ru) => "Будильник",
        (ScheduleKind::Alarm, ReplyLang::En) => "Alarm",
        (ScheduleKind::Reminder, ReplyLang::Ru) => "Напоминание",
        (ScheduleKind::Reminder, ReplyLang::En) => "Reminder",
    }
}

pub fn recurrence_label(recurrence: Recurrence, lang: ReplyLang) -> &'static str {
    match (recurrence, lang) {
        (Recurrence::Once, ReplyLang::Ru) => "один раз",
        (Recurrence::Once, ReplyLang::En) => "once",
        (Recurrence::Daily, ReplyLang::Ru) => "каждый день",
        (Recurrence::Daily, ReplyLang::En) => "every day",
        (Recurrence::Weekdays, ReplyLang::Ru) => "по будням",
        (Recurrence::Weekdays, ReplyLang::En) => "on weekdays",
    }
}

fn local_due(due_utc: &str) -> Option<DateTime<Local>> {
    parse_utc(due_utc).map(|dt| dt.with_timezone(&Local))
}

/// "сегодня в 14:05", "завтра в 07:30", "25.12 в 09:00" / English equivalents.
pub fn due_when(due_utc: &str, lang: ReplyLang) -> String {
    let Some(due) = local_due(due_utc) else {
        return due_utc.to_string();
    };
    let now = Local::now();
    let days = (due.date_naive() - now.date_naive()).num_days();
    let time = due.format("%H:%M");
    match (lang, days) {
        (ReplyLang::Ru, 0) => format!("сегодня в {time}"),
        (ReplyLang::Ru, 1) => format!("завтра в {time}"),
        (ReplyLang::Ru, _) => format!("{} в {time}", due.format("%d.%m")),
        (ReplyLang::En, 0) => format!("today at {time}"),
        (ReplyLang::En, 1) => format!("tomorrow at {time}"),
        (ReplyLang::En, _) => format!("on {} at {time}", due.format("%d.%m")),
    }
}

pub fn notification_text(schedule: &Schedule, lang: ReplyLang) -> String {
    match (schedule.kind, lang) {
        (ScheduleKind::Timer, ReplyLang::Ru) => format!("Таймер на {} сработал.", schedule.label),
        (ScheduleKind::Timer, ReplyLang::En) => format!("Your {} timer is up.", schedule.label),
        (ScheduleKind::Alarm, ReplyLang::Ru) => {
            format!("Будильник на {}. Пора вставать!", schedule.label)
        }
        (ScheduleKind::Alarm, ReplyLang::En) => {
            format!("Alarm for {}. Time to get up!", schedule.label)
        }
        (ScheduleKind::Reminder, ReplyLang::Ru) => format!("Напоминание: {}.", schedule.label),
        (ScheduleKind::Reminder, ReplyLang::En) => format!("Reminder: {}.", schedule.label),
    }
}

pub fn timer_created(lang: ReplyLang, label: &str, due_utc: &str) -> String {
    match lang {
        ReplyLang::Ru => format!(
            "Таймер на {label} поставлен — сработает {}.",
            due_when(due_utc, lang)
        ),
        ReplyLang::En => format!(
            "Timer set for {label} — it will go off {}.",
            due_when(due_utc, lang)
        ),
    }
}

pub fn alarm_created(
    lang: ReplyLang,
    label: &str,
    recurrence: Recurrence,
    due_utc: &str,
) -> String {
    let when = due_when(due_utc, lang);
    match lang {
        ReplyLang::Ru => {
            if recurrence == Recurrence::Once {
                format!("Будильник на {label} — {when}.")
            } else {
                format!(
                    "Будильник на {label} ({when}), повтор: {}.",
                    recurrence_label(recurrence, lang)
                )
            }
        }
        ReplyLang::En => {
            if recurrence == Recurrence::Once {
                format!("Alarm set for {label}, {when}.")
            } else {
                format!(
                    "Alarm set for {label} ({when}), repeating {}.",
                    recurrence_label(recurrence, lang)
                )
            }
        }
    }
}

pub fn reminder_created(lang: ReplyLang, text: &str, due_utc: &str) -> String {
    let when = due_when(due_utc, lang);
    let text = if text.trim().is_empty() {
        match lang {
            ReplyLang::Ru => "напоминание",
            ReplyLang::En => "reminder",
        }
    } else {
        text.trim()
    };
    match lang {
        ReplyLang::Ru => format!("Хорошо, напомню {when}: {text}."),
        ReplyLang::En => format!("Okay, I'll remind you {when}: {text}."),
    }
}

pub fn schedules_empty(lang: ReplyLang, kind: Option<ScheduleKind>) -> String {
    match (lang, kind) {
        (ReplyLang::Ru, Some(ScheduleKind::Timer)) => "Активных таймеров нет.".to_string(),
        (ReplyLang::Ru, Some(ScheduleKind::Alarm)) => "Будильники не поставлены.".to_string(),
        (ReplyLang::Ru, Some(ScheduleKind::Reminder)) => "Активных напоминаний нет.".to_string(),
        (ReplyLang::Ru, None) => "Сейчас ничего не запланировано.".to_string(),
        (ReplyLang::En, Some(ScheduleKind::Timer)) => "There are no active timers.".to_string(),
        (ReplyLang::En, Some(ScheduleKind::Alarm)) => "No alarms are set.".to_string(),
        (ReplyLang::En, Some(ScheduleKind::Reminder)) => {
            "There are no active reminders.".to_string()
        }
        (ReplyLang::En, None) => "Nothing is scheduled right now.".to_string(),
    }
}

pub fn schedules_list(
    lang: ReplyLang,
    kind: Option<ScheduleKind>,
    schedules: &[Schedule],
) -> String {
    if schedules.is_empty() {
        return schedules_empty(lang, kind);
    }
    let header = match (lang, kind) {
        (ReplyLang::Ru, Some(ScheduleKind::Timer)) => "Активные таймеры:",
        (ReplyLang::Ru, Some(ScheduleKind::Alarm)) => "Будильники:",
        (ReplyLang::Ru, Some(ScheduleKind::Reminder)) => "Активные напоминания:",
        (ReplyLang::Ru, None) => "Расписание:",
        (ReplyLang::En, Some(ScheduleKind::Timer)) => "Active timers:",
        (ReplyLang::En, Some(ScheduleKind::Alarm)) => "Alarms:",
        (ReplyLang::En, Some(ScheduleKind::Reminder)) => "Active reminders:",
        (ReplyLang::En, None) => "Schedule:",
    };
    let mut lines = vec![header.to_string()];
    for schedule in schedules {
        let when = due_when(&schedule.due_at, lang);
        let line = match (schedule.kind, lang) {
            (ScheduleKind::Timer, ReplyLang::Ru) => {
                format!("• Таймер на {} — {when}", schedule.label)
            }
            (ScheduleKind::Timer, ReplyLang::En) => format!("• {} timer — {when}", schedule.label),
            (ScheduleKind::Alarm, ReplyLang::Ru) => {
                if schedule.recurrence == Recurrence::Once {
                    format!("• Будильник на {} — {when}", schedule.label)
                } else {
                    format!(
                        "• Будильник на {} — {when}, {}",
                        schedule.label,
                        recurrence_label(schedule.recurrence, lang)
                    )
                }
            }
            (ScheduleKind::Alarm, ReplyLang::En) => {
                if schedule.recurrence == Recurrence::Once {
                    format!("• Alarm for {} — {when}", schedule.label)
                } else {
                    format!(
                        "• Alarm for {} — {when}, {}",
                        schedule.label,
                        recurrence_label(schedule.recurrence, lang)
                    )
                }
            }
            (ScheduleKind::Reminder, ReplyLang::Ru) => {
                format!("• Напоминание: «{}» — {when}", schedule.label)
            }
            (ScheduleKind::Reminder, ReplyLang::En) => {
                format!("• Reminder: “{}” — {when}", schedule.label)
            }
        };
        lines.push(line);
    }
    lines.join("\n")
}

pub fn schedule_cancelled(lang: ReplyLang, count: usize, schedule: Option<&Schedule>) -> String {
    match (lang, count, schedule) {
        (_, 0, _) => match lang {
            ReplyLang::Ru => "Нечего отменять — подходящих активных записей нет.".to_string(),
            ReplyLang::En => "Nothing to cancel — there are no matching active items.".to_string(),
        },
        (ReplyLang::Ru, 1, Some(item)) => {
            format!("Отменил: {} «{}».", kind_label(item.kind, lang), item.label)
        }
        (ReplyLang::En, 1, Some(item)) => format!(
            "Cancelled the {} “{}”.",
            kind_label(item.kind, lang),
            item.label
        ),
        (ReplyLang::Ru, n, _) => format!("Отменил записей: {n}."),
        (ReplyLang::En, n, _) => format!("Cancelled {n} scheduled items."),
    }
}

// ---------------------------------------------------------------- power/GitHub

pub fn power_confirm_prompt(lang: ReplyLang, action: crate::command::PowerAction) -> String {
    let what = match (lang, action) {
        (ReplyLang::Ru, crate::command::PowerAction::Shutdown) => "выключить компьютер",
        (ReplyLang::Ru, crate::command::PowerAction::Reboot) => "перезагрузить компьютер",
        (ReplyLang::Ru, crate::command::PowerAction::Lock) => "заблокировать экран",
        (ReplyLang::En, crate::command::PowerAction::Shutdown) => "shut down the computer",
        (ReplyLang::En, crate::command::PowerAction::Reboot) => "restart the computer",
        (ReplyLang::En, crate::command::PowerAction::Lock) => "lock the screen",
    };
    match lang {
        ReplyLang::Ru => format!(
            "Точно {what}? Напиши «подтверждаю» или «отмена». Подтверждение действует минуту."
        ),
        ReplyLang::En => format!(
            "Really {what}? Reply “confirm” or “cancel”. This request is valid for one minute."
        ),
    }
}

pub fn power_done(lang: ReplyLang, action: crate::command::PowerAction) -> String {
    match (lang, action) {
        (ReplyLang::Ru, crate::command::PowerAction::Shutdown) => {
            "Подтверждено. Выключаю компьютер.".to_string()
        }
        (ReplyLang::Ru, crate::command::PowerAction::Reboot) => {
            "Подтверждено. Перезагружаю компьютер.".to_string()
        }
        (ReplyLang::Ru, crate::command::PowerAction::Lock) => {
            "Подтверждено. Блокирую экран.".to_string()
        }
        (ReplyLang::En, crate::command::PowerAction::Shutdown) => {
            "Confirmed. Shutting down the computer.".to_string()
        }
        (ReplyLang::En, crate::command::PowerAction::Reboot) => {
            "Confirmed. Restarting the computer.".to_string()
        }
        (ReplyLang::En, crate::command::PowerAction::Lock) => {
            "Confirmed. Locking the screen.".to_string()
        }
    }
}

pub fn power_disabled(lang: ReplyLang) -> &'static str {
    match lang {
        ReplyLang::Ru => "Выключение и перезагрузка отключены в настройках автоматизации.",
        ReplyLang::En => "Shutdown and restart are disabled in Automation settings.",
    }
}

pub fn confirm_cancelled(lang: ReplyLang) -> &'static str {
    match lang {
        ReplyLang::Ru => "Отменил. Ничего не делаю.",
        ReplyLang::En => "Cancelled. Nothing will be done.",
    }
}

pub fn confirm_expired(lang: ReplyLang) -> &'static str {
    match lang {
        ReplyLang::Ru => {
            "Подтверждение устарело — ничего не делаю. Повтори команду, если всё ещё нужно."
        }
        ReplyLang::En => {
            "That confirmation expired, so I did nothing. Ask again if you still want it."
        }
    }
}

pub fn github_not_connected(lang: ReplyLang) -> &'static str {
    match lang {
        ReplyLang::Ru => {
            "GitHub пока не подключён. Добавь токен в «Настройки → Почта и GitHub» и попробуй снова."
        }
        ReplyLang::En => {
            "GitHub isn't connected yet. Add a token in Settings → Mail & GitHub and try again."
        }
    }
}

pub fn github_whoami(lang: ReplyLang, login: &str) -> String {
    match lang {
        ReplyLang::Ru => format!("На GitHub ты @{login}."),
        ReplyLang::En => format!("You're signed in to GitHub as @{login}."),
    }
}

pub fn github_repos(lang: ReplyLang, repos: &[RepoItem]) -> String {
    if repos.is_empty() {
        return match lang {
            ReplyLang::Ru => "На GitHub пока нет доступных репозиториев.".to_string(),
            ReplyLang::En => "No repositories are available on GitHub yet.".to_string(),
        };
    }
    let mut lines = vec![match lang {
        ReplyLang::Ru => "Последние репозитории на GitHub:".to_string(),
        ReplyLang::En => "Your most recently updated GitHub repositories:".to_string(),
    }];
    for (i, repo) in repos.iter().enumerate() {
        let description = repo
            .description
            .as_deref()
            .map(str::trim)
            .filter(|d| !d.is_empty())
            .map(|d| format!(" — {d}"))
            .unwrap_or_default();
        lines.push(format!(
            "{}. {} (★ {}){description}",
            i + 1,
            repo.full_name,
            repo.stars
        ));
    }
    lines.join("\n")
}

pub fn github_repo_search(lang: ReplyLang, query: &str, repos: &[RepoItem]) -> String {
    if repos.is_empty() {
        return match lang {
            ReplyLang::Ru => format!("На GitHub ничего не нашлось по запросу «{query}»."),
            ReplyLang::En => format!("GitHub search for “{query}” returned nothing."),
        };
    }
    let mut lines = vec![match lang {
        ReplyLang::Ru => format!("На GitHub по запросу «{query}»:"),
        ReplyLang::En => format!("GitHub repositories matching “{query}”:"),
    }];
    for (i, repo) in repos.iter().enumerate() {
        let description = repo
            .description
            .as_deref()
            .map(str::trim)
            .filter(|d| !d.is_empty())
            .map(|d| format!(" — {d}"))
            .unwrap_or_default();
        lines.push(format!(
            "{}. {} (★ {}){description}",
            i + 1,
            repo.full_name,
            repo.stars
        ));
    }
    lines.join("\n")
}

fn issue_lines(header: &str, empty: &str, issues: &[IssueItem]) -> String {
    if issues.is_empty() {
        return empty.to_string();
    }
    let mut lines = vec![header.to_string()];
    for issue in issues {
        let repo = issue
            .repo
            .as_deref()
            .map(|r| format!("{r}: "))
            .unwrap_or_default();
        lines.push(format!("• {repo}{}", issue.title));
    }
    lines.join("\n")
}

pub fn github_issues(lang: ReplyLang, issues: &[IssueItem]) -> String {
    match lang {
        ReplyLang::Ru => issue_lines(
            "Открытые задачи, назначенные на тебя:",
            "Назначенных на тебя открытых задач нет.",
            issues,
        ),
        ReplyLang::En => issue_lines(
            "Open issues assigned to you:",
            "No open issues are assigned to you.",
            issues,
        ),
    }
}

pub fn github_prs(lang: ReplyLang, prs: &[IssueItem]) -> String {
    match lang {
        ReplyLang::Ru => issue_lines(
            "Твои открытые пул-реквесты:",
            "Твоих открытых пул-реквестов нет.",
            prs,
        ),
        ReplyLang::En => issue_lines(
            "Your open pull requests:",
            "You have no open pull requests.",
            prs,
        ),
    }
}

pub fn github_notifications(lang: ReplyLang, items: &[NotificationItem]) -> String {
    if items.is_empty() {
        return match lang {
            ReplyLang::Ru => "Новых уведомлений GitHub нет.".to_string(),
            ReplyLang::En => "You have no unread GitHub notifications.".to_string(),
        };
    }
    let mut lines = vec![match lang {
        ReplyLang::Ru => "Последние уведомления GitHub:".to_string(),
        ReplyLang::En => "Latest GitHub notifications:".to_string(),
    }];
    for item in items {
        let repo = item
            .repo
            .as_deref()
            .map(|r| format!(" ({r})"))
            .unwrap_or_default();
        lines.push(format!("• {}{repo}", item.title));
    }
    lines.join("\n")
}

pub fn github_issue_confirm(lang: ReplyLang, repo: &str, title: &str) -> String {
    match lang {
        ReplyLang::Ru => format!(
            "Создать задачу «{title}» в {repo}? Напиши «подтверждаю» или «отмена». Запрос действует минуту."
        ),
        ReplyLang::En => format!(
            "Create the issue “{title}” in {repo}? Reply “confirm” or “cancel”. This request is valid for one minute."
        ),
    }
}

pub fn github_issue_repo_missing(lang: ReplyLang) -> &'static str {
    match lang {
        ReplyLang::Ru => {
            "Не понял, в каком репозитории создать задачу. Скажи: «Создай issue в owner/repo: название» или укажи репозиторий по умолчанию в настройках."
        }
        ReplyLang::En => {
            "I couldn't tell which repository to use. Say “Create issue in owner/repo: title” or set a default repository in settings."
        }
    }
}

pub fn github_issue_created(lang: ReplyLang, title: &str, url: &str) -> String {
    match lang {
        ReplyLang::Ru => {
            if url.is_empty() {
                format!("Задача «{title}» создана.")
            } else {
                format!("Задача «{title}» создана: {url}")
            }
        }
        ReplyLang::En => {
            if url.is_empty() {
                format!("Issue “{title}” created.")
            } else {
                format!("Issue “{title}” created: {url}")
            }
        }
    }
}

pub fn reminder_due_from_seconds(seconds: i64, now: DateTime<Utc>) -> DateTime<Utc> {
    now + chrono::Duration::seconds(seconds)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn schedule(
        kind: ScheduleKind,
        label: &str,
        due: DateTime<Utc>,
        recurrence: Recurrence,
    ) -> Schedule {
        Schedule {
            id: "id".into(),
            kind,
            label: label.into(),
            due_at: due.to_rfc3339(),
            recurrence,
            enabled: true,
            fired_at: None,
            created_at: Utc::now().to_rfc3339(),
        }
    }

    #[test]
    fn compact_durations_in_both_languages() {
        assert_eq!(duration_compact(300, ReplyLang::Ru), "5 мин");
        assert_eq!(duration_compact(5400, ReplyLang::Ru), "1 ч 30 мин");
        assert_eq!(duration_compact(5400, ReplyLang::En), "1 h 30 min");
        assert_eq!(duration_compact(45, ReplyLang::En), "45 s");
        assert_eq!(duration_compact(86_400 + 60, ReplyLang::Ru), "1 д 1 мин");
    }

    #[test]
    fn notification_lines_are_fresh_and_localized() {
        let due = Utc::now() + chrono::Duration::minutes(5);
        let timer = schedule(ScheduleKind::Timer, "5 мин", due, Recurrence::Once);
        assert_eq!(
            notification_text(&timer, ReplyLang::Ru),
            "Таймер на 5 мин сработал."
        );
        assert_eq!(
            notification_text(&timer, ReplyLang::En),
            "Your 5 мин timer is up."
        );
        let reminder = schedule(
            ScheduleKind::Reminder,
            "позвонить маме",
            due,
            Recurrence::Once,
        );
        assert!(notification_text(&reminder, ReplyLang::Ru).contains("позвонить маме"));
    }

    #[test]
    fn date_and_time_do_not_panic() {
        assert!(time_now(ReplyLang::Ru).starts_with("Сейчас "));
        assert!(date_today(ReplyLang::En).starts_with("Today is "));
    }
}
