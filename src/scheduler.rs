//! Background due-check: promotes timers, alarms and reminders to notifications.

use std::time::Duration;

use chrono::{DateTime, Local, SecondsFormat, Utc};

use crate::command::datetime::{next_occurrence_utc, parse_utc};
use crate::error::AppResult;
use crate::models::{Recurrence, Schedule};
use crate::state::{AppState, ServerEvent};

fn stamp(dt: DateTime<Utc>) -> String {
    dt.to_rfc3339_opts(SecondsFormat::Millis, true)
}

/// Process everything due at `now`. Public so tests can drive time explicitly.
pub fn tick(state: &AppState, now: DateTime<Utc>) -> AppResult<Vec<Schedule>> {
    let now_stamp = stamp(now);
    let due = state.db.due_schedules(&now_stamp)?;
    let mut fired = Vec::with_capacity(due.len());
    for schedule in due {
        match schedule.recurrence {
            Recurrence::Once => {
                state.db.mark_schedule_fired(&schedule.id, &now_stamp)?;
            }
            recurrence => {
                let next = parse_utc(&schedule.due_at).and_then(|due_at| {
                    next_occurrence_utc(due_at, recurrence, now.with_timezone(&Local))
                });
                match next {
                    Some(next_due) => state.db.reschedule(&schedule.id, &stamp(next_due))?,
                    None => state.db.mark_schedule_fired(&schedule.id, &now_stamp)?,
                }
            }
        }
        let _ = state.events.send(ServerEvent::Notification {
            schedule: schedule.clone(),
        });
        fired.push(schedule);
    }
    Ok(fired)
}

/// Kick off the one-second loop. The task exits when the process does.
pub fn spawn(state: AppState) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(1));
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            interval.tick().await;
            match tick(&state, Utc::now()) {
                Ok(fired) if !fired.is_empty() => {
                    tracing::info!(count = fired.len(), "scheduled notifications fired");
                }
                Ok(_) => {}
                Err(err) => tracing::warn!(error = %err, "scheduler tick failed"),
            }
        }
    })
}
