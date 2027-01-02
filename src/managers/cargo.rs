use std::path::{Path, PathBuf};

use anyhow::Result;

use super::{Ctx, Manager, ManagerId, Spec, Tool, days_text, toml_file_get};
use crate::duration::DAY;
use crate::files::Key;
use crate::paths;
use crate::version::Version;

/// Cargo >= 1.100: `[registry] global-min-publish-age = "7 days"` in
/// `$CARGO_HOME/config.toml`. A `[registries.crates-io] min-publish-age`
/// overrides it for crates.io, so that one is read first and kept in step.
pub struct Cargo;

const GLOBAL: [&str; 2] = ["registry", "global-min-publish-age"];
const CRATES_IO: [&str; 3] = ["registries", "crates-io", "min-publish-age"];

fn cargo_home() -> PathBuf {
    std::env::var_os("CARGO_HOME")
        .filter(|v| !v.is_empty())
        .map_or_else(|| paths::home().join(".cargo"), PathBuf::from)
}

/// `config.toml`, or the extension-less `config` older setups still use:
/// when both exist, Cargo reads `config`, so that is the one to change.
fn config_file() -> PathBuf {
    let home = cargo_home();
    let legacy = home.join("config");
    if legacy.is_file() {
        legacy
    } else {
        home.join("config.toml")
    }
}

const SPEC: Spec = Spec {
    id: ManagerId::Cargo,
    name: "Cargo",
    binaries: &["cargo"],
    min_version: Version::new(1, 100, 0),
    setting: "registry.global-min-publish-age",
    bare_unit: DAY,
    backup: true,
    overrides: &[
        "CARGO_REGISTRY_GLOBAL_MIN_PUBLISH_AGE",
        "CARGO_REGISTRIES_CRATES_IO_MIN_PUBLISH_AGE",
    ],
};

impl Manager for Cargo {
    fn spec(&self) -> &'static Spec {
        &SPEC
    }
    fn target(&self, days: u32) -> String {
        days_text(days)
    }
    /// A duration such as `7 days`.
    fn accepts(&self, _raw: &str) -> bool {
        true
    }
    fn location(&self, _tool: &Tool) -> PathBuf {
        config_file()
    }
    fn keys(&self, _file: &Path) -> Vec<Key> {
        vec![Key::Toml(&GLOBAL), Key::Toml(&CRATES_IO)]
    }
    fn read(&self, _tool: &Tool, _ctx: &Ctx) -> Result<Option<String>> {
        let path = config_file();
        if let Some(v) = toml_file_get(&path, &CRATES_IO)? {
            return Ok(Some(v));
        }
        toml_file_get(&path, &GLOBAL)
    }
    fn literal(&self, value: &str) -> String {
        format!("\"{value}\"")
    }
}
