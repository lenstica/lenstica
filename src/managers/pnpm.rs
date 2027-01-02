use std::path::{Path, PathBuf};

use anyhow::Result;

use super::{Ctx, Manager, ManagerId, Spec, Tool, cli_get, cli_set};
use crate::duration::MINUTE;
use crate::files::Key;
use crate::paths;
use crate::version::Version;

/// pnpm >= 10.16: `minimumReleaseAge` in minutes. pnpm 11 moved global
/// settings from the INI `rc` file to `config.yaml` (camelCase keys), so the
/// key and file follow the installed version. Writes go through `pnpm config`.
pub struct Pnpm;

const YAML_KEY: &str = "minimumReleaseAge";
const INI_KEY: &str = "minimum-release-age";

fn uses_yaml(tool: &Tool) -> bool {
    tool.version.is_none_or(|v| v >= Version::new(11, 0, 0))
}

fn key(tool: &Tool) -> &'static str {
    if uses_yaml(tool) { YAML_KEY } else { INI_KEY }
}

fn config_dir() -> PathBuf {
    if let Some(xdg) = paths::xdg_config_home() {
        return xdg.join("pnpm");
    }
    if cfg!(target_os = "macos") {
        paths::home()
            .join("Library")
            .join("Preferences")
            .join("pnpm")
    } else if cfg!(windows) {
        paths::local_appdata().join("pnpm").join("config")
    } else {
        paths::home().join(".config").join("pnpm")
    }
}

const SPEC: Spec = Spec {
    id: ManagerId::Pnpm,
    name: "pnpm",
    binaries: &["pnpm"],
    min_version: Version::new(10, 16, 0),
    setting: "minimumReleaseAge",
    bare_unit: MINUTE,
    own_command: true,
};

impl Manager for Pnpm {
    fn spec(&self) -> &'static Spec {
        &SPEC
    }
    fn location(&self, tool: &Tool) -> PathBuf {
        config_dir().join(if uses_yaml(tool) { "config.yaml" } else { "rc" })
    }
    /// By the file, which an older or newer pnpm may have written.
    fn keys(&self, file: &Path) -> Vec<Key> {
        let yaml = file.extension().is_some_and(|e| e == "yaml" || e == "yml");
        vec![if yaml {
            Key::Yaml(YAML_KEY)
        } else {
            Key::Ini(None, INI_KEY)
        }]
    }
    fn read(&self, tool: &Tool, ctx: &Ctx) -> Result<Option<String>> {
        cli_get(tool, ctx, &["config", "get", key(tool)], None)
    }
    fn write(&self, tool: &Tool, value: &str, ctx: &Ctx) -> Result<()> {
        cli_set(
            &tool.bin,
            &ctx.search,
            &["config", "set", "--global", key(tool), value],
        )
    }
}
