//! "Start when I sign in" support for every desktop platform.
//!
//! - **Windows** — a single value under
//!   `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`.
//! - **macOS** — a LaunchAgent plist in
//!   `~/Library/LaunchAgents/com.qwark.desktop.plist`.
//! - **Linux (XDG)** — a desktop entry in `$XDG_CONFIG_HOME/autostart/qwark.desktop`
//!   (usually `~/.config/autostart/qwark.desktop`).
//!
//! Nothing is written until the user turns the switch on in Settings → Automation,
//! and every platform stores only the path of the current executable (no
//! arguments, no secrets). All of these are per-user settings that need no
//! administrator rights.

use crate::models::AutostartInfo;

pub trait Autostart: Send + Sync {
    fn status(&self) -> AutostartInfo;
    fn set_enabled(&self, enabled: bool) -> Result<AutostartInfo, String>;
}

/// Real per-user autostart through the platform's own mechanism.
#[derive(Debug, Default, Clone, Copy)]
pub struct RealAutostart;

/// Name used for the autostart entry (registry value, launch agent label, file).
pub const VALUE_NAME: &str = "Qwark";

/// Current executable as a plain path. On Windows `current_exe()` can return a
/// `\\?\C:\...` verbatim path; the prefix is stripped so the stored command is
/// a normal path.
#[cfg(windows)]
fn exe_path_clean() -> Result<String, String> {
    let path = std::env::current_exe()
        .map_err(|err| format!("Could not locate the Qwark executable: {err}"))?;
    let text = path.to_string_lossy().into_owned();
    Ok(text.strip_prefix(r"\\?\").unwrap_or(&text).to_string())
}

#[cfg(not(windows))]
fn exe_path_clean() -> Result<String, String> {
    let path = std::env::current_exe()
        .map_err(|err| format!("Could not locate the Qwark executable: {err}"))?;
    Ok(path.to_string_lossy().into_owned())
}

// --------------------------------------------------------------------- Windows

#[cfg(windows)]
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

/// Registry values for executables with spaces are stored quoted.
#[cfg(windows)]
fn quoted_exe(path: &str) -> String {
    format!("\"{}\"", path.trim().trim_matches('"'))
}

/// Compare a Run value with the current executable, ignoring quotes, outer spaces
/// and case (Windows paths are case-insensitive).
#[cfg(windows)]
fn command_matches(value: &str, exe: &str) -> bool {
    let registered = value.trim().trim_matches('"').trim();
    let current = exe.trim().trim_matches('"').trim();
    !registered.is_empty() && registered.eq_ignore_ascii_case(current)
}

#[cfg(windows)]
impl Autostart for RealAutostart {
    fn status(&self) -> AutostartInfo {
        use std::io::ErrorKind;
        use winreg::HKCU;
        use winreg::enums::KEY_READ;

        let exe = match exe_path_clean() {
            Ok(exe) => exe,
            Err(error) => {
                return AutostartInfo {
                    enabled: false,
                    supported: true,
                    path: None,
                    error: Some(error),
                };
            }
        };
        let mut info = AutostartInfo {
            enabled: false,
            supported: true,
            path: Some(exe.clone()),
            error: None,
        };
        match HKCU
            .open_subkey_with_flags(RUN_KEY, KEY_READ)
            .and_then(|key| key.get_value::<String, _>(VALUE_NAME))
        {
            Ok(value) => info.enabled = command_matches(&value, &exe),
            Err(err) if err.kind() == ErrorKind::NotFound => {}
            Err(err) => {
                info.error = Some(format!("Could not read the Windows startup list: {err}"));
            }
        }
        info
    }

    fn set_enabled(&self, enabled: bool) -> Result<AutostartInfo, String> {
        use std::io::ErrorKind;
        use winreg::HKCU;
        use winreg::enums::KEY_WRITE;

        if enabled {
            let exe = exe_path_clean()?;
            let (key, _) = HKCU
                .create_subkey(RUN_KEY)
                .map_err(|err| format!("Could not open the Windows startup list: {err}"))?;
            key.set_value(VALUE_NAME, &quoted_exe(&exe))
                .map_err(|err| format!("Could not enable autostart: {err}"))?;
        } else {
            match HKCU.open_subkey_with_flags(RUN_KEY, KEY_WRITE) {
                Ok(key) => match key.delete_value(VALUE_NAME) {
                    Ok(()) => {}
                    Err(err) if err.kind() == ErrorKind::NotFound => {}
                    Err(err) => return Err(format!("Could not disable autostart: {err}")),
                },
                Err(err) if err.kind() == ErrorKind::NotFound => {}
                Err(err) => return Err(format!("Could not open the Windows startup list: {err}")),
            }
        }
        Ok(self.status())
    }
}

// ----------------------------------------------------------------------- macOS

#[cfg(target_os = "macos")]
mod macos {
    use super::*;
    use std::fs;
    use std::io::ErrorKind;
    use std::path::PathBuf;

    /// Reverse-DNS label of the per-user LaunchAgent.
    pub const AGENT_LABEL: &str = "com.qwark.desktop";
    const XML_HEADER: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\">\n";

    pub fn agent_path() -> Option<PathBuf> {
        let home = std::env::var_os("HOME").filter(|value| !value.is_empty())?;
        Some(
            PathBuf::from(home)
                .join("Library")
                .join("LaunchAgents")
                .join(format!("{AGENT_LABEL}.plist")),
        )
    }

    fn xml_escape(text: &str) -> String {
        text.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    }

    /// A minimal LaunchAgent: run the Qwark executable at login in the GUI
    /// session, no keep-alive (the app is a tray companion, not a daemon).
    pub fn render_plist(exe: &str) -> String {
        format!(
            "{XML_HEADER}<dict>\n\t<key>Label</key>\n\t<string>{AGENT_LABEL}</string>\n\t<key>ProgramArguments</key>\n\t<array>\n\t\t<string>{}</string>\n\t</array>\n\t<key>RunAtLoad</key>\n\t<true/>\n\t<key>LimitLoadToSessionType</key>\n\t<string>Aqua</string>\n\t<key>ProcessType</key>\n\t<string>Interactive</string>\n</dict>\n</plist>\n",
            xml_escape(exe)
        )
    }

    /// The plist describes this exact executable as a RunAtLoad LaunchAgent.
    pub fn plist_matches(text: &str, exe: &str) -> bool {
        text.contains(&format!("<string>{}</string>", xml_escape(exe)))
            && text.contains(&format!("<string>{AGENT_LABEL}</string>"))
            && text.contains("<key>RunAtLoad</key>")
    }

    pub fn read_state(exe: &str) -> AutostartInfo {
        let mut info = AutostartInfo {
            enabled: false,
            supported: true,
            path: Some(exe.to_string()),
            error: None,
        };
        let Some(path) = agent_path() else {
            info.error = Some("Could not locate the home folder for the LaunchAgent.".to_string());
            return info;
        };
        match fs::read_to_string(&path) {
            Ok(text) => info.enabled = plist_matches(&text, exe),
            Err(err) if err.kind() == ErrorKind::NotFound => {}
            Err(err) => info.error = Some(format!("Could not read the LaunchAgent: {err}")),
        }
        info
    }

    pub fn set(exe: &str, enabled: bool) -> Result<(), String> {
        let Some(path) = agent_path() else {
            return Err("Could not locate the home folder for the LaunchAgent.".to_string());
        };
        if enabled {
            if let Some(dir) = path.parent() {
                fs::create_dir_all(dir)
                    .map_err(|err| format!("Could not create the LaunchAgents folder: {err}"))?;
            }
            fs::write(&path, render_plist(exe))
                .map_err(|err| format!("Could not write the LaunchAgent: {err}"))?;
        } else {
            match fs::remove_file(&path) {
                Ok(()) => {}
                Err(err) if err.kind() == ErrorKind::NotFound => {}
                Err(err) => return Err(format!("Could not remove the LaunchAgent: {err}")),
            }
        }
        Ok(())
    }
}

#[cfg(target_os = "macos")]
impl Autostart for RealAutostart {
    fn status(&self) -> AutostartInfo {
        match exe_path_clean() {
            Ok(exe) => macos::read_state(&exe),
            Err(error) => AutostartInfo {
                enabled: false,
                supported: true,
                path: None,
                error: Some(error),
            },
        }
    }

    fn set_enabled(&self, enabled: bool) -> Result<AutostartInfo, String> {
        let exe = exe_path_clean()?;
        macos::set(&exe, enabled)?;
        Ok(macos::read_state(&exe))
    }
}

// ----------------------------------------------------------------------- Linux

#[cfg(target_os = "linux")]
mod linux {
    use super::*;
    use std::fs;
    use std::io::ErrorKind;
    use std::path::PathBuf;

    pub const ENTRY_FILE: &str = "qwark.desktop";

    /// `$XDG_CONFIG_HOME/autostart`, falling back to `~/.config/autostart`.
    pub fn autostart_dir() -> Option<PathBuf> {
        if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME").filter(|value| !value.is_empty()) {
            return Some(PathBuf::from(xdg).join("autostart"));
        }
        let home = std::env::var_os("HOME").filter(|value| !value.is_empty())?;
        Some(PathBuf::from(home).join(".config").join("autostart"))
    }

    pub fn entry_path() -> Option<PathBuf> {
        autostart_dir().map(|dir| dir.join(ENTRY_FILE))
    }

    /// Quote one `Exec=` argument per the freedesktop Desktop Entry spec.
    pub fn desktop_exec_quote(exe: &str) -> String {
        let mut out = String::from("\"");
        for ch in exe.chars() {
            match ch {
                '"' | '`' | '$' | '\\' => {
                    out.push('\\');
                    out.push(ch);
                }
                '%' => out.push_str("%%"),
                _ => out.push(ch),
            }
        }
        out.push('"');
        out
    }

    pub fn render_entry(exe: &str) -> String {
        format!(
            "[Desktop Entry]\nType=Application\nVersion=1.0\nName=Qwark\nComment=A quiet desktop companion\nExec={}\nTerminal=false\nNoDisplay=false\nX-GNOME-Autostart-enabled=true\n",
            desktop_exec_quote(exe)
        )
    }

    /// The executable named by an `Exec=` line (first word, quotes and escapes
    /// undone). Good enough for the single-path entries Qwark writes.
    pub fn entry_exec(text: &str) -> Option<String> {
        let raw = text.lines().find_map(|line| line.strip_prefix("Exec="))?;
        let raw = raw.trim();
        let body = if raw.starts_with('"') {
            match raw.rfind('"') {
                Some(end) if end > 0 => raw[1..end].to_string(),
                _ => String::new(),
            }
        } else {
            raw.split_whitespace().next().unwrap_or("").to_string()
        };
        let mut out = String::new();
        let mut chars = body.chars();
        while let Some(ch) = chars.next() {
            match ch {
                '\\' => {
                    if let Some(next) = chars.next() {
                        out.push(next);
                    }
                }
                '%' => {
                    if chars.next() == Some('%') {
                        out.push('%');
                    }
                }
                _ => out.push(ch),
            }
        }
        Some(out)
    }

    pub fn entry_matches(text: &str, exe: &str) -> bool {
        entry_exec(text).is_some_and(|candidate| candidate == exe)
    }

    pub fn read_state(exe: &str) -> AutostartInfo {
        let mut info = AutostartInfo {
            enabled: false,
            supported: true,
            path: Some(exe.to_string()),
            error: None,
        };
        let Some(path) = entry_path() else {
            info.error = Some("Could not locate the XDG autostart folder.".to_string());
            return info;
        };
        match fs::read_to_string(&path) {
            Ok(text) => info.enabled = entry_matches(&text, exe),
            Err(err) if err.kind() == ErrorKind::NotFound => {}
            Err(err) => info.error = Some(format!("Could not read the autostart entry: {err}")),
        }
        info
    }

    pub fn set(exe: &str, enabled: bool) -> Result<(), String> {
        let Some(path) = entry_path() else {
            return Err("Could not locate the XDG autostart folder.".to_string());
        };
        if enabled {
            if let Some(dir) = path.parent() {
                fs::create_dir_all(dir)
                    .map_err(|err| format!("Could not create the autostart folder: {err}"))?;
            }
            fs::write(&path, render_entry(exe))
                .map_err(|err| format!("Could not write the autostart entry: {err}"))?;
        } else {
            match fs::remove_file(&path) {
                Ok(()) => {}
                Err(err) if err.kind() == ErrorKind::NotFound => {}
                Err(err) => return Err(format!("Could not remove the autostart entry: {err}")),
            }
        }
        Ok(())
    }
}

#[cfg(target_os = "linux")]
impl Autostart for RealAutostart {
    fn status(&self) -> AutostartInfo {
        match exe_path_clean() {
            Ok(exe) => linux::read_state(&exe),
            Err(error) => AutostartInfo {
                enabled: false,
                supported: true,
                path: None,
                error: Some(error),
            },
        }
    }

    fn set_enabled(&self, enabled: bool) -> Result<AutostartInfo, String> {
        let exe = exe_path_clean()?;
        linux::set(&exe, enabled)?;
        Ok(linux::read_state(&exe))
    }
}

// -------------------------------------------------------------------- fallback

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
impl Autostart for RealAutostart {
    fn status(&self) -> AutostartInfo {
        AutostartInfo {
            enabled: false,
            supported: false,
            path: None,
            error: None,
        }
    }

    fn set_enabled(&self, _enabled: bool) -> Result<AutostartInfo, String> {
        Err("Autostart is not supported on this platform.".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn quoted_paths_are_registered_cleanly() {
        assert_eq!(
            quoted_exe(r"C:\Program Files\Qwark\Qwark.exe"),
            "\"C:\\Program Files\\Qwark\\Qwark.exe\""
        );
        assert_eq!(quoted_exe("  \"C:\\Qwark.exe\"  "), "\"C:\\Qwark.exe\"");
    }

    #[cfg(windows)]
    #[test]
    fn registry_comparison_ignores_quotes_case_and_spaces() {
        let exe = r"C:\Users\Me\Qwark.exe";
        assert!(command_matches("\"c:\\users\\me\\qwark.exe\"", exe));
        assert!(command_matches("  C:\\Users\\Me\\Qwark.exe  ", exe));
        assert!(!command_matches("\"C:\\Old\\Qwark.exe\"", exe));
        assert!(!command_matches("", exe));
        assert!(!command_matches(
            "C:\\Users\\Me\\Qwark.exe --autostart",
            exe
        ));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn launch_agent_plist_round_trips() {
        let exe = "/Applications/Qwark & Friends/Qwark";
        let plist = macos::render_plist(exe);
        assert!(plist.contains("<string>/Applications/Qwark &amp; Friends/Qwark</string>"));
        assert!(plist.contains("<key>RunAtLoad</key>"));
        assert!(macos::plist_matches(&plist, exe));
        assert!(!macos::plist_matches(&plist, "/Applications/Other/Qwark"));
        let other = macos::render_plist("/opt/qwark/qwark");
        assert!(!macos::plist_matches(&other, exe));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn desktop_entry_round_trips_paths_with_spaces() {
        let exe = "/home/me/My Apps/Qwark/qwark";
        let entry = linux::render_entry(exe);
        assert!(entry.starts_with("[Desktop Entry]"));
        assert!(entry.contains("Exec=\"/home/me/My Apps/Qwark/qwark\""));
        assert_eq!(linux::entry_exec(&entry).as_deref(), Some(exe));
        assert!(linux::entry_matches(&entry, exe));
        assert!(!linux::entry_matches(&entry, "/usr/bin/qwark"));
        // Characters that are special inside Exec= quotes are escaped and restored.
        let odd = "/home/me/$HOME/`x`/\"q\"/q%wark";
        let entry = linux::render_entry(odd);
        assert_eq!(linux::entry_exec(&entry).as_deref(), Some(odd));
        assert!(linux::desktop_exec_quote(odd).contains("%%"));
        // A hand-written unquoted entry is still understood.
        assert!(linux::entry_matches(
            "[Desktop Entry]\nExec=/usr/bin/qwark --tray\n",
            "/usr/bin/qwark"
        ));
    }
}
