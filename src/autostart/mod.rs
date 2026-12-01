//! Start the monitor at login. On macOS the menu bar app is a login item
//! (`SMAppService.mainApp`: listed under Open at Login with the app's name and
//! icon), and `watch`, or a binary outside Lenstica.app, a launchd agent. On
//! Linux an XDG autostart entry (menu bar) or systemd user unit (headless), and
//! on Windows the Run key.

use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// The menu bar / tray app.
    Tray,
    /// `lenstica watch`, notifications only.
    Headless,
}

impl Kind {
    fn subcommand(self) -> &'static str {
        match self {
            Kind::Tray => "tray",
            Kind::Headless => "watch",
        }
    }
}

pub fn executable() -> Result<PathBuf> {
    let exe = std::env::current_exe().context("cannot find the Lenstica executable")?;
    Ok(exe.canonicalize().unwrap_or(exe))
}

/// True when the executable lives in a cargo build directory that a
/// `cargo clean` would delete out from under the login item.
pub fn is_build_artifact(exe: &Path) -> bool {
    let s = exe.to_string_lossy();
    [
        "/target/debug/",
        "/target/release/",
        "\\target\\debug\\",
        "\\target\\release\\",
    ]
    .iter()
    .any(|p| s.contains(p))
}

fn run_checked(cmd: &mut Command) -> Result<()> {
    let out = cmd
        .output()
        .with_context(|| format!("cannot run {cmd:?}"))?;
    if !out.status.success() {
        bail!(
            "{:?} failed: {}",
            cmd,
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(())
}

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
use macos as imp;
#[cfg(target_os = "macos")]
pub(crate) use macos::gui_domain;
#[cfg(all(target_os = "macos", feature = "tray"))]
pub use macos::move_agent_to_login_item;

#[cfg(all(unix, not(target_os = "macos")))]
mod linux;
#[cfg(all(unix, not(target_os = "macos")))]
use linux as imp;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows as imp;
#[cfg(windows)]
pub(crate) use windows::RUN_KEY;

/// `install(kind, start_now)`: install the login item, and with `start_now`
/// start it now; where it is. `uninstall(stop)`: remove the login items, and
/// with `stop` what they started; what was removed. `installed()`: where the
/// login item is, if there is one.
pub use imp::{install, installed, uninstall};
