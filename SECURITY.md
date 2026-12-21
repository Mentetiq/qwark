# Security

Qwark is a local-first desktop companion. It is not a sandbox, a server or a password manager, and it is not designed to defend against a user who already controls your Windows / Linux / macOS account.

## Reporting a vulnerability

Please **do not open a public issue** for security problems.

Use GitHub's private vulnerability reporting on this repository:
**Security → Report a vulnerability** (GitHub Security Advisories). Include the affected platform and version, steps to reproduce and, if possible, a proof of concept. You can expect an initial reply within a few days.

## Supported versions

| Version | Supported |
| :--- | :--- |
| `0.2.x` (current) | ✅ security fixes land on `main` and in the latest release |
| older / forks | ❌ |

## Security design

- **No listening ports.** The shipped desktop app talks to its in-process axum router through Tauri IPC only (`Router::oneshot`). `qwark-web` is a loopback-only test harness and is never shipped.
- **Secrets never leave the OS keychain.** The API key and GitHub token live in Windows Credential Manager, the macOS Keychain or the Linux Secret Service. The UI, API responses and data export only ever see a mask of the last four characters; the SQLite database and `qwark.log` never contain them.
- **No shell.** Local commands map to typed intents: URLs are limited to `http`/`https`, app launches come from a fixed allow-list and power actions require an explicit confirmation. Process arguments are passed as `argv` arrays, never through a shell.
- **Locked-down webview.** The embedded UI ships with a restrictive Content-Security-Policy (`script-src 'self'`, no remote origins, no frames), no remote scripts or fonts, and a minimal Tauri capability set. All model, memory and user text is HTML-escaped before rendering.
- **Local-only data.** SQLite in the per-user data folder; no telemetry, no accounts, no auto-update channel.
- **Reproducible CI/CD.** Source, tests and release binaries are built by GitHub Actions from tagged commits; CI runs with a read-only token and release builds receive the write token only in the publish job.

## Verifying a release

Every release lists the size and SHA-256 of each binary.

```powershell
Get-FileHash .\Qwark.exe -Algorithm SHA256
```

```bash
sha256sum ./Qwark-linux-x86_64 ./Qwark-macos-universal
```

Binaries are **not code-signed** yet: SmartScreen or Gatekeeper may warn on first launch. Only download them from the [Releases](https://github.com/Mentetiq/qwark/releases) page.

## Threat model notes

- Anyone who can run code as your user can read your keychain entries (when unlocked), your Qwark database and your clipboard; that is outside Qwark's control.
- Prompt-injected or malicious model output cannot execute local commands: commands are parsed only from your own messages, and the assistant reply is displayed as plain escaped text.
- On Linux, the global hotkey uses X11 and the tray uses StatusNotifier; on Wayland availability depends on the desktop portal/host. This affects functionality, not data safety.
- Dependency advisories are tracked with Dependabot. Known non-exploitable "unmaintained" notices in transitive crates are reviewed on update.
