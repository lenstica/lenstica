//! The one settings file: `~/.config/lenstica/lenstica.toml`
//! (`$XDG_CONFIG_HOME/lenstica/lenstica.toml` when that is set).

use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use lenstica_lens::Severity;
use serde::{Deserialize, Deserializer, Serialize, Serializer, de};
use toml_edit::DocumentMut;

use crate::duration::DAY;
use crate::files;
use crate::paths;

pub const MAX_DAYS: u32 = 365;

static PATH_OVERRIDE: OnceLock<PathBuf> = OnceLock::new();

pub fn set_path_override(path: PathBuf) {
    let _ = PATH_OVERRIDE.set(path);
}

#[cfg(test)]
fn set_path_override_for_test(path: &std::path::Path) {
    // Tests in this module share the process; only this one sets it.
    let _ = PATH_OVERRIDE.set(path.to_path_buf());
}

pub fn path() -> PathBuf {
    if let Some(p) = PATH_OVERRIDE.get() {
        return p.clone();
    }
    if let Some(p) = std::env::var_os("LENSTICA_CONFIG").filter(|p| !p.is_empty()) {
        return PathBuf::from(p);
    }
    paths::config_root()
        .join(crate::flavor::DIR)
        .join("lenstica.toml")
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct Config {
    pub min_days: u32,
    pub monitor: Monitor,
    pub managers: Managers,
    pub scan: Scan,
    pub audit: Audit,
    pub install_scripts: InstallScripts,
    pub homebrew: Homebrew,
    pub software: Software,
    pub window: Window,
    pub updates: Updates,
    pub apps: Apps,
    pub prompts: Prompts,
    /// `[lenses.<id>]`: `enabled`, `interval_minutes`, and lens-specific keys.
    #[serde(alias = "checkers")]
    pub lenses: std::collections::BTreeMap<String, toml::Table>,
    /// `[[external]]`: other tools run as lenses.
    pub external: Vec<External>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct InstallScripts {
    /// Write the settings that stop dependencies' install scripts from running.
    pub block: bool,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Homebrew {
    /// Keep `HOMEBREW_NO_AUTO_UPDATE=1` in Homebrew's environment file.
    pub no_auto_update: bool,
}

/// `[software]`: which installed software the software-age lens looks at.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct Software {
    /// npm, pnpm, Yarn, Bun, Deno, uv, pip, Poetry and Cargo themselves.
    pub package_managers: bool,
    /// Homebrew formulae, dated by when their bottle was published.
    pub homebrew: bool,
    /// Homebrew casks (apps), dated by their download's Last-Modified time.
    pub casks: bool,
    /// Rust toolchains installed with rustup.
    pub rust_toolchains: bool,
    /// Node.js, when it is not from Homebrew.
    pub node: bool,
    /// Software never to flag, as "name" or "name@version".
    pub ignore: Vec<String>,
}

impl Default for Software {
    fn default() -> Self {
        Self {
            package_managers: true,
            homebrew: true,
            casks: true,
            rust_toolchains: true,
            node: true,
            ignore: Vec::new(),
        }
    }
}

/// `[prompts]`: the templates prompts for AI agents are written with; an
/// empty one means Lenstica's own (`crate::prompt::DEFAULT_*`).
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Prompts {
    pub finding: String,
    pub findings: String,
    pub item: String,
}

/// `[window]`: how the window looks.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct Window {
    pub appearance: Appearance,
    /// `system`, or a language code the window speaks (`en`); one it does not
    /// speak falls back to English.
    pub language: String,
}

impl Default for Window {
    fn default() -> Self {
        Self {
            appearance: Appearance::System,
            language: "system".to_string(),
        }
    }
}

/// `[updates]`: whether the app updates itself from Lenstica's releases.
/// Like the packages it guards, a release is installed by itself only once
/// it has been out for `min_days` (`src/gui/updates.rs`).
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct Updates {
    pub automatic: bool,
}

impl Default for Updates {
    fn default() -> Self {
        Self { automatic: true }
    }
}

/// `[apps]`: what opens a file, shows it in a file manager, or opens a
/// terminal in its folder. `system` is the platform's own; otherwise an app's
/// name on macOS ("Visual Studio Code", "iTerm") or a command elsewhere ("code").
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct Apps {
    pub editor: String,
    pub terminal: String,
    pub files: String,
}

impl Default for Apps {
    fn default() -> Self {
        Self {
            editor: "system".to_string(),
            terminal: "system".to_string(),
            files: "system".to_string(),
        }
    }
}

/// Light or dark: `system` follows the system's setting, the others keep to one.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Appearance {
    #[default]
    System,
    Light,
    Dark,
}

/// Another tool run as a lens; see `[[external]]` in the template.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct External {
    pub id: String,
    #[serde(default)]
    pub title: Option<String>,
    /// Program and arguments; `{root}` is replaced by each search root when `per_root`.
    pub command: Vec<String>,
    #[serde(default)]
    pub format: ExternalFormat,
    /// Where the tool appears: one or more of agents, packages, software,
    /// secrets, malware, network, privacy. Known scanners have a default.
    #[serde(default)]
    pub categories: Vec<lenstica_lens::Category>,
    #[serde(default)]
    pub per_root: bool,
    #[serde(default)]
    pub interval_minutes: Option<u64>,
    #[serde(default = "default_external_timeout")]
    pub timeout_seconds: u64,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

/// How an external tool's output is read.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ExternalFormat {
    /// Lenstica's own JSON report (`cooldown` before the rename).
    #[default]
    #[serde(alias = "cooldown")]
    Lenstica,
    Gitleaks,
    OsvScanner,
    Trufflehog,
}

impl ExternalFormat {
    /// Where a scanner's findings go when `categories` is not given.
    pub fn default_categories(self) -> &'static [lenstica_lens::Category] {
        use lenstica_lens::Category;
        match self {
            Self::Lenstica => &[],
            Self::Gitleaks | Self::Trufflehog => &[Category::Secrets],
            Self::OsvScanner => &[Category::Packages, Category::Malware],
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Lenstica => "lenstica",
            Self::Gitleaks => "gitleaks",
            Self::OsvScanner => "osv-scanner",
            Self::Trufflehog => "trufflehog",
        }
    }
}

fn default_external_timeout() -> u64 {
    600
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct Monitor {
    pub interval_minutes: u64,
    pub auto_apply: bool,
    pub notify: bool,
    /// Lowest severity that counts as a problem: turns the icon orange, is
    /// notified, and fails `lenstica check`. `low`, `medium`, `high`, `critical`.
    #[serde(deserialize_with = "read_severity")]
    pub alert_severity: Severity,
    /// Lowest severity worth a notification; empty (`None`) means `alert_severity`.
    #[serde(
        deserialize_with = "read_optional_severity",
        serialize_with = "write_optional_severity"
    )]
    pub notify_severity: Option<Severity>,
    /// Also notify when Lenstica restores a setting by itself.
    pub notify_fixes: bool,
}

/// A severity as people write it (`High`, `moderate`), not only as Lenstica writes it.
fn read_severity<'de, D: Deserializer<'de>>(d: D) -> Result<Severity, D::Error> {
    String::deserialize(d)?.parse().map_err(de::Error::custom)
}

/// A severity, or none when empty.
fn read_optional_severity<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Severity>, D::Error> {
    let s = String::deserialize(d)?;
    if s.trim().is_empty() {
        return Ok(None);
    }
    s.parse().map(Some).map_err(de::Error::custom)
}

/// None as the empty string, the way the template writes it.
fn write_optional_severity<S: Serializer>(sev: &Option<Severity>, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(sev.map_or("", Severity::label))
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Managers {
    pub disabled: Vec<String>,
    pub extra_path: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct Scan {
    pub roots: Vec<String>,
    /// Folders under the roots to leave out: paths, or bare folder names.
    pub exclude: Vec<String>,
    pub worktrees: bool,
    pub max_depth: usize,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            min_days: 7,
            monitor: Monitor::default(),
            managers: Managers::default(),
            scan: Scan::default(),
            audit: Audit::default(),
            install_scripts: InstallScripts::default(),
            homebrew: Homebrew::default(),
            software: Software::default(),
            window: Window::default(),
            updates: Updates::default(),
            apps: Apps::default(),
            prompts: Prompts::default(),
            lenses: Default::default(),
            external: Vec::new(),
        }
    }
}

impl Default for Monitor {
    fn default() -> Self {
        Self {
            interval_minutes: 15,
            auto_apply: true,
            notify: true,
            alert_severity: Severity::Medium,
            notify_severity: None,
            notify_fixes: true,
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct Audit {
    pub enabled: bool,
    pub interval_minutes: u64,
    pub global: bool,
    pub ignore: Vec<String>,
    pub npm_registry: String,
    pub pypi_url: String,
    pub crates_index: String,
}

impl Default for Audit {
    fn default() -> Self {
        Self {
            enabled: true,
            interval_minutes: 30,
            global: true,
            ignore: Vec::new(),
            npm_registry: "https://registry.npmjs.org".to_string(),
            pypi_url: "https://pypi.org".to_string(),
            crates_index: "https://index.crates.io".to_string(),
        }
    }
}

impl Default for Scan {
    fn default() -> Self {
        Self {
            roots: Vec::new(),
            exclude: Vec::new(),
            worktrees: true,
            max_depth: 6,
        }
    }
}

const TEMPLATE: &str = r#"# Lenstica - the single place that decides how old a package version must be
# before any package manager on this machine may install it.
#
# `lenstica apply` writes this into every detected package manager's own
# user-level config; the menu bar app and `lenstica watch` keep it that way.

# Minimum age, in days, of a newly published version before it can be installed (1-365).
# Recommended: 7. Most malicious releases are caught and pulled within a week.
min_days = 7

[monitor]
# How often the menu bar app and `lenstica watch` re-check, in minutes.
interval_minutes = 15
# Re-apply automatically when a package manager is missing the setting or has a
# weaker one, including a package manager installed after Lenstica was set up.
auto_apply = true
# Show a desktop notification when something needs attention. Turn off one
# lens's notifications with `notify = false` under [lenses.<id>].
notify = true
# Lowest severity that counts as a problem (icon, notifications, `lenstica check`):
# low, medium, high or critical. Lower findings are still listed.
alert_severity = "medium"
# Lowest severity worth a notification, if different: e.g. "high" to be told
# only about high and critical findings. Empty means alert_severity.
notify_severity = ""
# Also notify when Lenstica restores a package manager's setting by itself.
notify_fixes = true

[managers]
# Package managers to leave alone, by id: npm, pnpm, yarn, bun, uv, pip, poetry, cargo.
disabled = []
# Extra directories to search for package-manager binaries, besides PATH.
extra_path = []

[scan]
# Directories searched for project-level configs that weaken the cooldown, such
# as a pnpm-workspace.yaml with a lower minimumReleaseAge. Project files are
# reported, never edited. An empty list turns the scan off.
roots = [__ROOTS__]
# Folders under the roots to leave out of every search (project settings,
# lockfiles, secrets, worktrees). A path ("~/Developer/old-stuff") skips that
# folder and everything below it; a bare name ("fixtures") skips every folder
# with that name. To search only some repositories, list them in `roots` instead.
exclude = []
# Also search every git worktree of each repository found under the roots,
# wherever it lives (worktree tools often keep them outside the repo, or in a
# hidden directory the search would otherwise skip).
worktrees = true
# How many directory levels below each root to search.
max_depth = 6

[audit]
# Also check what is already installed: every lockfile under scan.roots
# (package-lock, pnpm, Yarn, Bun, uv, Poetry, Cargo) and, with `global`, npm -g,
# pnpm -g, uv tools, pip --user and cargo install. Flags versions published less than
# min_days ago, and versions that were that young when their lockfile changed.
enabled = true
# How often the menu bar app and `lenstica watch` re-audit, in minutes.
# Publish times are cached for good, so only new versions cost a lookup.
interval_minutes = 30
global = true
# Packages never to flag, as "name" or "name@version".
ignore = []
# Where publish times are looked up. Lockfile entries from any other registry are skipped.
npm_registry = "https://registry.npmjs.org"
pypi_url = "https://pypi.org"
crates_index = "https://index.crates.io"

[install_scripts]
# Stop dependencies' install scripts from running, the way Shai-Hulud-style
# worms execute: npm ignore-scripts, Yarn enableScripts: false. (pnpm 10+ and
# Bun already skip them unless a package is allowed by name.) Off by default
# because native builds then need their packages allowed explicitly.
block = false

[homebrew]
# Homebrew has no minimum-age setting, and `brew install` / `brew upgrade`
# fetch the newest formulae first. With this on, Lenstica keeps
# HOMEBREW_NO_AUTO_UPDATE=1 in ~/.homebrew/brew.env, so new versions arrive
# only when you run `brew update`. Off by default: `brew install` then uses
# formulae as of your last `brew update`.
no_auto_update = false

[software]
# Also check how recently the software itself was published, not only the
# packages in your projects. None of these can hold back new versions the way
# the package-manager setting does, so a version younger than min_days is
# reported after it was installed.
# npm, pnpm, Yarn, Bun, Deno, uv, pip, Poetry and Cargo themselves.
package_managers = true
# Homebrew formulae, dated by when their bottle was published on ghcr.io.
homebrew = true
# Homebrew casks (apps), dated by their download's Last-Modified time.
casks = true
# Rust toolchains installed with rustup, dated by the Rust release manifest.
rust_toolchains = true
# Node.js when it is not from Homebrew, dated by nodejs.org.
node = true
# Software never to flag, as "name" or "name@version" (audit.ignore applies too).
ignore = []

[prompts]
# Templates for the prompts handed to AI agents (Copy Prompt for AI Agent,
# `lenstica prompt`, the MCP server). Empty means Lenstica's own; edit them in
# Settings → AI prompts, which shows the defaults and a preview. {{title}}
# inserts a value; {{#remedy}}...{{/remedy}} keeps its text only when the value
# is not empty, {{^remedy}}...{{/remedy}} only when it is. The values are listed
# in docs/ai-agents.md.
finding = ""               # one finding
findings = ""              # several; {{findings}} is each one written with `item`
item = ""                  # one finding in that list

[window]
# The window's look: "system" follows the system's light or dark setting;
# "light" or "dark" keeps to one whatever the system uses.
appearance = "system"
# The window's language: "system", or a language code it speaks ("en").
language = "system"

[updates]
# Update the app by itself from Lenstica's releases on GitHub. Like the
# packages it guards, a new version is installed only once it has been out
# for min_days; Settings → General can install a newer one sooner. Only the
# app installed from a release updates itself, not `cargo install`.
automatic = true

[apps]
# What opens a finding's file or the settings file, shows one in a file
# manager, and opens a terminal in its folder: "system" uses the system's own
# (a text editor, Finder or Explorer, Terminal); otherwise an app's name on
# macOS ("Visual Studio Code", "iTerm", "Path Finder") or a command on Linux
# and Windows ("code", "konsole", "dolphin"). Settings → General lists the
# ones installed.
editor = "system"
terminal = "system"
files = "system"

# Other tools can run as lenses. Their findings appear in the menu, the
# window and notifications like the built-in ones. `format` is `lenstica`
# (the tool prints Lenstica's JSON report), `gitleaks`, `osv-scanner` or
# `trufflehog`. With `per_root`, the command runs once per search root and
# worktree, with `{root}` replaced. Secret values in tool output are discarded.
#
# A tool printing Lenstica's report also says where it belongs:
# `categories = ["secrets"]` (agents, packages, software, secrets, malware,
# network, privacy); the scanners above have a default.
#
# [[external]]
# id = "gitleaks"
# command = ["gitleaks", "dir", "{root}", "--report-format", "json", "--report-path", "-", "--no-banner", "--exit-code", "0"]
# format = "gitleaks"
# per_root = true
# interval_minutes = 240

# Per-lens settings: `enabled`, `interval_minutes`, and the lens's own
# keys. `lenstica lenses` lists the ids. Lenses that rely on a third party
# are off until you turn them on with `enabled = true`.
[lenses]
# [lenses.vulnerabilities]
# enabled = true           # opt in: sends package names and versions to OSV.dev
# refresh_hours = 6        # how often OSV.dev is asked again about each package
# ignore_advisories = []   # e.g. ["GHSA-xxxx-xxxx-xxxx"] once you have assessed it
# [lenses.secrets]
# enabled = true
# max_depth = 6            # folder levels below each root searched for .env and key files
# [lenses.aikido-malware]
# enabled = true           # opt in: downloads Aikido Security's malware lists
# refresh_hours = 6        # how often the Aikido malware lists are downloaded again
# [lenses.safe-chain]
# enabled = true           # opt in: recommends installing Aikido Safe Chain
# [lenses.agent-instructions]
# ignore = []              # files or folders whose agent instructions you have reviewed, e.g. ["~/.agents/skills/mine"]
# [lenses.listening-ports]
# ignore = []              # ports ("5432"), programs ("Orca") or both ("node:3000") you accept on your network
# max_depth = 6            # how deep to look for CLAUDE.md, AGENTS.md, .claude/, .cursor/ ... in your repositories
"#;

fn default_roots() -> Vec<String> {
    [
        "Developer",
        "Projects",
        "src",
        "code",
        "dev",
        "repos",
        "workspace",
    ]
    .iter()
    .filter(|d| paths::home().join(d).is_dir())
    .map(|d| format!("~/{d}"))
    .collect()
}

fn render_template() -> String {
    let roots = default_roots()
        .iter()
        .map(|r| format!("\"{r}\""))
        .collect::<Vec<_>>()
        .join(", ");
    TEMPLATE.replace("__ROOTS__", &roots)
}

/// Make sure the settings file exists (from the documented template), without
/// reading it: opening a broken file to repair it must still work.
pub fn ensure_exists() -> Result<PathBuf> {
    let path = path();
    if !path.exists() {
        files::write_atomic(&path, &render_template())?;
    }
    Ok(path)
}

impl Config {
    /// Load the settings file, creating it from the documented template on first use.
    pub fn load() -> Result<Self> {
        let path = path();
        let src = match files::read_optional(&path)? {
            Some(src) => match add_missing_settings(&src)? {
                // Written only when the result still reads: a new key must never
                // be what breaks the user's file.
                Some(upgraded) if toml::from_str::<Config>(&upgraded).is_ok() => {
                    files::write_atomic(&path, &upgraded)?;
                    upgraded
                }
                _ => src,
            },
            None => {
                let src = render_template();
                files::write_atomic(&path, &src)?;
                src
            }
        };
        let cfg: Config = toml::from_str(&src)
            .with_context(|| format!("invalid settings in {}", path.display()))?;
        cfg.validate()
            .with_context(|| format!("invalid settings in {}", path.display()))?;
        Ok(cfg)
    }

    pub fn validate(&self) -> Result<()> {
        if !(1..=MAX_DAYS).contains(&self.min_days) {
            bail!(
                "min_days must be between 1 and {MAX_DAYS}, got {}",
                self.min_days
            );
        }
        crate::prompt::Templates::from_config(self).check()?;
        let builtin = crate::lenses::registry(&Config::default());
        let mut ids = std::collections::BTreeSet::new();
        for e in &self.external {
            // The id names the lens's state directory, so it must be a plain name.
            if e.id.is_empty()
                || !e
                    .id
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
            {
                bail!(
                    "external lens id `{}` must be letters, digits, `-` and `_` only",
                    e.id
                );
            }
            if e.command.is_empty() {
                bail!("external lens `{}` has an empty command", e.id);
            }
            if e.categories.is_empty() && e.format.default_categories().is_empty() {
                let ids: Vec<&str> = lenstica_lens::Category::ALL
                    .iter()
                    .map(|c| c.id())
                    .collect();
                bail!(
                    "external lens `{}`: say where it belongs with `categories = [...]`, one or more of {}",
                    e.id,
                    ids.join(", ")
                );
            }
            if e.interval_minutes == Some(0) {
                bail!(
                    "external lens `{}`: interval_minutes must be at least 1",
                    e.id
                );
            }
            if e.timeout_seconds == 0 {
                bail!(
                    "external lens `{}`: timeout_seconds must be at least 1",
                    e.id
                );
            }
            if builtin.iter().any(|r| r.id() == e.id) {
                bail!("external lens id `{}` is taken by a built-in lens", e.id);
            }
            if !ids.insert(e.id.as_str()) {
                bail!("external lens id `{}` is used twice", e.id);
            }
        }
        if self.audit.interval_minutes == 0 {
            bail!("audit.interval_minutes must be at least 1");
        }
        if self.monitor.interval_minutes == 0 {
            bail!("monitor.interval_minutes must be at least 1");
        }
        let known = crate::managers::ids();
        for id in &self.managers.disabled {
            if !known.contains(&id.as_str()) {
                bail!(
                    "managers.disabled: unknown package manager `{id}` (known: {})",
                    known.join(", ")
                );
            }
        }
        Ok(())
    }

    pub fn target_secs(&self) -> i64 {
        i64::from(self.min_days) * DAY
    }

    pub fn interval(&self) -> Duration {
        Duration::from_secs(self.monitor.interval_minutes.saturating_mul(60))
    }

    pub fn audit_interval(&self) -> Duration {
        Duration::from_secs(self.audit.interval_minutes.saturating_mul(60))
    }

    pub fn is_enabled(&self, id: &str) -> bool {
        !self.managers.disabled.iter().any(|d| d == id)
    }

    pub fn extra_path(&self) -> Vec<PathBuf> {
        self.managers
            .extra_path
            .iter()
            .map(|p| paths::expand(p))
            .collect()
    }

    pub fn scan_roots(&self) -> Vec<PathBuf> {
        self.scan.roots.iter().map(|p| paths::expand(p)).collect()
    }

    pub fn exclude(&self) -> lenstica_lens::Exclude {
        lenstica_lens::Exclude::new(self.scan.exclude.iter().map(|p| paths::expand(p.trim())))
    }
}

/// Settings added to Lenstica after the file was written, taken from the
/// template with their comments, so every option stays documented in the
/// user's own file. Existing values are never touched. `None` if nothing is missing.
fn add_missing_settings(src: &str) -> Result<Option<String>> {
    // Older names for a template table: a file that still uses one has the table.
    const ALIASES: &[(&str, &str)] = &[("lenses", "checkers")];
    let template: DocumentMut = render_template()
        .parse()
        .expect("the template is valid TOML");
    let mut doc: DocumentMut = src
        .parse()
        .with_context(|| format!("invalid TOML in {}", path().display()))?;
    let mut changed = false;
    for (name, item) in template.as_table() {
        if ALIASES
            .iter()
            .any(|(new, old)| *new == name && doc.contains_key(old))
        {
            continue;
        }
        let (key, _) = template
            .as_table()
            .get_key_value(name)
            .expect("iterating its own keys");
        let Some(existing) = doc.as_table_mut().get_mut(name) else {
            let mut item = item.clone();
            if let Some(table) = item.as_table_mut() {
                // Append after the user's own tables rather than at the template's position.
                table.set_position(None);
            }
            doc.as_table_mut().insert_formatted(key, item);
            changed = true;
            continue;
        };
        let (Some(wanted), Some(have)) = (item.as_table(), existing.as_table_mut()) else {
            continue;
        };
        for (sub, value) in wanted {
            if !have.contains_key(sub) {
                let (sub_key, _) = wanted.get_key_value(sub).expect("iterating its own keys");
                have.insert_formatted(sub_key, value.clone());
                changed = true;
            }
        }
    }
    Ok(changed.then(|| doc.to_string()))
}

/// Edit the settings file in place (comments and layout kept), refusing any
/// edit that would leave it invalid.
pub fn update(edit: impl FnOnce(&mut DocumentMut) -> Result<()>) -> Result<()> {
    // One edit at a time, across the app's threads and any CLI command, so
    // two changes made together can't both start from the same file.
    static THREADS: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _thread = THREADS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let _process = crate::system::wait_named_lock("settings")?;
    Config::load()?;
    let path = path();
    let src = files::read_optional(&path)?.unwrap_or_default();
    let mut doc: DocumentMut = src
        .parse()
        .with_context(|| format!("invalid TOML in {}", path.display()))?;
    edit(&mut doc)?;
    let text = doc.to_string();
    let cfg: Config =
        toml::from_str(&text).context("the change would make the settings invalid")?;
    cfg.validate()?;
    files::write_atomic(&path, &text)
}

/// The table at `keys`, created (as a normal `[table]`) where missing.
fn table_at<'a>(
    doc: &'a mut DocumentMut,
    keys: &[&str],
) -> Result<&'a mut dyn toml_edit::TableLike> {
    files::toml_table_at(doc.as_item_mut(), keys)
}

/// Set one value: `set_value(&["monitor", "notify"], false.into())`.
pub fn set_value(keys: &[&str], value: toml_edit::Value) -> Result<()> {
    let (last, tables) = keys.split_last().context("empty settings path")?;
    update(|doc| {
        let table = table_at(doc, tables)?;
        match table.get_mut(last).and_then(toml_edit::Item::as_value_mut) {
            // Replace the value but keep its spacing and trailing comment; the key
            // (and the comment lines above it) stays untouched.
            Some(existing) => {
                let decor = existing.decor().clone();
                *existing = value;
                *existing.decor_mut() = decor;
            }
            None => {
                table.insert(last, toml_edit::Item::Value(value));
            }
        }
        Ok(())
    })
}

#[cfg_attr(not(feature = "tray"), allow(dead_code))]
/// Add a string to a list setting unless it is already there; true if added.
pub fn add_to_list(keys: &[&str], item: &str) -> Result<bool> {
    let (last, tables) = keys.split_last().context("empty settings path")?;
    let mut added = false;
    update(|doc| {
        let table = table_at(doc, tables)?;
        if !table.contains_key(last) {
            table.insert(last, toml_edit::value(toml_edit::Array::new()));
        }
        let array = table
            .get_mut(last)
            .and_then(toml_edit::Item::as_array_mut)
            .with_context(|| format!("`{}` is not a list", keys.join(".")))?;
        if !array.iter().any(|v| v.as_str() == Some(item)) {
            array.push(item);
            added = true;
        }
        Ok(())
    })?;
    Ok(added)
}

#[cfg_attr(not(feature = "tray"), allow(dead_code))]
/// Remove every copy of a string from a list setting; true if any was there.
pub fn remove_from_list(keys: &[&str], item: &str) -> Result<bool> {
    let (last, tables) = keys.split_last().context("empty settings path")?;
    let mut removed = false;
    update(|doc| {
        let table = table_at(doc, tables)?;
        if let Some(array) = table.get_mut(last).and_then(toml_edit::Item::as_array_mut) {
            let before = array.len();
            array.retain(|v| v.as_str() != Some(item));
            removed = array.len() != before;
        }
        Ok(())
    })?;
    Ok(removed)
}

/// Change `min_days` in place, keeping the file's comments and layout.
pub fn set_min_days(days: u32) -> Result<()> {
    if !(1..=MAX_DAYS).contains(&days) {
        bail!("days must be between 1 and {MAX_DAYS}");
    }
    set_value(&["min_days"], i64::from(days).into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn template_parses_to_the_defaults() {
        let cfg: Config =
            toml::from_str(&TEMPLATE.replace("__ROOTS__", "\"~/Developer\"")).unwrap();
        assert_eq!(cfg.min_days, 7);
        assert_eq!(cfg.monitor.interval_minutes, 15);
        assert!(cfg.monitor.auto_apply && cfg.monitor.notify);
        assert_eq!(cfg.scan.roots, vec!["~/Developer"]);
        assert_eq!(cfg.window.appearance, Appearance::System);
        assert_eq!(cfg.apps.editor, "system");
        cfg.validate().unwrap();
    }

    #[test]
    fn appearance_is_system_light_or_dark() {
        let cfg: Config = toml::from_str("[window]\nappearance = \"light\"").unwrap();
        assert_eq!(cfg.window.appearance, Appearance::Light);
        let err = toml::from_str::<Config>("[window]\nappearance = \"sepia\"").unwrap_err();
        assert!(err.to_string().contains("system"), "{err}");
    }

    #[test]
    fn a_broken_prompt_template_makes_the_settings_invalid() {
        let cfg: Config = toml::from_str("[prompts]\nfinding = \"{{nope}}\"").unwrap();
        assert!(
            cfg.validate()
                .unwrap_err()
                .to_string()
                .contains("prompts.finding")
        );
    }

    #[test]
    fn an_external_report_tool_says_where_it_belongs() {
        let tool = "[[external]]\nid = \"mine\"\ncommand = [\"mine\"]\n";
        let cfg: Config = toml::from_str(tool).unwrap();
        let err = cfg.validate().unwrap_err().to_string();
        assert!(err.contains("categories = [...]"), "{err}");
        let cfg: Config = toml::from_str(&format!("{tool}categories = [\"network\"]")).unwrap();
        cfg.validate().unwrap();
        let cfg: Config = toml::from_str(
            "[[external]]\nid = \"gl\"\ncommand = [\"gitleaks\"]\nformat = \"gitleaks\"",
        )
        .unwrap();
        cfg.validate().unwrap();
    }

    #[test]
    fn adds_missing_settings_without_touching_existing_ones() {
        let old = "# mine\nmin_days = 3\n\n[scan]\nroots = [\"~/code\"]\nmax_depth = 2\n";
        let new = add_missing_settings(old)
            .unwrap()
            .expect("[audit] and scan.worktrees are missing");
        assert!(new.starts_with("# mine\nmin_days = 3\n"), "{new}");
        let cfg: Config = toml::from_str(&new).unwrap();
        assert_eq!((cfg.min_days, cfg.scan.max_depth), (3, 2));
        assert_eq!(cfg.scan.roots, vec!["~/code"]);
        assert!(
            new.contains("# Also search every git worktree") && new.contains("worktrees = true")
        );
        assert!(new.contains("[audit]") && new.contains("[monitor]"));
        assert_eq!(
            add_missing_settings(&new).unwrap(),
            None,
            "second pass adds nothing"
        );
    }

    #[test]
    fn edits_keep_comments_and_refuse_invalid_values() {
        let dir = std::env::temp_dir().join(format!("lenstica-cfg-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let file = dir.join("lenstica.toml");
        set_path_override_for_test(&file);
        Config::load().unwrap();
        set_value(&["monitor", "alert_severity"], "high".into()).unwrap();
        assert!(
            add_to_list(
                &["lenses", "vulnerabilities", "ignore_advisories"],
                "GHSA-x"
            )
            .unwrap()
        );
        assert!(
            !add_to_list(
                &["lenses", "vulnerabilities", "ignore_advisories"],
                "GHSA-x"
            )
            .unwrap()
        );
        assert!(add_to_list(&["managers", "disabled"], "poetry").unwrap());
        assert!(remove_from_list(&["managers", "disabled"], "poetry").unwrap());
        assert!(!remove_from_list(&["managers", "disabled"], "poetry").unwrap());
        assert!(
            add_to_list(&["managers", "disabled"], "nmp").is_err(),
            "an unknown package manager must be refused"
        );
        assert!(
            set_value(&["min_days"], 0.into()).is_err(),
            "min_days 0 must be refused"
        );
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.contains("# Lowest severity that counts as a problem"));
        let cfg = Config::load().unwrap();
        assert_eq!(
            (cfg.monitor.alert_severity, cfg.min_days),
            (Severity::High, 7)
        );
        assert_eq!(
            cfg.lenses["vulnerabilities"]["ignore_advisories"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn rejects_bad_values() {
        let cfg: Config = toml::from_str("min_days = 0").unwrap();
        assert!(cfg.validate().is_err());
        let cfg: Config = toml::from_str("[managers]\ndisabled = [\"nmp\"]").unwrap();
        assert!(cfg.validate().is_err());
    }

    /// The settings as a TOML table, the way they are written to a file.
    fn as_table(cfg: &Config) -> toml::Table {
        toml::Table::try_from(cfg).expect("settings serialize to a table")
    }

    /// The template documents every setting, each at its default, and
    /// nothing else: a misspelt key in it would be silently ignored, and a
    /// setting missing from it would never be added to users' files.
    #[test]
    fn the_template_is_exactly_the_defaults() {
        let template: toml::Table = toml::from_str(&TEMPLATE.replace("__ROOTS__", "")).unwrap();
        let mut defaults = as_table(&Config::default());
        // `[[external]]` is only an example in comments: there is none by default.
        assert_eq!(
            defaults.remove("external"),
            Some(toml::Value::Array(Vec::new()))
        );
        for (key, value) in &template {
            let Some(default) = defaults.get(key) else {
                panic!("the template's `{key}` is not a setting");
            };
            if let (Some(t), Some(d)) = (value.as_table(), default.as_table()) {
                for sub in t.keys() {
                    assert!(
                        d.contains_key(sub),
                        "the template's `{key}.{sub}` is not a setting"
                    );
                }
                for sub in d.keys() {
                    assert!(
                        t.contains_key(sub),
                        "`{key}.{sub}` is missing from the template"
                    );
                }
            }
            assert_eq!(value, default, "the template's `{key}` is not the default");
        }
        for key in defaults.keys() {
            assert!(
                template.contains_key(key),
                "`{key}` is missing from the template"
            );
        }
    }

    mod properties {
        use super::*;
        use proptest::prelude::*;

        fn severity() -> impl Strategy<Value = Severity> {
            prop::sample::select(Severity::ALL.to_vec())
        }

        fn lens_table() -> impl Strategy<Value = toml::Table> {
            (
                any::<bool>(),
                prop::option::of(1i64..10_000),
                prop::collection::vec(any::<String>(), 0..3),
            )
                .prop_map(|(enabled, interval, ignore)| {
                    let mut t = toml::Table::new();
                    t.insert("enabled".into(), enabled.into());
                    if let Some(m) = interval {
                        t.insert("interval_minutes".into(), m.into());
                    }
                    t.insert("ignore".into(), ignore.into());
                    t
                })
        }

        fn external() -> impl Strategy<Value = External> {
            (
                "[a-z0-9_-]{1,12}",
                prop::collection::vec(any::<String>(), 1..4),
                prop::sample::select(vec![
                    ExternalFormat::Lenstica,
                    ExternalFormat::Gitleaks,
                    ExternalFormat::OsvScanner,
                    ExternalFormat::Trufflehog,
                ]),
                prop::sample::subsequence(lenstica_lens::Category::ALL.to_vec(), 0..3),
                (
                    any::<bool>(),
                    prop::option::of(1u64..10_000),
                    1u64..100_000,
                    any::<bool>(),
                ),
            )
                .prop_map(
                    |(
                        id,
                        command,
                        format,
                        categories,
                        (per_root, interval_minutes, timeout_seconds, enabled),
                    )| External {
                        title: (id.len() % 2 == 0).then(|| id.to_uppercase()),
                        id,
                        command,
                        format,
                        categories,
                        per_root,
                        interval_minutes,
                        timeout_seconds,
                        enabled,
                    },
                )
        }

        /// Settings as someone might have them: any values, starting from
        /// the defaults so a new setting needs no change here.
        fn settings() -> impl Strategy<Value = Config> {
            (
                (
                    0u32..400,
                    1u64..100_000,
                    any::<bool>(),
                    any::<bool>(),
                    severity(),
                    prop::option::of(severity()),
                ),
                (
                    prop::sample::subsequence(crate::managers::ids(), 0..3),
                    prop::collection::vec(any::<String>(), 0..3),
                    prop::collection::vec(any::<String>(), 0..3),
                    prop::collection::vec(any::<String>(), 0..3),
                    any::<bool>(),
                    0usize..20,
                ),
                (
                    any::<bool>(),
                    1u64..100_000,
                    prop::collection::vec("[a-z@./-]{1,20}", 0..3),
                    any::<String>(),
                ),
                (
                    prop::sample::select(vec![
                        Appearance::System,
                        Appearance::Light,
                        Appearance::Dark,
                    ]),
                    "[a-z]{2}(-[A-Z]{2})?|system",
                    any::<String>(),
                    any::<bool>(),
                ),
                prop::collection::btree_map("[a-z-]{1,16}", lens_table(), 0..3),
                prop::collection::vec(external(), 0..3),
            )
                .prop_map(|(monitor, scan, audit, look, lenses, external)| {
                    let mut cfg = Config::default();
                    let (days, interval, auto_apply, notify, alert, notify_at) = monitor;
                    cfg.min_days = days;
                    cfg.monitor.interval_minutes = interval;
                    cfg.monitor.auto_apply = auto_apply;
                    cfg.monitor.notify = notify;
                    cfg.monitor.alert_severity = alert;
                    cfg.monitor.notify_severity = notify_at;
                    let (disabled, extra_path, roots, exclude, worktrees, depth) = scan;
                    cfg.managers.disabled = disabled.into_iter().map(str::to_string).collect();
                    cfg.managers.extra_path = extra_path;
                    cfg.scan.roots = roots;
                    cfg.scan.exclude = exclude;
                    cfg.scan.worktrees = worktrees;
                    cfg.scan.max_depth = depth;
                    let (enabled, audit_interval, ignore, registry) = audit;
                    cfg.audit.enabled = enabled;
                    cfg.audit.interval_minutes = audit_interval;
                    cfg.audit.ignore = ignore.clone();
                    cfg.audit.npm_registry = registry;
                    cfg.software.ignore = ignore;
                    let (appearance, language, editor, block) = look;
                    cfg.window.appearance = appearance;
                    cfg.window.language = language;
                    cfg.apps.editor = editor;
                    cfg.install_scripts.block = block;
                    cfg.lenses = lenses;
                    cfg.external = external;
                    cfg
                })
        }

        proptest! {
            /// Written out and read back, settings are the same settings,
            /// and just as valid or invalid.
            #[test]
            fn settings_round_trip_through_toml(cfg in settings()) {
                let text = toml::to_string(&cfg).expect("settings serialize");
                let back: Config = toml::from_str(&text).expect("what was written reads back");
                prop_assert_eq!(as_table(&back), as_table(&cfg));
                prop_assert_eq!(back.validate().is_ok(), cfg.validate().is_ok());
            }

            /// Settings added since a file was written are filled in from the
            /// template, and the user's own values, whatever they are, are
            /// never changed.
            #[test]
            fn adding_missing_settings_keeps_every_existing_value(
                cfg in settings(),
                drop_top in prop::collection::vec(any::<bool>(), 32),
                drop_sub in prop::collection::vec(any::<bool>(), 256),
            ) {
                let mut partial = as_table(&cfg);
                let mut flips = drop_sub.iter().cycle();
                for (i, key) in partial.keys().cloned().collect::<Vec<_>>().into_iter().enumerate() {
                    if drop_top[i % drop_top.len()] {
                        partial.remove(&key);
                    } else if let Some(t) = partial.get_mut(&key).and_then(toml::Value::as_table_mut) {
                        t.retain(|_, _| !*flips.next().unwrap());
                    }
                }
                let text = toml::to_string(&partial).unwrap();
                let upgraded = add_missing_settings(&text).expect("a valid file upgrades");
                let upgraded: toml::Table = match &upgraded {
                    Some(new) => toml::from_str(new).expect("the upgraded file is valid TOML"),
                    None => partial.clone(),
                };
                // What the file should hold: the user's values over the template's.
                let mut want: toml::Table = toml::from_str(&render_template()).unwrap();
                for (key, value) in &partial {
                    match (want.get_mut(key).and_then(toml::Value::as_table_mut), value.as_table()) {
                        (Some(template), Some(mine)) => {
                            for (sub, v) in mine {
                                template.insert(sub.clone(), v.clone());
                            }
                        }
                        _ => {
                            want.insert(key.clone(), value.clone());
                        }
                    }
                }
                prop_assert_eq!(&upgraded, &want);
                // And once upgraded, there is nothing left to add.
                let again = add_missing_settings(&toml::to_string(&upgraded).unwrap()).unwrap();
                prop_assert_eq!(again, None);
            }

            /// `min_days` is valid exactly from 1 to 365.
            #[test]
            fn min_days_must_be_1_to_365(days in any::<u32>()) {
                let cfg = Config { min_days: days, ..Config::default() };
                prop_assert_eq!(cfg.validate().is_ok(), (1..=MAX_DAYS).contains(&days));
            }
        }
    }
}
