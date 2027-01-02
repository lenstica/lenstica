use std::path::{Path, PathBuf};

use anyhow::Result;

use super::{Ctx, Manager, ManagerId, Spec, Tool, toml_file_get};
use crate::files::Key;
use crate::paths;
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
    backup: true,
    overrides: &[],
};

impl Manager for Bun {
    fn spec(&self) -> &'static Spec {
        &SPEC
    }
    fn location(&self, _tool: &Tool) -> PathBuf {
        global_bunfig()
    }
    fn keys(&self, _file: &Path) -> Vec<Key> {
        vec![Key::Toml(&KEYS)]
    }
    fn read(&self, _tool: &Tool, _ctx: &Ctx) -> Result<Option<String>> {
        toml_file_get(&global_bunfig(), &KEYS)
    }
}
