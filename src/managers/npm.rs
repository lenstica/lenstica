use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use anyhow::Result;

use super::{Ctx, Manager, ManagerId, Spec, Tool, cli_get, cli_set};
use crate::duration::DAY;
use crate::files::Key;
use crate::paths;
use crate::undo::Place;
use crate::version::Version;

/// npm >= 11.10: `min-release-age` in days, in the user `.npmrc`.
pub struct Npm;

const KEY: &str = "min-release-age";

pub(crate) fn user_config() -> PathBuf {
    ["NPM_CONFIG_USERCONFIG", "npm_config_userconfig"]
        .iter()
        .find_map(|v| std::env::var_os(v).filter(|p| !p.is_empty()))
        .map_or_else(|| paths::home().join(".npmrc"), PathBuf::from)
}

/// Set a key of the user's `.npmrc`, or with no value remove it, with npm itself.
pub(crate) fn set(npm: &Path, search: &OsStr, key: &str, value: Option<&str>) -> Result<()> {
    match value {
        Some(v) => {
            let assignment = format!("{key}={v}");
            cli_set(
                npm,
                search,
                &["config", "set", &assignment, "--location=user"],
            )
        }
        None => cli_set(npm, search, &["config", "delete", key, "--location=user"]),
    }
}

const SPEC: Spec = Spec {
    id: ManagerId::Npm,
    name: "npm",
    binaries: &["npm"],
    min_version: Version::new(11, 10, 0),
    setting: KEY,
    bare_unit: DAY,
    own_command: true,
};

impl Manager for Npm {
    fn spec(&self) -> &'static Spec {
        &SPEC
    }
    fn place(&self, _tool: &Tool) -> Place {
        Place {
            path: user_config(),
            keys: vec![Key::Ini(None, KEY)],
        }
    }
    fn read(&self, tool: &Tool, ctx: &Ctx) -> Result<Option<String>> {
        cli_get(tool, ctx, &["config", "get", KEY], None)
    }
    fn write(&self, tool: &Tool, value: &str, ctx: &Ctx) -> Result<()> {
        set(&tool.bin, &ctx.search, KEY, Some(value))
    }
    fn restore(&self, tool: &Tool, before: &[Option<String>], ctx: &Ctx) -> Result<()> {
        let before = before.iter().flatten().next().map(String::as_str);
        set(&tool.bin, &ctx.search, KEY, before)
    }
}
