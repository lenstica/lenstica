//! Which current findings to list, as `lenstica findings` and the MCP
//! server's `lenstica_findings` ask for them.

use std::collections::BTreeMap;

use lenstica_lens::{Category, Finding, Severity};

use super::store::RunResult;
use super::{by_severity, live_results};
use crate::config::Config;

/// The findings of enabled lenses, narrowed down.
#[derive(Clone, Debug)]
pub struct Query {
    /// Only this lens.
    pub lens: Option<String>,
    pub category: Option<Category>,
    /// The lowest severity listed.
    pub min: Severity,
    /// Only findings whose title, detail or locations hold this text, in any case.
    pub text: Option<String>,
}

impl Query {
    /// The matching findings, most severe first.
    pub fn matching<'a>(
        &self,
        cfg: &Config,
        results: &'a BTreeMap<String, RunResult>,
    ) -> Vec<&'a Finding> {
        let text = self.text.as_deref().map(str::to_lowercase);
        let mut list: Vec<&Finding> = live_results(cfg, results)
            .filter(|r| self.lens.as_ref().is_none_or(|l| &r.id == l))
            .flat_map(|r| &r.findings)
            .filter(|f| f.severity >= self.min)
            .filter(|f| self.category.is_none_or(|c| f.category == c))
            .filter(|f| text.as_deref().is_none_or(|t| mentions(f, t)))
            .collect();
        list.sort_by(|a, b| by_severity(a, b));
        list
    }
}

/// Whether the finding's title, detail or a location holds `text` (lower case).
fn mentions(f: &Finding, text: &str) -> bool {
    [f.title.as_str(), f.detail.as_str()]
        .into_iter()
        .chain(f.locations.iter().map(|l| l.label.as_str()))
        .any(|s| s.to_lowercase().contains(text))
}
