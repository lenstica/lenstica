//! Platform directory resolution. Everything is derived from environment
//! variables (`HOME`, `XDG_*`, `APPDATA`, ...) so a sandboxed `HOME` redirects
//! every read and write, which is how the end-to-end tests run.

use std::env;
use std::path::PathBuf;

pub use lenstica_lens::{home_dir as home, tilde};

fn env_dir(var: &str) -> Option<PathBuf> {
    env::var_os(var)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
}

pub fn xdg_config_home() -> Option<PathBuf> {
    env_dir("XDG_CONFIG_HOME")
}

/// `$XDG_CONFIG_HOME`, or `~/.config` on every OS.
pub fn config_root() -> PathBuf {
    xdg_config_home().unwrap_or_else(|| home().join(".config"))
}

pub fn state_dir() -> PathBuf {
    env_dir("XDG_STATE_HOME")
        .unwrap_or_else(|| home().join(".local").join("state"))
        .join(crate::flavor::DIR)
}

pub fn appdata() -> PathBuf {
    env_dir("APPDATA").unwrap_or_else(|| home().join("AppData").join("Roaming"))
}

pub fn local_appdata() -> PathBuf {
    env_dir("LOCALAPPDATA").unwrap_or_else(|| home().join("AppData").join("Local"))
}

/// Expand a leading `~` to the home directory.
pub fn expand(raw: &str) -> PathBuf {
    if raw == "~" {
        return home();
    }
    match raw.strip_prefix("~/").or_else(|| raw.strip_prefix("~\\")) {
        Some(rest) => home().join(rest),
        None => PathBuf::from(raw),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    use std::path::{MAIN_SEPARATOR, MAIN_SEPARATOR_STR};

    proptest! {
        /// `~/x` in a setting is a path under the home directory, and
        /// shows as `~/x` again.
        #[test]
        fn tilde_paths_round_trip(parts in prop::collection::vec("[A-Za-z0-9._ -]{1,12}", 1..5)) {
            prop_assume!(parts.iter().all(|p| p != "." && p != ".."));
            let rest = parts.join(MAIN_SEPARATOR_STR);
            let written = format!("~{MAIN_SEPARATOR}{rest}");
            let path = expand(&written);
            prop_assert!(path.starts_with(home()));
            prop_assert_eq!(tilde(&path), written);
            // Both separators are accepted after the `~`.
            prop_assert_eq!(expand(&format!("~/{}", parts.join("/"))), home().join(parts.join("/")));
        }

        /// Anything not starting with `~/` is taken as written.
        #[test]
        fn other_paths_are_unchanged(raw in any::<String>()) {
            prop_assume!(raw != "~" && !raw.starts_with("~/") && !raw.starts_with("~\\"));
            prop_assert_eq!(expand(&raw), PathBuf::from(&raw));
        }
    }

    #[test]
    fn the_home_directory_itself() {
        assert_eq!(expand("~"), home());
        assert_eq!(tilde(&home()), "~");
        // `~user` is not this user's home.
        assert_eq!(expand("~root/x"), PathBuf::from("~root/x"));
    }
}
