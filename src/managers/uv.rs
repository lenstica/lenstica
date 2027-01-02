use std::path::PathBuf;

use anyhow::Result;
use toml_edit::Value;

use super::{Ctx, Manager, ManagerId, Spec, Tool, days_text, toml_file_get, toml_file_set};
use crate::duration::DAY;
use crate::files::Key;
use crate::paths;
use crate::undo::Place;
use crate::version::Version;

/// uv >= 0.9.17: `exclude-newer = "7 days"` in the user `uv.toml`.
pub struct Uv;

const KEYS: [&str; 1] = ["exclude-newer"];

fn user_config() -> PathBuf {
    if cfg!(windows) {
        paths::appdata().join("uv").join("uv.toml")
    } else {
        paths::config_root().join("uv").join("uv.toml")
    }
}

const SPEC: Spec = Spec {
    id: ManagerId::Uv,
    name: "uv",
    binaries: &["uv"],
    min_version: Version::new(0, 9, 17),
    setting: "exclude-newer",
    bare_unit: DAY,
    own_command: false,
};

impl Manager for Uv {
    fn spec(&self) -> &'static Spec {
        &SPEC
    }
    fn target(&self, days: u32) -> String {
        days_text(days)
    }
    /// A duration (`7 days`, `P7D`) or a date.
    fn accepts(&self, _raw: &str) -> bool {
        true
    }
    fn place(&self, _tool: &Tool) -> Place {
        Place {
            path: user_config(),
            keys: vec![Key::Toml(&KEYS)],
        }
    }
    fn read(&self, _tool: &Tool, _ctx: &Ctx) -> Result<Option<String>> {
        toml_file_get(&user_config(), &KEYS)
    }
    fn write(&self, _tool: &Tool, value: &str, _ctx: &Ctx) -> Result<()> {
        toml_file_set(&user_config(), &KEYS, Value::from(value))
    }
}
