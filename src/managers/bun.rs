use std::path::PathBuf;

use anyhow::{Context, Result};
use toml_edit::Value;

use super::{Ctx, Manager, ManagerId, Spec, Tool, toml_file_get, toml_file_set};
use crate::files::Key;
use crate::paths;
use crate::undo::Place;
use crate::version::Version;

/// Bun >= 1.3: `[install] minimumReleaseAge` in seconds, in the global
/// bunfig. Bun reads exactly one: `$XDG_CONFIG_HOME/.bunfig.toml` when that
/// variable is set, else `~/.bunfig.toml`.
pub struct Bun;

pub(crate) const KEYS: [&str; 2] = ["install", "minimumReleaseAge"];

fn global_bunfig() -> PathBuf {
    paths::xdg_config_home()
        .unwrap_or_else(paths::home)
        .join(".bunfig.toml")
}

const SPEC: Spec = Spec {
    id: ManagerId::Bun,
    name: "Bun",
    binaries: &["bun"],
    min_version: Version::new(1, 3, 0),
    setting: "install.minimumReleaseAge",
    bare_unit: 1,
    own_command: false,
};

impl Manager for Bun {
    fn spec(&self) -> &'static Spec {
        &SPEC
    }
    fn place(&self, _tool: &Tool) -> Place {
        Place {
            path: global_bunfig(),
            keys: vec![Key::Toml(&KEYS)],
        }
    }
    fn read(&self, _tool: &Tool, _ctx: &Ctx) -> Result<Option<String>> {
        toml_file_get(&global_bunfig(), &KEYS)
    }
    fn write(&self, _tool: &Tool, value: &str, _ctx: &Ctx) -> Result<()> {
        let seconds: i64 = value
            .parse()
            .context("bun cooldown must be whole seconds")?;
        toml_file_set(&global_bunfig(), &KEYS, Value::from(seconds))
    }
}
