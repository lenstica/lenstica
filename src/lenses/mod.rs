//! The lens registry and runner.
//!
//! Every check is a [`Lens`] from the `lenstica-lens` crate: built in
//! (this module), compiled in from a plugin crate (`lenstica-secrets`), or an
//! external tool declared under `[[external]]`. All of them produce the same
//! [`Finding`]s, which [`store`] keeps and notifies, and which the CLI, the
//! menu and the window display without knowing which lens made them.

mod age;
mod agents;
mod aikido;
mod cvss;
mod deprecated;
mod external;
mod homebrew;
mod managers;
mod osv;
pub mod ports;
mod projects;
mod safe_chain;
mod scripts;
pub mod shared;
pub(crate) mod software;
pub mod store;

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::panic::{self, AssertUnwindSafe};
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, anyhow, bail};
use lenstica_lens::{Context, Finding, Lens, Severity};

use crate::config::Config;
use crate::managers::Ctx;
use crate::paths;
use store::RunResult;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    Builtin,
    /// Compiled in from a separate crate implementing the lens API.
    Plugin,
    External,
}

impl Origin {
    pub fn label(self) -> &'static str {
        match self {
            Origin::Builtin => "built-in",
            Origin::Plugin => "plugin crate",
            Origin::External => "external tool",
        }
    }
}

/// Which settings section supplies a lens's defaults.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    /// `[monitor]`: package-manager settings and project files.
    Settings,
    /// `[audit]`: everything that looks at locked and installed packages.
    Dependencies,
    Other,
}

#[derive(Clone)]
pub struct Registered {
    pub lens: Arc<dyn Lens>,
    pub origin: Origin,
    pub group: Group,
}

impl Registered {
    pub fn id(&self) -> &str {
        self.lens.id()
    }
}

fn builtin(lens: impl Lens + 'static, group: Group) -> Registered {
    Registered {
        lens: Arc::new(lens),
        origin: Origin::Builtin,
        group,
    }
}

/// Every lens, in display order, each holding the settings it runs with.
pub fn registry(cfg: &Config) -> Vec<Registered> {
    let shared = Arc::new(cfg.clone());
    let mut all = vec![
        builtin(managers::Managers::new(shared.clone()), Group::Settings),
        builtin(
            projects::ProjectSettings::new(shared.clone()),
            Group::Settings,
        ),
        builtin(age::PackageAge::new(shared.clone()), Group::Dependencies),
        builtin(osv::Vulnerabilities::new(&cfg.audit), Group::Dependencies),
        builtin(aikido::AikidoMalware::new(&cfg.audit), Group::Dependencies),
        builtin(
            deprecated::Deprecated::new(shared.clone()),
            Group::Dependencies,
        ),
        builtin(software::SoftwareAge::new(shared), Group::Other),
        builtin(scripts::InstallScripts::new(cfg), Group::Settings),
        builtin(homebrew::HomebrewUpdates::new(cfg), Group::Settings),
        builtin(safe_chain::SafeChain, Group::Other),
        builtin(agents::AgentInstructions, Group::Other),
        builtin(ports::ListeningPorts, Group::Other),
    ];
    // Plugin crates: each one is a dependency implementing `lenstica_lens::Lens`,
    // registered here behind its feature.
    #[cfg(feature = "secrets")]
    all.push(Registered {
        lens: Arc::new(lenstica_secrets::Secrets),
        origin: Origin::Plugin,
        group: Group::Other,
    });
    all.extend(external::from_config(cfg));
    all
}

/// The lenses registered with a category, on or off, in display order.
#[cfg_attr(not(feature = "tray"), allow(dead_code))] // only the app uses it
pub fn in_category(all: &[Registered], category: lenstica_lens::Category) -> Vec<&Registered> {
    all.iter()
        .filter(|r| r.lens.categories().contains(&category))
        .collect()
}

pub fn find(cfg: &Config, id: &str) -> Result<Registered> {
    let all = registry(cfg);
    let known: Vec<String> = all.iter().map(|r| r.id().to_string()).collect();
    all.into_iter()
        .find(|r| r.id() == id)
        .with_context(|| format!("unknown lens `{id}` (known: {})", known.join(", ")))
}

fn own_settings<'a>(cfg: &'a Config, id: &str) -> Option<&'a toml::Table> {
    cfg.lenses.get(id)
}

pub fn enabled(cfg: &Config, r: &Registered) -> bool {
    if let Some(on) = own_settings(cfg, r.id())
        .and_then(|t| t.get("enabled"))
        .and_then(toml::Value::as_bool)
    {
        return on;
    }
    // A lens that relies on a third party is off until the user turns it on.
    if r.lens.third_party().is_some() {
        return false;
    }
    match r.group {
        Group::Dependencies => cfg.audit.enabled,
        _ => true,
    }
}

pub fn interval(cfg: &Config, r: &Registered) -> Duration {
    if let Some(m) = own_settings(cfg, r.id())
        .and_then(|t| t.get("interval_minutes"))
        .and_then(toml::Value::as_integer)
    {
        // At least a minute, at most a year: a huge value mustn't wrap to a tiny one.
        let minutes = u64::try_from(m).unwrap_or(1).clamp(1, 365 * 24 * 60);
        return Duration::from_secs(minutes * 60);
    }
    match r.group {
        Group::Settings => cfg.interval(),
        Group::Dependencies => cfg.audit_interval(),
        Group::Other => r.lens.default_interval(),
    }
}

/// The lens's `[lenses.<id>]` table as JSON, for [`Context::settings`].
fn settings_json(cfg: &Config, id: &str) -> serde_json::Value {
    own_settings(cfg, id)
        .and_then(|t| serde_json::to_value(t).ok())
        .unwrap_or_else(|| serde_json::Value::Object(Default::default()))
}

pub fn parse_severity(s: &str) -> Option<Severity> {
    Some(match s.trim().to_ascii_lowercase().as_str() {
        "info" => Severity::Info,
        "low" => Severity::Low,
        "medium" | "moderate" => Severity::Medium,
        "high" => Severity::High,
        "critical" => Severity::Critical,
        _ => return None,
    })
}

/// The lowest severity that counts as a problem.
pub fn threshold(cfg: &Config) -> Severity {
    parse_severity(&cfg.monitor.alert_severity).unwrap_or(Severity::Medium)
}

/// The lowest severity that is notified (`monitor.notify_severity`, else the alert threshold).
pub fn notify_threshold(cfg: &Config) -> Severity {
    parse_severity(&cfg.monitor.notify_severity).unwrap_or_else(|| threshold(cfg))
}

/// Whether this lens's findings are notified (`[lenses.<id>] notify`).
pub fn notifies(cfg: &Config, id: &str) -> bool {
    own_settings(cfg, id)
        .and_then(|t| t.get("notify"))
        .and_then(toml::Value::as_bool)
        .unwrap_or(true)
}

pub fn is_alert(cfg: &Config, f: &Finding) -> bool {
    f.severity >= threshold(cfg)
}

/// Most severe first, then by title: the order every list of findings uses.
pub fn by_severity(a: &Finding, b: &Finding) -> Ordering {
    b.severity
        .cmp(&a.severity)
        .then_with(|| a.title.cmp(&b.title))
}

/// The ids of the lenses that exist and are turned on.
pub fn enabled_ids(cfg: &Config) -> BTreeSet<String> {
    registry(cfg)
        .iter()
        .filter(|r| enabled(cfg, r))
        .map(|r| r.id().to_string())
        .collect()
}

/// Stored results of the lenses that exist and are turned on: what the CLI,
/// the menu, the window and MCP all show.
pub fn live_results<'a>(
    cfg: &Config,
    results: &'a BTreeMap<String, RunResult>,
) -> impl Iterator<Item = &'a RunResult> {
    let enabled = enabled_ids(cfg);
    results.values().filter(move |r| enabled.contains(&r.id))
}

/// Build what a lens sees and hand it to `f`.
fn with_context<T>(cfg: &Config, id: &str, offline: bool, f: impl FnOnce(&Context) -> T) -> T {
    let ctx = Ctx::new(cfg);
    let roots = shared::roots(cfg, &ctx.search);
    let settings = settings_json(cfg, id);
    let exclude = cfg.exclude();
    let global = cfg.audit.global;
    let inventory =
        || shared::inventory(cfg, &ctx, &roots.paths, global).map(|inv| inv.api.clone());
    let mut cx = Context::new(
        cfg.min_days,
        &roots.paths,
        &exclude,
        &ctx.search,
        paths::state_dir()
            .join("lenses")
            .join(lenstica_lens::key_part(id)),
        &settings,
        &inventory,
    );
    cx.offline = offline;
    f(&cx)
}

/// Run one lens now and record the result.
pub fn run(cfg: &Config, r: &Registered, offline: bool) -> RunResult {
    let started = Instant::now();
    let outcome = with_context(cfg, r.id(), offline, |cx| {
        std::fs::create_dir_all(&cx.state_dir)
            .with_context(|| format!("cannot create {}", cx.state_dir.display()))?;
        // A panicking lens is reported as failed rather than vanishing.
        panic::catch_unwind(AssertUnwindSafe(|| r.lens.run(cx)))
            .unwrap_or_else(|_| Err(anyhow!("the lens crashed")))
    });
    let result = RunResult::new(r, outcome, started.elapsed());
    if let Err(e) = store::record(&result) {
        eprintln!("lenstica: {e:#}");
    }
    result
}

/// Whether a lens last run at `last` is due again, by the wall clock (time
/// asleep counts, so a laptop that slept past an interval runs it at once).
pub fn is_due(
    cfg: &Config,
    r: &Registered,
    last: Option<chrono::DateTime<chrono::Utc>>,
    now: chrono::DateTime<chrono::Utc>,
) -> bool {
    last.is_none_or(|t| (now - t).to_std().unwrap_or_default() >= interval(cfg, r))
}

/// The enabled lenses (of `only`, when given) that are due, or all of them with `force`.
pub fn due(cfg: &Config, force: bool, only: &[String]) -> Vec<Registered> {
    let saved = store::load();
    let now = chrono::Utc::now();
    registry(cfg)
        .into_iter()
        .filter(|r| enabled(cfg, r))
        .filter(|r| only.is_empty() || only.iter().any(|o| o == r.id()))
        .filter(|r| force || is_due(cfg, r, saved.get(r.id()).map(|last| last.ran_at), now))
        .collect()
}

/// Run every enabled lens that is due (or all of them with `force`), in parallel.
pub fn run_due(cfg: &Config, force: bool, only: &[String], offline: bool) -> Vec<RunResult> {
    run_all(cfg, &due(cfg, force, only), offline)
}

/// Run these lenses now, in parallel.
pub fn run_all(cfg: &Config, lenses: &[Registered], offline: bool) -> Vec<RunResult> {
    std::thread::scope(|s| {
        let handles: Vec<_> = lenses
            .iter()
            .map(|r| s.spawn(move || run(cfg, r, offline)))
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().unwrap_or_else(|e| panic::resume_unwind(e)))
            .collect()
    })
}

/// Fix one finding through the lens that reported it, then re-run that lens.
/// Returns what was done and the new result.
pub fn fix(cfg: &Config, lens_id: &str, key: &str) -> Result<(String, RunResult)> {
    let r = find(cfg, lens_id)?;
    let finding = store::load()
        .get(lens_id)
        .and_then(|res| res.findings.iter().find(|f| f.key == key).cloned())
        .with_context(|| format!("no current finding `{key}` from {lens_id}"))?;
    if !finding.fixable {
        bail!(
            "`{}` cannot be fixed automatically: {}",
            finding.title,
            finding.remedy
        );
    }
    let done = with_context(cfg, lens_id, false, |cx| {
        panic::catch_unwind(AssertUnwindSafe(|| r.lens.fix(cx, &finding)))
            .unwrap_or_else(|_| Err(anyhow!("the fix crashed")))
    })?;
    Ok((done, run(cfg, &r, false)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_lens_has_a_category_and_third_parties_are_opt_in() {
        let cfg = Config::default();
        for r in registry(&cfg) {
            assert!(
                !r.lens.categories().is_empty(),
                "{} has no category",
                r.id()
            );
            assert_eq!(
                enabled(&cfg, &r),
                r.lens.third_party().is_none(),
                "{} on by default",
                r.id()
            );
        }
        let off: Vec<String> = registry(&cfg)
            .iter()
            .filter(|r| !enabled(&cfg, r))
            .map(|r| r.id().to_string())
            .collect();
        assert_eq!(off, ["vulnerabilities", "aikido-malware", "safe-chain"]);
    }

    /// A lens runs on the settings it was built with, never reading the
    /// settings file itself: Homebrew, looked for on an empty PATH, is absent.
    #[test]
    fn a_lens_runs_on_the_settings_it_was_given() {
        let cfg = Config::default();
        let r = find(&cfg, "homebrew-updates").unwrap();
        let settings = serde_json::json!({});
        let exclude = lenstica_lens::Exclude::default();
        let inventory = || -> Result<Arc<lenstica_lens::Inventory>> { bail!("not needed") };
        let cx = Context::new(
            cfg.min_days,
            &[],
            &exclude,
            std::ffi::OsStr::new(""),
            std::env::temp_dir(),
            &settings,
            &inventory,
        );
        assert_eq!(
            r.lens.run(&cx).unwrap().summary,
            "Homebrew is not installed"
        );
    }

    #[test]
    fn a_third_party_lens_turns_on_in_its_own_settings() {
        let cfg: Config = toml::from_str("[lenses.vulnerabilities]\nenabled = true").unwrap();
        let osv = find(&cfg, "vulnerabilities").unwrap();
        assert!(enabled(&cfg, &osv));
    }

    #[test]
    fn the_window_names_categories_and_topics_as_the_lens_api_does() {
        // The window's English messages repeat these, so a translation has them to start from.
        let en = include_str!("../../i18n/en.json");
        for c in lenstica_lens::Category::ALL {
            assert!(
                en.contains(&format!("\"{}\"", c.title())),
                "{} title",
                c.id()
            );
            assert!(
                en.contains(&format!("\"{}\"", c.description())),
                "{} description",
                c.id()
            );
            for (id, title) in c.topics() {
                assert!(
                    en.contains(&format!("{id}: \"{title}\""))
                        || en.contains(&format!("\"{id}\": \"{title}\"")),
                    "topic {id}"
                );
            }
        }
    }

    #[test]
    fn stored_findings_from_before_categories_still_load() {
        let old = r#"{"key":"vuln|npm|x|1","severity":"high","category":"vulnerability","title":"t","lens":"vulnerabilities"}"#;
        let f: Finding = serde_json::from_str(old).unwrap();
        assert_eq!(
            (f.category, f.topic.as_str()),
            (lenstica_lens::Category::Packages, "")
        );
    }

    /// The README's table of lenses and the registry agree, so a new lens is
    /// documented and a documented one exists.
    #[test]
    fn the_readme_lists_every_lens() {
        let readme = include_str!("../../README.md");
        let table = readme.split("## Lenses").nth(1).expect("a Lenses section");
        let documented: BTreeSet<&str> = table
            .lines()
            .skip_while(|l| !l.starts_with('|'))
            .take_while(|l| l.starts_with('|'))
            .filter_map(|l| l.split('|').nth(2)?.split('`').nth(1))
            .collect();
        let cfg = Config::default();
        let registered: BTreeSet<String> =
            registry(&cfg).iter().map(|r| r.id().to_string()).collect();
        let mut expected: BTreeSet<String> = documented.iter().map(|s| s.to_string()).collect();
        if !cfg!(feature = "secrets") {
            expected.remove("secrets");
        }
        assert_eq!(registered, expected);
        // Lenses marked * rely on a third party, exactly as the registry says.
        for r in registry(&cfg) {
            let starred = table.contains(&format!("`{}`\\*", r.id()));
            assert_eq!(starred, r.lens.third_party().is_some(), "{}", r.id());
        }
    }

    mod properties {
        use super::*;
        use proptest::prelude::*;

        proptest! {
            /// Severities in settings and MCP arguments read in any case,
            /// with spaces around; nothing else is a severity.
            #[test]
            fn severities_read_in_any_case(
                which in 0usize..5,
                upper in prop::collection::vec(any::<bool>(), 8),
                pad in "[ \t]{0,2}",
            ) {
                let sev = [Severity::Info, Severity::Low, Severity::Medium, Severity::High, Severity::Critical][which];
                let written: String = sev
                    .label()
                    .chars()
                    .zip(upper.iter().cycle())
                    .map(|(c, &u)| if u { c.to_ascii_uppercase() } else { c })
                    .collect();
                prop_assert_eq!(parse_severity(&format!("{pad}{written}{pad}")), Some(sev));
            }

            #[test]
            fn other_words_are_not_severities(word in "[a-z]{0,10}") {
                let known = ["info", "low", "medium", "moderate", "high", "critical"];
                prop_assert_eq!(parse_severity(&word).is_some(), known.contains(&word.as_str()));
            }
        }
    }
}
