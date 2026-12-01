//! Known vulnerabilities and malicious packages, from OSV.dev.
//!
//! OSV aggregates GitHub advisories, PyPI's advisory database, RustSec and the
//! OpenSSF malicious-packages dataset. Malware is reported separately and at
//! critical severity: an `MAL-` id, or an advisory tagged CWE-506 (embedded
//! malicious code), which is how GitHub files some worm releases. RustSec's
//! informational notices (unmaintained, unsound) are shown as information.
//! Severity comes from the advisory's label, else its CVSS v3 vector (v4-only
//! advisories fall back to medium).
//!
//! Each package version is asked about once per `refresh_hours` (default 6):
//! advisories, malware above all, are published for versions that are already
//! installed. Advisory details are cached by their `modified` time.
//! Only the names and versions of public packages are sent.

mod advisory;
mod client;
mod finding;
pub(super) mod schema;

use std::collections::{BTreeMap, BTreeSet};

use anyhow::Result;
use chrono::{DateTime, Utc};
use lenstica_lens::{Category, Context, Lens, Package, Report, Severity};
use serde::Deserialize;

use super::shared::RefreshHours;
use crate::audit;
use crate::config::Audit;
use advisory::{Advisory, dedupe, fixed_in};
use client::{Cache, refresh_advisories, refresh_packages};
use finding::finding;

pub struct Vulnerabilities {
    /// `audit.ignore`: packages the user has accepted.
    ignore: Vec<String>,
}

impl Vulnerabilities {
    pub fn new(audit: &Audit) -> Self {
        Self {
            ignore: audit.ignore.clone(),
        }
    }
}

/// `[lenses.vulnerabilities]`.
#[derive(Default, Deserialize)]
#[serde(default)]
struct Settings {
    refresh_hours: RefreshHours,
    /// Advisories the user has accepted, by id or alias.
    ignore_advisories: BTreeSet<String>,
}

impl Lens for Vulnerabilities {
    fn id(&self) -> &str {
        "vulnerabilities"
    }
    fn title(&self) -> &str {
        "Vulnerabilities and malware"
    }
    fn description(&self) -> &str {
        "Locked and installed packages with known vulnerabilities or known malicious releases, from OSV.dev (GitHub, PyPI, RustSec and OpenSSF malicious-packages advisories)."
    }
    fn categories(&self) -> &[Category] {
        &[Category::Packages, Category::Malware]
    }
    fn third_party(&self) -> Option<&str> {
        Some(
            "Sends the names and versions of your locked and installed packages to OSV.dev, the open vulnerability database run by Google.",
        )
    }

    fn run(&self, cx: &Context) -> Result<Report> {
        let inventory = cx.inventory()?;
        let by_package = inventory.by_package();
        let packages: Vec<&Package> = by_package
            .keys()
            .copied()
            .filter(|p| !audit::ignore_matches(&self.ignore, &p.name, &p.version))
            .collect();
        let Settings {
            refresh_hours,
            ignore_advisories,
        } = cx.settings()?;
        let refresh_hours = refresh_hours.hours();

        let mut cache = Cache::load(&cx.state_dir);
        let now = DateTime::<Utc>::from(cx.now).timestamp();
        let mut problems = Vec::new();
        if !cx.offline {
            let refresh_secs = i64::try_from(refresh_hours * 3600).unwrap_or(i64::MAX);
            if let Err(e) = refresh_packages(&mut cache, &packages, refresh_secs, now, cx) {
                problems.push(format!("OSV.dev: {e:#}"));
            }
            let wanted: BTreeMap<String, String> = packages
                .iter()
                .filter_map(|p| cache.packages.get(&p.to_string()))
                .flat_map(|c| &c.advisories)
                .map(|l| (l.id.clone(), l.modified.clone()))
                .collect();
            if let Err(e) = refresh_advisories(&mut cache, &wanted, cx) {
                problems.push(format!("OSV.dev advisories: {e:#}"));
            }
        }

        let mut findings = Vec::new();
        let mut checked = 0;
        for pkg in &packages {
            let Some(listed) = cache.packages.get(&pkg.to_string()) else {
                continue;
            };
            checked += 1;
            let advisories: Vec<&Advisory> = listed
                .advisories
                .iter()
                .filter(|l| !ignore_advisories.contains(&l.id))
                .filter_map(|l| cache.advisories.get(&l.id))
                .filter(|a| !a.aliases.iter().any(|x| ignore_advisories.contains(x)))
                .collect();
            let advisories = dedupe(advisories);
            if advisories.is_empty() {
                continue;
            }
            let fix = fixed_in(&advisories, pkg);
            findings.push(finding(pkg, &advisories, &by_package[pkg], fix));
        }
        let malware = findings
            .iter()
            .filter(|f| f.category == Category::Malware)
            .count();
        let count = |s: Severity| {
            findings
                .iter()
                .filter(|f| f.category == Category::Packages && f.severity == s)
                .count()
        };
        let summary = format!(
            "{} malicious, {} vulnerable ({} critical, {} high) of {} packages checked",
            malware,
            findings.len() - malware,
            count(Severity::Critical),
            count(Severity::High),
            checked
        );
        let mut passing = vec![format!(
            "{checked} of {} packages checked against OSV.dev (each re-checked every {refresh_hours} h)",
            packages.len()
        )];
        if malware == 0 {
            passing.push("No installed or locked package is known to be malicious".to_string());
        }
        passing.extend(problems);
        Ok(Report::new(findings).summary(summary).passing(passing))
    }
}
