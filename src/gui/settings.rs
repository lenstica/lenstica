//! The settings the app works with: the file as last read, read again when it
//! changes on disk or the app edits it. While the file is broken, the last
//! good settings stay in use, and each distinct problem is reported once.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::SystemTime;

use anyhow::{Result, anyhow};

use crate::config::{self, Config};
use crate::i18n::t;

/// The file as last read.
struct Loaded {
    /// The file's modification time and the app's edit count when it was
    /// read; `None` before the first read.
    stamp: Option<(Option<SystemTime>, u64)>,
    /// The last settings that loaded.
    good: Option<Arc<Config>>,
    /// What is wrong with the file as it is now.
    problem: Option<String>,
}

static LOADED: Mutex<Loaded> = Mutex::new(Loaded {
    stamp: None,
    good: None,
    problem: None,
});

fn loaded() -> MutexGuard<'static, Loaded> {
    LOADED.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The settings; while the file is broken, the last that loaded. An error
/// only when none has loaded since the app started.
pub fn get() -> Result<Arc<Config>> {
    read_if_changed();
    let loaded = loaded();
    match (&loaded.good, &loaded.problem) {
        (Some(cfg), _) => Ok(Arc::clone(cfg)),
        (None, Some(problem)) => Err(anyhow!("{problem}")),
        (None, None) => Ok(Arc::default()),
    }
}

/// What is wrong with the settings file, while it is broken.
pub fn problem() -> Option<String> {
    read_if_changed();
    loaded().problem.clone()
}

fn read_if_changed() {
    let modified = std::fs::metadata(config::path())
        .and_then(|m| m.modified())
        .ok();
    let stamp = Some((modified, config::edits()));
    let report = {
        let mut loaded = loaded();
        if loaded.stamp == stamp {
            return;
        }
        loaded.stamp = stamp;
        match Config::load() {
            Ok(cfg) => {
                loaded.good = Some(Arc::new(cfg));
                loaded.problem = None;
                None
            }
            Err(e) => {
                let text = format!("{e:#}");
                let new = loaded.problem.as_ref() != Some(&text);
                loaded.problem = Some(text.clone());
                new.then_some(text)
            }
        }
    };
    // Told outside the lock: notifying reads the settings too.
    if let Some(text) = report {
        super::notify_error(&t!("notify.badSettings", error = text));
    }
}
