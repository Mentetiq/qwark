//! Windows "start when I sign in" support.
//!
//! The setting writes a single value under
//! `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`. Nothing is written until
//! the user turns the switch on in Settings → Automation, and it stores only the
//! path of the current executable (no arguments, no secrets).

use crate::models::AutostartInfo;

pub trait Autostart: Send + Sync {
    fn status(&self) -> AutostartInfo;
    fn set_enabled(&self, enabled: bool) -> Result<AutostartInfo, String>;
}

/// Real per-user Windows Run key implementation.
#[derive(Debug, Default, Clone, Copy)]
pub struct RealAutostart;

pub const VALUE_NAME: &str = "Qwark";

#[cfg(windows)]
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

#[cfg(windows)]
fn clean_exe_path() -> Result<String, String> {
    let path = std::env::current_exe()
        .map_err(|err| format!("Could not locate the Qwark executable: {err}"))?;
    let text = path.to_string_lossy().into_owned();
    Ok(text.strip_prefix(r"\\?\").unwrap_or(&text).to_string())
}

/// Registry values for executables with spaces are stored quoted.
fn quoted_exe(path: &str) -> String {
    format!("\"{}\"", path.trim().trim_matches('"'))
}

/// Compare a Run value with the current executable, ignoring quotes, outer spaces
/// and case (Windows paths are case-insensitive).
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

        let exe = match clean_exe_path() {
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
            let exe = clean_exe_path()?;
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

#[cfg(not(windows))]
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
        Err("Autostart is only wired up on Windows in this build.".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quoted_paths_are_registered_cleanly() {
        assert_eq!(
            quoted_exe(r"C:\Program Files\Qwark\Qwark.exe"),
            "\"C:\\Program Files\\Qwark\\Qwark.exe\""
        );
        assert_eq!(quoted_exe("  \"C:\\Qwark.exe\"  "), "\"C:\\Qwark.exe\"");
    }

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
}
