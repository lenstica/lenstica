//! When each installed version was published: from the package registries'
//! cache, or looked up once and kept for good.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result};
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{Item, Origin};
use crate::audit::lockfiles::Package;
use crate::audit::publish_times::PublishTimes;
use crate::audit::registry::{Cache as RegistryCache, Want};
use crate::config::Config;
use crate::files;
use crate::http;
use crate::managers::Ctx;

const GHCR_ACCEPT: &str = "Accept: application/vnd.oci.image.index.v1+json";
/// ghcr.io's anonymous token for public images, as `brew` itself sends it.
const GHCR_AUTH: &str = "Authorization: Bearer QQ==";
const BOTTLE_HEADERS: &[&str] = &["--header", GHCR_ACCEPT, "--header", GHCR_AUTH];
const NODE_INDEX: &str = "https://nodejs.org/dist/index.json";

/// Publish times of things the package registries do not cover.
#[derive(Default, Serialize, Deserialize)]
pub struct Cache {
    #[serde(flatten)]
    times: PublishTimes,
    /// Casks whose app updates itself, so the installed cask version is not
    /// what runs: their age cannot be judged from Homebrew.
    #[serde(default)]
    pub self_updating: BTreeSet<String>,
}

impl Cache {
    fn path(dir: &Path) -> PathBuf {
        dir.join("publish-times.json")
    }

    pub fn load(dir: &Path) -> Self {
        files::read_state_or_default(&Self::path(dir))
    }

    fn save(&self, dir: &Path) -> Result<()> {
        files::write_state(&Self::path(dir), &serde_json::to_string(self)?)
            .context("cannot save the software publish-time cache")
    }

    fn get(&self, key: &str) -> Option<DateTime<Utc>> {
        self.times.get(key)
    }

    fn wants(&self, key: &str, now: i64) -> bool {
        self.times.wants(key, now)
            && !key
                .strip_prefix("cask:")
                .and_then(|k| k.rsplit_once('@'))
                .is_some_and(|(token, _)| self.self_updating.contains(token))
    }
}

pub fn parse_time(raw: &str) -> Option<DateTime<Utc>> {
    if let Ok(t) = DateTime::parse_from_rfc3339(raw.trim()) {
        return Some(t.with_timezone(&Utc));
    }
    if let Ok(t) = DateTime::parse_from_rfc2822(raw.trim()) {
        return Some(t.with_timezone(&Utc));
    }
    end_of_day(raw)
}

/// `2026-02-12` -> the last moment of that day, UTC.
pub fn end_of_day(raw: &str) -> Option<DateTime<Utc>> {
    let day = NaiveDate::parse_from_str(raw.trim().trim_matches('"'), "%Y-%m-%d").ok()?;
    Some(day.and_hms_opt(23, 59, 59)?.and_utc())
}

/// When `item` was published, as far as the caches know.
pub fn published(item: &Item, cache: &Cache, registry: &RegistryCache) -> Option<DateTime<Utc>> {
    match &item.origin {
        Origin::Toolchain(released) => Some(*released),
        Origin::Published(p) => registry.lookup(p),
        _ => cache.get(&item.cache_key()),
    }
}

/// Fetch every publish time the caches cannot answer; returns problems.
pub fn fill(
    cfg: &Config,
    ctx: &Ctx,
    items: &[Item],
    cache: &mut Cache,
    registry: &mut RegistryCache,
    dir: &Path,
) -> Vec<String> {
    let mut problems = Vec::new();
    // npm and PyPI: through the package audit's cache.
    let packages: BTreeSet<Package> = items
        .iter()
        .filter_map(|i| match &i.origin {
            Origin::Published(p) => Some(p.clone()),
            _ => None,
        })
        .collect();
    if !packages.is_empty()
        && let Err(e) = registry.fill(&packages, &cfg.audit, &ctx.search, ctx.now, Want::Dates)
    {
        problems.push(format!("package registries: {e:#}"));
    }
    let mut dater = Dater {
        ctx,
        dir,
        cache,
        problems,
    };
    dater.bottles(items);
    dater.cargo(items);
    dater.node(items);
    dater.casks(items);
    let Dater {
        cache,
        mut problems,
        ..
    } = dater;
    if let Err(e) = cache.save(dir) {
        problems.push(format!("{e:#}"));
    }
    problems
}

/// Looks up the publish times the cache cannot answer, a kind at a time,
/// noting what could not be reached.
struct Dater<'a> {
    ctx: &'a Ctx,
    /// Where scratch files go.
    dir: &'a Path,
    cache: &'a mut Cache,
    problems: Vec<String>,
}

impl Dater<'_> {
    fn now(&self) -> i64 {
        self.ctx.now.timestamp()
    }

    /// The items `of` picks that are still to be dated.
    fn pending<'i>(&self, items: &'i [Item], of: impl Fn(&Origin) -> bool) -> Vec<&'i Item> {
        let now = self.now();
        items
            .iter()
            .filter(|i| of(&i.origin) && self.cache.wants(&i.cache_key(), now))
            .collect()
    }

    /// GET each URL; the body of each response, `None` where it failed.
    fn fetch(&self, urls: &[String], extra: &[&str]) -> Result<Vec<Option<String>>> {
        Ok(http::get_many(urls, extra, self.dir, &self.ctx.search)?.collect())
    }

    /// Date each item with one request, all in one batch: `read` turns a
    /// response into a publish time.
    fn date_each(
        &mut self,
        requests: &[(&Item, String)],
        extra: &[&str],
        read: impl Fn(&str) -> Option<DateTime<Utc>>,
    ) {
        let urls: Vec<String> = requests.iter().map(|(_, url)| url.clone()).collect();
        match self.fetch(&urls, extra) {
            Ok(bodies) => {
                let now = self.now();
                for ((item, _), body) in requests.iter().zip(bodies) {
                    let time = body.as_deref().and_then(&read);
                    self.cache.times.record(item.cache_key(), time, now);
                }
            }
            Err(e) => self.problems.push(format!("{e:#}")),
        }
    }

    /// Homebrew formulae: when their bottle was published.
    fn bottles(&mut self, items: &[Item]) {
        let now = self.now();
        let bottles: Vec<(&Item, &str, &str)> = items
            .iter()
            .filter_map(|i| match &i.origin {
                Origin::Formula { repo, tag } if self.cache.wants(&i.cache_key(), now) => {
                    Some((i, repo.as_str(), tag.as_str()))
                }
                _ => None,
            })
            .collect();
        let manifests: Vec<(&Item, String)> = bottles
            .iter()
            .map(|&(item, repo, tag)| (item, manifest_url(repo, tag)))
            .collect();
        self.date_each(&manifests, BOTTLE_HEADERS, bottle_created);

        // A rebuilt bottle replaces the version's tag with `<tag>-<n>`: find it
        // for the bottles the first pass could not date.
        let rebuilt: Vec<(&Item, &str, &str)> = bottles
            .into_iter()
            .filter(|(item, ..)| self.cache.get(&item.cache_key()).is_none())
            .collect();
        let lists: Vec<String> = rebuilt
            .iter()
            .map(|(_, repo, _)| format!("https://ghcr.io/v2/homebrew/core/{repo}/tags/list"))
            .collect();
        let Ok(bodies) = self.fetch(&lists, &["--header", GHCR_AUTH]) else {
            return;
        };
        let found: Vec<(&Item, String)> = rebuilt
            .iter()
            .zip(bodies)
            .filter_map(|(&(item, repo, tag), body)| {
                let tags = body
                    .and_then(|b| serde_json::from_str::<TagList>(&b).ok())
                    .map(|list| list.tags)
                    .unwrap_or_default();
                Some((item, manifest_url(repo, first_rebuild(&tags, tag)?)))
            })
            .collect();
        self.date_each(&found, BOTTLE_HEADERS, bottle_created);
    }

    /// A cargo that rustup does not manage: the Rust release it came with.
    fn cargo(&mut self, items: &[Item]) {
        let requests: Vec<(&Item, String)> = self
            .pending(items, |o| *o == Origin::Cargo)
            .into_iter()
            .map(|i| {
                let manifest = format!(
                    "https://static.rust-lang.org/dist/channel-rust-{}.toml",
                    i.version
                );
                (i, manifest)
            })
            .collect();
        self.date_each(&requests, &["--range", "0-511"], |body| {
            end_of_day(&files::ini_get(body, None, "date")?)
        });
    }

    /// Node.js: one index answers every version.
    fn node(&mut self, items: &[Item]) {
        let node = self.pending(items, |o| *o == Origin::Node);
        if node.is_empty() {
            return;
        }
        match self.fetch(&[NODE_INDEX.to_string()], &[]) {
            Ok(bodies) => {
                let releases: Vec<NodeRelease> = bodies
                    .into_iter()
                    .flatten()
                    .next()
                    .and_then(|b| serde_json::from_str(&b).ok())
                    .unwrap_or_default();
                let now = self.now();
                for item in node {
                    let tag = format!("v{}", item.version);
                    let date = releases
                        .iter()
                        .find(|r| r.version == tag)
                        .and_then(|r| end_of_day(&r.date));
                    self.cache.times.record(item.cache_key(), date, now);
                }
            }
            Err(e) => self.problems.push(format!("nodejs.org: {e:#}")),
        }
    }

    /// Casks: the installed version's download URL, then its Last-Modified.
    fn casks(&mut self, items: &[Item]) {
        let casks = self.pending(items, |o| *o == Origin::Cask);
        let api: Vec<String> = casks
            .iter()
            .map(|i| format!("https://formulae.brew.sh/api/cask/{}.json", i.name))
            .collect();
        let docs = match self.fetch(&api, &[]) {
            Ok(docs) => docs,
            Err(e) => {
                self.problems.push(format!("formulae.brew.sh: {e:#}"));
                return;
            }
        };
        let now = self.now();
        let mut downloads: Vec<(&Item, String)> = Vec::new();
        for (item, doc) in casks.into_iter().zip(docs) {
            let doc: Option<Value> = doc.and_then(|b| serde_json::from_str(&b).ok());
            let updates_itself = doc
                .as_ref()
                .and_then(|d| d.get("auto_updates"))
                .and_then(Value::as_bool)
                == Some(true);
            if updates_itself {
                self.cache.self_updating.insert(item.name.clone());
            } else if doc.is_some() {
                self.cache.self_updating.remove(&item.name);
            }
            match doc.as_ref().and_then(|d| cask_download(d, &item.version)) {
                Some(url) => downloads.push((item, url)),
                None => self.cache.times.record(item.cache_key(), None, now),
            }
        }
        self.date_each(&downloads, &["--head"], last_modified);
    }
}

fn manifest_url(repo: &str, tag: &str) -> String {
    format!("https://ghcr.io/v2/homebrew/core/{repo}/manifests/{tag}")
}

/// A bottle's tags on ghcr.io.
#[derive(Deserialize)]
struct TagList {
    #[serde(default)]
    tags: Vec<String>,
}

/// One release in nodejs.org's index.
#[derive(Default, Deserialize)]
#[serde(default)]
struct NodeRelease {
    /// `v23.1.0`.
    version: String,
    /// `2024-10-29`.
    date: String,
}

fn bottle_created(body: &str) -> Option<DateTime<Utc>> {
    let doc: Value = serde_json::from_str(body).ok()?;
    parse_time(
        doc.pointer("/annotations/org.opencontainers.image.created")?
            .as_str()?,
    )
}

/// The earliest rebuild of `tag` among a bottle's tags: `0.1.3-1` for `0.1.3`.
fn first_rebuild<'a>(tags: &'a [String], tag: &str) -> Option<&'a str> {
    tags.iter()
        .filter_map(|t| {
            let n: u32 = t.strip_prefix(tag)?.strip_prefix('-')?.parse().ok()?;
            Some((n, t.as_str()))
        })
        .min()
        .map(|(_, t)| t)
}

/// The last `Last-Modified` in a header dump: after redirects, the file's own.
fn last_modified(headers: &str) -> Option<DateTime<Utc>> {
    headers
        .lines()
        .rev()
        .find_map(|l| {
            let (k, v) = l.split_once(':')?;
            k.trim()
                .eq_ignore_ascii_case("last-modified")
                .then(|| v.trim().to_string())
        })
        .and_then(|v| parse_time(&v))
}

/// The download URL of `version` of a cask, from its formulae.brew.sh entry.
/// The API describes the newest version only; an older installed one is
/// found by putting its version into that URL. A cask that updates itself,
/// or whose URL does not contain its version, cannot be dated.
fn cask_download(doc: &Value, installed: &str) -> Option<String> {
    if doc.get("auto_updates").and_then(Value::as_bool) == Some(true) {
        return None;
    }
    let url = doc.get("url")?.as_str()?;
    let current = doc.get("version")?.as_str()?;
    if current == installed {
        return Some(url.to_string());
    }
    // `1.2.3,abcd` versions: Homebrew puts the parts into the URL separately.
    let parts: Vec<(&str, &str)> = current.split(',').zip(installed.split(',')).collect();
    if parts.is_empty() || !parts.iter().all(|(c, _)| !c.is_empty() && url.contains(c)) {
        return None;
    }
    let mut out = url.to_string();
    for (c, i) in parts {
        out = out.replace(c, i);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_rust_manifests_and_dates_whole_days_late() {
        let src = "manifest-version = \"2\"\ndate = \"2026-02-12\"\n\n[pkg.cargo]\nversion = \"0.94.0\"\n[pkg.rust]\nversion = \"1.93.1 (01f6ddf75 2026-02-11)\"\n";
        assert_eq!(
            files::ini_get(src, None, "date").as_deref(),
            Some("2026-02-12")
        );
        assert_eq!(
            files::ini_get(src, Some("pkg.rust"), "version").as_deref(),
            Some("1.93.1 (01f6ddf75 2026-02-11)")
        );
        assert_eq!(
            end_of_day("2026-02-12").unwrap().to_rfc3339(),
            "2026-02-12T23:59:59+00:00"
        );
        assert!(parse_time("Tue, 27 Oct 2026 01:19:34 GMT").is_some());
    }

    #[test]
    fn finds_rebuilt_bottles() {
        let tags: Vec<String> = ["0.1.3-2", "0.1.3-1", "0.1.30", "0.1.3_1-1"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(first_rebuild(&tags, "0.1.3"), Some("0.1.3-1"));
        assert_eq!(first_rebuild(&tags, "0.1.3_1"), Some("0.1.3_1-1"));
        assert_eq!(first_rebuild(&tags, "0.2"), None);
    }

    #[test]
    fn finds_an_older_casks_download() {
        let doc: Value = serde_json::from_str(
            r#"{"version":"159.0","url":"https://cdn/firefox/releases/159.0/mac/Firefox%20159.0.dmg"}"#,
        )
        .unwrap();
        assert_eq!(
            cask_download(&doc, "158.0.1").as_deref(),
            Some("https://cdn/firefox/releases/158.0.1/mac/Firefox%20158.0.1.dmg")
        );
        let updates: Value =
            serde_json::from_str(r#"{"version":"1","url":"https://x/1","auto_updates":true}"#)
                .unwrap();
        assert_eq!(cask_download(&updates, "1"), None);
        let opaque: Value =
            serde_json::from_str(r#"{"version":"2.0","url":"https://x/latest.dmg"}"#).unwrap();
        assert_eq!(cask_download(&opaque, "1.0"), None);
    }
}
