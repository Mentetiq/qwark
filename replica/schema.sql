-- Qwark Rust rebuild — SQLite schema v1 (PRAGMA user_version = 1).
-- No table stores API keys, tokens, passwords or any credential payload.
-- Secrets live in the OS credential vault behind the SecretStore trait.

PRAGMA foreign_keys = ON;

CREATE TABLE IF NOT EXISTS settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL,              -- JSON scalar/object: persona.*, ui.*, speech.*, llm.*, auto.*, onboarding.*, device.id
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS conversations (
    id TEXT PRIMARY KEY,
    title TEXT NOT NULL,               -- excerpt of the first user message, max 57 chars
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_conversations_updated ON conversations(updated_at DESC);

CREATE TABLE IF NOT EXISTS messages (
    id TEXT PRIMARY KEY,
    conversation_id TEXT NOT NULL REFERENCES conversations(id) ON DELETE CASCADE,
    role TEXT NOT NULL CHECK (role IN ('user', 'assistant')),
    content TEXT NOT NULL,
    meta TEXT NOT NULL DEFAULT '{}',   -- kind, provider, error flags, confirmation payload
    created_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_messages_conversation ON messages(conversation_id, created_at);

CREATE TABLE IF NOT EXISTS memories (
    id TEXT PRIMARY KEY,
    content TEXT NOT NULL,             -- max 400 characters, deduplicated case-insensitively
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS schedules (
    id TEXT PRIMARY KEY,
    kind TEXT NOT NULL CHECK (kind IN ('timer', 'alarm', 'reminder')),
    label TEXT NOT NULL,               -- duration for timer, HH:MM for alarm, text for reminder
    due_at TEXT NOT NULL,              -- RFC 3339 UTC; due if enabled = 1 AND due_at <= now
    recurrence TEXT NOT NULL DEFAULT 'once' CHECK (recurrence IN ('once', 'daily', 'weekdays')),
    enabled INTEGER NOT NULL DEFAULT 1,
    fired_at TEXT,                     -- set when a one-shot fires
    created_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_schedules_due ON schedules(enabled, due_at);

CREATE TABLE IF NOT EXISTS pending_actions (
    id TEXT PRIMARY KEY,
    conversation_id TEXT NOT NULL REFERENCES conversations(id) ON DELETE CASCADE,
    kind TEXT NOT NULL,                -- power | github_issue
    payload TEXT NOT NULL DEFAULT '{}',
    created_at TEXT NOT NULL,
    expires_at TEXT NOT NULL           -- 60 seconds after creation, enforced by the orchestrator
);
CREATE INDEX IF NOT EXISTS idx_pending_conversation ON pending_actions(conversation_id, created_at DESC);

-- Reserved for a later custom-voice stage. The shipped UI lists built-in profiles only
-- and never writes to this table.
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
    action TEXT NOT NULL,              -- power, github_issue, github_test; never secret values
    details TEXT NOT NULL DEFAULT '{}'
);
