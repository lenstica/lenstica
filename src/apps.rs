//! Opening a file in the text editor picked in `[apps]` (`system`: the
//! platform's own). The window's other apps, and the list of those
//! installed, are in `gui/apps.rs`.

use std::path::Path;
use std::process::Command;

use anyhow::Result;

use crate::config::Apps;
use crate::system;

/// The app a setting picks; `None` for the system's own.
pub fn chosen(setting: &str) -> Option<&str> {
    let s = setting.trim();
    (!s.is_empty() && s != "system").then_some(s)
}

/// Open `path` in the editor `apps` picks.
pub fn edit(apps: &Apps, path: &Path) -> Result<()> {
    match chosen(&apps.editor) {
        // The system's text editor can't open a folder: show that instead.
        None => system::open_any(path),
        Some(app) => {
            let mut cmd = if cfg!(target_os = "macos") {
                let mut c = Command::new("open");
                c.arg("-a").arg(app);
                c
            } else {
                Command::new(app)
            };
            cmd.arg(path);
            system::spawn(cmd, &path.display().to_string())
        }
    }
}
