//! The first launch: what to ask before Lenstica sets anything.
//!
//! Writing a new settings file leaves a note that nobody has been asked yet.
//! Until the window's first screen is answered the app checks nothing, and no
//! tool's settings are touched: `monitor.auto_apply` is off in a new file.

use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result};

use crate::{files, paths};

fn note() -> PathBuf {
    paths::state_dir().join("not-asked-yet")
}

/// A settings file was just made, so there is someone to ask.
pub fn begin() -> Result<()> {
    files::write_state(&note(), "").context("cannot note the first launch")
}

/// Folder names people keep code in, searched when they exist.
const USUAL: [&str; 8] = [
    "Developer",
    "Projects",
    "src",
    "code",
    "dev",
    "repos",
    "source",
    "workspace",
];

/// Folders not looked into for repositories: macOS asks before an app reads
/// some of them, and the rest hold no one's code.
const NOT_LOOKED_INTO: [&str; 12] = [
    "AppData",
    "Applications",
    "Desktop",
    "Documents",
    "Downloads",
    "Library",
    "Movies",
    "Music",
    "Pictures",
    "Public",
    "Templates",
    "Videos",
];

/// Entries of one folder looked at for a repository.
const MAX_ENTRIES: usize = 1000;

/// The folders in `home` that seem to hold code: the usual names, and any
/// that is a repository or has one directly inside.
pub fn code_folders(home: &Path) -> Vec<String> {
    let named = |names: &[&str], name: &str| names.iter().any(|n| n.eq_ignore_ascii_case(name));
    let mut found: Vec<String> = std::fs::read_dir(home)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let path = entry.path();
            let holds_code = if named(&USUAL, &name) {
                path.is_dir()
            } else {
                !name.starts_with('.')
                    && !named(&NOT_LOOKED_INTO, &name)
                    && entry.file_type().is_ok_and(|t| t.is_dir())
                    && holds_a_repository(&path)
            };
            holds_code.then(|| format!("~/{name}"))
        })
        .collect();
    found.sort();
    found
}

fn holds_a_repository(dir: &Path) -> bool {
    let is_one = |dir: &Path| dir.join(".git").symlink_metadata().is_ok();
    is_one(dir)
        || std::fs::read_dir(dir).is_ok_and(|entries| {
            entries
                .flatten()
                .take(MAX_ENTRIES)
                .any(|e| is_one(&e.path()))
        })
}

#[cfg(feature = "tray")]
pub use answers::{Answers, Offer, offer, pending, save};

#[cfg(feature = "tray")]
mod answers {
    use anyhow::{Result, bail};
    use serde::{Deserialize, Serialize};
    use toml_edit::{Array, Value};

    use super::{code_folders, note};
    use crate::config::{self, Config};
    use crate::exec;
    use crate::managers::{self, ManagerId};
    use crate::paths;

    /// The lenses offered on the first screen, off unless ticked: each relies
    /// on a third party, and the screen says what it sends.
    const OFFERED: [&str; 2] = ["vulnerabilities", "aikido-malware"];

    /// Whether the first screen has still to be answered.
    pub fn pending() -> bool {
        note().exists()
    }

    /// What the first screen shows.
    #[derive(Serialize)]
    pub struct Offer {
        /// The package managers found here.
        managers: Vec<ManagerId>,
        folders: Vec<String>,
        lenses: [&'static str; 2],
    }

    pub fn offer(cfg: &Config) -> Offer {
        Offer {
            managers: installed(cfg),
            folders: code_folders(&paths::home()),
            lenses: OFFERED,
        }
    }

    fn installed(cfg: &Config) -> Vec<ManagerId> {
        let search = exec::search_path(&cfg.extra_path());
        managers::all()
            .into_iter()
            .filter(|m| {
                let names = m.spec().binaries;
                names.iter().any(|b| exec::find(b, &search).is_some())
            })
            .map(|m| m.spec().id)
            .collect()
    }

    /// What was ticked on the first screen.
    #[derive(Debug, Default, Deserialize)]
    pub struct Answers {
        managers: Vec<ManagerId>,
        folders: Vec<String>,
        lenses: Vec<String>,
    }

    impl Answers {
        /// The settings they stand for, given the package managers shown.
        fn settings(&self, shown: &[ManagerId]) -> Vec<(Vec<&'static str>, Value)> {
            let defaults = Config::default();
            let left_alone = ManagerId::ALL.into_iter().filter(|id| {
                !self.managers.contains(id) && (shown.contains(id) || !defaults.is_enabled(*id))
            });
            let mut settings: Vec<(Vec<&'static str>, Value)> = vec![
                (
                    vec!["managers", "disabled"],
                    left_alone.map(ManagerId::as_str).collect::<Array>().into(),
                ),
                (
                    vec!["monitor", "auto_apply"],
                    (!self.managers.is_empty()).into(),
                ),
                (
                    vec!["scan", "roots"],
                    self.folders
                        .iter()
                        .map(String::as_str)
                        .collect::<Array>()
                        .into(),
                ),
            ];
            for id in OFFERED {
                let on = self.lenses.iter().any(|l| l == id);
                settings.push((vec!["lenses", id, "enabled"], on.into()));
            }
            settings
        }
    }

    /// Save the answers as settings, all or none of them, and ask no more.
    pub fn save(answers: &Answers, cfg: &Config) -> Result<()> {
        for folder in &answers.folders {
            let path = paths::expand(folder);
            if !(path.is_absolute() && path.is_dir()) {
                bail!("{}", crate::i18n::t!("welcome.noFolder", path = folder));
            }
        }
        config::set_values(answers.settings(&installed(cfg)))?;
        std::fs::remove_file(note()).or_else(|e| match e.kind() {
            std::io::ErrorKind::NotFound => Ok(()),
            _ => Err(e.into()),
        })
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn of(answers: &Answers, keys: &[&str]) -> String {
            let shown = [ManagerId::Npm, ManagerId::Yarn, ManagerId::Uv];
            let (_, value) = answers
                .settings(&shown)
                .into_iter()
                .find(|(k, _)| k == keys)
                .unwrap();
            value.to_string()
        }

        #[test]
        fn nothing_ticked_sets_nothing() {
            let none = Answers::default();
            assert_eq!(of(&none, &["monitor", "auto_apply"]), "false");
            assert_eq!(
                of(&none, &["managers", "disabled"]),
                r#"["npm", "yarn", "uv", "pip"]"#
            );
            assert_eq!(of(&none, &["scan", "roots"]), "[]");
            for id in OFFERED {
                assert_eq!(of(&none, &["lenses", id, "enabled"]), "false");
            }
        }

        #[test]
        fn what_is_ticked_is_set_and_the_rest_left_alone() {
            let some = Answers {
                managers: vec![ManagerId::Npm, ManagerId::Uv],
                folders: vec!["~/code".into()],
                lenses: vec!["vulnerabilities".into()],
            };
            assert_eq!(of(&some, &["monitor", "auto_apply"]), "true");
            assert_eq!(of(&some, &["managers", "disabled"]), r#"["yarn", "pip"]"#);
            assert_eq!(of(&some, &["scan", "roots"]), r#"["~/code"]"#);
            assert_eq!(of(&some, &["lenses", "vulnerabilities", "enabled"]), "true");
            assert_eq!(of(&some, &["lenses", "aikido-malware", "enabled"]), "false");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_with_code_are_found_by_name_or_by_what_they_hold() {
        let home = std::env::temp_dir().join(format!("lenstica-folders-{}", std::process::id()));
        for dir in [
            "code",
            "work/app/.git",
            "dotfiles/.git",
            "notes/2026",
            "Documents/app/.git",
            ".cache/app/.git",
        ] {
            std::fs::create_dir_all(home.join(dir)).unwrap();
        }
        assert_eq!(code_folders(&home), ["~/code", "~/dotfiles", "~/work"]);
        std::fs::remove_dir_all(&home).unwrap();
        assert!(code_folders(&home).is_empty());
    }
}
