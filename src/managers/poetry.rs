use std::path::PathBuf;

use anyhow::Result;

use super::{Ctx, Manager, ManagerId, Spec, Tool, cli_get, cli_set};
use crate::duration::{DAY, unquote};
use crate::files::Key;
use crate::paths;
use crate::undo::Place;
use crate::version::Version;

/// Poetry >= 2.4: `solver.min-release-age` in days (0, the default, disables it).
pub struct Poetry;

const KEY: &str = "solver.min-release-age";

fn config_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("POETRY_CONFIG_DIR").filter(|d| !d.is_empty()) {
        return PathBuf::from(dir);
    }
    if let Some(xdg) = paths::xdg_config_home() {
        xdg.join("pypoetry")
    } else if cfg!(target_os = "macos") {
        paths::home()
            .join("Library")
            .join("Application Support")
            .join("pypoetry")
    } else if cfg!(windows) {
        paths::appdata().join("pypoetry")
    } else {
        paths::home().join(".config").join("pypoetry")
    }
}

const SPEC: Spec = Spec {
    id: ManagerId::Poetry,
    name: "Poetry",
    binaries: &["poetry"],
    min_version: Version::new(2, 4, 0),
    setting: KEY,
    bare_unit: DAY,
    own_command: true,
};

impl Manager for Poetry {
    fn spec(&self) -> &'static Spec {
        &SPEC
    }
    fn place(&self, _tool: &Tool) -> Place {
        Place {
            path: config_dir().join("config.toml"),
            keys: vec![Key::Toml(&["solver", "min-release-age"])],
        }
    }
    fn read(&self, tool: &Tool, ctx: &Ctx) -> Result<Option<String>> {
        cli_get(tool, ctx, &["config", KEY], None)
    }
    fn write(&self, tool: &Tool, value: &str, ctx: &Ctx) -> Result<()> {
        cli_set(&tool.bin, &ctx.search, &["config", KEY, value])
    }
    fn restore(&self, tool: &Tool, before: &[Option<String>], ctx: &Ctx) -> Result<()> {
        match before.iter().flatten().next() {
            Some(value) => self.write(tool, unquote(value), ctx),
            None => cli_set(&tool.bin, &ctx.search, &["config", KEY, "--unset"]),
        }
    }
}
