//! OSV records (<https://ossf.github.io/osv-schema/>), the parts Lenstica
//! reads, and the rules it reads them by. OSV.dev answers in this format, and
//! so does osv-scanner for each vulnerability it reports.

use lenstica_lens::{Ecosystem, Severity};
use serde::{Deserialize, Deserializer};
use serde_json::Value;

use crate::lenses::{cvss, parse_severity};

/// One advisory.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Vuln {
    pub id: String,
    pub modified: String,
    pub summary: String,
    pub details: String,
    pub aliases: Vec<String>,
    /// Scores: a CVSS vector each.
    pub severity: Vec<Score>,
    pub affected: Vec<Affected>,
    pub references: Vec<Reference>,
    #[serde(deserialize_with = "or_default")]
    pub database_specific: Specific,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Score {
    pub score: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Affected {
    pub package: AffectedPackage,
    pub ranges: Vec<Range>,
    #[serde(deserialize_with = "or_default")]
    pub database_specific: AffectedSpecific,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct AffectedPackage {
    /// As OSV names it: `npm`, `PyPI`, `crates.io`.
    pub ecosystem: String,
    pub name: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Range {
    pub events: Vec<Event>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Event {
    pub fixed: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Reference {
    #[serde(rename = "type")]
    pub kind: String,
    pub url: String,
}

/// What a database adds about the advisory (GitHub: a severity label and CWE ids).
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Specific {
    #[serde(deserialize_with = "or_default")]
    pub severity: Option<String>,
    #[serde(deserialize_with = "or_default")]
    pub cwe_ids: Vec<String>,
}

/// What a database adds about one affected package (RustSec: `informational`).
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct AffectedSpecific {
    pub informational: Option<Value>,
}

/// `database_specific` is free-form: a part shaped otherwise than expected
/// reads as empty instead of losing the advisory.
fn or_default<'de, D, T>(d: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: serde::de::DeserializeOwned + Default,
{
    Ok(T::deserialize(Value::deserialize(d)?).unwrap_or_default())
}

impl Vuln {
    /// Malware: an `MAL-` id or alias (the OpenSSF malicious-packages
    /// dataset), or CWE-506, embedded malicious code, which is how GitHub
    /// files some worm releases.
    pub fn is_malicious(&self) -> bool {
        self.id.starts_with("MAL-")
            || self.aliases.iter().any(|a| a.starts_with("MAL-"))
            || self
                .database_specific
                .cwe_ids
                .iter()
                .any(|c| c == "CWE-506")
    }

    /// A RustSec notice (unmaintained, unsound), not a vulnerability.
    pub fn is_informational(&self) -> bool {
        self.affected.iter().any(|a| {
            a.database_specific
                .informational
                .as_ref()
                .is_some_and(|v| !v.is_null())
        })
    }

    /// Malware is critical and notices are information; otherwise the
    /// advisory's label, else its worst CVSS v3 score, else medium.
    pub fn severity(&self) -> Severity {
        if self.is_malicious() {
            return Severity::Critical;
        }
        if self.is_informational() {
            return Severity::Info;
        }
        let labelled = self
            .database_specific
            .severity
            .as_deref()
            .and_then(parse_severity);
        let scored = self
            .severity
            .iter()
            .filter_map(|s| cvss::base_score(&s.score))
            .reduce(f64::max)
            .map(cvss::severity);
        labelled.or(scored).unwrap_or(Severity::Medium)
    }

    /// Its own summary, else the first line of its details, cut short.
    pub fn summary_line(&self) -> String {
        if !self.summary.is_empty() {
            return self.summary.clone();
        }
        let first = self.details.lines().next().unwrap_or("");
        first.chars().take(160).collect()
    }

    /// The advisory's own page, else its first reference, else OSV.dev's.
    pub fn url(&self) -> String {
        self.references
            .iter()
            .find(|r| r.kind == "ADVISORY")
            .or_else(|| self.references.first())
            .map(|r| r.url.clone())
            .filter(|u| !u.is_empty())
            .unwrap_or_else(|| format!("https://osv.dev/vulnerability/{}", self.id))
    }
}

/// The ecosystem OSV calls `name` (`PyPI`), when Lenstica knows it.
pub fn ecosystem(name: &str) -> Option<Ecosystem> {
    [Ecosystem::Npm, Ecosystem::Pypi, Ecosystem::Crates]
        .into_iter()
        .find(|e| e.osv_name() == name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn malware_by_id_alias_or_cwe() {
        let read = |json: &str| serde_json::from_str::<Vuln>(json).unwrap();
        assert!(read(r#"{"id":"MAL-2025-1"}"#).is_malicious());
        assert!(read(r#"{"id":"GHSA-x","aliases":["MAL-2025-1"]}"#).is_malicious());
        let worm = read(r#"{"id":"GHSA-y","database_specific":{"cwe_ids":["CWE-506"]}}"#);
        assert!(worm.is_malicious() && worm.severity() == Severity::Critical);
        assert!(!read(r#"{"id":"GHSA-z","database_specific":{"severity":"LOW"}}"#).is_malicious());
        // A free-form part shaped otherwise reads as empty.
        let odd = read(r#"{"id":"X-1","database_specific":{"severity":3,"cwe_ids":"CWE-79"}}"#);
        assert_eq!(odd.severity(), Severity::Medium);
        assert_eq!(ecosystem("PyPI"), Some(Ecosystem::Pypi));
        assert_eq!(ecosystem("Go"), None);
    }
}
