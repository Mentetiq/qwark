//! Local SQLite storage: settings, conversations, messages, memories, schedules,
//! pending confirmations and a small audit log. No secrets are ever stored here.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use chrono::{SecondsFormat, Utc};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde_json::Value;
use uuid::Uuid;

use crate::error::{AppError, AppResult};
use crate::models::{
    Conversation, Memory, Message, PendingAction, Recurrence, Schedule, ScheduleKind,
};

const SCHEMA_VERSION: i64 = 1;

const SCHEMA_V1: &str = r#"
CREATE TABLE IF NOT EXISTS settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS conversations (
    id TEXT PRIMARY KEY,
    title TEXT NOT NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_conversations_updated ON conversations(updated_at DESC);

CREATE TABLE IF NOT EXISTS messages (
    id TEXT PRIMARY KEY,
    conversation_id TEXT NOT NULL REFERENCES conversations(id) ON DELETE CASCADE,
    role TEXT NOT NULL CHECK (role IN ('user', 'assistant')),
    content TEXT NOT NULL,
    meta TEXT NOT NULL DEFAULT '{}',
    created_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_messages_conversation ON messages(conversation_id, created_at);

CREATE TABLE IF NOT EXISTS memories (
    id TEXT PRIMARY KEY,
    content TEXT NOT NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS schedules (
    id TEXT PRIMARY KEY,
    kind TEXT NOT NULL CHECK (kind IN ('timer', 'alarm', 'reminder')),
    label TEXT NOT NULL,
    due_at TEXT NOT NULL,
    recurrence TEXT NOT NULL DEFAULT 'once' CHECK (recurrence IN ('once', 'daily', 'weekdays')),
    enabled INTEGER NOT NULL DEFAULT 1,
    fired_at TEXT,
    created_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_schedules_due ON schedules(enabled, due_at);

CREATE TABLE IF NOT EXISTS pending_actions (
    id TEXT PRIMARY KEY,
    conversation_id TEXT NOT NULL REFERENCES conversations(id) ON DELETE CASCADE,
    kind TEXT NOT NULL,
    payload TEXT NOT NULL DEFAULT '{}',
    created_at TEXT NOT NULL,
    expires_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_pending_conversation ON pending_actions(conversation_id, created_at DESC);

CREATE TABLE IF NOT EXISTS custom_voices (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    engine TEXT NOT NULL,
    languages TEXT NOT NULL DEFAULT '[]',
    path TEXT NOT NULL,
    checksum TEXT NOT NULL DEFAULT '',
    license TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS audit_log (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    ts TEXT NOT NULL,
    action TEXT NOT NULL,
    details TEXT NOT NULL DEFAULT '{}'
);
"#;

/// Current UTC time as RFC 3339 with millisecond precision.
pub fn now_iso() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true)
}

#[derive(Clone)]
pub struct Database {
    conn: Arc<Mutex<Connection>>,
    path: PathBuf,
}

impl Database {
    pub fn open(path: impl AsRef<Path>) -> AppResult<Self> {
        let path = path.as_ref().to_path_buf();
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(&path)?;
        Self::from_connection(conn, path)
    }

    pub fn open_in_memory() -> AppResult<Self> {
        let conn = Connection::open_in_memory()?;
        Self::from_connection(conn, PathBuf::from(":memory:"))
    }

    fn from_connection(mut conn: Connection, path: PathBuf) -> AppResult<Self> {
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        if path != Path::new(":memory:") {
            // WAL is a persistent setting; ignore if the filesystem does not support it.
            let _ = conn.pragma_update(None, "journal_mode", "WAL");
            let _ = conn.pragma_update(None, "synchronous", "NORMAL");
        }
        migrate(&mut conn)?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
            path,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn lock(&self) -> AppResult<MutexGuard<'_, Connection>> {
        self.conn
            .lock()
            .map_err(|_| AppError::internal("database lock was poisoned"))
    }

    // ------------------------------------------------------------------ settings

    pub fn get_setting(&self, key: &str) -> AppResult<Option<Value>> {
        let conn = self.lock()?;
        let raw: Option<String> = conn
            .query_row(
                "SELECT value FROM settings WHERE key = ?1",
                params![key],
                |row| row.get(0),
            )
            .optional()?;
        raw.map(|text| parse_json(&text, "setting")).transpose()
    }

    pub fn set_setting(&self, key: &str, value: &Value) -> AppResult<()> {
        let conn = self.lock()?;
        let text = serde_json::to_string(value).map_err(|e| AppError::internal(e.to_string()))?;
        conn.execute(
            "INSERT INTO settings(key, value, updated_at) VALUES (?1, ?2, ?3)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
            params![key, text, now_iso()],
        )?;
        Ok(())
    }

    pub fn set_settings(&self, values: &[(String, Value)]) -> AppResult<()> {
        let mut conn = self.lock()?;
        let tx = conn.transaction()?;
        let now = now_iso();
        for (key, value) in values {
            let text =
                serde_json::to_string(value).map_err(|e| AppError::internal(e.to_string()))?;
            tx.execute(
                "INSERT INTO settings(key, value, updated_at) VALUES (?1, ?2, ?3)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
                params![key, text, now],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn all_settings(&self) -> AppResult<HashMap<String, Value>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare("SELECT key, value FROM settings")?;
        let rows = stmt.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;
        let mut out = HashMap::new();
        for row in rows {
            let (key, raw) = row?;
            out.insert(key, parse_json(&raw, "setting")?);
        }
        Ok(out)
    }

    // ------------------------------------------------------------- conversations

    pub fn create_conversation(&self, title: &str) -> AppResult<Conversation> {
        let conn = self.lock()?;
        let now = now_iso();
        let conversation = Conversation {
            id: Uuid::new_v4().to_string(),
            title: title.trim().to_string(),
            created_at: now.clone(),
            updated_at: now,
        };
        conn.execute(
            "INSERT INTO conversations(id, title, created_at, updated_at) VALUES (?1, ?2, ?3, ?4)",
            params![
                conversation.id,
                conversation.title,
                conversation.created_at,
                conversation.updated_at
            ],
        )?;
        Ok(conversation)
    }

    pub fn get_conversation(&self, id: &str) -> AppResult<Option<Conversation>> {
        let conn = self.lock()?;
        conn.query_row(
            "SELECT id, title, created_at, updated_at FROM conversations WHERE id = ?1",
            params![id],
            map_conversation,
        )
        .optional()
        .map_err(Into::into)
    }

    pub fn list_conversations(&self) -> AppResult<Vec<Conversation>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT c.id, c.title, c.created_at, c.updated_at
             FROM conversations c
             WHERE EXISTS (SELECT 1 FROM messages m WHERE m.conversation_id = c.id)
             ORDER BY c.updated_at DESC, c.rowid DESC",
        )?;
        let rows = stmt.query_map([], map_conversation)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn touch_conversation(&self, id: &str) -> AppResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "UPDATE conversations SET updated_at = ?1 WHERE id = ?2",
            params![now_iso(), id],
        )?;
        Ok(())
    }

    pub fn delete_conversation(&self, id: &str) -> AppResult<bool> {
        let conn = self.lock()?;
        let changed = conn.execute("DELETE FROM conversations WHERE id = ?1", params![id])?;
        Ok(changed > 0)
    }

    pub fn clear_conversations(&self) -> AppResult<usize> {
        let conn = self.lock()?;
        Ok(conn.execute("DELETE FROM conversations", [])?)
    }

    // ------------------------------------------------------------------ messages

    pub fn add_message(
        &self,
        conversation_id: &str,
        role: &str,
        content: &str,
        meta: &Value,
    ) -> AppResult<Message> {
        let conn = self.lock()?;
        let message = Message {
            id: Uuid::new_v4().to_string(),
            conversation_id: conversation_id.to_string(),
            role: role.to_string(),
            content: content.to_string(),
            meta: meta.clone(),
            created_at: now_iso(),
        };
        let meta_text =
            serde_json::to_string(meta).map_err(|e| AppError::internal(e.to_string()))?;
        conn.execute(
            "INSERT INTO messages(id, conversation_id, role, content, meta, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                message.id,
                message.conversation_id,
                message.role,
                message.content,
                meta_text,
                message.created_at
            ],
        )?;
        conn.execute(
            "UPDATE conversations SET updated_at = ?1 WHERE id = ?2",
            params![message.created_at, conversation_id],
        )?;
        Ok(message)
    }

    /// Remove the user message `message_id` and every message after it in the
    /// same conversation (the branch that is being edited). Returns `false` and
    /// deletes nothing when `message_id` is not a user message of that conversation.
    pub fn truncate_from_user_message(
        &self,
        conversation_id: &str,
        message_id: &str,
    ) -> AppResult<bool> {
        let conn = self.lock()?;
        let changed = conn.execute(
            "DELETE FROM messages
             WHERE conversation_id = ?1
               AND rowid >= (SELECT rowid FROM messages
                             WHERE id = ?2 AND conversation_id = ?1 AND role = 'user')",
            params![conversation_id, message_id],
        )?;
        Ok(changed > 0)
    }

    pub fn list_messages(&self, conversation_id: &str) -> AppResult<Vec<Message>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT id, conversation_id, role, content, meta, created_at
             FROM messages WHERE conversation_id = ?1 ORDER BY created_at ASC, rowid ASC",
        )?;
        let rows = stmt.query_map(params![conversation_id], map_message)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    /// Last `limit` messages in chronological order, for the LLM context window.
    pub fn recent_messages(&self, conversation_id: &str, limit: usize) -> AppResult<Vec<Message>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT id, conversation_id, role, content, meta, created_at FROM (
                 SELECT rowid AS rid, id, conversation_id, role, content, meta, created_at
                 FROM messages WHERE conversation_id = ?1 ORDER BY rowid DESC LIMIT ?2
             ) ORDER BY rid ASC",
        )?;
        let rows = stmt.query_map(params![conversation_id, limit as i64], map_message)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    // ------------------------------------------------------------------ memories

    pub fn list_memories(&self) -> AppResult<Vec<Memory>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT id, content, created_at, updated_at FROM memories ORDER BY created_at ASC, rowid ASC",
        )?;
        let rows = stmt.query_map([], map_memory)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn add_memory(&self, content: &str) -> AppResult<Memory> {
        let conn = self.lock()?;
        let now = now_iso();
        let memory = Memory {
            id: Uuid::new_v4().to_string(),
            content: content.trim().to_string(),
            created_at: now.clone(),
            updated_at: now,
        };
        conn.execute(
            "INSERT INTO memories(id, content, created_at, updated_at) VALUES (?1, ?2, ?3, ?4)",
            params![
                memory.id,
                memory.content,
                memory.created_at,
                memory.updated_at
            ],
        )?;
        Ok(memory)
    }

    pub fn delete_memory(&self, id: &str) -> AppResult<bool> {
        let conn = self.lock()?;
        Ok(conn.execute("DELETE FROM memories WHERE id = ?1", params![id])? > 0)
    }

    pub fn clear_memories(&self) -> AppResult<usize> {
        let conn = self.lock()?;
        Ok(conn.execute("DELETE FROM memories", [])?)
    }

    // ----------------------------------------------------------------- schedules

    pub fn add_schedule(
        &self,
        kind: ScheduleKind,
        label: &str,
        due_at: &str,
        recurrence: Recurrence,
    ) -> AppResult<Schedule> {
        let conn = self.lock()?;
        let schedule = Schedule {
            id: Uuid::new_v4().to_string(),
            kind,
            label: label.trim().to_string(),
            due_at: due_at.to_string(),
            recurrence,
            enabled: true,
            fired_at: None,
            created_at: now_iso(),
        };
        conn.execute(
            "INSERT INTO schedules(id, kind, label, due_at, recurrence, enabled, fired_at, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, 1, NULL, ?6)",
            params![
                schedule.id,
                schedule.kind.as_str(),
                schedule.label,
                schedule.due_at,
                schedule.recurrence.as_str(),
                schedule.created_at
            ],
        )?;
        Ok(schedule)
    }

    pub fn get_schedule(&self, id: &str) -> AppResult<Option<Schedule>> {
        let conn = self.lock()?;
        conn.query_row(
            "SELECT id, kind, label, due_at, recurrence, enabled, fired_at, created_at
             FROM schedules WHERE id = ?1",
            params![id],
            map_schedule,
        )
        .optional()
        .map_err(Into::into)
    }

    /// Enabled schedules in due order. With `include_disabled`, every row is returned
    /// (used by export/diagnostics).
    pub fn list_schedules(&self, include_disabled: bool) -> AppResult<Vec<Schedule>> {
        let conn = self.lock()?;
        let sql = if include_disabled {
            "SELECT id, kind, label, due_at, recurrence, enabled, fired_at, created_at
             FROM schedules ORDER BY due_at ASC, rowid ASC"
        } else {
            "SELECT id, kind, label, due_at, recurrence, enabled, fired_at, created_at
             FROM schedules WHERE enabled = 1 ORDER BY due_at ASC, rowid ASC"
        };
        let mut stmt = conn.prepare(sql)?;
        let rows = stmt.query_map([], map_schedule)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn due_schedules(&self, now: &str) -> AppResult<Vec<Schedule>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT id, kind, label, due_at, recurrence, enabled, fired_at, created_at
             FROM schedules WHERE enabled = 1 AND due_at <= ?1 ORDER BY due_at ASC, rowid ASC",
        )?;
        let rows = stmt.query_map(params![now], map_schedule)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    /// Disable a one-shot schedule and remember when it fired.
    pub fn mark_schedule_fired(&self, id: &str, fired_at: &str) -> AppResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "UPDATE schedules SET enabled = 0, fired_at = ?1 WHERE id = ?2",
            params![fired_at, id],
        )?;
        Ok(())
    }

    /// Move a repeating schedule to its next occurrence.
    pub fn reschedule(&self, id: &str, next_due_at: &str) -> AppResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "UPDATE schedules SET due_at = ?1, fired_at = NULL WHERE id = ?2",
            params![next_due_at, id],
        )?;
        Ok(())
    }

    pub fn delete_schedule(&self, id: &str) -> AppResult<bool> {
        let conn = self.lock()?;
        Ok(conn.execute("DELETE FROM schedules WHERE id = ?1", params![id])? > 0)
    }

    // ----------------------------------------------------------- pending actions

    /// Replace any previous pending action in the conversation (one at a time).
    pub fn replace_pending(
        &self,
        conversation_id: &str,
        kind: &str,
        payload: &Value,
        expires_at: &str,
    ) -> AppResult<PendingAction> {
        let mut conn = self.lock()?;
        let tx = conn.transaction()?;
        tx.execute(
            "DELETE FROM pending_actions WHERE conversation_id = ?1",
            params![conversation_id],
        )?;
        let action = PendingAction {
            id: Uuid::new_v4().to_string(),
            conversation_id: conversation_id.to_string(),
            kind: kind.to_string(),
            payload: payload.clone(),
            created_at: now_iso(),
            expires_at: expires_at.to_string(),
        };
        let payload_text =
            serde_json::to_string(payload).map_err(|e| AppError::internal(e.to_string()))?;
        tx.execute(
            "INSERT INTO pending_actions(id, conversation_id, kind, payload, created_at, expires_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                action.id,
                action.conversation_id,
                action.kind,
                payload_text,
                action.created_at,
                action.expires_at
            ],
        )?;
        tx.commit()?;
        Ok(action)
    }

    pub fn latest_pending(&self, conversation_id: &str) -> AppResult<Option<PendingAction>> {
        let conn = self.lock()?;
        conn.query_row(
            "SELECT id, conversation_id, kind, payload, created_at, expires_at
             FROM pending_actions WHERE conversation_id = ?1
             ORDER BY created_at DESC, rowid DESC LIMIT 1",
            params![conversation_id],
            |row| {
                let payload_raw: String = row.get(3)?;
                Ok(PendingAction {
                    id: row.get(0)?,
                    conversation_id: row.get(1)?,
                    kind: row.get(2)?,
                    payload: parse_json(&payload_raw, "pending payload").map_err(to_sql_error)?,
                    created_at: row.get(4)?,
                    expires_at: row.get(5)?,
                })
            },
        )
        .optional()
        .map_err(Into::into)
    }

    pub fn delete_pending(&self, id: &str) -> AppResult<bool> {
        let conn = self.lock()?;
        Ok(conn.execute("DELETE FROM pending_actions WHERE id = ?1", params![id])? > 0)
    }

    pub fn delete_pending_for_conversation(&self, conversation_id: &str) -> AppResult<usize> {
        let conn = self.lock()?;
        Ok(conn.execute(
            "DELETE FROM pending_actions WHERE conversation_id = ?1",
            params![conversation_id],
        )?)
    }

    // -------------------------------------------------------------------- audit

    pub fn log_audit(&self, action: &str, details: &Value) -> AppResult<()> {
        let conn = self.lock()?;
        let text = serde_json::to_string(details).map_err(|e| AppError::internal(e.to_string()))?;
        conn.execute(
            "INSERT INTO audit_log(ts, action, details) VALUES (?1, ?2, ?3)",
            params![now_iso(), action, text],
        )?;
        Ok(())
    }
}

fn migrate(conn: &mut Connection) -> AppResult<()> {
    let version: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    if version > SCHEMA_VERSION {
        return Err(AppError::internal(format!(
            "database schema v{version} is newer than this build understands (v{SCHEMA_VERSION})"
        )));
    }
    if version < 1 {
        let tx = conn.transaction()?;
        tx.execute_batch(SCHEMA_V1)?;
        tx.pragma_update(None, "user_version", 1)?;
        tx.commit()?;
    }
    Ok(())
}

fn parse_json(raw: &str, what: &str) -> AppResult<Value> {
    serde_json::from_str(raw).map_err(|e| AppError::internal(format!("corrupt {what} JSON: {e}")))
}

fn to_sql_error(err: AppError) -> rusqlite::Error {
    rusqlite::Error::ToSqlConversionFailure(Box::new(err))
}

fn map_conversation(row: &Row<'_>) -> rusqlite::Result<Conversation> {
    Ok(Conversation {
        id: row.get(0)?,
        title: row.get(1)?,
        created_at: row.get(2)?,
        updated_at: row.get(3)?,
    })
}

fn map_message(row: &Row<'_>) -> rusqlite::Result<Message> {
    let meta_raw: String = row.get(4)?;
    let meta = serde_json::from_str(&meta_raw).unwrap_or(Value::Null);
    Ok(Message {
        id: row.get(0)?,
        conversation_id: row.get(1)?,
        role: row.get(2)?,
        content: row.get(3)?,
        meta,
        created_at: row.get(5)?,
    })
}

fn map_memory(row: &Row<'_>) -> rusqlite::Result<Memory> {
    Ok(Memory {
        id: row.get(0)?,
        content: row.get(1)?,
        created_at: row.get(2)?,
        updated_at: row.get(3)?,
    })
}

fn map_schedule(row: &Row<'_>) -> rusqlite::Result<Schedule> {
    let kind_raw: String = row.get(1)?;
    let recurrence_raw: String = row.get(4)?;
    let kind = ScheduleKind::parse(&kind_raw).ok_or_else(|| {
        rusqlite::Error::FromSqlConversionFailure(
            1,
            rusqlite::types::Type::Text,
            format!("unknown schedule kind: {kind_raw}").into(),
        )
    })?;
    let recurrence = Recurrence::parse(&recurrence_raw).ok_or_else(|| {
        rusqlite::Error::FromSqlConversionFailure(
            4,
            rusqlite::types::Type::Text,
            format!("unknown recurrence: {recurrence_raw}").into(),
        )
    })?;
    Ok(Schedule {
        id: row.get(0)?,
        kind,
        label: row.get(2)?,
        due_at: row.get(3)?,
        recurrence,
        enabled: row.get::<_, i64>(5)? != 0,
        fired_at: row.get(6)?,
        created_at: row.get(7)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn db() -> Database {
        Database::open_in_memory().expect("in-memory database")
    }

    #[test]
    fn settings_roundtrip_and_overwrite() {
        let db = db();
        db.set_setting("ui.theme", &json!("dark")).unwrap();
        assert_eq!(db.get_setting("ui.theme").unwrap(), Some(json!("dark")));
        db.set_setting("ui.theme", &json!("light")).unwrap();
        assert_eq!(db.get_setting("ui.theme").unwrap(), Some(json!("light")));
        assert_eq!(db.get_setting("missing").unwrap(), None);
    }

    #[test]
    fn deleting_conversation_cascades_messages_and_pending() {
        let db = db();
        let conv = db.create_conversation("Hello").unwrap();
        db.add_message(&conv.id, "user", "привет", &json!({}))
            .unwrap();
        db.add_message(&conv.id, "assistant", "здравствуйте", &json!({}))
            .unwrap();
        db.replace_pending(
            &conv.id,
            "power",
            &json!({"action": "lock"}),
            "2099-01-01T00:00:00.000Z",
        )
        .unwrap();
        assert_eq!(db.list_messages(&conv.id).unwrap().len(), 2);
        assert!(db.delete_conversation(&conv.id).unwrap());
        assert!(db.list_messages(&conv.id).unwrap().is_empty());
        assert!(db.latest_pending(&conv.id).unwrap().is_none());
        assert!(db.list_conversations().unwrap().is_empty());
    }

    #[test]
    fn empty_conversations_are_hidden_from_history() {
        let db = db();
        let conv = db.create_conversation("Empty").unwrap();
        assert!(db.list_conversations().unwrap().is_empty());
        db.add_message(&conv.id, "user", "hi", &json!({})).unwrap();
        assert_eq!(db.list_conversations().unwrap().len(), 1);
    }

    #[test]
    fn truncating_from_a_user_message_drops_it_and_everything_after() {
        let db = db();
        let conv = db.create_conversation("Edit").unwrap();
        let other = db.create_conversation("Other").unwrap();
        let first = db.add_message(&conv.id, "user", "one", &json!({})).unwrap();
        db.add_message(&conv.id, "assistant", "one-a", &json!({}))
            .unwrap();
        let second = db.add_message(&conv.id, "user", "two", &json!({})).unwrap();
        let second_reply = db
            .add_message(&conv.id, "assistant", "two-a", &json!({}))
            .unwrap();
        db.add_message(&other.id, "user", "keep", &json!({}))
            .unwrap();

        // A non-user message, an unknown id or another conversation's message deletes nothing.
        assert!(
            !db.truncate_from_user_message(&conv.id, &second_reply.id)
                .unwrap()
        );
        assert!(!db.truncate_from_user_message(&conv.id, "nope").unwrap());
        assert!(!db.truncate_from_user_message(&other.id, &first.id).unwrap());
        assert_eq!(db.list_messages(&conv.id).unwrap().len(), 4);
        assert_eq!(db.list_messages(&other.id).unwrap().len(), 1);

        // Editing the second user message removes it and its reply.
        assert!(db.truncate_from_user_message(&conv.id, &second.id).unwrap());
        let left: Vec<_> = db
            .list_messages(&conv.id)
            .unwrap()
            .into_iter()
            .map(|m| m.content)
            .collect();
        assert_eq!(left, vec!["one", "one-a"]);
        assert_eq!(db.list_messages(&other.id).unwrap().len(), 1);

        // Editing the first message removes the whole branch.
        assert!(db.truncate_from_user_message(&conv.id, &first.id).unwrap());
        assert!(db.list_messages(&conv.id).unwrap().is_empty());
        // The conversation row itself survives (only empty conversations are hidden).
        assert!(db.get_conversation(&conv.id).unwrap().is_some());
    }

    #[test]
    fn recent_messages_returns_chronological_tail() {
        let db = db();
        let conv = db.create_conversation("Tail").unwrap();
        for (i, text) in ["one", "two", "three", "four"].iter().enumerate() {
            db.add_message(
                &conv.id,
                if i % 2 == 0 { "user" } else { "assistant" },
                text,
                &json!({}),
            )
            .unwrap();
        }
        let tail = db.recent_messages(&conv.id, 2).unwrap();
        let texts: Vec<_> = tail.iter().map(|m| m.content.as_str()).collect();
        assert_eq!(texts, vec!["three", "four"]);
    }

    #[test]
    fn pending_action_replaces_previous_one() {
        let db = db();
        let conv = db.create_conversation("Pending").unwrap();
        let first = db
            .replace_pending(
                &conv.id,
                "power",
                &json!({"action": "lock"}),
                "2099-01-01T00:00:00.000Z",
            )
            .unwrap();
        let second = db
            .replace_pending(
                &conv.id,
                "github_issue",
                &json!({"title": "x"}),
                "2099-01-01T00:01:00.000Z",
            )
            .unwrap();
        let latest = db.latest_pending(&conv.id).unwrap().unwrap();
        assert_eq!(latest.id, second.id);
        assert_ne!(latest.id, first.id);
    }

    #[test]
    fn schedules_due_only_returns_enabled_due_rows() {
        let db = db();
        let due = db
            .add_schedule(
                ScheduleKind::Timer,
                "Tea",
                "2026-01-01T10:00:00.000Z",
                Recurrence::Once,
            )
            .unwrap();
        let future = db
            .add_schedule(
                ScheduleKind::Alarm,
                "Wake",
                "2027-01-01T07:00:00.000Z",
                Recurrence::Daily,
            )
            .unwrap();
        let rows = db.due_schedules("2026-06-01T00:00:00.000Z").unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].id, due.id);
        db.mark_schedule_fired(&due.id, "2026-06-01T00:00:00.000Z")
            .unwrap();
        assert!(
            db.due_schedules("2026-06-01T00:00:00.000Z")
                .unwrap()
                .is_empty()
        );
        assert_eq!(db.list_schedules(false).unwrap().len(), 1);
        assert_eq!(db.list_schedules(false).unwrap()[0].id, future.id);
    }

    #[test]
    fn memories_add_list_delete() {
        let db = db();
        let mem = db.add_memory("  I like green tea  ").unwrap();
        assert_eq!(mem.content, "I like green tea");
        assert_eq!(db.list_memories().unwrap().len(), 1);
        assert!(db.delete_memory(&mem.id).unwrap());
        assert!(db.list_memories().unwrap().is_empty());
    }
}
