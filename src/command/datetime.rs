//! Natural-language duration/time parsing and schedule recurrence math.
//! All stored timestamps are UTC; recurrence is computed on the local calendar.

use chrono::{
    DateTime, Datelike, Duration, Local, LocalResult, NaiveDate, NaiveDateTime, NaiveTime,
    TimeZone, Utc, Weekday,
};
use regex::Regex;
use std::sync::LazyLock;

use crate::models::Recurrence;

static DURATION_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)(\d+)\s*(часов|часа|час|hours|hour|hrs|hr|h|ч|минут|минуты|минуту|минута|minutes|minute|mins|min|m|мин|секунд|секунды|секунду|секунда|seconds|second|secs|sec|s|сек|c|дней|дня|день|days|day|d)\b",
    )
    .expect("duration regex")
});

/// Parse "5 минут", "1 час 30 минут", "for 10 minutes", "2 days" into seconds.
/// Returns `None` when no positive duration is present.
pub fn parse_duration_seconds(text: &str) -> Option<i64> {
    parse_duration_with_end(text).map(|(seconds, _)| seconds)
}

/// Same as `parse_duration_seconds`, also returning the byte offset just after the
/// last duration unit — used to split "через 10 минут | выключить духовку".
pub fn parse_duration_with_end(text: &str) -> Option<(i64, usize)> {
    let mut total: i64 = 0;
    let mut last_end = 0usize;
    for caps in DURATION_RE.captures_iter(text) {
        let amount: i64 = caps.get(1)?.as_str().parse().ok()?;
        let unit = caps.get(2)?.as_str().to_lowercase();
        let factor: i64 = if unit.starts_with("час")
            || matches!(unit.as_str(), "hour" | "hours" | "hr" | "hrs" | "h" | "ч")
        {
            3_600
        } else if unit.starts_with("мин")
            || matches!(unit.as_str(), "minute" | "minutes" | "min" | "mins" | "m")
        {
            60
        } else if unit.starts_with("сек")
            || matches!(
                unit.as_str(),
                "second" | "seconds" | "sec" | "secs" | "s" | "c"
            )
        {
            1
        } else if unit.starts_with("дн")
            || unit.starts_with("ден")
            || matches!(unit.as_str(), "day" | "days" | "d")
        {
            86_400
        } else {
            0
        };
        total = total.checked_add(amount.checked_mul(factor)?)?;
        if let Some(m) = caps.get(0) {
            last_end = m.end();
        }
    }
    if total > 0 && total <= 366 * 86_400 {
        Some((total, last_end))
    } else {
        None
    }
}

fn apply_period(hour: u32, period: Option<&str>) -> Option<(u32, u32)> {
    let Some(period) = period else {
        return (hour <= 23).then_some((hour, 0));
    };
    let p = period.to_lowercase();
    let is_pm = matches!(p.as_str(), "pm" | "дня" | "вечера");
    let is_am = matches!(p.as_str(), "am" | "утра" | "ночи");
    if hour > 12 || hour == 0 {
        // 0 am or 13 pm are not valid 12-hour clock inputs; 0:30 with no period is handled above.
        if !(hour == 0 && is_am) {
            return None;
        }
    }
    let h = if is_am {
        if hour == 12 { 0 } else { hour }
    } else if is_pm {
        if hour == 12 { 12 } else { hour + 12 }
    } else {
        hour
    };
    Some((h, 0))
}

static TIME_HM: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(\d{1,2})[:.](\d{2})(?:\s*(am|pm|утра|дня|вечера|ночи))?").expect("hm regex")
});
static TIME_PERIOD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(\d{1,2})\s*(am|pm|утра|дня|вечера|ночи)\b").expect("period regex")
});
static TIME_BARE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:\b(?:в|во|к|at|for)\s+)(\d{1,2})\b").expect("bare hour regex")
});

/// Extract a clock time from phrases like "в 7:30", "7 pm", "в 6 утра", "at 21:15".
/// Returns `(hour, minute)` in 24-hour local time.
pub fn parse_time_of_day(text: &str) -> Option<(u32, u32)> {
    parse_time_with_end(text).map(|(h, m, _)| (h, m))
}

/// Same as `parse_time_of_day`, also returning the byte offset just after the time
/// expression — used to split "в 9:00 | позвонить маме".
pub fn parse_time_with_end(text: &str) -> Option<(u32, u32, usize)> {
    if let Some(caps) = TIME_HM.captures(text) {
        let hour: u32 = caps.get(1)?.as_str().parse().ok()?;
        let minute: u32 = caps.get(2)?.as_str().parse().ok()?;
        let period = caps.get(3).map(|m| m.as_str());
        let end = caps.get(0)?.end();
        if minute > 59 {
            return None;
        }
        if period.is_none() {
            return (hour <= 23).then_some((hour, minute, end));
        }
        let (h, _) = apply_period(hour, period)?;
        return Some((h, minute, end));
    }
    if let Some(caps) = TIME_PERIOD.captures(text) {
        let hour: u32 = caps.get(1)?.as_str().parse().ok()?;
        let end = caps.get(0)?.end();
        let (h, m) = apply_period(hour, caps.get(2).map(|m| m.as_str()))?;
        return Some((h, m, end));
    }
    if let Some(caps) = TIME_BARE.captures(text) {
        let hour: u32 = caps.get(1)?.as_str().parse().ok()?;
        let end = caps.get(0)?.end();
        if hour <= 23 {
            return Some((hour, 0, end));
        }
    }
    None
}

fn resolve_local(naive: NaiveDateTime) -> Option<DateTime<Local>> {
    match Local.from_local_datetime(&naive) {
        LocalResult::Single(dt) => Some(dt),
        LocalResult::Ambiguous(a, _) => Some(a),
        LocalResult::None => {
            // A DST spring-forward gap: try the next valid local hour.
            let shifted = naive + Duration::hours(1);
            match Local.from_local_datetime(&shifted) {
                LocalResult::Single(dt) => Some(dt),
                LocalResult::Ambiguous(a, _) => Some(a),
                LocalResult::None => None,
            }
        }
    }
}

fn at_local(date: NaiveDate, hour: u32, minute: u32) -> Option<DateTime<Local>> {
    let time = NaiveTime::from_hms_opt(hour, minute, 0)?;
    resolve_local(NaiveDateTime::new(date, time))
}

/// Next alarm occurrence for the first firing. `Once` rolls to tomorrow when the
/// clock time already passed; `Weekdays` skips Saturday and Sunday.
pub fn initial_alarm_utc(
    hour: u32,
    minute: u32,
    recurrence: Recurrence,
    now_local: DateTime<Local>,
) -> Option<DateTime<Utc>> {
    if hour > 23 || minute > 59 {
        return None;
    }
    let mut date = now_local.date_naive();
    for _ in 0..14 {
        let candidate = at_local(date, hour, minute)?;
        let weekday_ok = match recurrence {
            Recurrence::Weekdays => !matches!(candidate.weekday(), Weekday::Sat | Weekday::Sun),
            _ => true,
        };
        if weekday_ok && candidate > now_local {
            return Some(candidate.with_timezone(&Utc));
        }
        date = date.succ_opt()?;
    }
    None
}

/// Next firing of a repeating schedule strictly after `now_local`.
pub fn next_occurrence_utc(
    scheduled_due_utc: DateTime<Utc>,
    recurrence: Recurrence,
    now_local: DateTime<Local>,
) -> Option<DateTime<Utc>> {
    if recurrence == Recurrence::Once {
        return None;
    }
    let local_due = scheduled_due_utc.with_timezone(&Local);
    let mut date = local_due.date_naive();
    let time = local_due.time();
    for _ in 0..370 {
        date = date.succ_opt()?;
        let candidate = resolve_local(NaiveDateTime::new(date, time))?;
        if recurrence == Recurrence::Weekdays
            && matches!(candidate.weekday(), Weekday::Sat | Weekday::Sun)
        {
            continue;
        }
        if candidate > now_local {
            return Some(candidate.with_timezone(&Utc));
        }
    }
    None
}

/// Next occurrence of a one-off clock time ("напомни в 9:00", "tomorrow at 7 pm").
pub fn next_clock_time_utc(
    hour: u32,
    minute: u32,
    tomorrow_only: bool,
    now_local: DateTime<Local>,
) -> Option<DateTime<Utc>> {
    if hour > 23 || minute > 59 {
        return None;
    }
    let mut date = now_local.date_naive();
    if tomorrow_only {
        date = date.succ_opt()?;
    } else if let Some(today) = at_local(date, hour, minute) {
        if today > now_local {
            return Some(today.with_timezone(&Utc));
        }
        date = date.succ_opt()?;
    }
    Some(at_local(date, hour, minute)?.with_timezone(&Utc))
}

/// Parse a stored RFC 3339 timestamp; returns `None` for corrupt values.
pub fn parse_utc(timestamp: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(timestamp)
        .ok()
        .map(|dt| dt.with_timezone(&Utc))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Timelike;

    #[test]
    fn durations_in_two_languages() {
        assert_eq!(parse_duration_seconds("таймер на 5 минут"), Some(300));
        assert_eq!(
            parse_duration_seconds("поставь таймер на 1 час 30 минут"),
            Some(5400)
        );
        assert_eq!(
            parse_duration_seconds("timer for 1 hour 30 minutes"),
            Some(5400)
        );
        assert_eq!(parse_duration_seconds("напомни через 90 секунд"), Some(90));
        assert_eq!(parse_duration_seconds("in 2 days"), Some(172_800));
        assert_eq!(parse_duration_seconds("без времени"), None);
        assert_eq!(parse_duration_seconds("0 минут"), None);
    }

    #[test]
    fn clock_times() {
        assert_eq!(parse_time_of_day("будильник на 7:30"), Some((7, 30)));
        assert_eq!(parse_time_of_day("будильник на 7 вечера"), Some((19, 0)));
        assert_eq!(parse_time_of_day("wake me at 6 am"), Some((6, 0)));
        assert_eq!(parse_time_of_day("at 12 pm"), Some((12, 0)));
        assert_eq!(parse_time_of_day("at 12 am"), Some((0, 0)));
        assert_eq!(parse_time_of_day("set alarm for 21:15"), Some((21, 15)));
        assert_eq!(parse_time_of_day("разбуди в 7"), Some((7, 0)));
        assert_eq!(parse_time_of_day("no time here"), None);
    }

    #[test]
    fn alarm_rolls_to_tomorrow_when_time_passed() {
        let now = Local
            .with_ymd_and_hms(2026, 12, 19, 22, 0, 0)
            .single()
            .unwrap();
        let due = initial_alarm_utc(7, 30, Recurrence::Once, now).unwrap();
        let local = due.with_timezone(&Local);
        assert_eq!(
            local.date_naive(),
            NaiveDate::from_ymd_opt(2026, 12, 20).unwrap()
        );
        assert_eq!((local.hour(), local.minute()), (7, 30));
    }

    #[test]
    fn weekday_alarm_skips_weekend() {
        // 2026-12-18 is a Friday.
        let now = Local
            .with_ymd_and_hms(2026, 12, 18, 8, 0, 0)
            .single()
            .unwrap();
        let due = initial_alarm_utc(7, 0, Recurrence::Weekdays, now).unwrap();
        let local = due.with_timezone(&Local);
        assert_eq!(
            local.date_naive(),
            NaiveDate::from_ymd_opt(2026, 12, 21).unwrap()
        );
        assert_eq!(local.weekday(), Weekday::Mon);
    }

    #[test]
    fn repeating_schedule_advances_strictly_after_now() {
        let due = Utc
            .with_ymd_and_hms(2026, 12, 19, 4, 0, 0)
            .single()
            .unwrap();
        let now_local = due.with_timezone(&Local) + Duration::minutes(5);
        let next = next_occurrence_utc(due, Recurrence::Daily, now_local).unwrap();
        assert!(next > due);
        assert_eq!((next - due).num_days(), 1);
    }

    #[test]
    fn clock_reminder_rolls_to_tomorrow_or_explicit_tomorrow() {
        let now = Local
            .with_ymd_and_hms(2026, 12, 19, 22, 0, 0)
            .single()
            .unwrap();
        let due = next_clock_time_utc(9, 0, false, now)
            .unwrap()
            .with_timezone(&Local);
        assert_eq!(
            due.date_naive(),
            NaiveDate::from_ymd_opt(2026, 12, 20).unwrap()
        );
        let tomorrow = next_clock_time_utc(7, 0, true, now)
            .unwrap()
            .with_timezone(&Local);
        assert_eq!(
            tomorrow.date_naive(),
            NaiveDate::from_ymd_opt(2026, 12, 20).unwrap()
        );
    }
}
