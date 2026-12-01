//! An advisory as the cache keeps it, and what several of them say together:
//! which to keep when they repeat each other, and which version fixes all.

use std::collections::BTreeSet;

use lenstica_lens::{Package, Severity};
use serde::{Deserialize, Serialize};

use super::schema::Vuln;
use crate::lenses::shared::normalise_name;
use crate::version::PackageVersion;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Advisory {
    pub id: String,
    pub modified: String,
    pub summary: String,
    pub severity: Severity,
    pub malicious: bool,
    pub aliases: Vec<String>,
    /// The first fixed version of each affected range.
    pub fixed: Vec<Fix>,
    pub url: String,
}

/// A release that fixes an advisory for one package.
/// Kept as a triple on disk: smaller, and the files from before still read.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "(String, String, String)", into = "(String, String, String)")]
pub struct Fix {
    /// As OSV names it: `npm`, `PyPI`, `crates.io`.
    pub ecosystem: String,
    /// Lowercase.
    pub package: String,
    pub version: String,
}

impl From<(String, String, String)> for Fix {
    fn from((ecosystem, package, version): (String, String, String)) -> Self {
        Self {
            ecosystem,
            package,
            version,
        }
    }
}

impl From<Fix> for (String, String, String) {
    fn from(f: Fix) -> Self {
        (f.ecosystem, f.package, f.version)
    }
}

impl From<&Vuln> for Advisory {
    fn from(v: &Vuln) -> Self {
        let fixed = v
            .affected
            .iter()
            .flat_map(|a| {
                let events = a.ranges.iter().flat_map(|r| &r.events);
                events.filter_map(|e| {
                    Some(Fix {
                        ecosystem: a.package.ecosystem.clone(),
                        package: a.package.name.to_lowercase(),
                        version: e.fixed.clone()?,
                    })
                })
            })
            .collect();
        Self {
            id: v.id.clone(),
            modified: v.modified.clone(),
            summary: v.summary_line(),
            severity: v.severity(),
            malicious: v.is_malicious(),
            aliases: v.aliases.clone(),
            fixed,
            url: v.url(),
        }
    }
}

/// Keep one id per advisory: OSV lists the same issue under GHSA, PYSEC, CVE
/// and MAL ids. Malware ids first, then GitHub's, then the rest.
pub fn dedupe(advisories: Vec<&Advisory>) -> Vec<&Advisory> {
    let rank = |a: &Advisory| match a.id.as_str() {
        id if id.starts_with("MAL-") => 0,
        id if id.starts_with("GHSA-") => 1,
        _ => 2,
    };
    let mut sorted = advisories;
    sorted.sort_by(|a, b| (rank(a), &a.id).cmp(&(rank(b), &b.id)));
    let mut covered: BTreeSet<&str> = BTreeSet::new();
    let mut kept = Vec::new();
    for a in sorted {
        if covered.contains(a.id.as_str()) || a.aliases.iter().any(|x| covered.contains(x.as_str()))
        {
            continue;
        }
        covered.insert(&a.id);
        covered.extend(a.aliases.iter().map(String::as_str));
        kept.push(a);
    }
    kept
}

/// The version that fixes every advisory listing a fix: per advisory the
/// lowest fixed version above `current`, then the highest of those. Also
/// how many advisories list no fix above `current`.
pub fn fixed_in(advisories: &[&Advisory], pkg: &Package) -> (Option<String>, usize) {
    let Some(current) = PackageVersion::parse(&pkg.version) else {
        return (None, advisories.len());
    };
    let name = normalise_name(pkg.ecosystem, &pkg.name).to_lowercase();
    let same_package = |f: &Fix| {
        f.ecosystem == pkg.ecosystem.osv_name()
            && normalise_name(pkg.ecosystem, &f.package).to_lowercase() == name
    };
    let mut unfixed = 0;
    let mut needed: Option<(PackageVersion, &String)> = None;
    for a in advisories {
        let lowest = a
            .fixed
            .iter()
            .filter(|f| same_package(f))
            .filter_map(|f| {
                PackageVersion::parse(&f.version)
                    .filter(|p| *p > current)
                    .map(|p| (p, &f.version))
            })
            .min();
        match lowest {
            Some(fix) => {
                if needed.as_ref().is_none_or(|n| fix.0 > n.0) {
                    needed = Some(fix);
                }
            }
            None => unfixed += 1,
        }
    }
    (needed.map(|(_, v)| v.clone()), unfixed)
}

#[cfg(test)]
mod tests {
    use lenstica_lens::Ecosystem;

    use super::*;

    fn advisory(json: &str) -> Advisory {
        Advisory::from(&serde_json::from_str::<Vuln>(json).unwrap())
    }

    #[test]
    fn reads_advisories_and_prefers_github_ids() {
        let g = advisory(
            r#"{"id":"GHSA-aaaa","modified":"m","summary":"Prototype pollution",
            "aliases":["CVE-1","PYSEC-1"],"database_specific":{"severity":"HIGH"},
            "affected":[{"package":{"ecosystem":"npm","name":"lodash"},"ranges":[{"events":[{"introduced":"0"},{"fixed":"4.17.21"}]}]}],
            "references":[{"type":"WEB","url":"https://x"},{"type":"ADVISORY","url":"https://github.com/advisories/GHSA-aaaa"}]}"#,
        );
        let p = advisory(
            r#"{"id":"PYSEC-1","modified":"m","details":"Same issue\nmore",
            "aliases":["GHSA-aaaa"],"severity":[{"type":"CVSS_V3","score":"CVSS:3.1/AV:N/AC:L/PR:N/UI:N/S:U/C:H/I:H/A:H"}]}"#,
        );
        let m = advisory(r#"{"id":"MAL-2025-1","modified":"m","summary":"Malicious code in x"}"#);
        assert_eq!(
            (g.severity, g.url.as_str()),
            (Severity::High, "https://github.com/advisories/GHSA-aaaa")
        );
        assert_eq!(
            (p.severity, p.summary.as_str()),
            (Severity::Critical, "Same issue")
        );
        assert!(m.malicious && m.severity == Severity::Critical && !g.malicious);
        assert_eq!(m.url, "https://osv.dev/vulnerability/MAL-2025-1");
        let kept: Vec<&str> = dedupe(vec![&p, &g, &m])
            .iter()
            .map(|a| a.id.as_str())
            .collect();
        assert_eq!(kept, vec!["MAL-2025-1", "GHSA-aaaa"]);
        let pkg = Package {
            ecosystem: Ecosystem::Npm,
            name: "lodash".into(),
            version: "4.17.15".into(),
        };
        assert_eq!(fixed_in(&[&g], &pkg), (Some("4.17.21".to_string()), 0));
        // Two advisories fixed in different releases: only the later fixes both.
        let mut older = g.clone();
        older.fixed = vec![("npm".into(), "lodash".into(), "4.17.16".into()).into()];
        assert_eq!(
            fixed_in(&[&older, &g], &pkg),
            (Some("4.17.21".to_string()), 0)
        );
        let mut unfixed = g.clone();
        unfixed.fixed.clear();
        assert_eq!(
            fixed_in(&[&unfixed, &g], &pkg),
            (Some("4.17.21".to_string()), 1)
        );
        // PyPI names match however they are spelled.
        let mut py = g.clone();
        py.fixed = vec![("PyPI".into(), "typing-extensions".into(), "4.5.0".into()).into()];
        let pkg = Package {
            ecosystem: Ecosystem::Pypi,
            name: "typing_extensions".into(),
            version: "4.4.0".into(),
        };
        assert_eq!(fixed_in(&[&py], &pkg).0.as_deref(), Some("4.5.0"));
        let notice = advisory(
            r#"{"id":"RUSTSEC-1","modified":"m","summary":"unmaintained",
            "affected":[{"package":{"ecosystem":"crates.io","name":"atty"},"database_specific":{"informational":"unmaintained"}}]}"#,
        );
        assert_eq!(notice.severity, Severity::Info);
    }

    /// Cached advisories keep the shape they had on disk.
    #[test]
    fn fixes_read_and_write_as_before() {
        let fix = Fix {
            ecosystem: "npm".into(),
            package: "lodash".into(),
            version: "4.17.21".into(),
        };
        let json = serde_json::to_string(&fix).unwrap();
        assert_eq!(json, r#"["npm","lodash","4.17.21"]"#);
        assert_eq!(serde_json::from_str::<Fix>(&json).unwrap(), fix);
    }
}
