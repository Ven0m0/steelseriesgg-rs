//! Start `ssgg-gui` hidden in the tray at login: a `Run` value on Windows, an XDG autostart entry on Linux.
//!
//! Offered only to the `ssgg-gui` binary itself: this module is also compiled into binaries that have no `--tray`.

use serde::Serialize;

use crate::Result;

#[derive(Clone, Copy, Debug, Serialize)]
pub struct Autostart {
    /// `ssgg-gui` may start itself at login on this system. True only for the `ssgg-gui` binary on Windows (a `Run`
    /// value) and Linux (an XDG autostart entry); not tested on hardware or by a login yet.
    pub can_autostart: bool,
    pub enabled: bool,
}

const UNSUPPORTED: Autostart = Autostart {
    can_autostart: false,
    enabled: false,
};

/// The running `ssgg-gui` binary, or `None` for any other binary or when the path cannot be read.
fn gui_exe() -> Option<String> {
    let exe = std::env::current_exe().ok()?;
    let path = exe.to_string_lossy().into_owned();
    // A line break would add keys to the `.desktop` entry; no real install path has one.
    (exe.file_stem()? == "ssgg-gui" && !path.contains(['\n', '\r'])).then_some(path)
}

/// The `Exec=` value: the path quoted and escaped as the Desktop Entry spec asks (inside double quotes `"`, `` ` ``,
/// `$` and `\` take a backslash, `%` is doubled), with every backslash doubled again for the string value itself.
#[cfg(any(target_os = "linux", test))]
fn desktop_entry(exe: &str) -> String {
    let mut quoted = String::new();
    for c in exe.chars() {
        match c {
            '"' | '`' | '$' => quoted.push_str(&format!("\\\\{c}")),
            '\\' => quoted.push_str("\\\\\\\\"),
            '%' => quoted.push_str("%%"),
            _ => quoted.push(c),
        }
    }
    format!("[Desktop Entry]\nType=Application\nName=ssgg\nExec=\"{quoted}\" --tray\nTerminal=false\n")
}

#[cfg(windows)]
mod platform {
    use super::{Autostart, UNSUPPORTED, gui_exe};
    use crate::Result;
    use crate::gui::registry;

    const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const VALUE: &str = "ssgg-gui";

    pub fn status() -> Autostart {
        match gui_exe() {
            Some(_) => Autostart {
                can_autostart: true,
                enabled: registry::value_exists(RUN_KEY, VALUE),
            },
            None => UNSUPPORTED,
        }
    }

    pub fn set(on: bool) -> Result<()> {
        if on {
            let exe = gui_exe().ok_or_else(|| crate::Error::Other("autostart needs the ssgg-gui binary".into()))?;
            registry::write_string(RUN_KEY, VALUE, &format!("\"{exe}\" --tray"))?;
        } else {
            registry::delete_value(RUN_KEY, VALUE)?;
        }
        Ok(())
    }
}

#[cfg(target_os = "linux")]
mod platform {
    use std::path::PathBuf;

    use super::{Autostart, UNSUPPORTED, desktop_entry, gui_exe};
    use crate::Result;

    /// `$XDG_CONFIG_HOME/autostart/ssgg-gui.desktop`, `~/.config` when unset.
    fn entry_path() -> Option<PathBuf> {
        directories::BaseDirs::new().map(|dirs| dirs.config_dir().join("autostart").join("ssgg-gui.desktop"))
    }

    pub fn status() -> Autostart {
        match (gui_exe(), entry_path()) {
            (Some(_), Some(path)) => Autostart {
                can_autostart: true,
                enabled: path.is_file(),
            },
            _ => UNSUPPORTED,
        }
    }

    pub fn set(on: bool) -> Result<()> {
        let path = entry_path().ok_or_else(|| crate::Error::Other("no config directory".into()))?;
        if on {
            let exe = gui_exe().ok_or_else(|| crate::Error::Other("autostart needs the ssgg-gui binary".into()))?;
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            std::fs::write(&path, desktop_entry(&exe))?;
        } else if let Err(e) = std::fs::remove_file(&path)
            && e.kind() != std::io::ErrorKind::NotFound
        {
            return Err(e.into());
        }
        Ok(())
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod platform {
    use super::{Autostart, UNSUPPORTED};
    use crate::Result;

    pub fn status() -> Autostart {
        UNSUPPORTED
    }

    pub fn set(_on: bool) -> Result<()> {
        Err(crate::Error::Other(
            "autostart is not available on this platform".into(),
        ))
    }
}

pub fn status() -> Autostart {
    platform::status()
}

/// Turn autostart on or off and return the new state. Refused where `status().can_autostart` is false.
pub fn set(on: bool) -> Result<Autostart> {
    if !status().can_autostart {
        return Err(crate::Error::Other("autostart is not available here".into()));
    }
    platform::set(on)?;
    Ok(status())
}

#[cfg(test)]
mod tests {
    use super::desktop_entry;

    #[test]
    fn entry_quotes_the_exec_path() {
        let text = desktop_entry("/home/me/.cargo/bin/ssgg-gui");
        assert!(text.starts_with("[Desktop Entry]\n"));
        assert!(
            text.contains("\nExec=\"/home/me/.cargo/bin/ssgg-gui\" --tray\n"),
            "{text}"
        );
    }

    #[test]
    fn entry_escapes_reserved_characters() {
        let text = desktop_entry(r#"/a b/$x/"q"/`t`/50%/back\slash/ssgg-gui"#);
        assert!(
            text.contains(r#"Exec="/a b/\\$x/\\"q\\"/\\`t\\`/50%%/back\\\\slash/ssgg-gui" --tray"#),
            "{text}"
        );
    }
}
