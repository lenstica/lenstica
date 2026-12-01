//! When things were published, as far as anyone could tell: a time once
//! known never changes, and a lookup that could not date something waits a
//! day before it is tried again (private and unpublished packages would
//! otherwise be asked about on every pass).

use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Deserializer, Serialize};

use crate::duration::DAY;

/// How long a failed lookup waits before it is tried again.
const RETRY_AFTER_SECS: i64 = DAY;

/// Publish times by key (`npm:react@19.0.0`, `brew:git@2.47.0`), and the
/// keys whose last lookup failed.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct PublishTimes {
    /// Written as RFC 3339. A time that does not read back is dropped, so
    /// it is looked up again rather than losing the whole file.
    #[serde(default, deserialize_with = "readable_times")]
    published: BTreeMap<String, DateTime<Utc>>,
    /// Unix time of the last lookup that could not date it. (`fetched` in
    /// the publish-time cache's files from before.)
    #[serde(default, alias = "fetched")]
    failed: BTreeMap<String, i64>,
}

fn readable_times<'de, D: Deserializer<'de>>(
    d: D,
) -> Result<BTreeMap<String, DateTime<Utc>>, D::Error> {
    let raw = BTreeMap::<String, String>::deserialize(d)?;
    Ok(raw
        .into_iter()
        .filter_map(|(k, v)| {
            let t = DateTime::parse_from_rfc3339(v.trim()).ok()?;
            Some((k, t.with_timezone(&Utc)))
        })
        .collect())
}

impl PublishTimes {
    pub fn get(&self, key: &str) -> Option<DateTime<Utc>> {
        self.published.get(key).copied()
    }

    /// Not known, and not failed within the last day.
    pub fn wants(&self, key: &str, now: i64) -> bool {
        !self.published.contains_key(key) && self.retry_due(key, now)
    }

    /// Whether a lookup of `key` may be tried: it has not failed within the last day.
    pub fn retry_due(&self, key: &str, now: i64) -> bool {
        self.failed
            .get(key)
            .is_none_or(|t| now - t >= RETRY_AFTER_SECS)
    }

    pub fn insert(&mut self, key: String, time: DateTime<Utc>) {
        self.failed.remove(&key);
        self.published.insert(key, time);
    }

    /// What one lookup found: a time, or a failure at `now`.
    pub fn record(&mut self, key: String, time: Option<DateTime<Utc>>, now: i64) {
        match time {
            Some(t) => self.insert(key, t),
            None => {
                self.failed.insert(key, now);
            }
        }
    }

    /// Take in what `newer` knows, as when merging into the file on disk.
    pub fn merge(&mut self, newer: &Self) {
        self.published.extend(newer.published.clone());
        self.failed.extend(newer.failed.clone());
        let published = &self.published;
        self.failed.retain(|k, _| !published.contains_key(k));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Both caches wrote RFC 3339 text, the registry's with `fetched` for
    /// its failures: those files still load, and save in the same format.
    #[test]
    fn earlier_files_still_load() {
        let registry = r#"{"published":{"npm:react@19.0.0":"2024-12-05T18:10:16.534Z",
            "pypi:uv@0.9.0":"2025-10-07T12:00:00+00:00","npm:odd@1.0.0":"yesterday"},
            "fetched":{"npm:private@1.0.0":1790000000},"status":{}}"#;
        let t: PublishTimes = serde_json::from_str(registry).unwrap();
        assert_eq!(
            t.get("npm:react@19.0.0").unwrap().to_rfc3339(),
            "2024-12-05T18:10:16.534+00:00"
        );
        assert!(t.get("pypi:uv@0.9.0").is_some());
        // Dropped, so asked for again.
        assert!(t.wants("npm:odd@1.0.0", 0));
        assert!(!t.retry_due("npm:private@1.0.0", 1_790_000_000 + 60));
        assert!(t.retry_due("npm:private@1.0.0", 1_790_000_000 + DAY));

        let software = r#"{"published":{"brew:git@2.47.0":"2024-10-07T23:59:59+00:00"},
            "failed":{"cask:x@1":5},"self_updating":[]}"#;
        let t: PublishTimes = serde_json::from_str(software).unwrap();
        assert!(t.get("brew:git@2.47.0").is_some() && !t.retry_due("cask:x@1", 6));

        let json = serde_json::to_string(&t).unwrap();
        assert_eq!(
            json,
            r#"{"published":{"brew:git@2.47.0":"2024-10-07T23:59:59Z"},"failed":{"cask:x@1":5}}"#
        );
        let back: PublishTimes = serde_json::from_str(&json).unwrap();
        assert_eq!(back.get("brew:git@2.47.0"), t.get("brew:git@2.47.0"));
    }

    #[test]
    fn a_time_clears_the_failure() {
        let mut t = PublishTimes::default();
        t.record("k".into(), None, 100);
        assert!(!t.wants("k", 101));
        let mut newer = PublishTimes::default();
        newer.record("k".into(), Some(DateTime::UNIX_EPOCH), 200);
        t.merge(&newer);
        assert!(t.get("k").is_some() && t.retry_due("k", 101));
    }
}
