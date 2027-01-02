use anyhow::Result;

use super::{Ctx, Manager, ManagerId, Spec, Tool, cli_get, cli_set};
use crate::duration::DAY;
use crate::files::Key;
use crate::paths;
use crate::undo::Place;
use crate::version::Version;

/// pip >= 26.1: `[install] uploaded-prior-to = P7D` (26.0 took absolute
/// timestamps only). Goes through `pip config --user`, which picks the right
/// file for the platform; every Python's pip shares that user file.
pub struct Pip;

const KEY: &str = "install.uploaded-prior-to";

const SPEC: Spec = Spec {
    id: ManagerId::Pip,
    name: "pip",
    binaries: &["pip3", "pip"],
    min_version: Version::new(26, 1, 0),
    setting: KEY,
    bare_unit: DAY,
    own_command: true,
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
    fn place(&self, _tool: &Tool) -> Place {
        let path = if cfg!(windows) {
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
        };
        Place {
            path,
            keys: vec![Key::Ini(Some("install"), "uploaded-prior-to")],
        }
    }
    fn read(&self, tool: &Tool, ctx: &Ctx) -> Result<Option<String>> {
        cli_get(tool, ctx, &["config", "get", KEY], Some("No such key"))
    }
    fn write(&self, tool: &Tool, value: &str, ctx: &Ctx) -> Result<()> {
        cli_set(
            &tool.bin,
            &ctx.search,
            &["config", "--user", "set", KEY, value],
        )
    }
    fn restore(&self, tool: &Tool, before: &[Option<String>], ctx: &Ctx) -> Result<()> {
        match before.iter().flatten().next() {
            Some(value) => self.write(tool, value, ctx),
            None => cli_set(&tool.bin, &ctx.search, &["config", "--user", "unset", KEY]),
        }
    }
}
