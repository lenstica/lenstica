use std::path::{Path, PathBuf};

use anyhow::Result;

use super::{Ctx, Gate, Manager, ManagerId, Spec, Tool, default_gate};
use crate::duration::MINUTE;
use crate::files::{self, Key};
use crate::paths;
use crate::version::Version;

/// Yarn >= 4.10: `npmMinimalAgeGate` in `~/.yarnrc.yml`. A bare number is
/// minutes, which 4.10 requires (duration strings arrived in 4.11).
///
/// Written straight to the file rather than through `yarn config set -H`: the
/// global `yarn` is often Yarn Classic or a Corepack shim, while each project
/// runs its own Yarn release, and every Yarn >= 2 reads `~/.yarnrc.yml`.
pub struct Yarn;

const KEY: &str = "npmMinimalAgeGate";

/// The user's own Yarn settings, in the home folder.
pub(crate) fn rc_path() -> PathBuf {
    let name = std::env::var_os("YARN_RC_FILENAME").filter(|n| !n.is_empty());
    paths::home().join(name.unwrap_or_else(|| ".yarnrc.yml".into()))
}

const SPEC: Spec = Spec {
    id: ManagerId::Yarn,
    name: "Yarn",
    binaries: &["yarn"],
    min_version: Version::new(4, 10, 0),
    setting: KEY,
    bare_unit: MINUTE,
    own_command: false,
};

impl Manager for Yarn {
    fn spec(&self) -> &'static Spec {
        &SPEC
    }
    /// Minutes, or (Yarn 4.11+) a duration string; each project runs its own Yarn.
    fn accepts(&self, _raw: &str) -> bool {
        true
    }
    fn location(&self, _tool: &Tool) -> PathBuf {
        rc_path()
    }
    fn keys(&self, _file: &Path) -> Vec<Key> {
        vec![Key::Yaml(KEY)]
    }
    fn gate(&self, version: Option<Version>) -> Gate {
        match version {
            Some(v) if v.major < 2 => Gate::Note(
                "global yarn is Yarn Classic, which has no age gate; projects on Yarn 4.10+ still read this".to_string(),
            ),
            other => default_gate(SPEC.min_version, other),
        }
    }
    fn read(&self, _tool: &Tool, _ctx: &Ctx) -> Result<Option<String>> {
        Ok(files::read_optional(&rc_path())?.and_then(|src| files::yaml_get_top(&src, KEY)))
    }
    fn write(&self, _tool: &Tool, value: &str, _ctx: &Ctx) -> Result<()> {
        let path = rc_path();
        let src = files::read_optional(&path)?.unwrap_or_default();
        files::write_atomic(&path, &files::yaml_set_top(&src, KEY, value))
    }
}
