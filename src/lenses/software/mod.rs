//! How recently the installed software itself was published: the package
//! managers, Homebrew formulae and casks, Rust toolchains and Node.js.
//!
//! None of these can hold back a new release the way a package manager's
//! minimum-age setting holds back a dependency, so this reports after the
//! fact: a version installed while it is younger than `min_days`.
//!
//! Where each publish time comes from:
//!
//! - Homebrew formulae: the bottle's `org.opencontainers.image.created` on
//!   ghcr.io, the moment the version became installable with `brew`.
//! - Homebrew casks: the download's `Last-Modified` header. Casks carry no
//!   date, and the file is what the vendor published.
//! - npm, pnpm, Yarn, Bun and Deno: the npm registry; uv, pip and Poetry: PyPI
//!   (the same cache the package audit uses).
//! - Cargo and rustup toolchains: the Rust release manifest's `date`.
//! - Node.js: nodejs.org's release index.
//!
//! Dates without a time of day count from the end of that day, so a release
//! is never reported as older than it is. Publish times never change and are
//! cached for good.

mod dating;
mod installed;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use chrono::{DateTime, Utc};
use lenstica_lens::{
    Category, Context, Ecosystem, Finding, Lens, Location, Report, Severity, capitalise, topic,
};

use super::shared::{self, plural};
use crate::audit;
use crate::audit::lockfiles::Package;
use crate::audit::registry::Cache as RegistryCache;
use crate::config::Config;
use crate::duration::humanize;
use crate::paths::tilde;
use dating::Cache;
pub(crate) use installed::brew_prefixes;

pub struct SoftwareAge {
    cfg: Arc<Config>,
}

impl SoftwareAge {
    pub fn new(cfg: Arc<Config>) -> Self {
        Self { cfg }
    }
}

/// What an installed program is, which says where its publish time is found.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Origin {
    /// A Homebrew formula's keg, dated by its bottle on ghcr.io
    /// (`ghcr.io/v2/homebrew/core/<repo>/manifests/<tag>`).
    Formula { repo: String, tag: String },
    /// A Homebrew cask, dated by its download.
    Cask,
    /// A Rust toolchain installed with rustup, dated by its local release manifest.
    Toolchain(DateTime<Utc>),
    /// A cargo that rustup does not manage, dated by the Rust release it came with.
    Cargo,
    /// Node.js, dated by nodejs.org's release index.
    Node,
    /// A package manager published on npm or PyPI, as this package.
    Published(Package),
}

impl Origin {
    /// The finding-key and cache-key namespace: `brew`, `cask`, `rust`, `node`, `npm`, `pypi`.
    fn key(&self) -> &'static str {
        match self {
            Origin::Formula { .. } => "brew",
            Origin::Cask => "cask",
            Origin::Toolchain(_) | Origin::Cargo => "rust",
            Origin::Node => "node",
            Origin::Published(p) => p.ecosystem.label(),
        }
    }

    /// What it is, for titles.
    fn what(&self) -> &'static str {
        match self {
            Origin::Formula { .. } => "Homebrew formula",
            Origin::Cask => "Homebrew cask",
            Origin::Toolchain(_) => "Rust toolchain",
            Origin::Cargo | Origin::Published(_) => "package manager",
            Origin::Node => "runtime",
        }
    }

    /// Where the date comes from, shown under the title.
    fn source(&self) -> &'static str {
        match self {
            Origin::Formula { .. } => "Dated by when its bottle was published on ghcr.io.",
            Origin::Cask => "Dated by the Last-Modified time of its download.",
            Origin::Toolchain(_) | Origin::Cargo => "Dated by its Rust release manifest.",
            Origin::Node => "Dated by nodejs.org's release index.",
            Origin::Published(p) => match p.ecosystem {
                Ecosystem::Pypi => "Dated by its upload to PyPI.",
                _ => "Dated by its publish time on the npm registry.",
            },
        }
    }
}

/// One installed program and version.
#[derive(Debug, Clone)]
struct Item {
    origin: Origin,
    name: String,
    version: String,
    /// Where it is installed.
    path: PathBuf,
}

impl Item {
    fn cache_key(&self) -> String {
        format!("{}:{}@{}", self.origin.key(), self.name, self.version)
    }

    fn remedy(&self, days: u32) -> String {
        let after = format!(
            "Once you have checked it, add \"{}@{}\" to software.ignore.",
            self.name, self.version
        );
        let what = match self.origin {
            Origin::Formula { .. } => format!(
                "Homebrew has no minimum-age setting, so `brew upgrade` installs a release as soon as its bottle exists. \
                 Check the release notes, and run `brew pin {}` to keep it from upgrading again until you have.",
                self.name
            ),
            Origin::Cask => "Homebrew has no minimum-age setting for casks. Check the vendor's release notes before you open it, \
                             and upgrade casks with `brew upgrade --cask` only when you mean to."
                .to_string(),
            Origin::Toolchain(_) | Origin::Cargo => "`rustup update` installs a new stable release the day it ships. To stay a release behind, \
                             pin one with `rustup default 1.xx.y` or a rust-toolchain.toml."
                .to_string(),
            Origin::Node => "Install an older release with your Node.js version manager, or wait.".to_string(),
            Origin::Published(_) => format!(
                "A package manager's minimum-age setting does not cover updates of the package manager itself. \
                 Go back to a release older than {days} days, or wait until this one is."
            ),
        };
        format!("{what} {after}")
    }

    fn ignored(&self, cfg: &Config) -> bool {
        audit::ignore_matches(
            cfg.software.ignore.iter().chain(&cfg.audit.ignore),
            &self.name,
            &self.version,
        )
    }
}

impl Lens for SoftwareAge {
    fn id(&self) -> &str {
        "software"
    }
    fn title(&self) -> &str {
        "Software ages"
    }
    fn description(&self) -> &str {
        "Installed software published less than the cooldown ago: the package managers themselves, Homebrew formulae and casks, Rust toolchains and Node.js. None of them can hold back new releases, so this reports them after installation."
    }
    fn categories(&self) -> &[Category] {
        &[Category::Software]
    }
    fn default_interval(&self) -> Duration {
        Duration::from_secs(60 * 60)
    }

    fn run(&self, cx: &Context) -> Result<Report> {
        let cfg = &*self.cfg;
        let ctx = shared::ctx(cx);
        let sw = &cfg.software;
        let mut items: Vec<Item> = Vec::new();
        let mut watch = Vec::new();
        let (mut other_taps, mut latest, mut prerelease) = (0, 0, 0);
        let prefixes = brew_prefixes();
        for prefix in &prefixes {
            if sw.homebrew {
                items.extend(installed::formulae(prefix, &mut other_taps));
                watch.push(prefix.join("Cellar"));
            }
            if sw.casks {
                items.extend(installed::casks(prefix, &mut latest));
                watch.push(prefix.join("Caskroom"));
            }
        }
        if sw.rust_toolchains {
            items.extend(installed::rust_toolchains(&mut prerelease));
            watch.push(installed::rustup_home().join("toolchains"));
        }
        items.extend(installed::tools(
            cfg,
            &ctx,
            sw.homebrew && !prefixes.is_empty(),
            sw.rust_toolchains,
        ));
        watch.retain(|p| p.is_dir());

        let mut cache = Cache::load(&cx.state_dir);
        let mut registry = RegistryCache::load();
        let mut problems = Vec::new();
        if !cx.offline {
            problems = dating::fill(cfg, &ctx, &items, &mut cache, &mut registry, &cx.state_dir);
        }

        let target = cfg.target_secs();
        let mut findings = Vec::new();
        let mut counts: BTreeMap<&'static str, (usize, usize)> = BTreeMap::new();
        let mut self_updating = 0;
        for item in &items {
            if item.origin == Origin::Cask && cache.self_updating.contains(&item.name) {
                self_updating += 1;
                continue;
            }
            let entry = counts.entry(item.origin.what()).or_default();
            entry.0 += 1;
            let Some(published) = dating::published(item, &cache, &registry) else {
                continue;
            };
            entry.1 += 1;
            let age = (ctx.now - published).num_seconds().max(0);
            if age >= target || item.ignored(cfg) {
                continue;
            }
            findings.push(
                Finding::new(
                    format!(
                        "too-new|{}|{}|{}",
                        item.origin.key(),
                        item.name,
                        item.version
                    ),
                    Severity::Medium,
                    Category::Software,
                    format!(
                        "{} {} was published {} ago",
                        item.name,
                        item.version,
                        humanize(age.max(60))
                    ),
                )
                .topic(topic::TOO_NEW)
                .listed(
                    format!("{} {}", item.name, item.version),
                    format!("{} old", humanize(age.max(60))),
                )
                .detail(format!(
                    "{} {}, published {} UTC. {}",
                    capitalise(item.origin.what()),
                    item.name,
                    published.format("%Y-%m-%d %H:%M"),
                    item.origin.source()
                ))
                .remedy(item.remedy(cfg.min_days))
                .at(Location::file(tilde(&item.path), item.path.clone())),
            );
        }
        let mut passing: Vec<String> = counts
            .iter()
            .map(|(what, (all, dated))| {
                let label = plural_what(what, *all);
                if all == dated {
                    format!("{all} {label}")
                } else {
                    format!("{all} {label} ({} could not be dated)", all - dated)
                }
            })
            .collect();
        if other_taps > 0 {
            passing.push(format!(
                "{} from other taps, or HEAD builds, not checked",
                plural(other_taps, "Homebrew install", "Homebrew installs")
            ));
        }
        if self_updating > 0 {
            passing.push(format!(
                "{} update themselves inside the app, so Homebrew's version says nothing about what runs; not checked",
                plural(self_updating, "cask", "casks")
            ));
        }
        if latest > 0 {
            passing.push(format!(
                "{} with version :latest not checked",
                plural(latest, "cask", "casks")
            ));
        }
        if prerelease > 0 {
            passing.push(format!(
                "{} not checked",
                plural(
                    prerelease,
                    "nightly or beta Rust toolchain",
                    "nightly or beta Rust toolchains"
                )
            ));
        }
        passing.extend(
            problems
                .into_iter()
                .take(5)
                .map(|p| format!("skipped: {p}")),
        );
        let summary = format!(
            "{} of {} installed programs published less than {} days ago",
            findings.len(),
            items.len() - self_updating,
            cfg.min_days
        );
        Ok(Report::new(findings)
            .summary(summary)
            .passing(passing)
            .watch(watch))
    }
}

fn plural_what(what: &str, n: usize) -> String {
    if n == 1 {
        return what.to_string();
    }
    match what {
        "Homebrew formula" => "Homebrew formulae".to_string(),
        other => format!("{other}s"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Finding keys and the cache's keys are what they were with string kinds.
    #[test]
    fn keys_by_origin() {
        let item = |origin| Item {
            origin,
            name: "x".into(),
            version: "1".into(),
            path: PathBuf::new(),
        };
        let uv = Package {
            ecosystem: Ecosystem::Pypi,
            name: "uv".into(),
            version: "1".into(),
        };
        let keys: Vec<String> = [
            Origin::Formula {
                repo: "x".into(),
                tag: "1".into(),
            },
            Origin::Cask,
            Origin::Toolchain(DateTime::UNIX_EPOCH),
            Origin::Cargo,
            Origin::Node,
            Origin::Published(uv),
        ]
        .into_iter()
        .map(|o| item(o).cache_key())
        .collect();
        assert_eq!(
            keys,
            [
                "brew:x@1", "cask:x@1", "rust:x@1", "rust:x@1", "node:x@1", "pypi:x@1"
            ]
        );
        assert_eq!(plural_what(Origin::Cargo.what(), 2), "package managers");
        assert_eq!(plural_what("Homebrew formula", 3), "Homebrew formulae");
    }
}
