//! The app's first screen: what it offers, and its answers as settings.
//!
//! Until it is answered (`monitor.started`) the app checks nothing, looks for
//! no updates and sets nothing. What is offered is only looked up when the
//! screen is shown, never at start-up.

use std::path::Path;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};
use toml_edit::{Array, Value};

use crate::config::{self, Config};
use crate::exec;
use crate::managers::{self, ManagerId};
use crate::paths;

/// The lenses offered, off unless ticked: each relies on a third party, and the
/// screen says what it sends.
const OFFERED: [&str; 2] = ["vulnerabilities", "aikido-malware"];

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
/// How long looking for folders may take: one on a network may not answer.
const PATIENCE: Duration = Duration::from_secs(3);

/// What the first screen shows.
#[derive(Serialize)]
pub struct Offer {
    /// The package managers found here.
    managers: Vec<ManagerId>,
    folders: Vec<String>,
    lenses: [&'static str; 2],
}

pub fn offer(cfg: &Config) -> Offer {
    let search = exec::search_path(&cfg.extra_path());
    let found = |m: &&'static dyn managers::Manager| {
        let names = m.spec().binaries;
        names.iter().any(|b| exec::find(b, &search).is_some())
    };
    let (send, folders) = mpsc::channel();
    thread::spawn(move || send.send(code_folders(&paths::home())));
    Offer {
        managers: managers::all()
            .into_iter()
            .filter(found)
            .map(|m| m.spec().id)
            .collect(),
        folders: folders
            .recv_timeout(PATIENCE)
            .unwrap_or_else(|_| config::usual_folders()),
        lenses: OFFERED,
    }
}

/// The folders in `home` that seem to hold code: those with the usual names,
/// and any that is a repository or has one directly inside. Links are only
/// listed by name, never looked into.
fn code_folders(home: &Path) -> Vec<String> {
    let named = |names: &[&str], name: &str| names.iter().any(|n| n.eq_ignore_ascii_case(name));
    let mut found: Vec<String> = std::fs::read_dir(home)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let path = entry.path();
            let holds_code = if named(&config::USUAL_FOLDERS, &name) {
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
                .any(|e| e.file_type().is_ok_and(|t| t.is_dir()) && is_one(&e.path()))
        })
}

/// What was ticked on the first screen.
#[derive(Debug, Default, Deserialize)]
pub struct Answers {
    /// The package managers shown, and those ticked.
    offered: Vec<ManagerId>,
    managers: Vec<ManagerId>,
    folders: Vec<String>,
    lenses: Vec<String>,
}

impl Answers {
    /// The settings they stand for.
    fn settings(&self) -> Vec<(Vec<&'static str>, Value)> {
        let defaults = Config::default();
        let left_alone = ManagerId::ALL.into_iter().filter(|id| {
            !self.managers.contains(id) && (self.offered.contains(id) || !defaults.is_enabled(*id))
        });
        let folders = self.folders.iter().map(String::as_str);
        let mut settings: Vec<(Vec<&'static str>, Value)> = vec![
            (
                vec!["managers", "disabled"],
                left_alone.map(ManagerId::as_str).collect::<Array>().into(),
            ),
            (
                vec!["monitor", "auto_apply"],
                (!self.managers.is_empty()).into(),
            ),
            (vec!["scan", "roots"], folders.collect::<Array>().into()),
        ];
        for id in OFFERED {
            let on = self.lenses.iter().any(|l| l == id);
            settings.push((vec!["lenses", id, "enabled"], on.into()));
        }
        settings.push((vec!["monitor", "started"], true.into()));
        settings
    }
}

/// Save the answers as settings, all in one edit, which also starts the app.
pub fn save(answers: &Answers) -> Result<()> {
    for folder in &answers.folders {
        let path = paths::expand(folder);
        if !(path.is_absolute() && path.is_dir()) {
            bail!("{}", crate::i18n::t!("welcome.noFolder", path = folder));
        }
    }
    config::set_values(answers.settings())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(answers: &Answers, keys: &[&str]) -> String {
        let (_, value) = answers
            .settings()
            .into_iter()
            .find(|(k, _)| k == keys)
            .unwrap();
        value.to_string()
    }

    const SHOWN: [ManagerId; 3] = [ManagerId::Npm, ManagerId::Yarn, ManagerId::Uv];

    #[test]
    fn nothing_ticked_sets_nothing() {
        let none = Answers {
            offered: SHOWN.into(),
            ..Answers::default()
        };
        assert_eq!(of(&none, &["monitor", "auto_apply"]), "false");
        assert_eq!(
            of(&none, &["managers", "disabled"]),
            r#"["npm", "yarn", "uv", "pip"]"#
        );
        assert_eq!(of(&none, &["scan", "roots"]), "[]");
        for id in OFFERED {
            assert_eq!(of(&none, &["lenses", id, "enabled"]), "false");
        }
        assert_eq!(of(&none, &["monitor", "started"]), "true");
    }

    #[test]
    fn what_is_ticked_is_set_and_the_rest_left_alone() {
        let odd = r#"~/my "code" \ work"#;
        let some = Answers {
            offered: SHOWN.into(),
            managers: vec![ManagerId::Npm, ManagerId::Uv],
            folders: vec!["~/code".into(), odd.into()],
            lenses: vec!["vulnerabilities".into()],
        };
        assert_eq!(of(&some, &["monitor", "auto_apply"]), "true");
        assert_eq!(of(&some, &["managers", "disabled"]), r#"["yarn", "pip"]"#);
        assert_eq!(of(&some, &["lenses", "vulnerabilities", "enabled"]), "true");
        assert_eq!(of(&some, &["lenses", "aikido-malware", "enabled"]), "false");
        // Any name a folder can have reads back as it is.
        let roots = format!("roots = {}", of(&some, &["scan", "roots"]));
        let read: toml::Table = toml::from_str(&roots).unwrap();
        let read: Vec<&str> = read["roots"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(toml::Value::as_str)
            .collect();
        assert_eq!(read, ["~/code", odd]);
    }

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
        // Links are not followed: they may lead to a network drive.
        #[cfg(unix)]
        {
            std::fs::create_dir(home.join("links")).unwrap();
            for (to, link) in [("work", "shared"), ("work/app", "links/app")] {
                std::os::unix::fs::symlink(home.join(to), home.join(link)).unwrap();
            }
        }
        assert_eq!(code_folders(&home), ["~/code", "~/dotfiles", "~/work"]);
        std::fs::remove_dir_all(&home).unwrap();
        assert!(code_folders(&home).is_empty());
    }
}
