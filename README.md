<div align="center">
  <img src="assets/banner.png" alt="Qwark — quiet desktop companion" width="100%" />
</div>

<p align="center">
  <strong>English</strong> · <a href="README.ru.md">Русский</a>
</p>

<p align="center">
  <img src="https://readme-typing-svg.demolab.com?font=Inter&weight=600&size=19&pause=1400&color=FFA476&center=true&vCenter=true&width=780&lines=A+quiet+companion+on+your+Windows+taskbar.;Chat%2C+timers%2C+memories%2C+weather+%E2%80%94+local-first+in+Rust.;16+languages.+20+local+neural+voices.+One+tiny+exe.;Hidden+at+rest.+One+keystroke+away%3A+Ctrl%2BAlt%2BQ." alt="Typing SVG" />
</p>

<p align="center">
  <a href="https://github.com/Mentetiq/qwark/releases/latest"><img src="https://img.shields.io/badge/release-v0.2.0-252335?style=for-the-badge&logo=github&logoColor=FFA476" alt="Latest release" /></a>
  <img src="https://img.shields.io/badge/Windows-x64-252335?style=for-the-badge&logo=windows&logoColor=72D9FF" alt="Windows x64" />
  <img src="https://img.shields.io/badge/Rust-1.92+-252335?style=for-the-badge&logo=rust&logoColor=FFA476" alt="Rust 1.92+" />
  <img src="https://img.shields.io/badge/Tauri_2-WebView2-252335?style=for-the-badge&logo=tauri&logoColor=FFD27D" alt="Tauri 2 · WebView2" />
  <img src="https://img.shields.io/badge/16_languages-20_voices-252335?style=for-the-badge&logoColor=D7A1FF" alt="16 languages · 20 voices" />
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-252335?style=for-the-badge&logo=opensourceinitiative&logoColor=72DFAA" alt="MIT License" /></a>
</p>

## { About }

**Qwark** is a quiet, local-first desktop companion for Windows from [Mentetiq](https://github.com/Mentetiq): one small `Qwark.exe` that lives as a tinted chat-bubble icon in the taskbar notification area — not a window. Click the icon, press **`Ctrl+Alt+Q`** anywhere in Windows, or launch the exe again, and a frameless glass **flyout opens directly above the icon** with a tail pointing at it. Chat, timers, reminders, memories, weather, calculator, local neural voices, 16 UI languages — all inside a single transparent WebView2 window driven by Rust, with **zero listening ports**.

- **Lives on the taskbar, not in a window** — at rest the window is hidden and the app *is* its icon; on Windows 11 Qwark promotes its own icon out of the overflow so it sits next to the system icons. While the flyout or settings are open they are listed on the taskbar and in Alt+Tab; due reminders open a small notice bubble above the tray icon.
- **One tiny exe, no ports, no browser** — every API call runs in-process through the same axum router the tests use (`Router::oneshot` over Tauri IPC). Nothing listens on a socket.
- **Local first** — deterministic commands work offline. Free-form answers use one pasted API key (the provider is detected from the key format) with a local Ollama-compatible model as fallback.
- **20 local neural voices, 16 languages** — Piper VITS voices rendered offline through a small persistent worker; click a voice to preview it. Volume starts at **0** (silent) until you raise it.
- **16 complete UI languages** — English is the master table, Russian is hand-written, 14 more locales are complete. On first launch Qwark adopts the Windows display language automatically: interface, onboarding and the default voice.
- **Two RustonOS themes** — plum glass dark and warm cream light (`System` / `Light` / `Dark`), text size, power-saving mode and an idle-hide timer in **Settings → Appearance**.
- **Your messages, your control** — Copy and Edit on your own bubbles (editing replaces that turn and every later reply), partial answers survive Stop, Replay speaks through the selected voice.

## { Screenshots }

<p align="center">
  <img src="assets/shot-onboarding.png" alt="Qwark first-run onboarding — dark theme" width="100%" />
</p>

<p align="center">
  <img src="assets/shot-chat.png" alt="Chat flyout with local commands answered instantly" width="31%" />
  <img src="assets/shot-chat-edit.png" alt="Editing your own message in the flyout" width="31%" />
</p>

<p align="center">
  <sub>The glass flyout: timers and memories answered locally, and <b>Edit</b> on your own message — resending replaces that turn and every reply after it.</sub>
</p>

<p align="center">
  <img src="assets/shot-appearance.png" alt="Appearance — dark RustonOS theme" width="49%" />
  <img src="assets/shot-appearance-light.png" alt="Appearance — light RustonOS theme" width="49%" />
</p>

<p align="center">
  <img src="assets/shot-voices.png" alt="20 local Piper neural voices in 16 languages" width="49%" />
  <img src="assets/shot-models.png" alt="Models and keys — one API key or a local model" width="49%" />
</p>

<p align="center">
  <img src="assets/shot-automation.png" alt="Automation and per-user autostart" width="72%" />
</p>

<p align="center">
  <sub>The real <code>Qwark.exe</code>: first-run onboarding and the 440×668 flyout with its tail pointing at the tray icon.</sub>
</p>

<p align="center">
  <img src="assets/flyout-onboarding.png" alt="Qwark first-run onboarding window" width="61%" />
  <img src="assets/flyout-panel.png" alt="Qwark flyout panel above the tray icon" width="27%" />
</p>

<p align="center">
  <img src="assets/flyout-tray.png" alt="Qwark icon in the Windows 11 taskbar tray" width="52%" />
  <img src="assets/flyout-notice.png" alt="Reminder notice bubble above the tray icon" width="38%" />
</p>

## { Features }

| Area | What it does |
| :--- | :--- |
| **Flyout shell** | Hidden at rest. Click the tray icon, press `Ctrl+Alt+Q`, or launch `Qwark.exe` again: a 440×668 frameless transparent flyout opens 6 px above the taskbar, horizontally centred on the tray icon (`Shell_NotifyIconGetRect`), clamped to the work area, with a tail pointing at it. Pointer opens grow out of the tail in 200 ms; the keyboard shortcut opens instantly. Esc, the chevron, the hotkey, the tray icon or the idle timer hide it again. |
| **Tray & Windows** | Native tray icon (left click toggles, right-click menu: open / settings / autostart / quit), single-instance wake, DWM frame stripped so only the rounded glass card shows, custom title bar for settings and onboarding, notice bubble that never takes focus and stays out of Alt+Tab. |
| **Chat** | Streamed answers over `qwark:chat` Tauri events: typing dots, blinking caret, cooperative **Stop** that keeps the partial reply, **Replay** through the neural voice, **Copy**, and **Edit & resend** on your own messages — editing truncates that turn and everything after it on the server and answers again. |
| **Local commands** | Time and date, safe calculator (`+ − × ÷`, powers, `%`, roots, parentheses), coin / die / random, timers, alarms (once / daily / weekdays), reminders (relative or today/tomorrow clock time), schedule list and cancel, memory (remember / recall / forget), weather via Open-Meteo, open URLs and `localhost` with ports and paths, web search, whitelisted apps, clipboard, power actions with confirmation, screen lock, GitHub reads and issue creation with confirmation. |
| **Models & keys** | One pasted API key, provider auto-detected (`gsk_…`, `sk-or-…`, `sk-…`), stored in Windows Credential Manager and shown only as a mask; on-demand test; local Ollama-compatible model card with endpoint test and automatic local fallback. |
| **Voices & speech** | 20 local Piper neural voices across 16 languages (English, Russian ×4, Spanish, Portuguese, French, German, Italian, Chinese, Japanese, Korean, Turkish, Polish, Ukrainian, Dutch, Vietnamese, Indonesian). Persistent worker, clip cache, click-to-preview in **Voices**, replies spoken when volume is raised, mic via WebView2 SpeechRecognition when available. |
| **Languages** | 16 complete UI locales (438 interface keys + 4 message-action keys = 442 per locale, verified identical key sets). On a fresh database the Windows display language is adopted automatically — interface, onboarding preselection and default voice. |
| **Appearance** | Theme `System` / `Light` / `Dark`, interface language, text size (Small / Regular / Large), power saving (no animations), hide the panel to the taskbar after 15 s / 30 s / 1 min / 2 min. Everything applies immediately and is stored in SQLite. |
| **History & memory** | Conversation history drawer with load / delete / new chat, memory facts injected into the model prompt, export JSON without secrets, clear history. |
| **Automation** | Per-user autostart via the real `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` value (also toggleable from the tray menu). |
| **Privacy** | SQLite in `%LOCALAPPDATA%\QwarkRS`, secrets in Windows Credential Manager, zero listening ports, no telemetry, no accounts. |

## { How it works }

```
taskbar tray icon (cream tile, chat bubble + spark — promoted on Windows 11)
   │  click · Ctrl+Alt+Q · second launch
   ▼
Qwark.exe — one frameless, transparent WebView2 window (Tauri 2, Rust)
   ├─ qwark_api · qwark_stream_chat ──► in-process axum router (no sockets)
   │      ├─ local commands · calculator · timers · memories
   │      ├─ streaming LLM client (cloud key or local Ollama) + fallback
   │      └─ weather · GitHub
   ├─ qwark_tts_speak ──► tts/piper_worker.py (persistent) ──► WAV bytes
   ├─ scheduler ticks ──► qwark:notification ──► notice bubble above the tray
   ├─ WinAPI: RegisterHotKey · Shell_NotifyIconGetRect · NotifyIconSettings
   └─ SQLite (history, memories, schedules) + Windows Credential Manager
```

- Rust 2024 edition, `tauri 2` + WebView2, `axum` router driven in-process, `rusqlite` (bundled SQLite), `reqwest` with rustls, `winreg` for the tray promotion and autostart.
- The web UI is plain HTML/CSS/JS embedded into the exe — no Node build step, no framework.
- `src/bin/qwark-web.rs` (`qwark-web`) is a loopback test harness used only by the Playwright suite; the shipped exe never opens a port.

## { Download }

Grab **`Qwark.exe`** from the [latest release](https://github.com/Mentetiq/qwark/releases/latest) and run it — Windows 10/11 x64 with the WebView2 Runtime (already present on current Windows).

- The exe is **not code-signed**, so SmartScreen may ask for confirmation the first time (`More info → Run anyway`).
- **Neural voices are optional.** The exe runs without them; to enable speech, put the Piper runtime and voice models next to it (or clone this repository):

```powershell
python -m venv .venv
.\.venv\Scripts\pip install piper-tts
# voice folders go to models\vits-piper-*  (see the voice catalogue below)
```

  Qwark looks for `tts/piper_worker.py`, `models/` and `.venv\Scripts\python.exe` next to the exe (walking up from `target\debug` / `target\release` when run from source), or under `QWARK_HOME`.

## { Build from source }

Requirements: Windows x64, Rust 1.92+ with the MSVC toolchain, WebView2 Runtime.

```powershell
git clone https://github.com/Mentetiq/qwark.git
cd qwark
cargo build --release --bin qwark
copy target\release\qwark.exe Qwark.exe
.\Qwark.exe
```

- Data directory: `%LOCALAPPDATA%\QwarkRS` (`qwark.db`, `qwark.log`); override with `QWARK_RS_DATA_DIR`.
- `QWARK_SYSTEM_LANGUAGE` overrides the detected display language (the tests pin `en` / `ru` with it).
- `QWARK_TTS_PYTHON` and `QWARK_HOME` steer the voice runtime discovery; `QWARK_GROQ_BASE_URL`, `QWARK_OPENAI_BASE_URL`, `QWARK_OPENROUTER_BASE_URL`, `QWARK_OLLAMA_BASE_URL`, `QWARK_GITHUB_API_URL`, `QWARK_GEO_BASE_URL`, `QWARK_FORECAST_BASE_URL` override upstreams for tests or proxies.
- `QWARK_INSECURE_MEMORY_SECRETS=1` swaps the vault for in-memory storage for tests and screenshots only — never use it with real keys.

<details>
<summary><b>Voice catalogue — 20 voices in 16 languages</b></summary>

| Language | Voices | Model folders under `models/` |
| :--- | :--- | :--- |
| English | Ryan, Amy | `vits-piper-en_US-ryan-medium`, `vits-piper-en_US-amy-medium` |
| Russian | Dmitri, Irina, Denis, Ruslan | `vits-piper-ru_RU-dmitri-medium`, `vits-piper-ru_RU-irina-medium`, `vits-piper-ru_RU-denis-medium`, `vits-piper-ru_RU-ruslan-medium` |
| Spanish | Dave | `vits-piper-es_ES-davefx-medium` |
| Portuguese (Brazil) | Faber | `vits-piper-pt_BR-faber-medium` |
| French | Tom | `vits-piper-fr_FR-tom-medium` |
| German | Thorsten | `vits-piper-de_DE-thorsten-medium` |
| Italian | Paola | `vits-piper-it_IT-paola-medium` |
| Chinese | Huayan | `vits-piper-zh_CN-huayan-medium` |
| Japanese | Captain | `vits-piper-ja_JP-hi_fi_captain-medium` |
| Korean | KSS | `vits-piper-ko_KR-kss-medium` |
| Turkish | DFKI | `vits-piper-tr_TR-dfki-medium` |
| Polish | Gosia | `vits-piper-pl_PL-gosia-medium` |
| Ukrainian | Lada | `vits-piper-uk_UA-lada-medium` |
| Dutch | Ronnie | `vits-piper-nl_NL-ronnie-medium` |
| Vietnamese | Vais | `vits-piper-vi_VN-vais1000-medium` |
| Indonesian | News | `vits-piper-id_ID-news_tts-medium` |

Each folder holds `<voice>.onnx` and `<voice>.onnx.json` (from the `rhasspy/piper-voices` collection). `piper-tts` is GPL-3.0-or-later and is installed in your own `.venv`, not bundled.

</details>

## { Tests }

```powershell
cargo fmt --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test                                              # 81 unit + 22 API integration tests

cargo build --bin qwark-web
python replica/scripts/e2e.py --binary target/debug/qwark-web.exe   # Playwright: every screen, 16 locales, TTS

cargo build --bin qwark
python replica/scripts/native_smoke.py --exe target/debug/qwark.exe # real WebView2 exe over CDP
python replica/scripts/contrast.py                                  # WCAG AA contrast reports
```

| Layer | What it proves | Latest report |
| :--- | :--- | :--- |
| Unit + API (`cargo test`) | parser, calculator, settings, vault, DB cascades and edit truncation, prompt, SSE, voices, WAV/TTS helpers; the real axum router with fake LLM / system / weather / autostart and real Piper synthesis | — |
| Browser E2E (`e2e.py`) | onboarding and live switching through all 16 locales, settings, API key save/test/remove, Piper `/api/tts` previews, Replay-at-volume-0 hint, user Copy/Edit, Stop, history, export, search, autostart, design check page, mobile layout, auto language on a simulated Russian system | [`replica/e2e-report.txt`](replica/e2e-report.txt) |
| Native smoke (`native_smoke.py`) | the shipped exe via WebView2 CDP: onboarding window, icon promotion (`IsPromoted`), hidden resting state, `Ctrl+Alt+Q` flyout geometry above the taskbar with visible tail and no frame, Alt+Tab/taskbar membership, `qwark_tts_speak` WAV, autostart registry round-trip, streamed chat, user-bubble Copy to the Windows clipboard and Edit over `qwark_stream_chat`, Stop, Replay, notice bubble, single instance, zero listening ports, clean quit, Russian auto-language launch | [`replica/native-smoke-report.txt`](replica/native-smoke-report.txt) |

## { Project layout }

```
qwark/
├─ src/                     Rust desktop shell (Tauri 2), API router, assistant, TTS, voices, lang
│  ├─ main.rs               tray flyout shell: modes, tray anchoring, DWM, hotkey, single instance
│  ├─ api.rs / db.rs …      axum router, SQLite schema, settings, vault, scheduler, assistant modules
│  ├─ tts.rs / voices.rs    Piper worker bridge, WAV + cache, the 20-voice catalogue
│  └─ bin/qwark-web.rs      loopback test harness (never shipped)
├─ web/                     embedded UI: index.html, assets/app.css, app.js, i18n.js (16 locales), logo SVG
├─ icons/                   app/tray icons (16–256 px PNG + icon.ico) generated by make_icons.py
├─ tts/piper_worker.py      persistent Piper synthesis worker (JSON lines, base64 PCM)
├─ tests/api.rs             API integration tests against the real router + SQLite
├─ replica/                 design system, architecture, feature matrix, build log, test reports, scripts
├─ assets/                  banner and screenshots for this README
├─ capabilities/            Tauri capability file
├─ Cargo.toml · build.rs · tauri.conf.json
└─ LICENSE                  MIT
```

## { Docs }

- [`replica/architecture.md`](replica/architecture.md) — stack, schema, API table, window modes, edge cases, frontend map.
- [`replica/design/components.md`](replica/design/components.md) — RustonOS tokens and component specs (flyout, tray, title bar, messages, logo).
- [`replica/features.csv`](replica/features.csv) — feature matrix (53 features, every must-have shipped).
- [`replica/build-log.md`](replica/build-log.md) — screen-by-screen build record and verification results.
- [`replica/scripts/make_icons.py`](replica/scripts/make_icons.py) — regenerates the logo icons from pure vector geometry; `banner.html` renders the banner above.

## { Limits }

- Windows only (Windows 10/11 x64); the exe is unsigned and there is no installer or auto-update.
- Neural voices need the Piper runtime + voice models placed next to Qwark (see **Download**); without them everything else works and Replay explains that the neural voice is unavailable.
- 14 of the 16 UI locales are machine-translated from the English master; the tray menu stays in Russian.
- No wake word, no acoustic barge-in, no local Whisper/GigaAM speech recognition: the mic button uses WebView2 SpeechRecognition when the runtime exposes it.
- Reminder parsing understands relative durations and today/tomorrow clock times, not free-form dates like “19 April”.
- The glass look is CSS over a transparent window — no OS Acrylic/Mica blur.

## { Credits }

- **Design & code** — [Yaroslav (synt2x)](https://github.com/synt2x) at [Mentetiq](https://github.com/Mentetiq).
- **Visual language** — RustonOS: plum glass, warm peach accent, Inter/Segoe type, 21 px windows; the logo and banner add a GTA6-flavoured sunset gradient (hot magenta → coral → peach → gold) on a cream tile.
- **Voices** — Piper by Rhasspy (`rhasspy/piper-voices`, `piper-tts`).
- **License** — [MIT](LICENSE).

---

<p align="center">
  <img src="assets/icon.png" alt="Qwark" width="46" />
</p>

<p align="center">
  <sub>{ MENTETIQ · QWARK · A QUIET COMPANION ON YOUR TASKBAR }</sub>
</p>
