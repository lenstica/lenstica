use std::path::{Path, PathBuf};

use anyhow::Result;

use super::{Ctx, Manager, ManagerId, Spec, Tool, cli_get};
use crate::duration::DAY;
use crate::files::Key;
use crate::paths;
use crate::version::Version;

/// npm >= 11.10: `min-release-age` in days, in the user `.npmrc`.
pub struct Npm;

const KEY: &str = "min-release-age";

pub(crate) fn user_config() -> PathBuf {
    ["NPM_CONFIG_USERCONFIG", "npm_config_userconfig"]
        .iter()
        .find_map(|v| std::env::var_os(v).filter(|p| !p.is_empty()))
        .map_or_else(
            || paths::home().join(".npmrc"),
            // npm expands `~/` itself.
            |p| paths::expand(&p.to_string_lossy()),
        )
}

const SPEC: Spec = Spec {
    id: ManagerId::Npm,
    name: "npm",
    binaries: &["npm"],
    min_version: Version::new(11, 10, 0),
    setting: KEY,
    bare_unit: DAY,
    backup: false,
    overrides: &["NPM_CONFIG_MIN_RELEASE_AGE"],
};

impl Manager for Npm {
    fn spec(&self) -> &'static Spec {
        &SPEC
    }
    fn location(&self, _tool: &Tool) -> PathBuf {
        user_config()
    }
    fn keys(&self, _file: &Path) -> Vec<Key> {
        vec![Key::Ini(None, KEY)]
    }
    fn reads_what_counts(&self) -> bool {
        true
    }
    fn read(&self, tool: &Tool, ctx: &Ctx) -> Result<Option<String>> {
        cli_get(tool, ctx, &["config", "get", KEY], None)
    }
}
