//! The interface every Lenstica lens implements.
//!
//! Lenstica runs a set of independent lenses (package-manager settings,
//! too-new packages, known vulnerabilities, exposed secrets, ...). Each one
//! returns [`Finding`]s in this one format, and everything that shows results
//! (the menu bar app, the window, notifications, `lenstica findings`) works
//! from findings alone, so a new lens appears everywhere without UI changes.
//!
//! There are three ways to add one:
//!
//! - **A Rust crate**: depend on this crate, implement [`Lens`], and add the
//!   lens to Lenstica's registry (`src/lenses/mod.rs`) behind a feature.
//! - **Any executable**: declare it in `lenstica.toml` under `[[external]]` with
//!   `format = "lenstica"` and print a [`Report`] as JSON on stdout.
//! - **An existing scanner** (gitleaks, osv-scanner, trufflehog): declare it
//!   under `[[external]]` with its own `format`, and Lenstica translates.
//!
//! Every lens registers with one or more [`Category`]s, which organise the
//! window and the menu bar menu. Findings must never carry secret values: name
//! the file, the setting and the kind of credential, not its contents.

use std::collections::BTreeMap;
use std::error::Error as StdError;
use std::ffi::OsStr;
use std::fmt;
use std::path::{MAIN_SEPARATOR, Path, PathBuf};
use std::str::FromStr;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use anyhow::Context as _;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

pub use anyhow::{Error, Result};

pub mod locations;
pub mod walk;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    /// Worth knowing; not a problem.
    Info,
    Low,
    Medium,
    High,
    Critical,
}

impl Severity {
    /// Every severity, lowest first.
    pub const ALL: [Severity; 5] = [
        Severity::Info,
        Severity::Low,
        Severity::Medium,
        Severity::High,
        Severity::Critical,
    ];

    /// Low and above: counted as findings rather than information. Whether a
    /// problem also turns the menu bar icon orange and fails `lenstica check`
    /// is up to the user's `monitor.alert_severity`.
    pub fn is_problem(self) -> bool {
        self >= Severity::Low
    }

    pub fn label(self) -> &'static str {
        match self {
            Severity::Info => "info",
            Severity::Low => "low",
            Severity::Medium => "medium",
            Severity::High => "high",
            Severity::Critical => "critical",
        }
    }
}

/// A severity as people write it: any case, spaces around, and `moderate`
/// (the word some advisories use) for medium.
impl FromStr for Severity {
    type Err = ParseSeverityError;

    fn from_str(s: &str) -> Result<Self, ParseSeverityError> {
        let word = s.trim().to_ascii_lowercase();
        if word == "moderate" {
            return Ok(Severity::Medium);
        }
        Severity::ALL
            .into_iter()
            .find(|sev| sev.label() == word)
            .ok_or_else(|| ParseSeverityError(s.to_string()))
    }
}

/// A word that is not a severity.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseSeverityError(String);

impl fmt::Display for ParseSeverityError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "unknown severity `{}` (info, low, medium, high or critical)",
            self.0
        )
    }
}

impl std::error::Error for ParseSeverityError {}

/// What a lens looks at. The window's sidebar and the menu bar menu are
/// organised by category; every lens registers with one or more
/// ([`Lens::categories`]), and every finding names one. Read with
/// [`FromStr`], so the names from before there were categories still work.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase", try_from = "String")]
#[non_exhaustive]
pub enum Category {
    Agents,
    Packages,
    Software,
    Secrets,
    Malware,
    Network,
    Privacy,
}

/// Well-known topics: the kinds of problem within a category, offered as
/// filters in the window ([`Category::topics`]). A lens may use others.
pub mod topic {
    pub const PROMPT_INJECTION: &str = "prompt-injection";
    pub const HIDDEN_TEXT: &str = "hidden-text";
    pub const PERMISSIONS: &str = "permissions";
    /// Agent instructions or settings that break rules you set (no lens reports it yet).
    pub const RULES_VIOLATIONS: &str = "rules-violations";
    pub const MCP: &str = "mcp";
    pub const COOLDOWN: &str = "cooldown";
    pub const INSTALL_SCRIPTS: &str = "install-scripts";
    pub const VULNERABILITIES: &str = "vulnerabilities";
    pub const DEPRECATED: &str = "deprecated";
    pub const TOO_NEW: &str = "too-new";
    /// Installed software far behind its current release (no lens reports it yet).
    pub const OUTDATED: &str = "outdated";
    pub const AUTO_UPDATES: &str = "auto-updates";
    pub const EXPOSED: &str = "exposed";
    pub const LEAKED: &str = "leaked";
    pub const TELEMETRY: &str = "telemetry";
    pub const OPEN_PORTS: &str = "open-ports";
}

impl Category {
    /// Every category, in display order.
    pub const ALL: [Category; 7] = [
        Category::Agents,
        Category::Packages,
        Category::Software,
        Category::Secrets,
        Category::Malware,
        Category::Network,
        Category::Privacy,
    ];

    /// The id used in settings, reports and `--category`: `agents`.
    pub fn id(self) -> &'static str {
        match self {
            Category::Agents => "agents",
            Category::Packages => "packages",
            Category::Software => "software",
            Category::Secrets => "secrets",
            Category::Malware => "malware",
            Category::Network => "network",
            Category::Privacy => "privacy",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Category::Agents => "AI agents",
            Category::Packages => "Packages",
            Category::Software => "Software",
            Category::Secrets => "Secrets",
            Category::Malware => "Malware",
            Category::Network => "Network",
            Category::Privacy => "Privacy",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Category::Agents => "What your coding agents load, and the permissions they run with.",
            Category::Packages => "Your dependencies and the package managers that install them.",
            Category::Software => "Installed tools and apps, and how they update.",
            Category::Secrets => {
                "Credentials on disk or in code that a malicious package could read."
            }
            Category::Malware => {
                "Known malicious packages, and protection against installing them."
            }
            Category::Network => {
                "Programs on this machine that others on your network could reach."
            }
            Category::Privacy => "Tools that report on you: telemetry and tracking.",
        }
    }

    /// The well-known topics within this category, as (id, title), in order.
    pub fn topics(self) -> &'static [(&'static str, &'static str)] {
        use topic::{
            AUTO_UPDATES, COOLDOWN, DEPRECATED, EXPOSED, HIDDEN_TEXT, INSTALL_SCRIPTS, LEAKED, MCP,
            OPEN_PORTS, OUTDATED, PERMISSIONS, PROMPT_INJECTION, RULES_VIOLATIONS, TELEMETRY,
            TOO_NEW, VULNERABILITIES,
        };
        match self {
            Category::Agents => &[
                (PROMPT_INJECTION, "Prompt injection"),
                (HIDDEN_TEXT, "Hidden text"),
                (PERMISSIONS, "Elevated permissions"),
                (RULES_VIOLATIONS, "Rules violations"),
                (MCP, "MCP servers"),
            ],
            // Cooldown: the package managers' settings; Too new: packages
            // published within it.
            Category::Packages => &[
                (COOLDOWN, "Cooldown"),
                (TOO_NEW, "Too new"),
                (INSTALL_SCRIPTS, "Install scripts"),
                (VULNERABILITIES, "Vulnerabilities"),
                (DEPRECATED, "Deprecated"),
            ],
            Category::Software => &[
                (TOO_NEW, "Too new"),
                (OUTDATED, "Outdated"),
                (AUTO_UPDATES, "Auto updates"),
            ],
            Category::Secrets => &[(EXPOSED, "Exposed"), (LEAKED, "Leaked")],
            Category::Privacy => &[(TELEMETRY, "Telemetry")],
            Category::Network => &[(OPEN_PORTS, "Open ports")],
            Category::Malware => &[],
        }
    }
}

/// An id or an older name, in any case: `agents`, `Secret`.
impl FromStr for Category {
    type Err = ParseCategoryError;

    fn from_str(s: &str) -> Result<Self, ParseCategoryError> {
        // The older names are what findings said before there were categories.
        Ok(match s.trim().to_ascii_lowercase().as_str() {
            "agents" | "agent" => Category::Agents,
            "packages" | "cooldown" | "vulnerability" | "deprecated" | "settings" => {
                Category::Packages
            }
            "software" => Category::Software,
            "secrets" | "secret" => Category::Secrets,
            "malware" => Category::Malware,
            "network" => Category::Network,
            "privacy" | "telemetry" => Category::Privacy,
            _ => return Err(ParseCategoryError(s.to_string())),
        })
    }
}

impl TryFrom<String> for Category {
    type Error = ParseCategoryError;

    fn try_from(s: String) -> Result<Self, ParseCategoryError> {
        s.parse()
    }
}

/// A name that is no category, kept as written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseCategoryError(String);

impl fmt::Display for ParseCategoryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let ids: Vec<&str> = Category::ALL.iter().map(|c| c.id()).collect();
        write!(
            f,
            "unknown category `{}` (one of {})",
            self.0,
            ids.join(", ")
        )
    }
}

impl StdError for ParseCategoryError {}

/// Where a finding is. `label` is for display (`~/code/app/.env`, `npm -g`);
/// `path`, when set, is a file the UI can open.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Location {
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
}

impl Location {
    /// A place with no file to open: `npm -g`, `and 3 more copies`.
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            path: None,
            line: None,
        }
    }

    pub fn file(label: impl Into<String>, path: impl Into<PathBuf>) -> Self {
        Self {
            label: label.into(),
            path: Some(path.into()),
            line: None,
        }
    }

    /// The line within the file, when known.
    pub fn line(mut self, line: impl Into<Option<u32>>) -> Self {
        self.line = line.into();
        self
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Finding {
    /// Stable identity within its lens. A finding is notified once per key,
    /// so include whatever makes it a *different* problem (a package version,
    /// a value that changed) and nothing that changes on its own (an age).
    pub key: String,
    pub severity: Severity,
    pub category: Category,
    /// The kind of problem within the category: one of [`Category::topics`]
    /// when one fits (`cooldown`, `prompt-injection`), or empty.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub topic: String,
    pub title: String,
    /// What a list calls it, kept short ("left-pad 1.3.0"); the title when empty.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// A few words a list shows beside the name ("2 days", "3 vulnerabilities").
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub aside: String,
    #[serde(default)]
    pub detail: String,
    #[serde(default)]
    pub locations: Vec<Location>,
    /// What to do about it.
    #[serde(default)]
    pub remedy: String,
    #[serde(default)]
    pub links: Vec<String>,
    /// [`Lens::fix`] can resolve it.
    #[serde(default)]
    pub fixable: bool,
    /// Filled in by Lenstica: the id of the lens that produced it.
    /// (`checker` in reports from before lenses were called lenses.)
    #[serde(default, alias = "checker")]
    pub lens: String,
}

impl Finding {
    pub fn new(
        key: impl Into<String>,
        severity: Severity,
        category: Category,
        title: impl Into<String>,
    ) -> Self {
        Self {
            key: key.into(),
            severity,
            category,
            topic: String::new(),
            title: title.into(),
            name: String::new(),
            aside: String::new(),
            detail: String::new(),
            locations: Vec::new(),
            remedy: String::new(),
            links: Vec::new(),
            fixable: false,
            lens: String::new(),
        }
    }

    pub fn topic(mut self, topic: impl Into<String>) -> Self {
        self.topic = topic.into();
        self
    }

    /// How a list shows it: a short name, and a few words beside it.
    pub fn listed(mut self, name: impl Into<String>, aside: impl Into<String>) -> Self {
        self.name = name.into();
        self.aside = aside.into();
        self
    }

    pub fn detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = detail.into();
        self
    }

    pub fn remedy(mut self, remedy: impl Into<String>) -> Self {
        self.remedy = remedy.into();
        self
    }

    pub fn at(mut self, location: Location) -> Self {
        self.locations.push(location);
        self
    }

    pub fn link(mut self, url: impl Into<String>) -> Self {
        self.links.push(url.into());
        self
    }

    pub fn fixable(mut self) -> Self {
        self.fixable = true;
        self
    }
}

/// What one run of a lens produced. Also the JSON an external lens
/// prints with `format = "lenstica"`.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Report {
    #[serde(default)]
    pub findings: Vec<Finding>,
    /// One line for the UI: "6 package managers hold back versions newer than 7 days".
    #[serde(default)]
    pub summary: String,
    /// Things that were checked and are fine, for the window's details pane.
    #[serde(default)]
    pub passing: Vec<String>,
    /// Things the lens changed during this run ("Reset npm min-release-age to 7").
    /// Each is notified.
    #[serde(default)]
    pub actions: Vec<String>,
    /// Files whose change should re-run this lens straight away (the menu
    /// bar app polls them every few seconds), e.g. the configs it enforces.
    #[serde(default)]
    pub watch: Vec<PathBuf>,
}

impl Report {
    pub fn new(findings: Vec<Finding>) -> Self {
        Self {
            findings,
            ..Self::default()
        }
    }

    pub fn summary(mut self, summary: impl Into<String>) -> Self {
        self.summary = summary.into();
        self
    }

    pub fn passing(mut self, passing: Vec<String>) -> Self {
        self.passing = passing;
        self
    }

    pub fn actions(mut self, actions: Vec<String>) -> Self {
        self.actions = actions;
        self
    }

    pub fn watch(mut self, watch: Vec<PathBuf>) -> Self {
        self.watch = watch;
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum Ecosystem {
    Npm,
    Pypi,
    /// Rust crates from crates.io.
    Crates,
}

impl Ecosystem {
    pub fn label(self) -> &'static str {
        match self {
            Ecosystem::Npm => "npm",
            Ecosystem::Pypi => "pypi",
            Ecosystem::Crates => "crates",
        }
    }

    /// The ecosystem name OSV and most advisory databases use.
    pub fn osv_name(self) -> &'static str {
        match self {
            Ecosystem::Npm => "npm",
            Ecosystem::Pypi => "PyPI",
            Ecosystem::Crates => "crates.io",
        }
    }
}

/// A package from a lockfile or a global install, collected once per pass and
/// shared by every lens that looks at dependencies.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Package {
    pub ecosystem: Ecosystem,
    pub name: String,
    pub version: String,
}

/// `npm:react@19.0.0`: one version of one package, as caches key it.
impl fmt::Display for Package {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}:{}@{}",
            self.ecosystem.label(),
            self.name,
            self.version
        )
    }
}

/// A lockfile or a global install.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct Source {
    /// `~/code/app/pnpm-lock.yaml`, or `npm -g`.
    pub label: String,
    pub path: Option<PathBuf>,
    /// Upper bound on when the lockfile last changed (commit time or mtime).
    pub locked_at: Option<SystemTime>,
    pub packages: Vec<Package>,
}

impl Source {
    pub fn new(
        label: impl Into<String>,
        path: Option<PathBuf>,
        locked_at: Option<SystemTime>,
        packages: Vec<Package>,
    ) -> Self {
        Self {
            label: label.into(),
            path,
            locked_at,
            packages,
        }
    }

    pub fn location(&self) -> Location {
        Location {
            label: self.label.clone(),
            path: self.path.clone(),
            line: None,
        }
    }
}

#[derive(Clone, Debug, Default)]
#[non_exhaustive]
pub struct Inventory {
    pub sources: Vec<Source>,
    /// Lockfiles that could not be read, as "path: error".
    pub errors: Vec<String>,
}

impl Inventory {
    pub fn new(sources: Vec<Source>, errors: Vec<String>) -> Self {
        Self { sources, errors }
    }

    /// Every distinct package, with the sources that contain it.
    pub fn by_package(&self) -> BTreeMap<&Package, Vec<&Source>> {
        let mut map: BTreeMap<&Package, Vec<&Source>> = BTreeMap::new();
        for source in &self.sources {
            for package in &source.packages {
                let list = map.entry(package).or_default();
                // Sources are visited in order, so a repeat can only be the last one.
                if !list.last().is_some_and(|s| std::ptr::eq(*s, source)) {
                    list.push(source);
                }
            }
        }
        map
    }
}

/// What Lenstica provides to a lens on each run.
pub struct Context<'a> {
    pub now: SystemTime,
    /// The configured minimum release age.
    pub min_days: u32,
    /// Directories to search (`scan.roots` plus their git worktrees).
    pub roots: &'a [PathBuf],
    /// Folders inside the roots that must not be searched (`scan.exclude`).
    /// A lens walking `roots` itself should skip whatever this matches.
    pub exclude: &'a Exclude,
    /// PATH to find tools with; login agents start with a minimal one.
    pub search_path: &'a OsStr,
    /// A directory of the lens's own for caches and state.
    pub state_dir: PathBuf,
    /// Make no network requests; use caches only.
    pub offline: bool,
    /// The lens's `[lenses.<id>]` table from lenstica.toml, as JSON.
    settings: &'a serde_json::Value,
    inventory: &'a dyn Fn() -> Result<Arc<Inventory>>,
}

impl<'a> Context<'a> {
    /// What a lens sees on one run: `now` is the current time, and the run
    /// is online until `offline` says otherwise.
    pub fn new(
        min_days: u32,
        roots: &'a [PathBuf],
        exclude: &'a Exclude,
        search_path: &'a OsStr,
        state_dir: PathBuf,
        settings: &'a serde_json::Value,
        inventory: &'a dyn Fn() -> Result<Arc<Inventory>>,
    ) -> Self {
        Self {
            now: SystemTime::now(),
            min_days,
            roots,
            exclude,
            search_path,
            state_dir,
            offline: false,
            settings,
            inventory,
        }
    }

    /// The lens's `[lenses.<id>]` settings as its own type. Give the type
    /// `#[serde(default)]` and a `Default`, so missing keys keep theirs;
    /// keys it does not name (`enabled`, `interval_minutes`) are ignored.
    pub fn settings<T: DeserializeOwned>(&self) -> Result<T> {
        T::deserialize(self.settings).context("invalid settings for this lens in lenstica.toml")
    }

    /// Packages from every lockfile under `roots` and global installs,
    /// collected on first use and shared by all lenses in the pass.
    pub fn inventory(&self) -> Result<Arc<Inventory>> {
        (self.inventory)()
    }
}

/// Folders left out of every search: by path (the folder and everything below
/// it), or by bare name (any folder called that, at any depth).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Exclude {
    pub paths: Vec<PathBuf>,
    pub names: Vec<String>,
}

impl Exclude {
    /// `~/code/old` and `/abs/path` are paths; `fixtures` is a name. `~` must
    /// already be expanded by the caller (Lenstica does it from the settings).
    /// A relative path such as `apps/legacy` matches that folder under any root.
    pub fn new(entries: impl IntoIterator<Item = PathBuf>) -> Self {
        let mut out = Self::default();
        for entry in entries {
            let text = entry.to_string_lossy();
            let text = text.trim_end_matches(['/', '\\']);
            if text.is_empty() {
                continue;
            }
            if text.contains(['/', '\\']) {
                out.paths.push(PathBuf::from(text));
            } else {
                out.names.push(text.to_string());
            }
        }
        out
    }

    pub fn is_empty(&self) -> bool {
        self.paths.is_empty() && self.names.is_empty()
    }

    /// Whether `path` is an excluded folder or inside one.
    pub fn skips(&self, path: &Path) -> bool {
        self.paths.iter().any(|p| {
            if p.is_absolute() {
                path.starts_with(p)
            } else {
                path.ancestors().any(|a| a.ends_with(p))
            }
        }) || (!self.names.is_empty()
            && path.components().any(|c| {
                let c = c.as_os_str().to_string_lossy();
                self.names.iter().any(|n| *n == c)
            }))
    }
}

pub trait Lens: Send + Sync {
    /// Stable, lowercase, used in settings and as the finding namespace: `secrets`.
    fn id(&self) -> &str;
    fn title(&self) -> &str;
    fn description(&self) -> &str;
    /// The categories this lens appears under, the main one first; at least one.
    fn categories(&self) -> &[Category];
    /// What the lens relies on outside Lenstica, in one sentence for the user:
    /// a service it sends data to, or a tool it runs or recommends ("Sends the
    /// names and versions of your packages to OSV.dev."). A lens with one is
    /// off until the user turns it on.
    fn third_party(&self) -> Option<&str> {
        None
    }
    fn default_interval(&self) -> Duration {
        Duration::from_secs(30 * 60)
    }
    fn run(&self, cx: &Context) -> Result<Report>;
    /// Resolve a finding this lens marked `fixable`; returns what was done.
    fn fix(&self, _cx: &Context, finding: &Finding) -> Result<String> {
        anyhow::bail!("{} cannot fix `{}` automatically", self.id(), finding.key)
    }
}

/// The user's home directory (`HOME`, or `USERPROFILE` on Windows), the way
/// Lenstica resolves it, so lenses read the same files it does.
pub fn home_dir() -> PathBuf {
    let primary = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    // Then the account database (a login item or launchd agent may start
    // without HOME); `.` only when even that has none.
    locations::env_path(primary)
        .or_else(|| locations::env_path("HOME"))
        .or_else(|| std::env::home_dir().filter(|p| p.is_absolute()))
        .unwrap_or_else(|| PathBuf::from("."))
}

/// A path with the home directory abbreviated to `~`, for labels.
pub fn tilde(path: &Path) -> String {
    match path.strip_prefix(home_dir()) {
        Ok(rest) if rest.as_os_str().is_empty() => "~".to_string(),
        Ok(rest) => format!("~{MAIN_SEPARATOR}{}", rest.display()),
        Err(_) => path.display().to_string(),
    }
}

/// Text with its first letter in upper case, for the start of a sentence:
/// "private key" -> "Private key".
pub fn capitalise(text: &str) -> String {
    let mut chars = text.chars();
    chars
        .next()
        .map(|c| c.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

/// Characters that make a reasonable stable key out of free text.
pub fn key_part(text: &str) -> String {
    text.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || "@/._-:".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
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
            let sev = Severity::ALL[which];
            let written: String = sev
                .label()
                .chars()
                .zip(upper.iter().cycle())
                .map(|(c, &u)| if u { c.to_ascii_uppercase() } else { c })
                .collect();
            prop_assert_eq!(format!("{pad}{written}{pad}").parse::<Severity>(), Ok(sev));
        }

        #[test]
        fn other_words_are_not_severities(word in "[a-z]{0,10}") {
            let known = ["info", "low", "medium", "moderate", "high", "critical"];
            prop_assert_eq!(word.parse::<Severity>().is_ok(), known.contains(&word.as_str()));
        }
    }

    #[test]
    fn exclude_matches_paths_and_names() {
        let ex = Exclude::new([
            PathBuf::from("/home/me/code/old/"),
            PathBuf::from("fixtures"),
        ]);
        assert!(ex.skips(std::path::Path::new("/home/me/code/old")));
        assert!(ex.skips(std::path::Path::new("/home/me/code/old/app/.env")));
        assert!(!ex.skips(std::path::Path::new("/home/me/code/older")));
        assert!(ex.skips(std::path::Path::new("/home/me/code/app/fixtures/.env")));
        assert!(!ex.skips(std::path::Path::new("/home/me/code/app/fixtures2")));
    }

    #[test]
    fn external_report_json_round_trips() {
        let json = r#"{"summary":"1 issue","findings":[{"key":"k","severity":"high","category":"secret","title":"t",
            "locations":[{"label":"~/x/.env","path":"/home/u/x/.env"}]}]}"#;
        let report: Report = serde_json::from_str(json).unwrap();
        assert_eq!(report.findings[0].severity, Severity::High);
        assert!(report.findings[0].severity.is_problem());
        assert!(!Severity::Info.is_problem());
        assert_eq!(
            report.findings[0].locations[0].path.as_deref(),
            Some(std::path::Path::new("/home/u/x/.env"))
        );
        assert!(report.passing.is_empty() && report.actions.is_empty());
        assert_eq!(report.findings[0].category, Category::Secrets);
    }

    /// Caches on disk are keyed by this text: it must not change.
    #[test]
    fn a_package_reads_as_its_cache_key() {
        let p = Package {
            ecosystem: Ecosystem::Pypi,
            name: "typing_extensions".into(),
            version: "4.4.0".into(),
        };
        assert_eq!(p.to_string(), "pypi:typing_extensions@4.4.0");
        let scoped = Package {
            ecosystem: Ecosystem::Npm,
            name: "@scope/name".into(),
            version: "1.0.0".into(),
        };
        assert_eq!(scoped.to_string(), "npm:@scope/name@1.0.0");
    }

    #[test]
    fn categories_read_ids_and_older_names() {
        for c in Category::ALL {
            assert_eq!(c.id().parse::<Category>(), Ok(c));
            assert_eq!(serde_json::to_value(c).unwrap(), c.id());
        }
        assert_eq!("vulnerability".parse(), Ok(Category::Packages));
        assert_eq!("Agent".parse(), Ok(Category::Agents));
        assert!(
            "weather"
                .parse::<Category>()
                .unwrap_err()
                .to_string()
                .contains("agents, packages")
        );
        // Settings and reports read categories the same way.
        let read: Category = serde_json::from_str("\"secret\"").unwrap();
        assert_eq!(read, Category::Secrets);
        assert!(serde_json::from_str::<Category>("\"weather\"").is_err());
    }
}
