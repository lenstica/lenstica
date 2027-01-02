//! The latest result of every lens, kept in `~/.local/state/lenstica/findings.json`,
//! and the notifications for findings not seen before.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::time::Duration;

use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use lenstica_lens::{Category, Finding, Report, Severity};
use serde::{Deserialize, Serialize};

use super::Registered;
use crate::config::Config;
use crate::files;
use crate::i18n::t;
use crate::notify;
use crate::paths;

/// The shape of results this version saves. Results saved by an older
/// version are re-run at start (1: findings carry a category and topic).
pub const FORMAT: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunResult {
    pub id: String,
    /// [`FORMAT`] when saved; 0 before there was one.
    #[serde(default)]
    pub format: u32,
    pub title: String,
    pub description: String,
    pub origin: String,
    pub ran_at: DateTime<Utc>,
    pub seconds: f64,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub passing: Vec<String>,
    #[serde(default)]
    pub findings: Vec<Finding>,
    #[serde(default)]
    pub watch: Vec<PathBuf>,
    #[serde(default)]
    pub error: Option<String>,
    /// What the lens changed in this run; notified, not stored.
    #[serde(skip)]
    pub actions: Vec<String>,
}

impl RunResult {
    pub fn new(r: &Registered, outcome: Result<Report>, took: Duration) -> Self {
        let mut result = Self {
            id: r.id().to_string(),
            format: FORMAT,
            title: r.lens.title().to_string(),
            description: r.lens.description().to_string(),
            origin: r.origin.label().to_string(),
            ran_at: Utc::now(),
            seconds: took.as_secs_f64(),
            summary: String::new(),
            passing: Vec::new(),
            findings: Vec::new(),
            watch: Vec::new(),
            error: None,
            actions: Vec::new(),
        };
        match outcome {
            Ok(report) => {
                result.summary = report.summary;
                result.passing = report.passing;
                result.watch = report.watch;
                result.actions = report.actions;
                result.findings = report.findings;
                for f in &mut result.findings {
                    f.lens.clone_from(&result.id);
                }
                place(&mut result.findings, r.lens.categories());
                result.findings.sort_by(super::by_severity);
            }
            Err(e) => result.error = Some(format!("{e:#}")),
        }
        result
    }

    /// The summary, or why the run failed.
    pub fn status_text(&self) -> String {
        self.error
            .as_ref()
            .map_or_else(|| self.summary.clone(), |e| format!("Failed: {e}"))
    }
}

fn path() -> PathBuf {
    paths::state_dir().join("findings.json")
}

/// Whether this lens has run here. Only reads.
pub fn has(lens: &str) -> bool {
    files::read_json::<BTreeMap<String, serde_json::Value>>(&path())
        .is_some_and(|all| all.contains_key(lens))
}

pub fn load() -> BTreeMap<String, RunResult> {
    let mut all: BTreeMap<String, RunResult> = files::read_state_or_default(&path());
    // Results saved before there were categories name an older one.
    for r in super::registry(&Config::default()) {
        if let Some(result) = all.get_mut(r.id()) {
            place(&mut result.findings, r.lens.categories());
        }
    }
    all
}

/// A finding goes under a category its lens registered with; one that names
/// another (an older name such as `settings`, or a tool's mistake) goes under
/// the lens's main category.
fn place(findings: &mut [Finding], categories: &[Category]) {
    let Some(main) = categories.first() else {
        return;
    };
    for f in findings {
        if !categories.contains(&f.category) {
            f.category = *main;
        }
    }
}

fn save(all: &BTreeMap<String, RunResult>) -> Result<()> {
    files::write_state(&path(), &serde_json::to_string_pretty(all)?).context("cannot save findings")
}

/// Replace one lens's entry, re-reading the file first.
pub fn record(result: &RunResult) -> Result<()> {
    files::with_state_lock(|| {
        let mut all = load();
        // A failed run keeps the previous findings visible next to the error.
        let mut entry = result.clone();
        if entry.error.is_some()
            && let Some(previous) = all.get(&entry.id)
        {
            entry.findings.clone_from(&previous.findings);
            entry.passing.clone_from(&previous.passing);
            entry.watch.clone_from(&previous.watch);
        }
        all.insert(entry.id.clone(), entry);
        save(&all)
    })
}

/// Drop results of lenses that no longer exist or are turned off.
pub fn prune(cfg: &Config) -> Result<()> {
    let live: BTreeSet<String> = super::registry(cfg)
        .iter()
        .filter(|r| super::enabled(cfg, r))
        .map(|r| r.id().to_string())
        .collect();
    files::with_state_lock(|| {
        let mut all = load();
        let before = all.len();
        all.retain(|id, _| live.contains(id));
        if all.len() == before {
            return Ok(());
        }
        save(&all)
    })
}

fn notified_path() -> PathBuf {
    paths::state_dir().join("notified.json")
}

/// Record which problems of this run are notified, and return the ones not
/// notified before.
fn unseen<'a>(result: &RunResult, problems: &[&'a Finding]) -> Result<Vec<&'a Finding>> {
    files::with_state_lock(|| {
        let mut seen: BTreeMap<String, BTreeSet<String>> =
            files::read_state_or_default(&notified_path());
        let previous = seen.remove(&result.id).unwrap_or_default();
        let fresh = problems
            .iter()
            .copied()
            .filter(|f| !previous.contains(&f.key))
            .collect();
        // A failed run says nothing about whether old problems are gone.
        let current = if result.error.is_none() {
            problems.iter().map(|f| f.key.clone()).collect()
        } else {
            previous
        };
        seen.insert(result.id.clone(), current);
        files::save_json(&notified_path(), &seen)?;
        Ok(fresh)
    })
}

/// What clicking a notification of `fresh` findings opens: the one finding,
/// or the category of several (a lens's findings share one).
fn opens(fresh: &[&Finding]) -> Option<notify::Opens> {
    match fresh {
        [] => None,
        [f] => Some(notify::Opens::Finding {
            category: f.category,
            lens: f.lens.clone(),
            key: f.key.clone(),
        }),
        [f, ..] => Some(notify::Opens::Category(f.category)),
    }
}

/// Notify what this run changed, and problems not notified before. Returns
/// the lines sent. A problem that goes away and comes back is notified again.
pub fn notify_new(cfg: &Config, result: &RunResult) -> Vec<String> {
    crate::i18n::choose(&cfg.window.language);
    let wanted = super::notifies(cfg, &result.id);
    let threshold = super::notify_threshold(cfg);
    let problems: Vec<&Finding> = if wanted {
        result
            .findings
            .iter()
            .filter(|f| f.severity >= threshold)
            .collect()
    } else {
        Vec::new()
    };
    let fresh = unseen(result, &problems).unwrap_or_else(|e| {
        eprintln!("lenstica: cannot record notifications: {e:#}");
        Vec::new()
    });

    let mut lines = if cfg.monitor.notify_fixes && wanted {
        result.actions.clone()
    } else {
        Vec::new()
    };
    if !fresh.is_empty() {
        let worst = fresh
            .iter()
            .map(|f| f.severity)
            .max()
            .unwrap_or(Severity::Info);
        lines.push(t!(
            "notify.newFindings",
            lens = result.title,
            count = fresh.len(),
            severity = t!(&format!("severity.{}", worst.label()))
        ));
        lines.extend(fresh.iter().take(3).map(|f| format!("• {}", f.title)));
    }
    if cfg.monitor.notify && !lines.is_empty() {
        let critical = fresh.iter().any(|f| f.severity == Severity::Critical);
        let title = if critical {
            t!("notify.critical")
        } else {
            t!("notify.title")
        };
        if let Err(e) = notify::send_about(&title, &lines.join("\n"), opens(&fresh)) {
            eprintln!("lenstica: notification failed: {e:#}");
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_notification_opens_its_finding_or_their_category() {
        let finding = |key: &str| {
            let mut f = Finding::new(key, Severity::High, Category::Secrets, "t");
            f.lens = "secrets".into();
            f
        };
        let (a, b) = (finding("a"), finding("b"));
        assert_eq!(opens(&[]), None);
        assert_eq!(
            opens(&[&a]),
            Some(notify::Opens::Finding {
                category: Category::Secrets,
                lens: "secrets".into(),
                key: "a".into()
            })
        );
        assert_eq!(
            opens(&[&a, &b]),
            Some(notify::Opens::Category(Category::Secrets))
        );
    }

    #[test]
    fn findings_go_under_a_category_their_lens_registered_with() {
        // The Homebrew lens's findings were `settings` before categories, which now reads as Packages.
        let old = r#"{"key":"k","severity":"low","category":"settings","title":"t"}"#;
        let mut findings = vec![serde_json::from_str::<Finding>(old).unwrap()];
        place(&mut findings, &[Category::Software]);
        assert_eq!(findings[0].category, Category::Software);
        let mut malware = vec![Finding::new("m", Severity::High, Category::Malware, "t")];
        place(&mut malware, &[Category::Packages, Category::Malware]);
        assert_eq!(malware[0].category, Category::Malware);
    }

    mod properties {
        use super::*;
        use lenstica_lens::Location;
        use proptest::prelude::*;

        fn severity() -> impl Strategy<Value = Severity> {
            prop::sample::select(vec![
                Severity::Info,
                Severity::Low,
                Severity::Medium,
                Severity::High,
                Severity::Critical,
            ])
        }

        fn location() -> impl Strategy<Value = Location> {
            (
                any::<String>(),
                prop::option::of("[a-z/._-]{1,30}"),
                prop::option::of(any::<u32>()),
            )
                .prop_map(|(label, path, line)| {
                    match path {
                        Some(p) => Location::file(label, p),
                        None => Location::new(label),
                    }
                    .line(line)
                })
        }

        /// Findings as lenses build them, with optional parts empty or not.
        fn finding() -> impl Strategy<Value = Finding> {
            (
                (
                    any::<String>(),
                    severity(),
                    prop::sample::select(Category::ALL.to_vec()),
                    any::<String>(),
                ),
                (
                    prop::option::of(any::<String>()),
                    prop::option::of(any::<String>()),
                    any::<String>(),
                    any::<String>(),
                ),
                (
                    prop::collection::vec(location(), 0..3),
                    prop::collection::vec(any::<String>(), 0..3),
                    any::<bool>(),
                    "[a-z-]{0,12}",
                ),
            )
                .prop_map(
                    |(
                        (key, sev, cat, title),
                        (topic, listed, detail, remedy),
                        (locations, links, fixable, lens),
                    )| {
                        let mut f = Finding::new(key, sev, cat, title)
                            .detail(detail)
                            .remedy(remedy);
                        if let Some(t) = topic {
                            f = f.topic(t);
                        }
                        if let Some(n) = listed {
                            f = f.listed(n.clone(), n);
                        }
                        for l in locations {
                            f = f.at(l);
                        }
                        for l in links {
                            f = f.link(l);
                        }
                        if fixable {
                            f = f.fixable();
                        }
                        f.lens = lens;
                        f
                    },
                )
        }

        proptest! {
            /// Findings saved to findings.json, or printed by an external
            /// lens, read back as the same findings; empty optional parts are
            /// left out of the JSON and come back empty.
            #[test]
            fn findings_round_trip_through_json(f in finding()) {
                let json = serde_json::to_value(&f).unwrap();
                for optional in ["topic", "name", "aside"] {
                    let empty = json[optional].as_str().is_none_or(str::is_empty);
                    prop_assert_eq!(json.get(optional).is_none(), empty, "{}", optional);
                }
                for (i, l) in f.locations.iter().enumerate() {
                    prop_assert_eq!(json["locations"][i].get("path").is_none(), l.path.is_none());
                    prop_assert_eq!(json["locations"][i].get("line").is_none(), l.line.is_none());
                }
                let back: Finding = serde_json::from_value(json.clone()).unwrap();
                prop_assert_eq!(serde_json::to_value(&back).unwrap(), json);
                prop_assert_eq!(back.locations, f.locations);
            }

            /// A report an external tool prints reads back whole.
            #[test]
            fn reports_round_trip_through_json(
                findings in prop::collection::vec(finding(), 0..4),
                summary in any::<String>(),
                passing in prop::collection::vec(any::<String>(), 0..3),
            ) {
                let report = Report::new(findings).summary(summary).passing(passing);
                let json = serde_json::to_string(&report).unwrap();
                let back: Report = serde_json::from_str(&json).unwrap();
                prop_assert_eq!(serde_json::to_string(&back).unwrap(), json);
            }

            /// Wherever a finding came from, it ends up under one of its
            /// lens's categories, and one it already had is kept.
            #[test]
            fn placed_findings_use_a_registered_category(
                mut findings in prop::collection::vec(finding(), 0..6),
                categories in prop::sample::subsequence(Category::ALL.to_vec(), 1..4),
            ) {
                let before: Vec<Category> = findings.iter().map(|f| f.category).collect();
                place(&mut findings, &categories);
                for (f, was) in findings.iter().zip(before) {
                    prop_assert!(categories.contains(&f.category));
                    if categories.contains(&was) {
                        prop_assert_eq!(f.category, was);
                    }
                }
            }
        }
    }
}
