//! Native action boundary. The assistant only ever calls these typed methods;
//! no intent is turned into an arbitrary shell command.
//!
//! Every method has a Windows, macOS and Linux implementation: URLs go to the
//! default browser, app aliases launch the platform's own equivalents, power
//! actions call the OS tooling directly and the clipboard goes through
//! `arboard` (Win32, AppKit, X11/Wayland).

use std::process::{Command, Stdio};

use crate::command::{AppAlias, PowerAction};

pub trait SystemAdapter: Send + Sync {
    fn open_url(&self, url: &str) -> Result<(), String>;
    fn open_app(&self, app: AppAlias) -> Result<(), String>;
    fn power(&self, action: PowerAction) -> Result<(), String>;
    fn clipboard_get(&self) -> Result<String, String>;
    fn clipboard_set(&self, text: &str) -> Result<(), String>;
}

/// Real desktop actions. URLs are limited to http/https; apps come from a fixed
/// alias list; power commands are separate argv entries with no shell.
#[derive(Debug, Default, Clone, Copy)]
pub struct RealSystem;

#[cfg(any(windows, target_os = "macos", target_os = "linux"))]
fn spawn_program(program: &str, args: &[&str]) -> Result<(), String> {
    Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("could not start {program}: {e}"))
}

/// Try candidate programs in order and start the first one that exists; this is
/// how one alias (for example "open the calculator") maps onto the different
/// desktop applications Linux distributions ship.
#[cfg(target_os = "linux")]
fn spawn_first(candidates: &[(&str, &[&str])]) -> Result<(), String> {
    let mut last_error = None;
    for (program, args) in candidates {
        match Command::new(program)
            .args(*args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            Ok(_) => return Ok(()),
            Err(err) => last_error = Some(format!("{program}: {err}")),
        }
    }
    Err(format!(
        "no supported application was found on this system ({})",
        last_error.unwrap_or_else(|| "no candidates".to_string())
    ))
}

#[cfg(target_os = "macos")]
fn open_macos(app: AppAlias) -> Result<(), String> {
    let args: &[&str] = match app {
        AppAlias::Browser => &["https://www.google.com/"],
        AppAlias::Notepad => &["-a", "TextEdit"],
        AppAlias::Calculator => &["-a", "Calculator"],
        AppAlias::Explorer => &["-a", "Finder"],
        AppAlias::Paint => &["-a", "Preview"],
        AppAlias::Terminal => &["-a", "Terminal"],
        AppAlias::TaskManager => &["-a", "Activity Monitor"],
        AppAlias::Settings => &["-a", "System Settings"],
    };
    spawn_program("open", args)
}

#[cfg(target_os = "linux")]
fn open_linux(app: AppAlias) -> Result<(), String> {
    match app {
        AppAlias::Browser => open::that_detached("https://www.google.com/")
            .map_err(|e| format!("could not open the browser: {e}")),
        AppAlias::Notepad => spawn_first(&[
            ("gnome-text-editor", &[]),
            ("kate", &[]),
            ("gedit", &[]),
            ("xed", &[]),
            ("mousepad", &[]),
        ]),
        AppAlias::Calculator => spawn_first(&[
            ("gnome-calculator", &[]),
            ("kcalc", &[]),
            ("qalculate-gtk", &[]),
            ("galculator", &[]),
        ]),
        AppAlias::Explorer => {
            let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());
            spawn_program("xdg-open", &[&home])
        }
        AppAlias::Paint => spawn_first(&[
            ("krita", &[]),
            ("gimp", &[]),
            ("gimp-3.0", &[]),
            ("drawing", &[]),
        ]),
        AppAlias::Terminal => spawn_first(&[
            ("x-terminal-emulator", &[]),
            ("kgx", &[]),
            ("gnome-terminal", &[]),
            ("konsole", &[]),
            ("xfce4-terminal", &[]),
            ("alacritty", &[]),
            ("kitty", &[]),
            ("xterm", &[]),
        ]),
        AppAlias::TaskManager => spawn_first(&[
            ("gnome-system-monitor", &[]),
            ("plasma-systemmonitor", &[]),
            ("ksysguard", &[]),
            ("xfce4-taskmanager", &[]),
            ("missioncenter", &[]),
        ]),
        AppAlias::Settings => spawn_first(&[
            ("gnome-control-center", &[]),
            ("systemsettings", &[]),
            ("systemsettings5", &[]),
            ("xfce4-settings-manager", &[]),
            ("cinnamon-settings", &[]),
        ]),
    }
}

impl SystemAdapter for RealSystem {
    fn open_url(&self, url: &str) -> Result<(), String> {
        let parsed = url::Url::parse(url)
            .map_err(|_| "That does not look like a valid link.".to_string())?;
        if !matches!(parsed.scheme(), "http" | "https") {
            return Err("Only http and https links can be opened.".to_string());
        }
        open::that_detached(parsed.as_str())
            .map_err(|e| format!("could not hand the link to the browser: {e}"))
    }

    fn open_app(&self, app: AppAlias) -> Result<(), String> {
        match app {
            AppAlias::Browser => open::that_detached("https://www.google.com/")
                .map_err(|e| format!("could not open the browser: {e}")),
            #[cfg(windows)]
            AppAlias::Notepad => spawn_program("notepad.exe", &[]),
            #[cfg(windows)]
            AppAlias::Calculator => spawn_program("calc.exe", &[]),
            #[cfg(windows)]
            AppAlias::Explorer => spawn_program("explorer.exe", &[]),
            #[cfg(windows)]
            AppAlias::Paint => spawn_program("mspaint.exe", &[]),
            #[cfg(windows)]
            AppAlias::Terminal => {
                if spawn_program("wt.exe", &[]).is_ok() {
                    Ok(())
                } else {
                    spawn_program("cmd.exe", &["/K"])
                }
            }
            #[cfg(windows)]
            AppAlias::TaskManager => spawn_program("taskmgr.exe", &[]),
            #[cfg(windows)]
            AppAlias::Settings => open::that_detached("ms-settings:")
                .map_err(|e| format!("could not open Windows Settings: {e}")),
            #[cfg(target_os = "macos")]
            other => open_macos(other),
            #[cfg(target_os = "linux")]
            other => open_linux(other),
            #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
            _ => Err("Launching desktop apps is not supported on this platform.".to_string()),
        }
    }

    fn power(&self, action: PowerAction) -> Result<(), String> {
        #[cfg(windows)]
        {
            match action {
                PowerAction::Shutdown => spawn_program("shutdown.exe", &["/s", "/t", "0"]),
                PowerAction::Reboot => spawn_program("shutdown.exe", &["/r", "/t", "0"]),
                PowerAction::Lock => spawn_program("rundll32.exe", &["user32.dll,LockWorkStation"]),
            }
        }
        #[cfg(target_os = "macos")]
        {
            match action {
                PowerAction::Shutdown => spawn_program(
                    "osascript",
                    &["-e", r#"tell application "System Events" to shut down"#],
                ),
                PowerAction::Reboot => spawn_program(
                    "osascript",
                    &["-e", r#"tell application "System Events" to restart"#],
                ),
                PowerAction::Lock => spawn_program(
                    "/System/Library/CoreServices/Menu Extras/User.menu/Contents/Resources/CGSession",
                    &["-suspend"],
                ),
            }
        }
        #[cfg(target_os = "linux")]
        {
            match action {
                PowerAction::Shutdown => spawn_program("systemctl", &["poweroff"]),
                PowerAction::Reboot => spawn_program("systemctl", &["reboot"]),
                PowerAction::Lock => spawn_first(&[
                    ("loginctl", &["lock-session"]),
                    ("xdg-screensaver", &["lock"]),
                    ("gnome-screensaver-command", &["-l"]),
                ]),
            }
        }
        #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
        {
            let _ = action;
            Err("Power actions are not supported on this platform.".to_string())
        }
    }

    fn clipboard_get(&self) -> Result<String, String> {
        let mut clipboard =
            arboard::Clipboard::new().map_err(|e| format!("clipboard is not available: {e}"))?;
        clipboard
            .get_text()
            .map_err(|_| "The clipboard has no text right now.".to_string())
    }

    fn clipboard_set(&self, text: &str) -> Result<(), String> {
        let mut clipboard =
            arboard::Clipboard::new().map_err(|e| format!("clipboard is not available: {e}"))?;
        clipboard
            .set_text(text.to_string())
            .map_err(|e| format!("could not write to the clipboard: {e}"))
    }
}
