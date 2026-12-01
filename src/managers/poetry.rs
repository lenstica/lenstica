use std::path::PathBuf;

use anyhow::Result;

use super::{Ctx, Manager, ManagerId, Spec, Tool, cli_get, cli_set};
use crate::duration::DAY;
use crate::paths;
use crate::version::Version;

/// Poetry >= 2.4: `solver.min-release-age` in days (0, the default, disables it).
pub struct Poetry;

const KEY: &str = "solver.min-release-age";

const SPEC: Spec = Spec {
    id: ManagerId::Poetry,
    name: "Poetry",
    binaries: &["poetry"],
    min_version: Version::new(2, 4, 0),
    setting: KEY,
    bare_unit: DAY,
};

impl Manager for Poetry {
    fn spec(&self) -> &'static Spec {
        &SPEC
    }
    fn location(&self, _tool: &Tool) -> PathBuf {
        if let Some(dir) = std::env::var_os("POETRY_CONFIG_DIR").filter(|d| !d.is_empty()) {
            return PathBuf::from(dir).join("config.toml");
        }
        let dir = if let Some(xdg) = paths::xdg_config_home() {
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
        };
        dir.join("config.toml")
    }
    fn read(&self, tool: &Tool, ctx: &Ctx) -> Result<Option<String>> {
        cli_get(tool, ctx, &["config", KEY], None)
    }
    fn write(&self, tool: &Tool, value: &str, ctx: &Ctx) -> Result<()> {
        cli_set(tool, ctx, &["config", KEY, value])
    }
}
