//! The one settings file: `~/.config/lenstica/lenstica.toml`
//! (`$XDG_CONFIG_HOME/lenstica/lenstica.toml` when that is set). Here, what it
//! holds and the defaults; the template it starts from, its checks, in-place
//! edits and where it is live in the modules below.

mod edit;
mod path;
mod template;
mod validate;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Duration;

use anyhow::{Context, Result};
use lenstica_lens::{Category, Exclude, Severity};
use serde::{Deserialize, Deserializer, Serialize, Serializer, de};

use crate::duration::DAY;
use crate::managers::ManagerId;
use crate::{files, paths};

pub use edit::{ListSetting, add_to_list, set_min_days, set_value};
#[cfg(feature = "tray")]
pub use edit::{edits, remove_from_list, set_values};
pub use path::{path, set_path_override};
#[cfg(feature = "tray")]
pub use template::{USUAL_FOLDERS, usual_folders};
pub use template::{ensure_exists, prepare_file};

/// The longest cooldown, in days.
pub const MAX_DAYS: u32 = 365;

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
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
    pub lenses: BTreeMap<String, toml::Table>,
    /// `[[external]]`: other tools run as lenses.
    pub external: Vec<External>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct InstallScripts {
    /// Write the settings that stop dependencies' install scripts from running.
    pub block: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct Homebrew {
    /// Keep `HOMEBREW_NO_AUTO_UPDATE=1` in Homebrew's environment file.
    pub no_auto_update: bool,
}

/// `[software]`: which installed software the software-age lens looks at.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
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
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct Prompts {
    pub finding: String,
    pub findings: String,
    pub item: String,
}

/// `[window]`: how the window looks.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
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
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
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
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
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
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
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
    pub categories: Vec<Category>,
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
    pub fn default_categories(self) -> &'static [Category] {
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

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct Monitor {
    /// The app's first screen was answered; until then it checks nothing.
    pub started: bool,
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

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct Managers {
    pub disabled: Vec<ManagerId>,
    pub extra_path: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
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
            started: true,
            // Nothing is written to anyone's tools before they say so.
            auto_apply: false,
            notify: true,
            alert_severity: Severity::Medium,
            notify_severity: None,
            notify_fixes: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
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

impl Default for Managers {
    fn default() -> Self {
        Self {
            // Theirs can break a project for the people it is shared with, or
            // pip itself: set only when chosen (docs/cooldown.md).
            disabled: vec![ManagerId::Uv, ManagerId::Pip],
            extra_path: Vec::new(),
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

impl Config {
    /// Read the settings file, or the template's settings while there is none.
    /// Never writes: [`prepare_file`] creates and upgrades the file at start-up.
    pub fn load() -> Result<Self> {
        let path = path();
        let src = files::read_optional(&path)?.unwrap_or_else(template::render);
        let cfg: Config = toml::from_str(&src).with_context(|| {
            // Not TOML at all, or TOML holding a value that is not a setting's.
            let what = if src.parse::<toml::Table>().is_ok() {
                "settings"
            } else {
                "TOML"
            };
            format!("invalid {what} in {}", path.display())
        })?;
        cfg.validate()
            .with_context(|| format!("invalid settings in {}", path.display()))?;
        Ok(cfg)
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

    pub fn is_enabled(&self, id: ManagerId) -> bool {
        !self.managers.disabled.contains(&id)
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

    pub fn exclude(&self) -> Exclude {
        Exclude::new(self.scan.exclude.iter().map(|p| paths::expand(p.trim())))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unknown_package_manager_does_not_read() {
        let err = toml::from_str::<Config>("[managers]\ndisabled = [\"nmp\"]").unwrap_err();
        assert!(
            err.to_string().contains("unknown package manager `nmp`"),
            "{err}"
        );
    }

    #[test]
    fn appearance_is_system_light_or_dark() {
        let cfg: Config = toml::from_str("[window]\nappearance = \"light\"").unwrap();
        assert_eq!(cfg.window.appearance, Appearance::Light);
        let err = toml::from_str::<Config>("[window]\nappearance = \"sepia\"").unwrap_err();
        assert!(err.to_string().contains("system"), "{err}");
    }

    /// The settings as a TOML table, the way they are written to a file.
    fn as_table(cfg: &Config) -> toml::Table {
        toml::Table::try_from(cfg).expect("settings serialize to a table")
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
                prop::sample::subsequence(Category::ALL.to_vec(), 0..3),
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
                    prop::sample::subsequence(ManagerId::ALL.to_vec(), 0..3),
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
                    cfg.managers.disabled = disabled;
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
                let upgraded = template::add_missing_settings(&text).expect("a valid file upgrades");
                let upgraded: toml::Table = match &upgraded {
                    Some(new) => toml::from_str(new).expect("the upgraded file is valid TOML"),
                    None => partial.clone(),
                };
                // What the file should hold: the user's values over the template's.
                let mut want: toml::Table = toml::from_str(&template::render()).unwrap();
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
                let again = template::add_missing_settings(&toml::to_string(&upgraded).unwrap()).unwrap();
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
