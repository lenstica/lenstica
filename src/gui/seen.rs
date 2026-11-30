//! Which findings the user has seen, so the menu bar icon turns orange only for
//! something new. Opening the menu or the window marks every current alert
//! seen; a finding that goes away and comes back counts as new again.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use crate::config::Config;
use crate::files;
use crate::lenses::{self, store::RunResult};
use crate::paths;

/// Lens id -> the keys of its alerts the user has seen.
type Seen = BTreeMap<String, BTreeSet<String>>;

fn path() -> PathBuf {
    paths::state_dir().join("seen.json")
}

/// The current alerts of enabled lenses, by lens.
fn alerts(cfg: &Config, results: &BTreeMap<String, RunResult>) -> Seen {
    let enabled = lenses::enabled_ids(cfg);
    results
        .iter()
        .filter(|(id, _)| enabled.contains(*id))
        .map(|(id, r)| {
            let keys = r
                .findings
                .iter()
                .filter(|f| lenses::is_alert(cfg, f))
                .map(|f| f.key.clone())
                .collect();
            (id.clone(), keys)
        })
        .collect()
}

fn save(seen: &Seen) {
    let written = serde_json::to_string(seen)
        .map_err(anyhow::Error::from)
        .and_then(|json| files::write_state(&path(), &json));
    if let Err(e) = written {
        eprintln!("lenstica: cannot record what was seen: {e:#}");
    }
}

/// Mark every current alert seen.
pub fn mark(cfg: &Config, results: &BTreeMap<String, RunResult>) {
    if !results.is_empty() {
        save(&alerts(cfg, results));
    }
}

/// How many current alerts the user has not seen. Before anything was ever
/// recorded (the first start with this feature), everything current counts
/// as seen, so an update does not turn the icon orange for old findings.
pub fn unseen(cfg: &Config, results: &BTreeMap<String, RunResult>) -> usize {
    let current = alerts(cfg, results);
    let Some(seen) = files::read_json::<Seen>(&path()) else {
        mark(cfg, results);
        return 0;
    };
    count_unseen(&current, &seen)
}

fn count_unseen(current: &Seen, seen: &Seen) -> usize {
    current
        .iter()
        .map(|(lens, keys)| match seen.get(lens) {
            Some(known) => keys.difference(known).count(),
            None => keys.len(),
        })
        .sum()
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

    #[test]
    fn counts_only_alerts_not_seen_before() {
        let seen = set(&[("secrets", &["a", "b"])]);
        assert_eq!(count_unseen(&set(&[("secrets", &["a", "b"])]), &seen), 0);
        assert_eq!(
            count_unseen(&set(&[("secrets", &["a"])]), &seen),
            0,
            "a resolved finding is not new"
        );
        assert_eq!(count_unseen(&set(&[("secrets", &["a", "c"])]), &seen), 1);
        assert_eq!(
            count_unseen(&set(&[("package-age", &["x", "y"])]), &seen),
            2,
            "a lens never seen"
        );
    }
}
