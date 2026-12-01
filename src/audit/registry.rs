//! Publish times and status (deprecated / yanked) from the public registries.
//!
//! A version's publish time never changes, so it is fetched once and cached
//! for good. Status can change (a maintainer deprecates an old release), so it
//! is re-checked weekly, and only when a lens asks for it.
//!
//! npm only exposes per-version times in the full package document, so one
//! fetch per package name answers every version of it. PyPI has a small
//! per-version endpoint.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ffi::OsStr;
use std::path::PathBuf;

use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use super::lockfiles::{Ecosystem, Package};
use super::publish_times::PublishTimes;
use crate::config::Audit;
use crate::duration::WEEK;
use crate::files;
use crate::http;
use crate::paths;

/// How old a deprecated/yanked answer may be before it is refreshed.
const STATUS_TTL_SECS: i64 = WEEK;
const BATCH: usize = 64;

#[derive(Default, Serialize, Deserialize)]
pub struct Cache {
    /// Keyed `npm:react@19.0.0`. Tracked per version: one npm document
    /// answers every version of a name, but only the versions wanted at the
    /// time are kept.
    #[serde(flatten)]
    times: PublishTimes,
    /// `npm:inflight@1.0.6` -> "" (fine), "deprecated: <message>" or "yanked: <reason>".
    #[serde(default)]
    status: BTreeMap<String, String>,
    /// Same keys -> unix time the status was read.
    #[serde(default)]
    status_checked: BTreeMap<String, i64>,
}

/// What a registry says about one version.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status<'a> {
    Fine,
    /// npm: the maintainers' deprecation message.
    Deprecated(&'a str),
    /// PyPI or crates.io: the reason given.
    Yanked(&'a str),
}

impl<'a> Status<'a> {
    /// The cache keeps `""`, `"deprecated: <message>"` or `"yanked: <reason>"`.
    fn parse(stored: &'a str) -> Self {
        match stored.split_once(": ") {
            Some(("deprecated", msg)) => Self::Deprecated(msg),
            Some(("yanked", msg)) => Self::Yanked(msg),
            _ => Self::Fine,
        }
    }
}

/// What [`Cache::fill`] asks the registries for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Want {
    /// Publish times only.
    Dates,
    /// Publish times, and deprecated/yanked status older than a week.
    DatesAndStatus,
}

impl Cache {
    fn path() -> PathBuf {
        paths::state_dir().join("publish-times.json")
    }

    pub fn load() -> Self {
        files::read_state_or_default(&Self::path())
    }

    /// Merge into what is on disk first: several lenses, the menu bar app
    /// and a CLI run may fill the cache at once, and none may drop another's work.
    pub fn save(&self) -> Result<()> {
        files::with_state_lock(|| self.merge_into_disk())
    }

    fn merge_into_disk(&self) -> Result<()> {
        let mut merged = Self::load();
        merged.times.merge(&self.times);
        merged
            .status
            .extend(self.status.iter().map(|(k, v)| (k.clone(), v.clone())));
        for (k, v) in &self.status_checked {
            let entry = merged.status_checked.entry(k.clone()).or_insert(*v);
            *entry = (*entry).max(*v);
        }
        files::write_state(&Self::path(), &serde_json::to_string(&merged)?)
            .context("cannot save the publish-time cache")
    }

    pub fn lookup(&self, pkg: &Package) -> Option<DateTime<Utc>> {
        self.times.get(&pkg.to_string())
    }

    /// `None` when never checked.
    pub fn status(&self, pkg: &Package) -> Option<Status<'_>> {
        self.status.get(&pkg.to_string()).map(|s| Status::parse(s))
    }

    fn needs_fetch(&self, pkg: &Package, now: i64, want: Want) -> bool {
        let key = pkg.to_string();
        // A name or version the registry did not know waits a day either way.
        let backing_off = !self.times.retry_due(&key, now);
        let undated = self.lookup(pkg).is_none() && !backing_off;
        let stale_status = want == Want::DatesAndStatus
            && !backing_off
            && self
                .status_checked
                .get(&key)
                .is_none_or(|t| now - t >= STATUS_TTL_SECS);
        undated || stale_status
    }

    /// Fetch what the cache cannot answer.
    pub fn fill(
        &mut self,
        wanted: &BTreeSet<Package>,
        cfg: &Audit,
        search: &OsStr,
        now: DateTime<Utc>,
        want: Want,
    ) -> Result<()> {
        let now_ts = now.timestamp();
        // npm and crates.io answer every version of a name in one document.
        let mut by_name: BTreeMap<(Ecosystem, String), Vec<Package>> = BTreeMap::new();
        let mut jobs: Vec<Job> = Vec::new();
        for pkg in wanted.iter().filter(|p| self.needs_fetch(p, now_ts, want)) {
            match pkg.ecosystem {
                Ecosystem::Npm | Ecosystem::Crates => by_name
                    .entry((pkg.ecosystem, pkg.name.clone()))
                    .or_default()
                    .push(pkg.clone()),
                Ecosystem::Pypi => jobs.push(Job {
                    url: format!(
                        "{}/pypi/{}/{}/json",
                        cfg.pypi_url.trim_end_matches('/'),
                        http::segment(&pkg.name),
                        http::segment(&pkg.version)
                    ),
                    pkgs: vec![pkg.clone()],
                }),
                // A registry Lenstica does not read: nothing to ask.
                _ => {}
            }
        }
        // Every wanted version of a name rides on the one document fetched for it.
        for ((eco, name), pkgs) in &mut by_name {
            pkgs.extend(
                wanted
                    .iter()
                    .filter(|p| p.ecosystem == *eco && &p.name == name)
                    .cloned(),
            );
            pkgs.sort();
            pkgs.dedup();
        }
        // Names come from lockfiles anyone can write: each goes into the URL
        // encoded, and a crate name that isn't one is left out.
        jobs.extend(by_name.into_iter().filter_map(|((eco, name), pkgs)| {
            let url = match eco {
                Ecosystem::Crates => format!(
                    "{}/{}",
                    cfg.crates_index.trim_end_matches('/'),
                    crate_index_path(&name)?
                ),
                // A scoped name's one slash is part of the name: `@scope%2Fname`.
                _ => format!(
                    "{}/{}",
                    cfg.npm_registry.trim_end_matches('/'),
                    http::segment(&name)
                ),
            };
            Some(Job { url, pkgs })
        }));
        if jobs.is_empty() {
            return Ok(());
        }
        for chunk in jobs.chunks(BATCH) {
            let urls: Vec<String> = chunk.iter().map(|j| j.url.clone()).collect();
            let bodies = http::get_many(&urls, &[], &paths::state_dir(), search)?;
            for (job, body) in chunk.iter().zip(bodies) {
                if let Some(body) = body {
                    self.absorb(job, &body, now_ts);
                }
                for p in &job.pkgs {
                    if self.lookup(p).is_none() {
                        self.times.record(p.to_string(), None, now_ts);
                    }
                }
            }
            self.save()?;
        }
        Ok(())
    }

    /// Record what one response says; an unusable response records nothing.
    fn absorb(&mut self, job: &Job, body: &str, now: i64) {
        match job.pkgs[0].ecosystem {
            Ecosystem::Crates => {
                // One JSON object per line, one line per published version.
                let mut versions: HashMap<String, IndexLine> = HashMap::new();
                for line in body.lines() {
                    if let Ok(entry) = serde_json::from_str::<IndexLine>(line) {
                        versions.insert(entry.vers.clone(), entry);
                    }
                }
                for p in &job.pkgs {
                    let Some(entry) = versions.get(&p.version) else {
                        continue;
                    };
                    let key = p.to_string();
                    if let Some(t) = entry.pubtime.as_deref().and_then(rfc3339) {
                        self.times.insert(key.clone(), t);
                    }
                    let status = if entry.yanked {
                        "yanked: yanked on crates.io".to_string()
                    } else {
                        String::new()
                    };
                    self.status.insert(key.clone(), status);
                    self.status_checked.insert(key, now);
                }
            }
            Ecosystem::Npm => {
                let Ok(doc) = serde_json::from_str::<Packument>(body) else {
                    return;
                };
                for p in &job.pkgs {
                    let key = p.to_string();
                    if let Some(t) = doc.time.get(&p.version).and_then(|t| rfc3339(t)) {
                        self.times.insert(key.clone(), t);
                    }
                    if let Some(v) = doc.versions.get(&p.version) {
                        let status = match &v.deprecated {
                            Some(serde_json::Value::String(msg)) if !msg.trim().is_empty() => {
                                format!("deprecated: {}", msg.trim())
                            }
                            _ => String::new(),
                        };
                        self.status.insert(key.clone(), status);
                        self.status_checked.insert(key, now);
                    }
                }
            }
            Ecosystem::Pypi => {
                let Ok(doc) = serde_json::from_str::<PypiRelease>(body) else {
                    return;
                };
                let key = job.pkgs[0].to_string();
                let earliest = doc
                    .urls
                    .iter()
                    .filter_map(|u| rfc3339(&u.upload_time_iso_8601))
                    .min();
                if let Some(t) = earliest {
                    self.times.insert(key.clone(), t);
                }
                let status = if doc.info.yanked {
                    let reason = doc.info.yanked_reason.unwrap_or_default();
                    format!(
                        "yanked: {}",
                        if reason.trim().is_empty() {
                            "no reason given"
                        } else {
                            reason.trim()
                        }
                    )
                } else {
                    String::new()
                };
                self.status.insert(key.clone(), status);
                self.status_checked.insert(key, now);
            }
            _ => {}
        }
    }
}

fn rfc3339(raw: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(raw)
        .ok()
        .map(|t| t.with_timezone(&Utc))
}

struct Job {
    url: String,
    pkgs: Vec<Package>,
}

/// Where the sparse index keeps a crate: `se/rd/serde`, `3/s/syn`, `2/cc`, `1/a`.
/// None for a name no crate can have (crates.io's rules: ASCII letters, digits,
/// `-` and `_`, at most 64), which a hand-made lockfile could hold.
fn crate_index_path(name: &str) -> Option<String> {
    let valid = !name.is_empty()
        && name.len() <= 64
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    if !valid {
        return None;
    }
    let n = name.to_ascii_lowercase();
    Some(match n.len() {
        1 => format!("1/{n}"),
        2 => format!("2/{n}"),
        3 => format!("3/{}/{n}", &n[..1]),
        _ => format!("{}/{}/{n}", &n[..2], &n[2..4]),
    })
}

/// One version in a crates.io sparse-index file.
#[derive(Deserialize)]
struct IndexLine {
    vers: String,
    #[serde(default)]
    yanked: bool,
    /// Publish time; recorded for versions published since the index began carrying it.
    #[serde(default)]
    pubtime: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::{Cache, Ecosystem, Package, Status, crate_index_path};

    /// The cache's file from before PublishTimes reads whole.
    #[test]
    fn an_earlier_cache_file_loads() {
        let old = r#"{"published":{"npm:inflight@1.0.6":"2016-10-07T20:57:00.000Z"},
            "fetched":{"npm:private@1.0.0":1790000000},
            "status":{"npm:inflight@1.0.6":"deprecated: leaks memory"},
            "status_checked":{"npm:inflight@1.0.6":1790000000}}"#;
        let cache: Cache = serde_json::from_str(old).unwrap();
        let inflight = Package {
            ecosystem: Ecosystem::Npm,
            name: "inflight".into(),
            version: "1.0.6".into(),
        };
        assert!(cache.lookup(&inflight).is_some());
        assert_eq!(
            cache.status(&inflight),
            Some(Status::Deprecated("leaks memory"))
        );
        assert!(!cache.times.retry_due("npm:private@1.0.0", 1_790_000_001));
    }

    #[test]
    fn sparse_index_paths() {
        assert_eq!(crate_index_path("a").as_deref(), Some("1/a"));
        assert_eq!(crate_index_path("cc").as_deref(), Some("2/cc"));
        assert_eq!(crate_index_path("syn").as_deref(), Some("3/s/syn"));
        assert_eq!(crate_index_path("Serde").as_deref(), Some("se/rd/serde"));
        assert_eq!(
            crate_index_path("tokio-util").as_deref(),
            Some("to/ki/tokio-util")
        );
        // From a hand-made lockfile: not a crate name, so no URL (and no panic
        // slicing inside a multi-byte character).
        for bad in ["éa", "a\nb", "../x", "", &"x".repeat(65)] {
            assert_eq!(crate_index_path(bad), None, "{bad:?}");
        }
    }
}

#[derive(Deserialize)]
struct Packument {
    #[serde(default)]
    time: HashMap<String, String>,
    #[serde(default)]
    versions: HashMap<String, VersionDoc>,
}

#[derive(Deserialize)]
struct VersionDoc {
    /// A message string when deprecated (npm has also stored `false`).
    #[serde(default)]
    deprecated: Option<serde_json::Value>,
}

#[derive(Deserialize)]
struct PypiRelease {
    #[serde(default)]
    urls: Vec<PypiFile>,
    #[serde(default)]
    info: PypiInfo,
}

#[derive(Deserialize, Default)]
struct PypiInfo {
    #[serde(default)]
    yanked: bool,
    #[serde(default)]
    yanked_reason: Option<String>,
}

#[derive(Deserialize)]
struct PypiFile {
    upload_time_iso_8601: String,
}
