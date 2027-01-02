//! What the CLI prints: the overview, findings, lenses and package managers, with colour on a terminal.

use std::collections::BTreeMap;
use std::io::IsTerminal;

use lenstica_lens::{Finding, Severity};

use crate::config::Config;
use crate::duration::{DAY, HOUR, MINUTE};
use crate::i18n::t;
use crate::lenses::store::RunResult;
use crate::managers::Action;
use crate::paths::tilde;
use crate::undo::{Outcome, Undone};
use crate::{config, lenses, managers, prompt};

pub(crate) fn ago(t: chrono::DateTime<chrono::Utc>) -> String {
    let secs = (chrono::Utc::now() - t).num_seconds().max(0);
    match secs {
        s if s < 60 => "just now".to_string(),
        s if s < HOUR => format!("{} min ago", s / MINUTE),
        s if s < DAY => format!("{} h ago", s / HOUR),
        s => format!("{} days ago", s / DAY),
    }
}

pub(crate) fn severity_tag(s: &Style, sev: Severity) -> String {
    match sev {
        Severity::Critical => s.paint("1;31", "CRITICAL"),
        Severity::High => s.red("HIGH    "),
        Severity::Medium => s.yellow("MEDIUM  "),
        Severity::Low => s.dim("LOW     "),
        Severity::Info => s.dim("INFO    "),
    }
}

pub(crate) fn where_label(f: &Finding) -> String {
    match f.locations.len() {
        0 => String::new(),
        1 => f.locations[0].label.clone(),
        n => format!("{} (+{} more)", f.locations[0].label, n - 1),
    }
}

pub(crate) fn print_overview(cfg: &Config, results: &BTreeMap<String, RunResult>) {
    let s = Style::detect();
    println!(
        "{} minimum release age {} days  {}",
        s.bold("Lenstica"),
        cfg.min_days,
        s.dim(&format!("({})", tilde(&config::path())))
    );
    println!();
    let registry = lenses::registry(cfg);
    let width = registry
        .iter()
        .map(|r| r.lens.title().chars().count())
        .max()
        .unwrap_or(0);
    for r in &registry {
        let title = pad(r.lens.title(), width);
        match results.get(r.id()) {
            _ if !lenses::enabled(cfg, r) => {
                println!("  {} {}  {}", s.dim("-"), s.dim(&title), s.dim("off"));
            }
            None => println!("  {} {}  {}", s.dim("…"), title, s.dim("not run yet")),
            Some(res) => {
                let alerts = res
                    .findings
                    .iter()
                    .filter(|f| lenses::is_alert(cfg, f))
                    .count();
                let mark = if res.error.is_some() {
                    s.red("!")
                } else if alerts > 0 {
                    s.red("✗")
                } else {
                    s.green("✓")
                };
                println!(
                    "  {mark} {title}  {}  {}",
                    res.status_text(),
                    s.dim(&ago(res.ran_at))
                );
            }
        }
    }
    println!();
    let mut alerts: Vec<&Finding> = results
        .values()
        .flat_map(|r| &r.findings)
        .filter(|f| lenses::is_alert(cfg, f))
        .collect();
    alerts.sort_by(|a, b| lenses::by_severity(a, b));
    if alerts.is_empty() {
        println!(
            "{}",
            s.green(&format!(
                "Nothing at {} or above needs attention.",
                lenses::threshold(cfg).label()
            ))
        );
        return;
    }
    for f in alerts.iter().take(15) {
        println!(
            "  {} {}  {}",
            severity_tag(&s, f.severity),
            f.title,
            s.dim(&where_label(f))
        );
    }
    if alerts.len() > 15 {
        println!("  {}", s.dim(&format!("… {} more", alerts.len() - 15)));
    }
    println!();
    println!(
        "{} need attention. Details and fixes: `lenstica findings` or `lenstica window`.",
        s.red(&format!("{}", alerts.len()))
    );
}

pub(crate) fn print_findings_detail(list: &[&Finding]) {
    let s = Style::detect();
    for f in list {
        println!("{} {}", severity_tag(&s, f.severity), s.bold(&f.title));
        for line in f.detail.lines().take(6) {
            println!("         {}", s.dim(line));
        }
        for loc in f.locations.iter().take(3) {
            println!("         at {}", loc.label);
        }
        if f.locations.len() > 3 {
            println!(
                "         {}",
                s.dim(&format!("… and {} more places", f.locations.len() - 3))
            );
        }
        if !f.remedy.is_empty() {
            println!("         {} {}", s.green("→"), f.remedy);
        }
        if let Some(link) = f.links.first() {
            println!("         {}", s.dim(link));
        }
        if let Some(fix) = prompt::fix_command(f) {
            println!("         {}", s.dim(&format!("fix: {fix}")));
        }
        println!();
    }
}

pub(crate) fn print_lenses(cfg: &Config) {
    let s = Style::detect();
    let results = lenses::store::load();
    for r in lenses::registry(cfg) {
        let on = lenses::enabled(cfg, &r);
        let state = if on { s.green("on ") } else { s.dim("off") };
        let categories: Vec<&str> = r.lens.categories().iter().map(|c| c.title()).collect();
        let every = lenses::interval(cfg, &r).as_secs() / 60;
        let last = results
            .get(r.id())
            .map_or_else(|| "never run".to_string(), |res| ago(res.ran_at));
        println!(
            "{state} {}  {}",
            s.bold(&format!("{:<18}", r.id())),
            s.dim(&format!(
                "{} · {} · every {every} min · {last}",
                categories.join(", "),
                r.origin.label()
            ))
        );
        println!("    {}", r.lens.description());
        if let Some(third) = r.lens.third_party() {
            println!("    {}", s.dim(&format!("Third party: {third}")));
        }
    }
    println!();
    println!(
        "{}",
        s.dim("Turn one on or off with `[lenses.<id>] enabled = true` or `false`; add tools under `[[external]]` (see the settings file).")
    );
}

pub(crate) struct Style {
    enabled: bool,
}

impl Style {
    pub(crate) fn detect() -> Self {
        Self {
            enabled: std::io::stdout().is_terminal() && std::env::var_os("NO_COLOR").is_none(),
        }
    }
    pub(crate) fn paint(&self, code: &str, text: &str) -> String {
        if self.enabled {
            format!("\x1b[{code}m{text}\x1b[0m")
        } else {
            text.to_string()
        }
    }
    pub(crate) fn green(&self, t: &str) -> String {
        self.paint("32", t)
    }
    pub(crate) fn red(&self, t: &str) -> String {
        self.paint("31", t)
    }
    pub(crate) fn yellow(&self, t: &str) -> String {
        self.paint("33", t)
    }
    pub(crate) fn dim(&self, t: &str) -> String {
        self.paint("2", t)
    }
    pub(crate) fn bold(&self, t: &str) -> String {
        self.paint("1", t)
    }
}

pub(crate) fn pad(text: &str, width: usize) -> String {
    let len = text.chars().count();
    format!("{text}{}", " ".repeat(width.saturating_sub(len)))
}

pub(crate) fn print_outcomes(outcomes: &[managers::Outcome], days: u32, dry_run: bool) {
    let s = Style::detect();
    if outcomes.is_empty() {
        println!("No supported package manager found on PATH.");
        return;
    }
    let name_w = outcomes.iter().map(|o| o.name.len()).max().unwrap_or(0);
    for o in outcomes {
        let (mark, text) = match &o.action {
            Action::Changed { from, to } => (
                s.green("✓"),
                format!("{} → {to}", from.as_deref().unwrap_or("not set")),
            ),
            Action::WouldChange { from, to } => (
                s.yellow("~"),
                format!("would set {} → {to}", from.as_deref().unwrap_or("not set")),
            ),
            Action::Unchanged => (s.dim("="), "already set".to_string()),
            Action::Skipped { reason } => (s.yellow("⚠"), format!("skipped: {reason}")),
            Action::Failed { error } => (s.red("✗"), format!("failed: {error}")),
        };
        println!(
            "  {mark} {}  {}  {}",
            pad(o.name, name_w),
            text,
            s.dim(&o.location)
        );
    }
    if !dry_run {
        println!();
        println!(
            "Every package manager above now refuses versions newer than {days} days, unless marked otherwise."
        );
    }
}

pub(crate) fn print_undone(done: &[Undone]) {
    let s = Style::detect();
    if done.is_empty() {
        println!("Lenstica has changed no settings of your tools.");
        return;
    }
    let shown = |v: &Option<String>| v.clone().unwrap_or_else(|| "not set".to_string());
    for u in done {
        let (mark, text) = match &u.outcome {
            Outcome::Undone { from, to } => {
                (s.green("✓"), format!("{} → {}", shown(from), shown(to)))
            }
            Outcome::WouldUndo { from, to } => (
                s.yellow("~"),
                format!("would put back {} → {}", shown(from), shown(to)),
            ),
            Outcome::ChangedSince { now } => (
                s.dim("="),
                format!("changed since, left as it is: {}", shown(now)),
            ),
            Outcome::Unsure { now } => (
                s.yellow("?"),
                format!(
                    "{now}, most likely set by an earlier Lenstica: `lenstica undo {}` puts it back",
                    u.setting
                ),
            ),
            Outcome::Failed { error } => (s.red("✗"), format!("failed: {error}")),
        };
        println!(
            "  {mark} {} {}  {text}  {}",
            u.name,
            s.dim(u.key),
            s.dim(&u.file)
        );
    }
}

pub(crate) fn print_managers() {
    const EXAMPLE_DAYS: u32 = 7;
    let s = Style::detect();
    println!("{}", s.bold("Configured by Lenstica:"));
    for m in managers::all() {
        let spec = m.spec();
        println!(
            "  {:<7} {:<26} {}  {}",
            spec.id.as_str(),
            spec.setting,
            s.dim(&format!("needs ≥ {}", spec.min_version)),
            s.dim(&format!("{EXAMPLE_DAYS} days = {}", m.target(EXAMPLE_DAYS)))
        );
        if !Config::default().is_enabled(spec.id) {
            let why = t!(&format!("settings.catch.{}", spec.id));
            println!(
                "          {}",
                s.dim(&format!("only if you choose it: {why}"))
            );
        }
    }
    println!();
    println!("{}", s.bold("Detected, but not configurable:"));
    for u in managers::UNSUPPORTED {
        println!("  {:<9} {}", u.id, s.dim(u.note));
    }
}
