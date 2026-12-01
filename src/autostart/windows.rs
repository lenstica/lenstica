//! Windows: the Run key.

use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;

use anyhow::{Context, Result};

use super::{Kind, executable, run_checked};

pub(crate) const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";

pub fn install(kind: Kind, start_now: bool) -> Result<PathBuf> {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let exe = executable()?;
    let command = format!("\"{}\" {}", exe.display(), kind.subcommand());
    run_checked(Command::new("reg").args([
        "add",
        RUN_KEY,
        "/v",
        crate::flavor::NAME,
        "/t",
        "REG_SZ",
        "/d",
        &command,
        "/f",
    ]))?;
    if start_now {
        Command::new(&exe)
            .arg(kind.subcommand())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .context("cannot start Lenstica")?;
    }
    Ok(PathBuf::from(format!(r"{RUN_KEY}\Lenstica")))
}

/// The Run key starts the app at the next login only; `stop` has nothing to stop.
pub fn uninstall(_stop: bool) -> Result<Vec<PathBuf>> {
    if installed().is_none() {
        return Ok(Vec::new());
    }
    run_checked(Command::new("reg").args(["delete", RUN_KEY, "/v", crate::flavor::NAME, "/f"]))?;
    Ok(vec![PathBuf::from(format!(r"{RUN_KEY}\Lenstica"))])
}

pub fn installed() -> Option<PathBuf> {
    let ok = Command::new("reg")
        .args(["query", RUN_KEY, "/v", crate::flavor::NAME])
        .output()
        .is_ok_and(|o| o.status.success());
    ok.then(|| PathBuf::from(format!(r"{RUN_KEY}\Lenstica")))
}
