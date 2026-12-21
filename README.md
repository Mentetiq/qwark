<div align="center">
  <img src="assets/banner.png" alt="Qwark — quiet desktop companion" width="100%" />
</div>

<p align="center">
  <strong>English</strong> · <a href="README.ru.md">Русский</a>
</p>

<p align="center">
  <img src="https://readme-typing-svg.demolab.com?font=Inter&weight=600&size=19&pause=1400&color=FFA476&center=true&vCenter=true&width=780&lines=A+quiet+companion+on+your+Windows%2C+Linux+or+Mac+desktop.;Chat%2C+timers%2C+memories%2C+weather+%E2%80%94+local-first+in+Rust.;16+languages.+20+local+neural+voices.+One+tiny+app.;Hidden+at+rest.+One+keystroke+away%3A+Ctrl%2BAlt%2BQ." alt="Typing SVG" />
</p>

<p align="center">
  <a href="https://github.com/Mentetiq/qwark/releases/latest"><img src="https://img.shields.io/badge/release-v0.2.0-252335?style=for-the-badge&logo=github&logoColor=FFA476" alt="Latest release" /></a>
  <img src="https://img.shields.io/badge/Windows_%C2%B7_Linux_%C2%B7_macOS-252335?style=for-the-badge&logo=linux&logoColor=FCC624" alt="Windows · Linux · macOS" />
  <img src="https://img.shields.io/badge/Rust-1.92+-252335?style=for-the-badge&logo=rust&logoColor=FFA476" alt="Rust 1.92+" />
  <img src="https://img.shields.io/badge/Tauri_2-WebView2_%C2%B7_WebKitGTK_%C2%B7_WKWebView-252335?style=for-the-badge&logo=tauri&logoColor=FFD27D" alt="Tauri 2 · WebView2 · WebKitGTK · WKWebView" />
  <img src="https://img.shields.io/badge/16_languages-20_voices-252335?style=for-the-badge&logoColor=D7A1FF" alt="16 languages · 20 voices" />
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-252335?style=for-the-badge&logo=opensourceinitiative&logoColor=72DFAA" alt="MIT License" /></a>
</p>

## { About }

**Qwark** is a quiet, local-first desktop companion for **Windows, Linux and macOS** from [Mentetiq](https://github.com/Mentetiq): one small native app that lives as a tinted chat-bubble icon in the system tray (the menu bar on macOS) — not a window. Click the icon, press **`Ctrl+Alt+Q`** (`Control+Option+Q` on macOS) anywhere, or launch Qwark again, and a frameless glass **flyout** opens anchored to the tray corner with a tail pointing at the icon. Chat, timers, reminders, memories, weather, calculator, local neural voices, 16 UI languages — all inside a single transparent webview driven by Rust, with **zero listening ports**.

- **Lives in the tray / menu bar, not in a window** — at rest the window is hidden and the app *is* its icon. On Windows 11 Qwark promotes its own icon out of the overflow next to the system icons; on macOS it is a menu-bar app with no Dock icon; on GNOME, KDE, XFCE, Cinnamon and friends it sits in the StatusNotifier tray. While the flyout or settings are open they appear on the taskbar / Dock and in Alt+Tab (Cmd+Tab on macOS); due reminders open a small notice bubble at the same anchor.
- **Anchored flyout on every desktop** — on Windows the icon rect comes from `Shell_NotifyIconGetRect`, so the panel opens 6 px above the tray icon. On macOS (menu bar) and top-panel Linux desktops (GNOME, Unity, Pantheon) the flyout drops from the top-right corner below the bar with its tail pointing up; on bottom-panel Linux desktops it opens in the bottom-right corner above the panel with the tail pointing down.
- **One tiny app, no ports, no browser** — every API call runs in-process through the same axum router the tests use (`Router::oneshot` over Tauri IPC). Nothing listens on a socket.
- **Local first** — deterministic commands work offline. Free-form answers use one pasted API key (the provider is detected from the key format) with a local Ollama-compatible model as fallback. The key lives in your OS keychain: Windows Credential Manager, macOS Keychain or the freedesktop Secret Service.
- **20 local neural voices, 16 languages** — Piper VITS voices rendered offline through a small persistent worker; click a voice to preview it. Volume starts at **0** (silent) until you raise it.
- **16 complete UI languages** — English is the master table, Russian is hand-written, 14 more locales are complete. On first launch Qwark adopts the OS display language automatically: interface, onboarding and the default voice.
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
  <sub>The real <code>Qwark.exe</code> on Windows 11: first-run onboarding and the 440×668 flyout with its tail pointing at the tray icon. The same UI ships unchanged on Linux and macOS.</sub>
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
| **Flyout shell** | Hidden at rest. Click the tray icon, press `Ctrl+Alt+Q`, or launch Qwark again: a 440×668 frameless transparent flyout opens anchored to the tray area — above the icon on Windows (exact `Shell_NotifyIconGetRect` rect), in the bottom-right on bottom-panel Linux desktops, and below the menu bar in the top-right on macOS and GNOME-style top bars. Pointer opens grow out of the tail in 200 ms; the keyboard shortcut opens instantly. Esc, the chevron, the hotkey, the tray icon or the idle timer hide it again. |
| **Tray & OS integration** | Native tray icon (left click toggles, right-click menu: open / settings / autostart / quit), single-instance wake through `tauri-plugin-single-instance`, system-wide hotkey through `tauri-plugin-global-shortcut` (Win32 `RegisterHotKey`, Carbon on macOS, X11 on Linux; a taken shortcut or a Wayland session is logged and the tray icon keeps working). Windows strips the DWM frame and promotes the icon on Windows 11; macOS runs as a menu-bar Accessory at rest and shows its Dock icon while a window is open. |
| **Chat** | Streamed answers over `qwark:chat` Tauri events: typing dots, blinking caret, cooperative **Stop** that keeps the partial reply, **Replay** through the neural voice, **Copy**, and **Edit & resend** on your own messages — editing truncates that turn and everything after it on the server and answers again. |
| **Local commands** | Time and date, safe calculator (`+ − × ÷`, powers, `%`, roots, parentheses), coin / die / random, timers, alarms (once / daily / weekdays), reminders (relative or today/tomorrow clock time), schedule list and cancel, memory (remember / recall / forget), weather via Open-Meteo, open URLs and `localhost` with ports and paths, web search, whitelisted apps, clipboard, power actions with confirmation, screen lock, GitHub reads and issue creation with confirmation. |
| **Models & keys** | One pasted API key, provider auto-detected (`gsk_…`, `sk-or-…`, `sk-…`), stored in the OS credential store (Windows Credential Manager / macOS Keychain / Secret Service on Linux) and shown only as a mask; on-demand test; local Ollama-compatible model card with endpoint test and automatic local fallback. |
| **Voices & speech** | 20 local Piper neural voices across 16 languages (English, Russian ×4, Spanish, Portuguese, French, German, Italian, Chinese, Japanese, Korean, Turkish, Polish, Ukrainian, Dutch, Vietnamese, Indonesian). Persistent worker, clip cache, click-to-preview in **Voices**, replies spoken when volume is raised, mic via WebView SpeechRecognition when available. |
| **Languages** | 16 complete UI locales (438 interface keys + 4 message-action keys = 442 per locale, verified identical key sets). On a fresh database the OS display language is adopted automatically — interface, onboarding preselection and default voice. |
| **Appearance** | Theme `System` / `Light` / `Dark`, interface language, text size (Small / Regular / Large), power saving (no animations), hide the panel to the tray after 15 s / 30 s / 1 min / 2 min. Everything applies immediately and is stored in SQLite. |
| **History & memory** | Conversation history drawer with load / delete / new chat, memory facts injected into the model prompt, export JSON without secrets, clear history. |
| **Automation** | Per-user autostart through each OS's own mechanism: `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` on Windows, a LaunchAgent plist (`~/Library/LaunchAgents/com.qwark.desktop.plist`) on macOS, an XDG desktop entry (`~/.config/autostart/qwark.desktop`) on Linux. Also toggleable from the tray menu. |
| **Privacy** | SQLite in the per-user data folder (`%LOCALAPPDATA%\QwarkRS`, `~/Library/Application Support/QwarkRS`, `$XDG_DATA_HOME/qwark-rs` or `~/.local/share/QwarkRS`), secrets in the OS keychain, zero listening ports, no telemetry, no accounts. |

## { How it works }

```
tray / menu-bar icon (cream tile, chat bubble + spark; Windows 11 promoted)
   │  click · Ctrl+Alt+Q (Control+Option+Q on macOS) · second launch
   ▼
Qwark — one frameless, transparent webview window (Tauri 2, Rust)
   ├─ WebView2 (Windows) · WebKitGTK 4.1 (Linux) · WKWebView (macOS)
   ├─ qwark_api · qwark_stream_chat ──► in-process axum router (no sockets)
   │      ├─ local commands · calculator · timers · memories
   │      ├─ streaming LLM client (cloud key or local Ollama) + fallback
   │      └─ weather · GitHub
   ├─ qwark_tts_speak ──► tts/piper_worker.py (persistent) ──► WAV bytes
   ├─ scheduler ticks ──► qwark:notification ──► notice bubble at the tray corner
   ├─ OS layer: single-instance + global-shortcut plugins · tray anchor · autostart
   └─ SQLite (history, memories, schedules) + OS keychain (API key, GitHub token)
```

- Rust 2024 edition, `tauri 2` + native webview, `axum` router driven in-process, `rusqlite` (bundled SQLite), `reqwest` with rustls, `keyring` against the platform credential store, `winreg` for the Windows tray promotion and autostart.
- The web UI is plain HTML/CSS/JS embedded into the binary — no Node build step, no framework.
- `src/bin/qwark-web.rs` (`qwark-web`) is a loopback test harness used only by the Playwright suite; the shipped app never opens a port.

## { Download }

Every release ships three unsigned binaries built by GitHub Actions from the tagged commit:

| Platform | Asset | Requirements |
| :--- | :--- | :--- |
| **Windows 10/11 x64** | [`Qwark.exe`](https://github.com/Mentetiq/qwark/releases/latest/download/Qwark.exe) | WebView2 Runtime (already present on current Windows) |
| **Linux x86_64** | [`Qwark-linux-x86_64`](https://github.com/Mentetiq/qwark/releases/latest/download/Qwark-linux-x86_64) | WebKitGTK 4.1, GTK 3, libayatana-appindicator3 (see below); X11 or XWayland |
| **macOS 11+ (universal: Apple Silicon + Intel)** | [`Qwark-macos-universal`](https://github.com/Mentetiq/qwark/releases/latest/download/Qwark-macos-universal) | macOS 11 Big Sur or newer; nothing else to install |

```powershell
# Windows (PowerShell): download Qwark.exe from the release and double-click it
```

```bash
# Linux
chmod +x Qwark-linux-x86_64 && ./Qwark-linux-x86_64
# Ubuntu / Debian runtime packages:
sudo apt-get install -y libwebkit2gtk-4.1-0 libgtk-3-0 libayatana-appindicator3-1
# Fedora:  sudo dnf install webkit2gtk4.1 gtk3 libayatana-appindicator-gtk3
# Arch:    sudo pacman -S webkit2gtk-4.1 gtk3 libayatana-appindicator

# macOS
chmod +x Qwark-macos-universal && ./Qwark-macos-universal
# The binaries are not notarised: on first launch use right-click → Open,
# or clear the quarantine flag:  xattr -dr com.apple.quarantine ./Qwark-macos-universal
```

- **No installer, no browser, no admin rights.** On Windows SmartScreen may ask for confirmation the first time (`More info → Run anyway`).
- **Neural voices are optional.** Qwark runs without them; to enable speech, put the Piper runtime and voice models next to the binary (or clone this repository):

```powershell
# Windows
python -m venv .venv
.\.venv\Scripts\pip install piper-tts
# voice folders go to models\vits-piper-*  (see the voice catalogue below)
```

```bash
# Linux / macOS
python3 -m venv .venv
.venv/bin/pip install piper-tts
# voice folders go to models/vits-piper-*  (see the voice catalogue below)
```

  Qwark looks for `tts/piper_worker.py`, `models/` and `.venv` (`Scripts/python.exe` on Windows, `bin/python` on Linux/macOS) next to the binary (walking up from `target/debug` / `target/release` when run from source), or under `QWARK_HOME` (`QWARK_TTS_PYTHON` points at a specific interpreter).

## { Build from source }

Requirements: Rust 1.92+, and for the native webview/tray: WebView2 on Windows, WebKitGTK 4.1 + GTK 3 + libayatana-appindicator3 on Linux, Xcode Command Line Tools on macOS.

```powershell
# Windows (PowerShell)
git clone https://github.com/Mentetiq/qwark.git
cd qwark
cargo build --release --bin qwark
copy target\release\qwark.exe Qwark.exe
.\Qwark.exe
```

```bash
# Linux (Ubuntu / Debian build dependencies)
sudo apt-get install -y build-essential curl wget file libwebkit2gtk-4.1-dev libgtk-3-dev \
  libayatana-appindicator3-dev librsvg2-dev libxdo-dev libssl-dev patchelf
git clone https://github.com/Mentetiq/qwark.git && cd qwark
cargo build --release --bin qwark && ./target/release/qwark

# macOS (Xcode Command Line Tools)
git clone https://github.com/Mentetiq/qwark.git && cd qwark
cargo build --release --bin qwark && ./target/release/qwark
```

- Data directory: `%LOCALAPPDATA%\QwarkRS` on Windows, `~/Library/Application Support/QwarkRS` on macOS, `$XDG_DATA_HOME/qwark-rs` or `~/.local/share/QwarkRS` on Linux (`qwark.db`, `qwark.log`); override with `QWARK_RS_DATA_DIR`.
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
python replica/scripts/native_smoke.py --exe target/debug/qwark.exe # Windows: real WebView2 exe over CDP
python replica/scripts/contrast.py                                  # WCAG AA contrast reports
```

GitHub Actions runs `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings` and the full `cargo test` suite on **Windows, Ubuntu and macOS** for every push (`.github/workflows/ci.yml`), and builds the three release binaries from a tag (`.github/workflows/release.yml`). The real-TTS test skips itself when the Piper runtime is not present.

| Layer | What it proves | Latest report |
| :--- | :--- | :--- |
| Unit + API (`cargo test`) | parser, calculator, settings, vault, DB cascades and edit truncation, prompt, SSE, voices, WAV/TTS helpers; the real axum router with fake LLM / system / weather / autostart and real Piper synthesis | — |
| Browser E2E (`e2e.py`) | onboarding and live switching through all 16 locales, settings, API key save/test/remove, Piper `/api/tts` previews, Replay-at-volume-0 hint, user Copy/Edit, Stop, history, export, search, autostart, design check page, mobile layout, auto language on a simulated Russian system | [`replica/e2e-report.txt`](replica/e2e-report.txt) |
| Native smoke (`native_smoke.py`, Windows) | the shipped exe via WebView2 CDP: onboarding window, icon promotion (`IsPromoted`), hidden resting state, `Ctrl+Alt+Q` flyout geometry above the taskbar with visible tail and no frame, Alt+Tab/taskbar membership, `qwark_tts_speak` WAV, autostart registry round-trip, streamed chat, user-bubble Copy to the Windows clipboard and Edit over `qwark_stream_chat`, Stop, Replay, notice bubble, single instance, zero listening ports, clean quit, Russian auto-language launch | [`replica/native-smoke-report.txt`](replica/native-smoke-report.txt) |

## { Project layout }

```
qwark/
├─ src/                     Rust desktop shell (Tauri 2), API router, assistant, TTS, voices, lang
│  ├─ main.rs               tray/menu-bar flyout shell: modes, anchoring, tail side, OS extras
│  ├─ autostart.rs          per-user autostart: Windows Run key · macOS LaunchAgent · XDG entry
│  ├─ system.rs             OS adapter: browser, app aliases, power actions, clipboard (3 platforms)
│  ├─ tts.rs / voices.rs    Piper worker bridge, WAV + cache, the 20-voice catalogue
│  ├─ api.rs / db.rs …      axum router, SQLite schema, settings, vault, scheduler, assistant modules
│  └─ bin/qwark-web.rs      loopback test harness (never shipped)
├─ web/                     embedded UI: index.html, assets/app.css, app.js, i18n.js (16 locales), logo SVG
├─ icons/                   app/tray icons: PNG 16–1024 px, icon.ico, icon.icns (generated by make_icons.py)
├─ tts/piper_worker.py      persistent Piper synthesis worker (JSON lines, base64 PCM)
├─ tests/api.rs             API integration tests against the real router + SQLite
├─ replica/                 design system, architecture, feature matrix, build log, test reports, scripts
├─ assets/                  banner and screenshots for this README
├─ .github/workflows/       ci.yml (fmt · clippy · tests on Windows/Linux/macOS) · release.yml (3 binaries)
├─ capabilities/            Tauri capability file
├─ Cargo.toml · build.rs · tauri.conf.json
└─ LICENSE                  MIT
```

## { Docs }

- [`replica/architecture.md`](replica/architecture.md) — stack, schema, API table, window modes, edge cases, frontend map, cross-platform notes.
- [`replica/design/components.md`](replica/design/components.md) — RustonOS tokens and component specs (flyout, tray, title bar, messages, logo).
- [`replica/features.csv`](replica/features.csv) — feature matrix (53 features, every must-have shipped).
- [`replica/build-log.md`](replica/build-log.md) — screen-by-screen build record and verification results.
- [`replica/scripts/make_icons.py`](replica/scripts/make_icons.py) — regenerates the logo icons from pure vector geometry; `banner.html` renders the banner above.
- [`SECURITY.md`](SECURITY.md) — how to report a vulnerability, the security design and how to verify a release.

## { Security }

- **No listening ports** — the shipped app reaches its axum router through Tauri IPC only; nothing binds a socket.
- **Secrets stay in the OS keychain** — API key and GitHub token live in Windows Credential Manager / macOS Keychain / Secret Service. The UI, API responses and the JSON export only ever see the last four characters; SQLite and `qwark.log` never contain them.
- **No shell, typed actions only** — URLs are restricted to `http`/`https`, app launches come from a fixed allow-list, power actions need an explicit confirmation, and every process is started with an `argv` array, never through a shell.
- **Hardened webview** — the embedded UI runs under a restrictive Content-Security-Policy (`script-src 'self'`, no remote origins, no frames), loads no remote scripts or fonts, and every model, memory or user string is HTML-escaped before it reaches the DOM. Model output is never executed as a command: local commands are parsed only from your own messages.
- **Least-privilege CI** — CI runs with a read-only token; only the release publish job receives write access. Release binaries are built by GitHub Actions from the tagged commit; verify them against the SHA-256 published in the release notes.
- Reporting a vulnerability: see [`SECURITY.md`](SECURITY.md) (GitHub private vulnerability reporting).

## { Limits }

- **Windows**: 10/11 x64 with WebView2. On Windows 11 the flyout is anchored to the exact tray icon rect; if the icon is hidden in the overflow it anchors to the overflow chevron.
- **macOS**: 11+ universal binary. The menu bar gives no icon coordinates to apps, so the flyout is placed against the top-right corner of the screen; Ctrl+Alt+Q means `Control+Option+Q`; the app is a menu-bar Accessory at rest (no Dock icon) and shows in the Dock only while a window is open.
- **Linux**: x86_64, WebKitGTK 4.1 and libayatana-appindicator3. The tray needs a StatusNotifier host (KDE, GNOME with the AppIndicator extension, XFCE, Cinnamon, MATE, LXQt); global shortcuts use X11 and may not register on a pure Wayland session (the tray icon and second launch still work); the keychain needs a Secret Service daemon (gnome-keyring, KWallet with the Secret Service bridge, KeePassXC). Clipboard uses X11/XWayland and Wayland data-control where available.
- **All platforms**: binaries are unsigned (SmartScreen on Windows, Gatekeeper on macOS), there is no installer or auto-update. Neural voices need the Piper runtime + voice models placed next to Qwark (see **Download**); without them everything else works and Replay explains that the neural voice is unavailable. No wake word, no acoustic barge-in, no local Whisper/GigaAM speech recognition. Reminder parsing understands relative durations and today/tomorrow clock times, not free-form dates like “19 April”. The glass look is CSS over a transparent window — no OS Acrylic/Mica/vibrancy blur.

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
