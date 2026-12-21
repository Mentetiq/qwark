# Architecture: Qwark Rust desktop rebuild

A local-first desktop companion rebuilt in Rust. The shipped `Qwark.exe` lives on
the Windows taskbar, not in a window: at rest the app is its orange spark **tray
icon** (promoted out of the Windows 11 overflow by the app itself) and its one
frameless, transparent, always-on-top Tauri v2 window is hidden. Clicking the
icon, pressing `Ctrl+Alt+Q` or launching the exe again opens a **flyout directly
above that icon** — the 440×668 chat panel with a tail pointing at it — or a
420×116 notice bubble for due reminders. Settings and first-run onboarding open
as centred RustonOS-style windows. Non-streaming API calls go straight to the
in-process axum router and streams arrive as Tauri events, so the app opens no
network ports. Everything is stored locally in SQLite; answers stream from an
OpenAI-compatible endpoint selected from one saved API key with a local
Ollama-compatible fallback. The UI is available in 16 languages (English
fallback; a fresh database adopts the Windows display language automatically)
and follows the RustonOS visual language (plum glass, peach accent, Inter/Segoe
type, 21px windows); replies can be spoken by 20 local Piper neural voices, with
the speech volume starting at 0 (silent).

## Stack

| layer | choice | why |
| --- | --- | --- |
| language | Rust 2024, `rustc 1.99` (Cargo `rust-version = 1.92`) | `@rust-qua` requirement; one native binary |
| desktop shell | `tauri 2` (wry/tao, WebView2) with `withGlobalTauri`, `tray-icon`, `image-png`, `tauri-build` | hidden-at-rest frameless transparent flyout window, tray icon/menu, IPC commands and events; no HTTP listener |
| WinAPI glue | raw `RegisterHotKey` + message loop, `CreateMutexW`/`CreateEventW` single instance, `EnumWindows` + `Shell_NotifyIconGetRect` tray-rect lookup, `keybd_event`-tested hotkey; `winreg` for `NotifyIconSettings` `IsPromoted` and autostart | small `extern "system"` blocks in `src/main.rs`; no extra plugins needed |
| HTTP router | `axum 0.8` + `tokio` + `tower` + `tower-http` | same typed router is used in-process via `Router::oneshot` (desktop) and over loopback by the `qwark-web` test harness; no socket needed for tests |
| UI | embedded HTML/CSS/vanilla ES modules (`frontendDist: ./web`) | no Node build, no external CDN, offline by default; RustonOS design tokens + theme layer |
| database | `rusqlite 0.37` (bundled SQLite), WAL, versioned migrations | single local file, inspectable, tests use `:memory:` |
| secrets | `keyring 3.6` → Windows Credential Manager, behind `SecretStore` | one API key and the GitHub token never in SQLite, JSON, logs or exports |
| autostart | `winreg 0.56` under `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`, behind `Autostart` | per-user sign-in launch, no admin rights, fake adapter in tests, real round-trip in native smoke |
| neural TTS | `piper-tts 1.9` from the project's `.venv` through `tts/piper_worker.py`; 20 Piper VITS ONNX models in `models/vits-piper-*` | natural offline voices for 16 languages; persistent worker keeps models loaded; no cloud TTS |
| outbound HTTP | `reqwest 0.12` + rustls, streaming SSE via `eventsource-stream` | cloud LLM streaming, weather, GitHub, key tests |
| time | `chrono` with local clock | timers, alarms, recurrence, human-readable replies |
| CLI harness | `clap` derive on the separate `qwark-web` binary only | `--port`, `--host`, `--data-dir`, `--no-open` for Playwright; shipped `Qwark.exe` takes none |
| logging | `tracing` + `tracing-subscriber` → append-only `qwark.log` in the data folder | the GUI exe has no console; warnings (hotkey taken, tray failure) stay inspectable |
| tests | 81 unit tests, 22 API integration tests, Playwright browser E2E on `qwark-web`, native WebView2 CDP smoke on the shipped exe | deterministic path for every layer; network mocked in tests; real Piper synthesis, tray promotion, flyout anchoring and system-language seeding covered in API/E2E/native layers |

Run:

```powershell
cargo build --release --bin qwark        # tray-flyout app -> target\release\qwark.exe (copied to .\Qwark.exe)
.\Qwark.exe                              # tray icon on the taskbar, no ports, no browser
cargo build --bin qwark-web              # test harness only
.\target\debug\qwark-web.exe --no-open   # loopback page layout for Playwright
```

Defaults: data directory `%LOCALAPPDATA%\QwarkRS` (override with
`QWARK_RS_DATA_DIR`), database `qwark.db`, warning log `qwark.log`. On a fresh
database the interface language (and default voice) starts as the Windows
display language when it is one of the 16 supported locales
(`QWARK_SYSTEM_LANGUAGE` overrides detection). The legacy Python data directory
and database are never touched.

### Window modes

`qwark_set_mode(mode)` in `src/main.rs` hides, sizes and positions the single
window (logical pixels, DPI-aware). `panel` and `notice` are tray-anchored
flyouts on the primary monitor; `settings`/`onboarding` are centred on the
current monitor:

| mode | logical size | position | taskbar / Alt+Tab | when (set by `syncWindowMode` in `app.js`) |
| --- | --- | --- | --- | --- |
| `corner` | — (hidden) | — | removed | resting state: the tray icon is the mascot, the window is hidden |
| `notice` | 420×116 | above the tray icon, 6px above the taskbar, tail at `--tail-x` | excluded (non-activating bubble) | a due reminder arrives while the panel is closed; hides after dismiss/timeout |
| `panel` | 440×668 (card 440×654 + 14px for the tail) | above the tray icon, 6px above the taskbar, tail at `--tail-x` | listed while open | panel open: chat card filling the window, tail pointing at the tray icon |
| `settings` | 1108×724 | centred | listed while open | Settings (and the `#/design` check page): custom drag bar + minimise/close |
| `onboarding` | 1024×716 | centred | listed while open | first run (or boot error): custom drag bar + minimise/close |

The window is created hidden from `tauri.conf.json` (transparent, no
decorations, no shadow, always-on-top, skip-taskbar, not resizable). The setup
hook strips the DWM frame (see below), keeps the window hidden at rest and only
applies `onboarding` immediately when onboarding is not finished yet (centred,
focused). `html[data-win-mode]` in the page mirrors the mode; CSS lays out each
surface for its real window shape, and the `--tail-x` custom property comes
from the `qwark_set_mode` reply (`{mode, width, height, tailX, anchored}`).
Panel, settings and onboarding take keyboard focus; notice never does.

### Native window chrome (pass 5.1)

- **No system frame.** In the setup hook `native::strip_window_frame(hwnd)`
  calls `DwmSetWindowAttribute` with `DWMWA_WINDOW_CORNER_PREFERENCE =
  DWMWCP_DONOTROUND` (33) and `DWMWA_BORDER_COLOR = DWMWA_COLOR_NONE` (34). On
  Windows 11 DWM otherwise draws its own rounded frame and a 1px border in the
  accent colour (active) or grey (inactive) around the window rectangle.
- **No clipped shadows.** The desktop surfaces (panel, notice toast, onboarding
  stage, settings window, design page, boot error) fill the transparent window
  edge to edge and set `box-shadow: none`: a wide CSS shadow was cut off at the
  window bounds and looked like a grey/plum frame. The panel keeps a 14px strip
  under the card for its tail (positioned `left: calc(var(--tail-x) - 7px)`);
  the notice toast fills its 420×116 window with 8px side/top and 22px bottom
  margin for its 12px tail.
- **Phone breakpoint scoped.** The `@media (max-width: 640px)` sheet rules apply
  only to `html:not(.is-desktop)`. They used to match the 440px-wide flyout
  window and hid the panel tail (`display: none`), squared the header/body
  corners and shrank paddings.
- **Taskbar and Alt+Tab.** tao's `set_skip_taskbar(true)` calls
  `ITaskbarList::DeleteTab`, which removes the window from the taskbar *and*
  from Alt+Tab. `apply_window_mode` now calls `set_skip_taskbar(false)` (AddTab)
  for `panel`, `settings` and `onboarding` after showing the window and
  `set_skip_taskbar(true)` (DeleteTab) for `notice` and for the hidden `corner`
  state. `IN_TASKBAR` mirrors the state and `qwark_shell_state` reports it as
  `in_taskbar`; the native smoke captures the real Alt+Tab switcher during
  onboarding and settings (`S16-native-alt-tab*.png`).
- **Entrance motion.** `syncWindowMode` sets `data-panel-enter="1"` on `<html>`
  for 220ms when the mode switches to `panel` with the pointer (tray icon,
  tray menu, second launch), after the `qwark_set_mode` reply supplied
  `--tail-x`. CSS then runs `panelFlyoutIn` (200ms,
  `cubic-bezier(0.23, 1, 0.32, 1)`, `translateY(10px) scale(0.96)`, opacity 0→1)
  with `transform-origin: calc(var(--tail-x) 100% + 16px)` at the tail tip.
  Re-renders inside the open panel and keyboard opens (`desktopHotkey`,
  `wakeHotkey`) never animate; reduced-motion disables it.
- **Focus landing spots and status dot (pass 5.2).** The accent focus ring is
  suppressed on programmatic-only focus targets (`:where([tabindex="-1"]):focus-visible
  { outline: none; }`, `.panel:focus, .panel:focus-visible { outline: none; }`), and
  `openPanel` focuses the composer in desktop mode (`isDesktop || matchMedia(...)`),
  so the 440px flyout no longer focuses the panel region (the 641px heuristic read
  the previous window size and landing on `#panel` drew an orange ring around the
  whole flyout on every open after the first). `.panel-status` dropped
  `overflow: hidden` (truncation moved to `.panel-status-text`), so the status
  dot's 3px ring is not clipped flat on the left. `build.rs` now emits
  `cargo:rerun-if-changed=icons/icon.ico`: `tauri-build` embeds that file as the
  exe icon resource (Explorer, taskbar, Alt+Tab, window icon) but did not watch
  it, so earlier rebuilds kept the previous teal logo.

### Tray anchoring (pass 5)

- **Promoted icon.** Windows 11 files new notification icons in the overflow by
  default. The shell keeps `HKCU\Control Panel\NotifyIconSettings\<hash>` entries
  (`ExecutablePath`, `UID`, `IsPromoted`, …) per icon. After creating the tray
  icon the app starts a small background thread that waits for the entry whose
  `ExecutablePath` equals the running exe and writes `IsPromoted = 1` (DWORD);
  Explorer shows the icon on the taskbar within a second or two. Best effort:
  older Windows builds lack the key and the flyout still anchors to the tray.
- **Icon rectangle.** Tauri's tray is built on `tray-icon`, which registers its
  icon from a hidden `tray_icon_app` window in our process (internal id 2 in
  practice). `native::tray_icon_rect()` enumerates windows of that class owned by
  our PID and calls `Shell_NotifyIconGetRect` for ids 0..8 until one answers.
  When the icon is visible in the taskbar the rect is the icon cell; when it is
  hidden in the overflow Windows returns the overflow chevron cell — both are
  good anchors at the right end of the taskbar.
- **Flyout geometry.** `flyout_geometry()` converts the rect to logical pixels
  with the primary monitor's scale factor, centres the flyout on the icon
  horizontally, clamps x into the work area (6px margins; the tail stays within
  26px of either window edge), and puts the bottom edge at `icon.top − 6px`
  (never below the taskbar). Without a rect (non-Windows, failed lookup) the
  flyout falls back to the bottom-right of the work area with the tail 36px from
  the right edge and `anchored: false`.
- **Resting state.** No floating corner orb exists any more; on `corner` the
  window is hidden while the webview keeps running (chat events, timers and
  notifications still work). `qwark_shell_state` exposes `{visible, in_taskbar,
  width, height, x, y, scale}` for diagnostics and the native smoke test.

Entry points:

- `src/main.rs` — Tauri app:
  - `qwark_api(method, path, body)` builds a synthetic `http://qwark.local/api/...`
    request, runs `Router::oneshot` and wraps the JSON as `{ok: true, data}` or
    `{ok: false, error, code, status}`. Only `/api/*` paths are accepted.
  - `qwark_stream_chat(streamId, conversationId, text)` spawns
    `assistant::handle_chat` with a `ChatEvent` channel and forwards each event
    as `qwark:chat` `{streamId, event, data}`, followed by `done`.
    `qwark_stop_chat(streamId)` sets a per-stream `AtomicBool`.
  - `qwark_set_mode`, `qwark_shell_state`, `qwark_focus`, `qwark_minimize`,
    `qwark_quit`.
  - Tray icon (`TrayIconBuilder`, menu: open / settings / checkable autostart /
    quit; left click toggles) emits `qwark:tray` `{action}`; autostart from the
    tray runs in Rust through the same `Autostart` adapter and updates the check
    state. After creation `native::promote_tray_icon()` promotes the icon on
    Windows 11.
  - Hotkey thread: `RegisterHotKey(null, id, MOD_CONTROL|MOD_ALT|MOD_NOREPEAT,
    'Q')` + `GetMessageW` loop, emits `qwark:hotkey`.
  - Single-instance mutex `Local\Qwark.Rust.Desktop.Mutex` plus auto-reset event
    `Local\Qwark.Rust.Desktop.Wake`: a second launch signals the event and exits;
    the running instance emits `qwark:tray` `{action: "open"}`.
  - Setup hook starts `scheduler::spawn` and forwards
    `ServerEvent::Notification` as `qwark:notification` `{schedule}`.
- `src/bin/qwark-web.rs` — loopback HTTP + SSE harness (`qwark-web`) with
  `rust-embed` assets and CLI flags, used only by tests/screenshots.
- `src/lib.rs` / `src/api.rs` — `router(state)` is shared by both transports.

## Clean-room boundary

Nothing is loaded from the original Python project, its domain, its CDN or its
screenshots. The UI is a fresh design system (`replica/design/`) in the RustonOS
visual language (palette, radii, glass surfaces and typography follow the user's
own `RustonOS` shell), an original "tide spark" mascot recoloured to the warm
peach palette and reused as the tray/app icon, original line icons and fresh
copy in 16 UI languages (EN master + hand-written RU, 14 machine-translated
locales, all 442 keys complete including the Edit/Copy message controls).

## Schema

Tables: 8 (+ implicit `sqlite_sequence`). No RLS: this is a single-user local
database on loopback; access rules live in the Rust data layer and the API never
returns secret values. Full DDL in `replica/schema.sql`.

```sql
settings(key PK, value JSON, updated_at)               -- persona.*, ui.*, speech.*, llm.*, auto.*, onboarding.*, device.id
conversations(id PK, title, created_at, updated_at)
messages(id PK, conversation_id FK CASCADE, role CHECK(user|assistant), content, meta JSON, created_at)
memories(id PK, content, created_at, updated_at)
schedules(id PK, kind CHECK(timer|alarm|reminder), label, due_at, recurrence, enabled, fired_at, created_at)
pending_actions(id PK, conversation_id FK CASCADE, kind, payload JSON, created_at, expires_at)
custom_voices(id PK, …)                                -- reserved; UI lists built-in profiles only
audit_log(id PK, ts, action, details JSON)             -- action outcomes, never secrets
```

Decisions that bite:

- Timestamps are UTC RFC 3339 with milliseconds. Recurrence is computed in local
  time for `daily`/`weekdays` and stored back as UTC. A timer that becomes due
  while the app is closed fires on the next start through the due query.
- IDs are UUID v4 generated server-side. Titles are a 57-character excerpt of the
  first user message. Conversations are created on the first message; empty ones
  don't exist in history.
- Pending confirmations are persisted, expire after 60 seconds, and are scoped to
  one conversation. A new non-confirm message drops the previous pending action
  before normal routing. Only one pending action per conversation is kept.
- Secrets: `SecretStore` has a `KeyringStore` (service `QwarkRS`, accounts
  `llm/api_key` for the single API key and `integrations/github_token`) and a
  `MemorySecretStore` for tests/E2E only, selected by
  `QWARK_INSECURE_MEMORY_SECRETS=1` which logs a loud warning. The overview
  exposes only `••••••••` + last four characters (`{configured, key: {last4, mask},
  backend, local_model, local_url}`). Raw values are read solely to build an
  `Authorization` header. `GROQ_API_KEY` / `OPENROUTER_API_KEY` /
  `OPENAI_API_KEY` env variables are honoured when no key is saved.
- Single key, internal routing: `detect_provider(key)` maps `gsk_` → groq,
  `sk-or-` → openrouter, `sk-` → openai (rejecting `sk-ant-` and unknown
  formats). `POST /api/secrets` validates the format and replaces the saved key.
  `Llm::chat_order()` returns `[detected, "local"]` when a saved/env key exists,
  else `["local"]`; there is no `llm.primary` setting and no provider list in
  the UI. The LLM background task walks the order: missing key, connection
  failure, non-2xx status, or an empty 2xx stream skips to the next provider
  before anything was announced. Once a provider is announced, a drop sends an
  `Err(Stream)` chunk, the orchestrator keeps the partial reply and marks
  `meta.error = true, interrupted = true` (no duplicate text).
- Base URLs can be overridden for tests/proxies: `QWARK_GROQ_BASE_URL`,
  `QWARK_OPENROUTER_BASE_URL`, `QWARK_OPENAI_BASE_URL`, `QWARK_OLLAMA_BASE_URL`,
  `QWARK_GITHUB_API_URL`, `QWARK_GEO_BASE_URL`, `QWARK_FORECAST_BASE_URL`.
  Default local model speaks the OpenAI-compatible `/v1/chat/completions`
  protocol, so one SSE parser covers every provider id.
- Autostart: `GET /api/autostart` reports `{enabled, supported, path, error}` for
  the current exe by comparing the `Qwark` value under the per-user Run key;
  `POST /api/autostart {enabled}` writes `"<exe path>"` or deletes the value and
  logs an audit entry. Nothing is written until the user turns the switch on.
- Native actions are typed: open `http`/`https` URL, open a whitelisted app alias,
  power action (confirmed separately), clipboard get/set. `RealSystem` uses
  `open::that_detached` and `Command::new(...)` with fixed argv (no shell, no user
  input), plus `arboard` for the clipboard. No arbitrary shell execution exists;
  unknown text goes to the LLM, which has no tool channel.
- Power actions (`shutdown`, `reboot`) require confirmation *and* the
  `auto.power_actions` toggle. `lock` requires confirmation but is not gated by
  the shutdown toggle. Keyboard/OCR automation is intentionally absent.
- Voice: playback uses **local Piper neural voices**. `src/tts.rs` discovers
  `tts/piper_worker.py`, `models/` and the Python environment next to the exe
  (exe dir and three ancestors so `target/debug`/`target/release` resolve to the
  project root, then cwd, `QWARK_HOME`, or the compile-time manifest dir;
  `QWARK_TTS_PYTHON` overrides the interpreter). The worker is started lazily on
  the first utterance with `CREATE_NO_WINDOW`, stays alive with up to three
  loaded voices, speaks JSON lines on stdin/stdout and returns base64 PCM; Rust
  wraps it in a WAV container and caches the last 16 clips. `POST /api/tts`
  (harness) and `qwark_tts_speak` (desktop; raw bytes via `tauri::ipc::Response`)
  return `audio/wav`; errors map to 422 `tts_empty`, 503 `tts_unavailable`,
  502 `tts_failed`, never leaking paths to the client. The webview plays the
  clip with `HTMLAudioElement` at `speech.volume`; the chime scales with the same
  volume. **`speech.volume` defaults to 0** (silent) and `speech.voice` defaults
  to `en-ryan`; a manual Replay at volume 0 shows the `chat.volumeZero` hint and
  auto-speech stays quiet. Mic input still uses
  `SpeechRecognition`/`webkitSpeechRecognition` when WebView2 exposes it. Wake
  word, acoustic barge-in and local Whisper/GigaAM recognition are not claimed.
- Transport: handlers stay axum handlers. In the desktop exe `qwark_api` turns
  a synthetic request into `Router::oneshot` and returns an IPC envelope; errors
  are `{ "error"?, "code", … }` inside a non-2xx response, validation is 422,
  conflicts 409, not found 404, upstream/credential-store failures map to
  502/500 with stable codes. `POST /api/chat` returns SSE events named
  `conversation`, `user`, `delta`, `completed` on the `qwark-web` harness; the
  same `ChatEvent` stream is forwarded as `qwark:chat` events by the shell. A
  rejection before streaming is a plain error. Errors after acceptance are
  persisted assistant messages with `meta.error = true` and a friendly
  explanation. `GET /api/events` (SSE, harness only) and `qwark:notification`
  (desktop) both carry due-schedule notifications.
- The `qwark-web` harness sends a strict CSP (`script-src 'self'`, no eval/no
  inline scripts), `X-Content-Type-Options: nosniff`, `Referrer-Policy:
  no-referrer` and `Cache-Control: no-cache`. The Tauri window loads only its own
  bundled `tauri.localhost` assets and has no CSP meta override. Keys are not in
  any response body. Export explicitly sets `secrets_included: false` and omits
  vault data.

## API

| method path | does | who | input | output | flow |
| --- | --- | --- | --- | --- | --- |
| `GET /api/health` | liveness + version | loopback | — | `{status, version}` | boot |
| `GET /api/bootstrap` | one-call initial UI state | UI | — | onboarding flag, settings, conversations, schedules, memories, voices, app info (no provider list) | F01–F07 |
| `POST /api/onboarding` | complete first run atomically | UI | `{mode, language, user_name, address, address_custom}` | updated bootstrap | F01 |
| `POST /api/onboarding/reset` | replay onboarding | UI | `{}` | `{ok}` | S13 |
| `PATCH /api/settings` | validate + persist one setting + linked effects | UI | `{key, value}` | `{key, value, settings}` | F07 |
| `GET /api/conversations` | list non-empty conversations | UI | — | `{conversations}` | S04 |
| `DELETE /api/conversations/:id` | delete conversation + cascade messages/pending | UI | — | `{ok}` | S04 |
| `GET /api/conversations/:id/messages` | load history | UI | — | `{messages}` | S04 |
| `POST /api/chat` | send message (or edit a user message), route, stream reply | UI | `{conversation_id?, text, edit_message_id?}` | SSE `conversation`, `user`, `delta`, `completed` | F02–F06 |
| `GET /api/schedules` | active schedules | UI | — | `{schedules}` | F04, S11 |
| `DELETE /api/schedules/:id` | remove schedule | UI | — | `{ok}` | S11 |
| `GET /api/memories` | list facts | UI | — | `{memories}` | F05 |
| `POST /api/memories` | add fact (dedupe, max 200/400 chars) | UI | `{content}` | 201 `{memory}` | F05 |
| `DELETE /api/memories/:id` | delete fact | UI | — | `{ok}` | F05 |
| `GET /api/secrets` | masked single key + vault backend + local endpoint | UI | — | `{configured, key?, backend, local_model, local_url}` | S08 |
| `POST /api/secrets` | validate key format, store/replace the single key (422 for unknown/short formats) | UI | `{key}` | masked overview | S08 |
| `POST /api/secrets/test` | test the saved key against its detected service | UI | `{}` | `{ok, message}` (200 even when the service rejects) | S08 |
| `DELETE /api/secrets` | remove the saved key | UI | — | masked overview | S08 |
| `POST /api/local/test` | probe the local endpoint / model | UI | `{}` | `{ok, message}` | S08 |
| `GET /api/autostart` | Windows sign-in launch status for this exe | UI | — | `{enabled, supported, path?, error?}` | S11 |
| `POST /api/autostart` | enable/disable the `HKCU\…\Run\Qwark` value | UI | `{enabled}` | updated status (422 when unsupported/failed) | S11 |
| `POST /api/tts` | synthesize a reply with the local Piper voice (`voice` defaults to the saved `speech.voice`) | UI (harness) | `{text, voice?}` | `audio/wav` bytes; JSON errors 422 `tts_empty`, 503 `tts_unavailable`, 502 `tts_failed` | S03, S14 |
| `GET /api/integrations/github` | GitHub connection status | UI | — | `{connected, token_last4, default_repo, login}` | S10 |
| `PATCH /api/integrations/github` | save default `owner/name` | UI | `{default_repo}` | updated info | S10 |
| `POST /api/integrations/github/token` | save token to vault | UI | `{token}` | updated info (never the token) | S10 |
| `DELETE /api/integrations/github/token` | remove token + default repo | UI | — | updated info | S10 |
| `POST /api/integrations/github/test` | `GET /user` with saved token | UI | `{}` | `{ok, message}` | S10 |
| `GET /api/export` | JSON export download (no secrets) | UI | — | export document | S12 |
| `POST /api/history/clear` | delete all conversations | UI | `{confirm: true}` | `{ok, removed}` | S12 |
| `GET /api/events` | SSE notifications for due schedules (harness; desktop uses `qwark:notification`) | UI | — | `event: notification` `{schedule}` | F04 |

Desktop-only Tauri commands (not HTTP): `qwark_api(method, path, body)`,
`qwark_stream_chat(streamId, conversationId, text)`, `qwark_stop_chat(streamId)`,
`qwark_tts_speak(text, voice?)` (raw WAV bytes), `qwark_set_mode(mode)`,
`qwark_focus()`, `qwark_minimize()`, `qwark_quit()`.
Desktop-only Tauri events (not HTTP): `qwark:chat`, `qwark:notification`,
`qwark:hotkey` (payload none), `qwark:tray` (`{action: "open" | "toggle" |
"settings" | "autostart", enabled?}`).

Confirm buttons do not need a separate endpoint: the UI sends the literal
confirmation word (`подтверждаю` / `отмена`, or `confirm` / `cancel`) through
`POST /api/chat`; the orchestrator resolves the persisted pending action before
normal routing.

Jobs: `scheduler` loop every second, promotes due enabled schedules: one-shots
are disabled with `fired_at`, daily/weekday alarms advance to the next local
occurrence, then `ServerEvent::Notification { schedule }` is published on a
broadcast channel consumed by `/api/events` (harness) or forwarded as the
`qwark:notification` Tauri event (desktop).

## Frontend map

- `web/index.html` — single page shell; no inline scripts; links `/assets/*`.
- `web/assets/tokens.css` — generated from `replica/design/tokens.json` by
  `replica/scripts/build_tokens.py` (same generator writes the web copy).
- `web/assets/fonts.css`, `fonts/` — Manrope 400–800 subsets (OFL 1.1) kept from
  the first pass but no longer linked; the RustonOS look uses Inter / Segoe UI
  Variable / Segoe UI from the token stack.
- `web/assets/app.css` — base components (stage, onboarding, mascot, panel, chat,
  drawer, toasts, modal, settings, responsive breakpoints, reduced motion) plus
  two appended layers: **RustonOS theme layer** (plum glass, peach accent,
  gradient primary buttons, orange user bubbles, glass chips/cards/toasts, token
  driven) and **Desktop flyout shell** (`html.is-desktop` transparent window;
  `corner` hides everything, `panel`/`notice` fill the flyout with a tail at
  `--tail-x`, `settings`/`onboarding` add the `.desk-titlebar` drag bar + window
  buttons). Colours and type come
  from CSS variables; derived `--fs-*` sizes follow `--text-scale`.
- `web/assets/i18n.js` — 16 languages: EN (default, master table) and RU
  hand-written, ES/PT/FR/DE/IT/ZH/JA/KO/TR/PL/UK/NL/VI/ID machine-translated from
  English with placeholders and product names protected. Every locale carries the
  same 442 keys (verified identical key sets, English final fallback); default
  `currentLang = 'en'`. Includes the desktop window-chrome strings (`desk.*`) and
  the About quit card.
- `web/assets/api.js` — dual transport: inside the exe `isDesktop` routes every
  call through `window.__TAURI__.core.invoke('qwark_api', …)`, `streamChat` listens
  on `qwark:chat` and aborts via `qwark_stop_chat`, `subscribeEvents` listens on
  `qwark:notification`, `subscribeShell` listens on `qwark:hotkey` and
  `qwark:tray`; `setWindowMode`, `focusWindow`, `minimizeWindow`, `quitApp` wrap
  the shell commands; `ttsSpeak(text, voice)` returns a WAV `Blob` from the raw
  IPC bytes (desktop) or `POST /api/tts` (harness). When served by `qwark-web` it
  falls back to `fetch` JSON, a `ReadableStream` SSE parser and `EventSource`.
  Shared typed `ApiError`.
- `web/assets/speech.js` — neural voice playback: calls `ttsSpeak()` (IPC in the
  desktop, `POST /api/tts` in the harness), plays the returned WAV with
  `HTMLAudioElement` at the configured volume, generation-token cancellation,
  remembers a `tts_unavailable` result; SpeechRecognition adapter for the mic
  button; WebAudio chime synthesizer that scales with volume (0 = silent).
- `web/assets/ui.js` — escaping, own line-icon set (incl. `minus`, `power`,
  `spark`), brand mark, spark mascot SVG, JSON download helper.
- `web/assets/settings-schema.js` — 10 sections → groups → items, option sources,
  visibility rules, and search text per item/section.
- `web/assets/app.js` — state container, history/hash router, onboarding flow,
  stage/panel rendering, chat state machine, streamed updates, stop/cancel,
  speech/mic wiring, toasts, confirm modal with focus trap, settings renderer and
  custom blocks, search, export, design-system check page, event notifications,
  and the desktop shell glue: `desiredWindowMode`/`syncWindowMode` (called from
  `renderApp`'s `finally`), `showCornerNotice`/`endCornerNotice`, `desktopHotkey`,
  `handleTrayAction`, and the desktop `deskTitlebar` markup for onboarding/settings.

## The parts that bite

- **Streaming + persistence**: deltas accumulate in `handle_chat` and the final
  assistant message is written once. `EventSink` checks an optional `Arc<AtomicBool>`
  before each event (desktop Stop) and treats a failed channel send (browser
  abort) the same way: stop at the next delta, persist the partial (or nothing if
  there was no text) with `stopped: true`. The Tauri shell always emits a final
  `done` frame so the JS promise settles after a cooperative Stop. Re-rendering a
  chat during a stream is safe because temporary streaming messages live in
  `state.messages`.
- **Confirmations**: persisted with a 60s expiry; expired confirmations are
  refused and cleaned up. Confirm buttons are rendered only on the last message,
  so old prompts disappear after any next turn. Two quick clicks cannot execute
  twice because the action is removed before execution.
- **Double-send / races**: composer Enter is ignored while generating and the send
  button becomes Stop; conversations are keyed by UUID; an unrelated command or
  new chat cancels the pending confirmation first.
- **Time**: schedule ticks compare UTC RFC 3339 strings; recurring alarms compute
  the next local occurrence with DST-gap handling; tests drive `tick(state, now)`.
- **Secrets**: UI validation removes common 4xx noise; server still validates.
  Tests assert raw key bytes are absent from the SQLite file, export, response
  bodies and the DOM.
- **Mobile**: at ≤640px (browser page only — the rules are scoped to
  `html:not(.is-desktop)` so the 440px native flyout keeps its tail and rounded
  inner corners) the panel becomes a full-screen sheet (mascot hidden while
  open), the settings sidebar becomes horizontally scrollable tabs, controls
  stack, and toasts move to the top. Focus traps cover modal and history drawer.
- **CSP and E2E**: the `qwark-web` harness sends a strict CSP, so the Playwright
  script polls with `page.evaluate` instead of `wait_for_function` (whose internal
  eval is correctly blocked). `replica/scripts/native_smoke.py` drives the real
  exe through WebView2's DevTools endpoint (`WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=
  --remote-debugging-port=…`) with `connect_over_cdp`, which is the only test of
  the Tauri transport, Stop flag, notification forwarding and registry write.
- **Single-key UI**: the key card sends only `{key}`; validation mirrors the
  server's prefix rules so typos never leave the window; failures show generic
  localised copy because backend error strings may contain internal service
  names. E2E asserts none of Groq/OpenRouter/Ollama/OpenAI appears in the models
  settings, modal or search results.
- **Tray-flyout window modes**: only one native window exists; `syncWindowMode`
  maps the UI state to `corner / notice / panel / settings / onboarding` and
  invokes `qwark_set_mode` when it changes (`loading` is skipped so the window
  keeps the initial shape chosen in Rust). `corner` hides the window; `panel` and
  `notice` show it as a tray-anchored flyout and return `tailX`, which JS stores
  in `--tail-x` for the CSS tail. The old corner orb is gone: `.mascot-dock` is
  hidden in desktop CSS and the animated mascot lives in the panel header/empty
  state. `page.screenshot(omit_background)` in the native smoke shows each state
  without the desktop behind it; the taskbar crop (`S16-native-tray.png`) shows
  the promoted icon and the Alt+Tab captures (`S16-native-alt-tab*.png`) show
  the window in Windows' real switcher. Panel toasts are anchored below the
  header (`top: 70px`) instead of covering the title and tools, and the CSS
  `panelFlyoutIn` entrance animates only when `html[data-panel-enter="1"]` is
  present (set by `syncWindowMode` for pointer-driven opens after the tail
  position is known, removed after 220ms).
- **Tray promotion race**: the `NotifyIconSettings` entry is created by Explorer
  only after the tray icon first registers, so `promote_tray_icon()` polls for up
  to 10 s (400 ms steps) for an entry whose `ExecutablePath` equals the running
  exe and writes `IsPromoted = 1` once. Failures (older builds without the key,
  registry access denied) end the thread silently. The smoke deletes the value
  before launch and waits for the app to set it again.
- **System language**: `lang::system_language()` checks `QWARK_SYSTEM_LANGUAGE`,
  then `GetUserDefaultUILanguage` (LANGID → 16 codes), then
  `GetUserDefaultLocaleName`, then English. `AppState::production` calls
  `settings::seed_system_language` right after opening the database; it only
  writes when neither `ui.interface_language` nor `onboarding.done` exists, and
  sets `ui.interface_language`, `speech.voice_language` and the default voice for
  that language. `tests/api.rs` uses `from_deps` (no seeding) so unit/API
  defaults stay English; the E2E and native smoke pin the simulated system
  language with the env variable.
- **Notice bubble**: `handleNotification` raises `noticeActive` only when the
  chat view is shown with the panel closed; `dismissToast` ends it when no
  notification toast remains, and a 15.5s safety timer collapses it. Opening the
  panel or settings clears the flag before rendering.
- **Frameless drag**: the settings/onboarding title bar carries
  `data-tauri-drag-region`; children have `pointer-events: none` except the window
  buttons, so mousedown lands on the drag region. The capability adds
  `core:window:allow-start-dragging`.
- **Tray / hotkey / wake races**: hotkey registration failure (taken by another
  program) is logged to `qwark.log` and ignored; tray creation failure is a
  warning, not a crash. Tray and wake events are plain Tauri events handled by
  `handleTrayAction`; the autostart menu item performs the registry write in Rust
  so it works even while the webview is busy, then tells the page to refresh.
- **Neural voice pipeline**: `TtsEngine::synthesize` is blocking (worker pipe +
  audio rendering) and always runs inside `spawn_blocking`; a request timeout
  (60 s) discards the worker so the next call starts a fresh one, and the worker
  is killed on drop (app exit). `speech.js` bumps a generation token on every
  speak/stop, so a slower synthesis that finishes after Stop or after a newer
  request is dropped instead of playing over the new one. At `speech.volume = 0`
  no IPC/HTTP call is made at all. Selecting a voice in Settings plays a short
  native-language sample at a fixed 0.8 level — a deliberate preview even while
  replies stay muted.
- **Languages**: `LANGUAGES` / `SPEECH_LOCALES` / `DICTS` in `i18n.js` and
  `LANG_CODES` in `lang.rs` must list the same 16 codes; `voices::VOICES` gives
  each language at least one model. Defaults live in `settings.rs`
  (`ui.interface_language = "en"`, `speech.voice_language = "en"`,
  `speech.voice = "en-ryan"`, `speech.volume = 0`); stored legacy values are
  repaired on load (unknown voice → default for the language).

## RustonOS theme

- `replica/design/tokens.json` holds the RustonOS palette. Dark: `bg #211F2B`,
  `surface #1B1826`, `surface-raised #262233`, `surface-muted #292534`, `text
  #FDF8F4`, `text-muted #C5C1CB`, `accent #FFA476`, `on-accent #2B1A10`. Light:
  `bg #F4EAE3`, `surface #FFFAF5`, `surface-muted #F0E4DC`, `text #302637`,
  `text-muted #665E6B`, `accent #AD420D`. Decor tokens recolour the mascot to
  peach/orange (`#FF7A3D`/`#FFC38F`), light and dark. Radius scale 8/12/16/21/24.
- `replica/scripts/build_tokens.py` regenerates `tokens.css`,
  `replica/design/tokens.css` and `tokens.dark.json`; `replica/scripts/contrast.py`
  checks the 25 pairs per theme and rewrites the two contrast reports (0 failures).
- The theme layer in `app.css` only uses `var(--color-*)`, `color-mix()` and the
  decor tokens; no raw hex values. Brand mark, primary buttons, avatars and the
  selected-key badge use a shared orange gradient `--ros-accent-grad` built from
  `--color-accent-hover` → `--color-accent`.

## Build order

1. Vertical slice: DB, settings, onboarding, shell, corner mascot/panel, local
   commands, SSE chat, history (S01–S04).
2. Settings schema/search, appearance/theme/i18n, speech voice profiles + browser
   speech adapters (S05–S07, S14).
3. Models & keys, LLM streaming with fallback, persona prompt/empathy, error
   states, provider tests (S08, F03).
4. GitHub integration, confirmations/power actions, scheduler + events, memory
   data tools, export (S10–S12, F04–F06).
5. Account honest local-only screen, automation schedules, about, design page
   (S09, S13, S15).
6. Playwright E2E with mock OpenAI/GitHub/Open-Meteo, screenshots at 1440 and 390,
   dark/light, contrast reports, feature matrix + build log, Rust quality gate.
7. Native shell pass: Tauri v2 window + IPC commands + event streaming, axum
   router reused in-process, single API key with format detection and no provider
   UI, Windows autostart switch, `qwark-web` harness for the browser suite, native
   WebView2 CDP smoke on the release exe, `Qwark.exe` + launcher.
8. Corner-overlay pass: transparent frameless always-on-top overlay with
   corner/notice/panel/settings/onboarding modes, tray icon, system-wide
   `Ctrl+Alt+Q`, single-instance wake, custom desktop title bars, notice bubble
   for due reminders, and the full RustonOS visual restyle (tokens regenerated,
   contrast re-checked, theme + desktop CSS layers appended).
9. Languages + voices pass: English became the default UI language; the string
   table grew to 16 complete locales (438 keys then, 442 after pass 5.2; 14 machine-translated from
   the English master with protected placeholders); 20 local Piper neural voices
   across 16 languages (7 models added: en-amy, tr-dfki, pl-gosia, uk-lada,
   nl-ronnie, vi-vais, id-news) with `src/tts.rs` + `tts/piper_worker.py`,
   `POST /api/tts` / `qwark_tts_speak`, HTMLAudio playback, click-to-preview in
   Settings → Voices, the chime following volume, and `speech.volume` defaulting
   to 0 (silent) with an explanatory Replay hint.
10. Tray-flyout pass: hidden resting state with the mascot as the tray icon,
   automatic `NotifyIconSettings` `IsPromoted` promotion on Windows 11,
   `Shell_NotifyIconGetRect` tray-icon anchoring for the 440×668 panel flyout and
   420×116 notice bubble with a dynamic tail (`tailX` → `--tail-x`), RustonOS
   palette app/tray icons, and automatic first-run language/voice selection from
   the Windows display language (`GetUserDefaultUILanguage`, seeded only on a
   fresh database; `QWARK_SYSTEM_LANGUAGE` override for tests).
11. Native chrome fixes (pass 5.1): DWM frame stripped (`DWMWA_BORDER_COLOR =
   none`, `DWMWA_WINDOW_CORNER_PREFERENCE = donotround`); desktop surfaces made
   flush with no outer box-shadow (no purple/grey frame); 640px phone breakpoint
   scoped to the browser page so the flyout gets its tail and inner radii; panel
   and settings/onboarding listed on the taskbar and in Alt+Tab while open via
   `set_skip_taskbar(false)` (notice and the hidden rest state stay excluded);
   tail-anchored 200ms entrance motion only for pointer opens (keyboard opens
   instant, re-renders never replay); status dot optically centred; stale
   "bottom-right corner" copy rewritten in all 16 locales; toasts in the panel
   moved below the header.
12. Native polish + message edit (pass 5.2): `build.rs` watches `icons/icon.ico`
   so `tauri-build` re-embeds the RustonOS icon resource (Explorer, taskbar,
   Alt+Tab, window icon) on every rebuild instead of keeping the old teal logo;
   user bubbles get Copy and Edit actions with an editing bar in the composer
   (Esc / Cancel restore the previous draft; `edit_message_id` /
   `editMessageId` truncates the edited branch through
   `db.truncate_from_user_message` before the new turn is generated; stale ids
   append instead of deleting); `[tabindex="-1"]` focus landing spots no longer
   draw the accent outline and the flyout focuses the composer, removing the
   orange focus frame around the panel; truncation moved from `.panel-status` to
   `.panel-status-text` so the status-dot halo is no longer clipped; four new
   i18n keys (`chat.copyMessage`, `chat.edit`, `chat.editing`, `chat.editSend`,
   442 keys × 16 locales).
13. Sunset-Q logo (pass 5.3): `replica/scripts/make_icons.py` renders the new
   mark — an upright Segoe UI Black "Q" with a hot-magenta → coral → orange →
   gold gradient and a neon bloom on a plum glass tile — into `icons/icon.png` (1024),
   `icons/128x128@2x.png`, `icons/128x128.png`, `icons/32x32.png` (tray,
   `include_bytes!`) and `icons/icon.ico` (16–256 px; small sizes slightly
   emboldened). `web/assets/favicon.svg` and the inline `brandMark()` SVG in
   `web/assets/ui.js` are vector twins (same viewBox geometry, gradients and
   glow; the glyph is live `<text>` in Segoe UI Black with Segoe UI / Arial
   Black / sans-serif fallbacks, unique gradient ids per mark). `.brand-mark` in
   `app.css` is now a transparent
   wrapper around the SVG with a drop-shadow instead of the old orange tile +
   spark icon; `index.html` theme-color metas and the favicon no longer use the
   teal palette. Rebuilds re-embed both `icon.ico` (build.rs watches it) and
   `32x32.png` (rustc dep-info for `include_bytes!`).
14. Bubble-and-spark logo (pass 5.4): after a round of logo exploration
   (`replica/logo-variants/`, generators `replica/scripts/logo_variants.py` and
   `logo_silhouettes.py`) the owner picked the gentle cream palette with a
   silhouette instead of a letter: a chat bubble with a symmetric four-point
   spark cut out of it. `replica/scripts/make_icons.py` now draws it from pure
   vector geometry (no font dependency): cream tile
   `#FFFAF4 → #FFECDE → #FFD6C4`, faint sunset haze (16%), bubble rounded rect
   `0.10..0.90 × 0.11..0.83` radius `0.235` + tail `(0.285,0.77) (0.44,0.80)
   (0.175,0.95)`, spark cut centred at `(0.50, 0.465)` radius `0.235` with
   concave quadratic arcs (control radius `0.18 R`, 1.10× larger cut at 16–32
   px), bubble gradient stretched over its own bounding box
   `#FF4694 → #FF607C → #FF8064 → #FFA670 → #FFD090`, top gloss 24%, plum drop
   shadow `#70304E` (blur 0.020, offset 0.024, alpha 150), warm hairline rim
   `#784652` alpha 46. `web/assets/favicon.svg` and `brandMark()` in `ui.js`
   are exact SVG twins (same mask/geometry/gradients/gloss/shadow, unique
   ids per instance; `.brand-mark` drop-shadow is now soft plum). The spark-cut
   arc bug from the first silhouette draft (wrap-around control point averaging
   to the opposite diagonal, bending the star into a pinwheel) was fixed with
   `amid = a0 + π/4` and verified 4-fold symmetric (rot90 mean diff 0.06).

## Cross-platform layer (pass 6)

Qwark targets Windows 10/11 x64, Linux x86_64 and macOS 11+ from one codebase.
Only the shell has platform branches; the library (router, SQLite, assistant,
commands, TTS bridge, voices, settings) is OS-independent.

| Concern | Windows | macOS | Linux |
| :--- | :--- | :--- | :--- |
| Webview / window | WebView2 (Tauri 2) | WKWebView, transparent via `macOSPrivateApi` | WebKitGTK 4.1 |
| Tray | Tauri tray + `NotifyIconSettings\…\IsPromoted` promotion; exact `Shell_NotifyIconGetRect` anchor | menu-bar status item; Accessory at rest (`set_activation_policy`), Regular while open | StatusNotifier (libayatana-appindicator3); tray host required |
| Flyout placement | above the tray icon (`tailSide: bottom`) | top-right below the menu bar (`tailSide: top`) | bottom-right above bottom panels (`bottom`), top-right for GNOME/Unity/Pantheon (`top`) |
| Hotkey `Ctrl+Alt+Q` | `tauri-plugin-global-shortcut` (Win32) | same plugin (Carbon) — `Control+Option+Q` | same plugin (X11; may be unavailable on pure Wayland) |
| Single instance | `tauri-plugin-single-instance` | same plugin | same plugin (DBus) |
| Autostart | `HKCU\…\Run\Qwark` | `~/Library/LaunchAgents/com.qwark.desktop.plist` | `$XDG_CONFIG_HOME/autostart/qwark.desktop` |
| Keychain | Windows Credential Manager (`windows-native`) | macOS Keychain (`apple-native`) | Secret Service (`sync-secret-service`, `crypto-rust`) |
| Data dir | `%LOCALAPPDATA%\QwarkRS` | `~/Library/Application Support/QwarkRS` | `$XDG_DATA_HOME/qwark-rs` → `~/.local/share/QwarkRS` |
| Clipboard | `arboard` (Win32) | `arboard` (AppKit) | `arboard` (X11 + Wayland data-control) |
| Power / apps | `shutdown.exe`, `rundll32`, `notepad.exe` … | `osascript` System Events, `CGSession -suspend`, `open -a …` | `systemctl`, `loginctl`, `xdg-open`, first-available desktop apps |
| Voice runtime | `.venv/Scripts/python.exe` | `.venv/bin/python` | `.venv/bin/python` |
| Icon | `icon.ico`, PNGs | `icon.icns` | PNGs |

The frontend learns the tail edge from the `qwark_set_mode` reply
(`tailSide` → `html[data-tail-side]`), so the panel and the notice bubble flip
their tail and entrance direction on top-panel desktops without any extra IPC.

