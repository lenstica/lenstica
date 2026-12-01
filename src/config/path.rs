//! Where the settings file is: `--config`, `LENSTICA_CONFIG`, or the
//! platform's config folder.

use std::path::PathBuf;
use std::sync::OnceLock;

use crate::{flavor, paths};

static PATH_OVERRIDE: OnceLock<PathBuf> = OnceLock::new();

/// Use this file instead (`--config`); set once, before anything reads the settings.
pub fn set_path_override(path: PathBuf) {
    let _ = PATH_OVERRIDE.set(path);
}

#[cfg(test)]
pub(super) fn set_path_override_for_test(path: &std::path::Path) {
    // Tests in this module share the process; only one sets it.
    let _ = PATH_OVERRIDE.set(path.to_path_buf());
}

pub fn path() -> PathBuf {
    if let Some(p) = PATH_OVERRIDE.get() {
        return p.clone();
    }
    if let Some(p) = std::env::var_os("LENSTICA_CONFIG").filter(|p| !p.is_empty()) {
        return PathBuf::from(p);
    }
    paths::config_root().join(flavor::DIR).join("lenstica.toml")
}
