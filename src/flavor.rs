//! Which Lenstica this build is: the released one, or a developer's build,
//! "Lenstica Dev", that runs beside it. The dev build has its own name and
//! bundle id (so macOS keeps its notifications, permissions and login item
//! apart), its own settings and state folders and monitor lock, and never
//! updates itself. Chosen when building, with `LENSTICA_FLAVOR=dev`
//! (`bun run dev-app`, CONTRIBUTING.md); `tauri.dev.conf.json` gives the app
//! the same name and id.

/// This is the dev build.
pub const DEV: bool = is_dev(option_env!("LENSTICA_FLAVOR"));

/// `Some("dev")`, compared byte by byte: a constant can't compare strings yet.
const fn is_dev(flavor: Option<&str>) -> bool {
    match flavor {
        Some(f) => {
            let b = f.as_bytes();
            b.len() == 3 && b[0] == b'd' && b[1] == b'e' && b[2] == b'v'
        }
        None => false,
    }
}

/// The released build's names, and the dev build's.
const RELEASED: Names = Names {
    name: "Lenstica",
    dir: "lenstica",
    bundle_id: "com.lenstica.Lenstica",
    agent: "com.lenstica.agent",
};
pub(crate) const DEV_NAMES: Names = Names {
    name: "Lenstica Dev",
    dir: "lenstica-dev",
    bundle_id: "com.lenstica.Lenstica.dev",
    agent: "com.lenstica.agent.dev",
};

pub(crate) struct Names {
    /// The app's name: `Lenstica.app`, the window's title.
    pub name: &'static str,
    /// The settings and state folders' name: `~/.config/lenstica`.
    pub dir: &'static str,
    /// The macOS bundle identifier (tauri.conf.json's `identifier`).
    pub bundle_id: &'static str,
    /// The launchd label that starts `lenstica watch` at login.
    pub agent: &'static str,
}

const NAMES: Names = if DEV { DEV_NAMES } else { RELEASED };

pub const NAME: &str = NAMES.name;
pub const DIR: &str = NAMES.dir;
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub const BUNDLE_ID: &str = NAMES.bundle_id;
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub const AGENT: &str = NAMES.agent;

#[cfg(test)]
mod tests {
    use super::*;

    /// The dev app's Tauri config names it as the dev build expects.
    #[test]
    fn the_dev_config_matches_the_dev_names() {
        let config: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.dev.conf.json")).unwrap();
        assert_eq!(config["productName"], DEV_NAMES.name);
        assert_eq!(config["identifier"], DEV_NAMES.bundle_id);
        let released: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        assert_eq!(released["productName"], RELEASED.name);
        assert_eq!(released["identifier"], RELEASED.bundle_id);
    }

    /// Nothing the two builds keep is shared.
    #[test]
    fn the_two_builds_share_nothing() {
        assert_ne!(RELEASED.name, DEV_NAMES.name);
        assert_ne!(RELEASED.dir, DEV_NAMES.dir);
        assert_ne!(RELEASED.bundle_id, DEV_NAMES.bundle_id);
        assert_ne!(RELEASED.agent, DEV_NAMES.agent);
        // Only "dev" makes a dev build; a plain test build is the released one.
        assert!(is_dev(Some("dev")));
        assert!(
            !is_dev(Some("Dev")) && !is_dev(Some("release")) && !is_dev(Some("")) && !is_dev(None)
        );
        // The names in use are the flavour's.
        let expected = if DEV { DEV_NAMES.dir } else { RELEASED.dir };
        assert_eq!(DIR, expected);
    }
}
