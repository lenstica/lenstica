use std::path::{Path, PathBuf};

use anyhow::Result;

use super::{Ctx, Manager, ManagerId, Spec, Tool, cli_get};
use crate::duration::DAY;
use crate::files::Key;
use crate::paths;
use crate::version::Version;

/// pip >= 26.1: `[install] uploaded-prior-to = P7D` (26.0 took absolute
/// timestamps only). Every Python's pip shares the user's file.
pub struct Pip;

const KEY: &str = "install.uploaded-prior-to";

const SPEC: Spec = Spec {
    id: ManagerId::Pip,
    name: "pip",
    binaries: &["pip3", "pip"],
    min_version: Version::new(26, 1, 0),
    setting: KEY,
    bare_unit: DAY,
    backup: false,
    overrides: &["PIP_UPLOADED_PRIOR_TO", "PIP_CONFIG_FILE"],
};

impl Manager for Pip {
    fn spec(&self) -> &'static Spec {
        &SPEC
    }
    fn target(&self, days: u32) -> String {
        format!("P{days}D")
    }
    /// `P<n>D` or an absolute date and time, nothing else.
    fn accepts(&self, raw: &str) -> bool {
        let v = crate::duration::unquote(raw);
        v.strip_prefix('P')
            .and_then(|d| d.strip_suffix('D'))
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
            || crate::duration::is_timestamp(v)
    }
    /// pip's user config: `%APPDATA%\pip\pip.ini`; on macOS
    /// `~/Library/Application Support/pip/pip.conf` when that folder exists,
    /// else `~/.config/pip/pip.conf` (pip ignores `XDG_CONFIG_HOME` there).
    fn location(&self, _tool: &Tool) -> PathBuf {
        if cfg!(windows) {
            paths::appdata().join("pip").join("pip.ini")
        } else if cfg!(target_os = "macos") {
            let library = paths::home()
                .join("Library")
                .join("Application Support")
                .join("pip");
            if library.is_dir() {
                library.join("pip.conf")
            } else {
                paths::home().join(".config").join("pip").join("pip.conf")
            }
        } else {
            paths::config_root().join("pip").join("pip.conf")
        }
    }
    fn keys(&self, _file: &Path) -> Vec<Key> {
        vec![Key::Ini(Some("install"), "uploaded-prior-to")]
    }
    fn read(&self, tool: &Tool, ctx: &Ctx) -> Result<Option<String>> {
        cli_get(tool, ctx, &["config", "get", KEY], Some("No such key"))
    }
    /// On macOS pip prefers a `pip` folder in `$XDG_DATA_HOME`.
    fn refuses(&self) -> Option<String> {
        let data = std::env::var_os("XDG_DATA_HOME").filter(|d| !d.is_empty());
        let elsewhere = cfg!(target_os = "macos")
            && data.is_some_and(|d| PathBuf::from(d).join("pip").is_dir());
        if elsewhere {
            return Some(format!(
                "pip reads $XDG_DATA_HOME/pip/pip.conf: set {KEY} there by hand"
            ));
        }
        super::overridden(SPEC.overrides)
    }
}
