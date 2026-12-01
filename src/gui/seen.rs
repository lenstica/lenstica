//! Which findings the user has opened, so the menu bar icon turns orange, and
//! the menu lists them under New, until each new alert is opened: from the
//! menu (clicking it) or in the window. Opening the menu or the window
//! isn't opening a finding. A finding that goes away and comes back is new
//! again.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use crate::config::Config;
use crate::files;
use crate::lenses::{self, store::RunResult};
use crate::paths;

/// Lens id -> the keys of its alerts the user has opened.
pub type Seen = BTreeMap<String, BTreeSet<String>>;

fn path() -> PathBuf {
    paths::state_dir().join("seen.json")
}

/// The current alerts of enabled lenses, by lens.
fn alerts(cfg: &Config, results: &BTreeMap<String, RunResult>) -> Seen {
    lenses::live_results(cfg, results)
        .map(|r| {
            let keys = r
                .findings
                .iter()
                .filter(|f| lenses::is_alert(cfg, f))
                .map(|f| f.key.clone())
                .collect();
            (r.id.clone(), keys)
        })
        .collect()
}

fn save(seen: &Seen) {
    if let Err(e) = files::save_json(&path(), seen) {
        eprintln!("lenstica: cannot record what was seen: {e:#}");
    }
}

/// On the first start with this feature (no record yet), record every
/// current alert as seen, so an update doesn't turn the icon orange for old
/// findings. Waits for the first results.
pub fn start(cfg: &Config, results: &BTreeMap<String, RunResult>) {
    if !results.is_empty() && !path().exists() {
        save(&alerts(cfg, results));
    }
}

/// What was recorded; with no record yet, every current alert (see
/// [`start`]). A record that can't be read counts as nothing opened: an
/// alert shown twice is better than one never shown.
fn recorded(cfg: &Config, results: &BTreeMap<String, RunResult>) -> Seen {
    match files::read_state::<Seen>(&path()) {
        Ok(Some(seen)) => seen,
        Ok(None) => alerts(cfg, results),
        Err(e) => {
            eprintln!("lenstica: {e:#}; every alert is new again");
            Seen::new()
        }
    }
}

/// The user opened one finding: it's seen from now on, until it goes away.
pub fn open(cfg: &Config, results: &BTreeMap<String, RunResult>, lens: &str, key: &str) {
    let current = alerts(cfg, results);
    let opened = files::with_state_lock(|| {
        save(&with_opened(recorded(cfg, results), &current, lens, key));
        Ok(())
    });
    if let Err(e) = opened {
        eprintln!("lenstica: cannot record what was seen: {e:#}");
    }
}

/// The current alerts the user hasn't opened, by lens.
pub fn unseen(cfg: &Config, results: &BTreeMap<String, RunResult>) -> Seen {
    new_alerts(&alerts(cfg, results), &recorded(cfg, results))
}

/// `seen` with (`lens`, `key`) added when it's a current alert, and without
/// what has gone from a lens's current alerts (so it is new if it comes back).
/// A lens with no results now keeps what was seen of it.
fn with_opened(mut seen: Seen, current: &Seen, lens: &str, key: &str) -> Seen {
    for (id, keys) in current {
        if let Some(known) = seen.get_mut(id) {
            known.retain(|k| keys.contains(k));
        }
    }
    if current.get(lens).is_some_and(|keys| keys.contains(key)) {
        seen.entry(lens.to_string())
            .or_default()
            .insert(key.to_string());
    }
    seen.retain(|_, keys| !keys.is_empty());
    seen
}

fn new_alerts(current: &Seen, seen: &Seen) -> Seen {
    current
        .iter()
        .map(|(lens, keys)| {
            let new: BTreeSet<String> = match seen.get(lens) {
                Some(known) => keys.difference(known).cloned().collect(),
                None => keys.clone(),
            };
            (lens.clone(), new)
        })
        .filter(|(_, keys)| !keys.is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(pairs: &[(&str, &[&str])]) -> Seen {
        pairs
            .iter()
            .map(|(lens, keys)| {
                (
                    lens.to_string(),
                    keys.iter().map(|k| k.to_string()).collect(),
                )
            })
            .collect()
    }

    fn count(seen: &Seen) -> usize {
        seen.values().map(BTreeSet::len).sum()
    }

    #[test]
    fn only_alerts_not_opened_are_new() {
        let seen = set(&[("secrets", &["a", "b"])]);
        assert_eq!(
            count(&new_alerts(&set(&[("secrets", &["a", "b"])]), &seen)),
            0
        );
        assert_eq!(
            count(&new_alerts(&set(&[("secrets", &["a"])]), &seen)),
            0,
            "a resolved finding is not new"
        );
        assert_eq!(
            new_alerts(&set(&[("secrets", &["a", "c"])]), &seen),
            set(&[("secrets", &["c"])])
        );
        assert_eq!(
            count(&new_alerts(&set(&[("package-age", &["x", "y"])]), &seen)),
            2,
            "a lens never seen"
        );
    }

    #[test]
    fn opening_one_finding_sees_only_that_one() {
        let current = set(&[("secrets", &["a", "b"]), ("ports", &["p"])]);
        let seen = with_opened(Seen::new(), &current, "secrets", "a");
        assert_eq!(
            new_alerts(&current, &seen),
            set(&[("secrets", &["b"]), ("ports", &["p"])])
        );
        // Not a current alert: nothing to see.
        assert_eq!(
            with_opened(Seen::new(), &current, "secrets", "gone"),
            Seen::new()
        );
    }

    #[test]
    fn a_finding_that_comes_back_is_new_again() {
        let seen = set(&[("secrets", &["a", "b"])]);
        // "a" went away; opening "b" forgets "a".
        let now = set(&[("secrets", &["b"])]);
        let seen = with_opened(seen, &now, "secrets", "b");
        let back = set(&[("secrets", &["a", "b"])]);
        assert_eq!(new_alerts(&back, &seen), set(&[("secrets", &["a"])]));
    }

    #[test]
    fn a_lens_without_results_keeps_what_was_seen() {
        let seen = set(&[("secrets", &["a"]), ("ports", &["p"])]);
        let seen = with_opened(seen, &set(&[("ports", &["p", "q"])]), "ports", "q");
        assert_eq!(seen, set(&[("secrets", &["a"]), ("ports", &["p", "q"])]));
    }

    proptest::proptest! {
        /// Opening every new alert, one at a time, leaves none new, each step one fewer.
        #[test]
        fn opening_each_new_alert_clears_them(
            current in proptest::collection::btree_map("[a-c]", proptest::collection::btree_set("[a-e]", 1..5), 0..4),
            seen in proptest::collection::btree_map("[a-d]", proptest::collection::btree_set("[a-f]", 0..5), 0..4),
        ) {
            let mut seen = seen;
            let new = new_alerts(&current, &seen);
            let mut left = count(&new);
            for (lens, keys) in &new {
                for key in keys {
                    seen = with_opened(seen, &current, lens, key);
                    let now = count(&new_alerts(&current, &seen));
                    proptest::prop_assert_eq!(now, left - 1);
                    left = now;
                    // Opening it again changes nothing.
                    proptest::prop_assert_eq!(with_opened(seen.clone(), &current, lens, key), seen.clone());
                }
            }
            proptest::prop_assert_eq!(left, 0);
        }
    }
}
