//! Linux and other Unix: an XDG autostart entry for the menu bar app, a
//! systemd user unit for `watch`.

use std::path::PathBuf;
use std::process::{Command, Stdio};

use anyhow::{Context, Result, bail};

use super::{Kind, executable, run_checked};
use crate::{files, paths};

fn desktop_path() -> PathBuf {
    paths::config_root()
        .join("autostart")
        .join("lenstica.desktop")
}

fn unit_path() -> PathBuf {
    paths::config_root()
        .join("systemd")
        .join("user")
        .join("lenstica.service")
}

fn remove_unit(stop: bool) -> Result<Option<PathBuf>> {
    let unit = unit_path();
    if !unit.exists() {
        return Ok(None);
    }
    let mut disable = Command::new("systemctl");
    disable.args(["--user", "disable"]);
    if stop {
        disable.arg("--now");
    }
    let _ = disable.arg("lenstica.service").output();
    std::fs::remove_file(&unit).with_context(|| format!("cannot remove {}", unit.display()))?;
    let _ = Command::new("systemctl")
        .args(["--user", "daemon-reload"])
        .output();
    Ok(Some(unit))
}

fn remove_desktop_entry() -> Result<Option<PathBuf>> {
    let desktop = desktop_path();
    if !desktop.exists() {
        return Ok(None);
    }
    std::fs::remove_file(&desktop)
        .with_context(|| format!("cannot remove {}", desktop.display()))?;
    Ok(Some(desktop))
}

/// One login item at a time: installing one kind removes the other, which
/// would otherwise start a second monitor that cannot get the lock.
pub fn install(kind: Kind, start_now: bool) -> Result<PathBuf> {
    let exe = executable()?;
    let exe_str = exe.to_string_lossy();
    if exe_str.chars().any(char::is_control) {
        bail!(
            "cannot start {} at login: its path has a control character",
            exe.display()
        );
    }
    match kind {
        Kind::Tray => remove_unit(start_now)?,
        Kind::Headless => remove_desktop_entry()?,
    };
    match kind {
        Kind::Tray => {
            let path = desktop_path();
            let entry = format!(
                "[Desktop Entry]\nType=Application\nName=Lenstica\nComment=Lenstica security monitor\nExec={exe} {sub}\nNoDisplay=true\nX-GNOME-Autostart-enabled=true\n",
                exe = desktop_exec_arg(&exe_str),
                sub = kind.subcommand()
            );
            files::write_state(&path, &entry)?;
            if start_now {
                Command::new(&exe)
                    .arg("tray")
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                    .context("cannot start lenstica tray")?;
            }
            Ok(path)
        }
        Kind::Headless => {
            let path = unit_path();
            let path_env = std::env::var("PATH").unwrap_or_default();
            let unit = format!(
                "[Unit]\nDescription=Lenstica security monitor\n\n[Service]\nExecStart={exe} {sub}\nEnvironment={path}\nRestart=on-failure\n\n[Install]\nWantedBy=default.target\n",
                exe = systemd_arg(&exe_str, true),
                path = systemd_arg(&format!("PATH={path_env}"), false),
                sub = kind.subcommand()
            );
            files::write_state(&path, &unit)?;
            run_checked(Command::new("systemctl").args(["--user", "daemon-reload"]))?;
            let mut enable = Command::new("systemctl");
            enable.args(["--user", "enable"]);
            if start_now {
                enable.arg("--now");
            }
            run_checked(enable.arg("lenstica.service"))?;
            Ok(path)
        }
    }
}

pub fn uninstall(stop: bool) -> Result<Vec<PathBuf>> {
    Ok([remove_unit(stop)?, remove_desktop_entry()?]
        .into_iter()
        .flatten()
        .collect())
}

pub fn installed() -> Option<PathBuf> {
    [unit_path(), desktop_path()]
        .into_iter()
        .find(|p| p.exists())
}

/// One argument of a desktop entry's `Exec`, quoted: `"`, `` ` ``, `$` and `\`
/// are backslash-escaped inside the quotes, then every backslash is escaped
/// again as the file's string rules require, and `%` (a field code) doubled.
fn desktop_exec_arg(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '\\' => out.push_str(r"\\\\"),
            '"' | '`' | '$' => {
                out.push_str(r"\\");
                out.push(c);
            }
            '%' => out.push_str("%%"),
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

/// A double-quoted systemd value: `\` and `"` escaped, `%` (a specifier)
/// doubled, and in a command line `$` (a variable) doubled too.
fn systemd_arg(s: &str, command: bool) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '\\' | '"' => {
                out.push('\\');
                out.push(c);
            }
            '%' => out.push_str("%%"),
            '$' if command => out.push_str("$$"),
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn login_entries_keep_an_odd_path_one_argument() {
        assert_eq!(
            desktop_exec_arg(r#"/opt/a b/$x`y"z\w 100%/lenstica"#),
            r#""/opt/a b/\\$x\\`y\\"z\\\\w 100%%/lenstica""#
        );
        assert_eq!(
            systemd_arg(r#"/opt/a b/$x"z\w 100%/lenstica"#, true),
            r#""/opt/a b/$$x\"z\\w 100%%/lenstica""#
        );
        assert_eq!(
            systemd_arg("PATH=/bin:$HOME", false),
            r#""PATH=/bin:$HOME""#
        );
    }
}
