//! Native action boundary. The assistant only ever calls these typed methods;
//! no intent is turned into an arbitrary shell command.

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
            #[cfg(not(windows))]
            _ => {
                Err("Launching desktop apps is only wired up on Windows in this build.".to_string())
            }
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
        #[cfg(not(windows))]
        {
            let _ = action;
            Err("Power actions are only wired up on Windows in this build.".to_string())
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
