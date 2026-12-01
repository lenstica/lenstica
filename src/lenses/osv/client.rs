//! Asking OSV.dev, and what the lens keeps of its answers.

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Context as _, Result};
use lenstica_lens::{Context, Package};
use serde::{Deserialize, Serialize};

use super::advisory::Advisory;
use super::schema::Vuln;
use crate::files;
use crate::http;

const API: &str = "https://api.osv.dev";
const QUERY_BATCH: usize = 1000;
const DETAIL_BATCH: usize = 64;
/// Pages of further advisories fetched for one package, at most.
const MAX_PAGES: usize = 10;
/// Bumped when reading an advisory changes, so cached advisories are re-read.
const CACHE_VERSION: u32 = 2;

#[derive(Default, Serialize, Deserialize)]
pub struct Cache {
    #[serde(default)]
    version: u32,
    /// Keyed `npm:lodash@4.17.15`.
    pub packages: BTreeMap<String, Checked>,
    pub advisories: BTreeMap<String, Advisory>,
}

/// What OSV.dev listed for one package version, and when it was asked.
/// Kept as a pair on disk: smaller, and the files from before still read.
#[derive(Clone, Serialize, Deserialize)]
#[serde(
    from = "(i64, Vec<(String, String)>)",
    into = "(i64, Vec<(String, String)>)"
)]
pub struct Checked {
    /// Unix time.
    pub at: i64,
    pub advisories: Vec<Listed>,
}

/// An advisory as a query lists it: its id, and when it last changed.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Listed {
    pub id: String,
    #[serde(default)]
    pub modified: String,
}

impl From<(i64, Vec<(String, String)>)> for Checked {
    fn from((at, listed): (i64, Vec<(String, String)>)) -> Self {
        let advisories = listed
            .into_iter()
            .map(|(id, modified)| Listed { id, modified })
            .collect();
        Self { at, advisories }
    }
}

impl From<Checked> for (i64, Vec<(String, String)>) {
    fn from(c: Checked) -> Self {
        let listed = c.advisories.into_iter().map(|l| (l.id, l.modified));
        (c.at, listed.collect())
    }
}

impl Cache {
    pub fn load(dir: &Path) -> Self {
        let mut cache: Self = files::read_state_or_default(&dir.join("osv.json"));
        if cache.version != CACHE_VERSION {
            cache.advisories.clear();
            cache.version = CACHE_VERSION;
        }
        cache
    }

    fn save(&self, dir: &Path) -> Result<()> {
        files::write_state(&dir.join("osv.json"), &serde_json::to_string(self)?)
            .context("cannot save the OSV cache")
    }
}

/// One package version to ask about, as `querybatch` takes it.
#[derive(Serialize)]
struct Query<'a> {
    package: QueryPackage<'a>,
    version: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    page_token: Option<&'a str>,
}

#[derive(Serialize)]
struct QueryPackage<'a> {
    name: &'a str,
    ecosystem: &'a str,
}

impl<'a> Query<'a> {
    fn new(p: &'a Package, page_token: Option<&'a str>) -> Self {
        Self {
            package: QueryPackage {
                name: &p.name,
                ecosystem: p.ecosystem.osv_name(),
            },
            version: &p.version,
            page_token,
        }
    }
}

#[derive(Deserialize)]
struct Reply {
    results: Vec<QueryResult>,
}

/// The advisories listed for one query, and the token for its next page.
#[derive(Default, Deserialize)]
#[serde(default)]
struct QueryResult {
    vulns: Vec<Listed>,
    next_page_token: Option<String>,
}

impl QueryResult {
    fn next_page(&self) -> Option<String> {
        self.next_page_token.clone().filter(|t| !t.is_empty())
    }
}

/// One `querybatch` call: a result per query, in order.
fn query_batch(queries: &[Query], cx: &Context) -> Result<Vec<QueryResult>> {
    #[derive(Serialize)]
    struct Batch<'q, 'a> {
        queries: &'q [Query<'a>],
    }
    let body = serde_json::to_string(&Batch { queries })?;
    let response = http::post_json(
        &format!("{API}/v1/querybatch"),
        &body,
        &cx.state_dir,
        cx.search_path,
    )?;
    let reply: Reply = serde_json::from_str(&response).context("unexpected reply from OSV.dev")?;
    Ok(reply.results)
}

/// Ask OSV about every package not checked within `refresh_secs`, following
/// result pages for packages with many advisories.
pub fn refresh_packages(
    cache: &mut Cache,
    packages: &[&Package],
    refresh_secs: i64,
    now: i64,
    cx: &Context,
) -> Result<()> {
    let stale: Vec<&Package> = packages
        .iter()
        .copied()
        .filter(|p| {
            cache
                .packages
                .get(&p.to_string())
                .is_none_or(|c| now - c.at >= refresh_secs)
        })
        .collect();
    for chunk in stale.chunks(QUERY_BATCH) {
        let queries: Vec<Query> = chunk.iter().map(|p| Query::new(p, None)).collect();
        let results = query_batch(&queries, cx)?;
        let mut found: Vec<Vec<Listed>> = Vec::with_capacity(chunk.len());
        let mut pages: Vec<(usize, String)> = Vec::new();
        for (i, result) in results.into_iter().enumerate().take(chunk.len()) {
            pages.extend(result.next_page().map(|t| (i, t)));
            found.push(result.vulns);
        }
        for _ in 0..MAX_PAGES {
            if pages.is_empty() {
                break;
            }
            let queries: Vec<Query> = pages
                .iter()
                .map(|(i, token)| Query::new(chunk[*i], Some(token)))
                .collect();
            let results = query_batch(&queries, cx)?;
            let mut next_pages = Vec::new();
            for ((i, _), result) in pages.iter().zip(results) {
                next_pages.extend(result.next_page().map(|t| (*i, t)));
                found[*i].extend(result.vulns);
            }
            pages = next_pages;
        }
        for (p, advisories) in chunk.iter().zip(found) {
            let checked = Checked {
                at: now,
                advisories,
            };
            cache.packages.insert(p.to_string(), checked);
        }
        cache.save(&cx.state_dir)?;
    }
    Ok(())
}

/// Fetch details for advisories not cached, or changed since.
pub fn refresh_advisories(
    cache: &mut Cache,
    wanted: &BTreeMap<String, String>,
    cx: &Context,
) -> Result<()> {
    let missing: Vec<&String> = wanted
        .iter()
        .filter(|(id, modified)| {
            cache
                .advisories
                .get(*id)
                .is_none_or(|a| &a.modified != *modified)
        })
        .map(|(id, _)| id)
        .collect();
    for chunk in missing.chunks(DETAIL_BATCH) {
        let urls: Vec<String> = chunk
            .iter()
            .map(|id| format!("{API}/v1/vulns/{}", http::segment(id)))
            .collect();
        for body in http::get_many(&urls, &[], &cx.state_dir, cx.search_path)?.flatten() {
            if let Ok(vuln) = serde_json::from_str::<Vuln>(&body)
                && !vuln.id.is_empty()
            {
                cache
                    .advisories
                    .insert(vuln.id.clone(), Advisory::from(&vuln));
            }
        }
        cache.save(&cx.state_dir)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use lenstica_lens::Ecosystem;

    use super::*;

    /// The cache's file keeps the shape it had, so an update does not ask
    /// OSV.dev about every package again.
    #[test]
    fn checked_packages_read_and_write_as_before() {
        let old = r#"{"version":2,"packages":{"npm:lodash@4.17.15":[1790000000,[["GHSA-aaaa","2025-01-01T00:00:00Z"]]]},"advisories":{}}"#;
        let cache: Cache = serde_json::from_str(old).unwrap();
        let c = &cache.packages["npm:lodash@4.17.15"];
        assert_eq!(
            (c.at, c.advisories[0].id.as_str()),
            (1_790_000_000, "GHSA-aaaa")
        );
        assert_eq!(serde_json::to_string(&cache).unwrap(), old);
    }

    #[test]
    fn queries_as_osv_reads_them() {
        let p = Package {
            ecosystem: Ecosystem::Pypi,
            name: "uv".into(),
            version: "0.9.0".into(),
        };
        assert_eq!(
            serde_json::to_string(&Query::new(&p, Some("t"))).unwrap(),
            r#"{"package":{"name":"uv","ecosystem":"PyPI"},"version":"0.9.0","page_token":"t"}"#
        );
        let result: QueryResult = serde_json::from_str(
            r#"{"vulns":[{"id":"GHSA-x","modified":"m"}],"next_page_token":""}"#,
        )
        .unwrap();
        assert_eq!((result.vulns.len(), result.next_page()), (1, None));
    }
}
