//! One module per supported package manager. Each knows where its user-level
//! setting lives, how to read and write it, the unit it counts in, and the
//! first release that understands it.

mod bun;
mod cargo;
pub(crate) mod npm;
mod pip;
mod pnpm;
mod poetry;
mod uv;
pub(crate) mod yarn;

use std::ffi::OsString;
use std::fmt;
use std::path::{Path, PathBuf};
use std::str::FromStr;

use anyhow::{Result, bail};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::config::Config;
use crate::duration::{DAY, humanize, parse_age};
use crate::exec;
use crate::files::Key;
use crate::paths::tilde;
use crate::undo::{self, Setting};
use crate::version::Version;

pub struct Ctx {
    pub days: u32,
    pub search: OsString,
    pub now: DateTime<Utc>,
}

impl Ctx {
    pub fn new(cfg: &Config) -> Self {
        Self {
            days: cfg.min_days,
            search: exec::search_path(&cfg.extra_path()),
            now: Utc::now(),
        }
    }
}

/// A package manager Lenstica configures, as settings and commands name it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase", try_from = "String")]
pub enum ManagerId {
    Npm,
    Pnpm,
    Yarn,
    Bun,
    Uv,
    Pip,
    Poetry,
    Cargo,
}

impl ManagerId {
    /// Every one, in the order they are listed and applied.
    pub const ALL: [ManagerId; 8] = [
        ManagerId::Npm,
        ManagerId::Pnpm,
        ManagerId::Yarn,
        ManagerId::Bun,
        ManagerId::Uv,
        ManagerId::Pip,
        ManagerId::Poetry,
        ManagerId::Cargo,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            ManagerId::Npm => "npm",
            ManagerId::Pnpm => "pnpm",
            ManagerId::Yarn => "yarn",
            ManagerId::Bun => "bun",
            ManagerId::Uv => "uv",
            ManagerId::Pip => "pip",
            ManagerId::Poetry => "poetry",
            ManagerId::Cargo => "cargo",
        }
    }
}

impl fmt::Display for ManagerId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for ManagerId {
    type Err = UnknownManager;

    fn from_str(s: &str) -> Result<Self, UnknownManager> {
        ManagerId::ALL
            .into_iter()
            .find(|id| id.as_str() == s)
            .ok_or_else(|| UnknownManager(s.to_string()))
    }
}

impl TryFrom<String> for ManagerId {
    type Error = UnknownManager;

    fn try_from(s: String) -> Result<Self, UnknownManager> {
        s.parse()
    }
}

/// A name that is not a package manager Lenstica configures.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnknownManager(String);

impl fmt::Display for UnknownManager {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let known: Vec<&str> = ManagerId::ALL.iter().map(|id| id.as_str()).collect();
        write!(
            f,
            "unknown package manager `{}` (known: {})",
            self.0,
            known.join(", ")
        )
    }
}

impl std::error::Error for UnknownManager {}

/// What Lenstica knows of a package manager without running it.
pub struct Spec {
    pub id: ManagerId,
    pub name: &'static str,
    /// Its programs, in the order they are looked for.
    pub binaries: &'static [&'static str],
    /// The first release that understands the setting.
    pub min_version: Version,
    /// The setting's name as the package manager spells it.
    pub setting: &'static str,
    /// Seconds per unit of a bare number in the setting.
    pub bare_unit: i64,
    /// Whether a changed file keeps a backup beside it: not for those Lenstica
    /// used to change with the manager's own command, as `.npmrc` can hold a token.
    pub backup: bool,
    /// Environment variables that take the place of the setting or its file.
    pub overrides: &'static [&'static str],
}

pub struct Tool {
    pub bin: PathBuf,
    pub version: Option<Version>,
    /// The version as the tool printed it (`25.0`, not `25.0.0`).
    pub version_text: Option<String>,
}

pub enum Gate {
    Supported,
    TooOld,
    /// Supported, with something the user should know.
    Note(String),
}

/// Says so when one of these environment variables is set, in any case.
pub(crate) fn overridden(names: &[&str]) -> Option<String> {
    std::env::vars_os()
        .filter(|(_, value)| !value.is_empty())
        .map(|(name, _)| name.to_string_lossy().into_owned())
        .find(|name| names.iter().any(|n| n.eq_ignore_ascii_case(name)))
        .map(|name| format!("{name} is set, and is used instead of the file Lenstica changes"))
}

pub trait Manager: Send + Sync {
    fn spec(&self) -> &'static Spec;
    /// The value that enforces `days`, in this manager's syntax: by default
    /// a bare number of [`Spec::bare_unit`]s.
    fn target(&self, days: u32) -> String {
        (i64::from(days) * DAY / self.spec().bare_unit).to_string()
    }
    /// Whether the manager itself understands `raw`. By default only a bare
    /// whole number does; Lenstica's own parser reads far more, and a value
    /// it reads but the manager rejects must not look fine.
    fn accepts(&self, raw: &str) -> bool {
        crate::duration::unquote(raw).parse::<u64>().is_ok()
    }
    /// The user-level file the setting is kept in.
    fn location(&self, tool: &Tool) -> PathBuf;
    /// The setting's keys in that file.
    fn keys(&self, file: &Path) -> Vec<Key>;
    fn read(&self, tool: &Tool, ctx: &Ctx) -> Result<Option<String>>;
    /// The value as the file writes it.
    fn literal(&self, value: &str) -> String {
        value.to_string()
    }
    /// Why the user's file is not the one to change, when it isn't.
    fn refuses(&self) -> Option<String> {
        overridden(self.spec().overrides)
    }
    /// Whether [`Manager::read`] gives the value in force, whatever sets it.
    fn reads_what_counts(&self) -> bool {
        false
    }

    fn gate(&self, version: Option<Version>) -> Gate {
        default_gate(self.spec().min_version, version)
    }
}

/// Supported from `min_version` on.
pub(crate) fn default_gate(min_version: Version, version: Option<Version>) -> Gate {
    match version {
        Some(v) if v < min_version => Gate::TooOld,
        Some(_) => Gate::Supported,
        None => Gate::Note("version could not be determined".to_string()),
    }
}

pub fn get(id: ManagerId) -> &'static dyn Manager {
    match id {
        ManagerId::Npm => &npm::Npm,
        ManagerId::Pnpm => &pnpm::Pnpm,
        ManagerId::Yarn => &yarn::Yarn,
        ManagerId::Bun => &bun::Bun,
        ManagerId::Uv => &uv::Uv,
        ManagerId::Pip => &pip::Pip,
        ManagerId::Poetry => &poetry::Poetry,
        ManagerId::Cargo => &cargo::Cargo,
    }
}

pub fn all() -> [&'static dyn Manager; 8] {
    ManagerId::ALL.map(get)
}

/// Package managers Lenstica can detect but not configure.
pub struct Unsupported {
    pub id: &'static str,
    pub name: &'static str,
    pub binaries: &'static [&'static str],
    pub note: &'static str,
}

pub const NO_SETTING: &str = "no user-level minimum-age setting that Lenstica can manage";

pub const UNSUPPORTED: &[Unsupported] = &[
    Unsupported {
        id: "brew",
        name: "Homebrew",
        binaries: &["brew"],
        note: NO_SETTING,
    },
    Unsupported {
        id: "gem",
        name: "RubyGems",
        binaries: &["gem"],
        note: NO_SETTING,
    },
    Unsupported {
        id: "go",
        name: "Go modules",
        binaries: &["go"],
        note: NO_SETTING,
    },
    Unsupported {
        id: "composer",
        name: "Composer",
        binaries: &["composer"],
        note: NO_SETTING,
    },
    Unsupported {
        id: "deno",
        name: "Deno",
        binaries: &["deno"],
        note: "per-project only: set minimumDependencyAge in each deno.json",
    },
    Unsupported {
        id: "conda",
        name: "conda",
        binaries: &["conda", "mamba", "micromamba"],
        note: NO_SETTING,
    },
    Unsupported {
        id: "pixi",
        name: "pixi",
        binaries: &["pixi"],
        note: NO_SETTING,
    },
    Unsupported {
        id: "dotnet",
        name: "NuGet (dotnet)",
        binaries: &["dotnet", "nuget"],
        note: NO_SETTING,
    },
    Unsupported {
        id: "maven",
        name: "Maven",
        binaries: &["mvn"],
        note: NO_SETTING,
    },
    Unsupported {
        id: "gradle",
        name: "Gradle",
        binaries: &["gradle"],
        note: NO_SETTING,
    },
    Unsupported {
        id: "cocoapods",
        name: "CocoaPods",
        binaries: &["pod"],
        note: NO_SETTING,
    },
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    /// Enforces exactly the configured age.
    Ok,
    /// Enforces more than the configured age.
    Stronger,
    /// No setting, or one that disables the cooldown.
    Missing,
    /// Enforces less than the configured age.
    Weaker,
    /// Installed release predates the setting.
    Outdated,
    /// The setting could not be read.
    Error,
}

impl State {
    pub fn is_problem(self) -> bool {
        matches!(
            self,
            State::Missing | State::Weaker | State::Outdated | State::Error
        )
    }

    /// Problems `apply` can fix by writing the setting.
    pub fn is_fixable(self) -> bool {
        matches!(self, State::Missing | State::Weaker | State::Error)
    }

    /// A stable name for finding keys, which must not change with a rename.
    pub fn key(self) -> &'static str {
        match self {
            State::Ok => "Ok",
            State::Stronger => "Stronger",
            State::Missing => "Missing",
            State::Weaker => "Weaker",
            State::Outdated => "Outdated",
            State::Error => "Error",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ManagerStatus {
    pub id: ManagerId,
    pub name: &'static str,
    pub binary: String,
    pub version: Option<String>,
    pub min_version: String,
    pub setting: &'static str,
    pub location: String,
    /// The file behind `location`, watched by the menu bar app for hand edits.
    #[serde(skip)]
    pub path: PathBuf,
    pub current: Option<String>,
    pub current_age: Option<String>,
    pub target: String,
    pub state: State,
    pub detail: Option<String>,
    pub note: Option<String>,
}

/// The manager's program: the first of its names on the search path.
pub fn binary(spec: &Spec, ctx: &Ctx) -> Option<PathBuf> {
    spec.binaries
        .iter()
        .find_map(|b| exec::find(b, &ctx.search))
}

/// The manager's program, and its version.
pub fn locate(m: &dyn Manager, ctx: &Ctx) -> Option<Tool> {
    let bin = binary(m.spec(), ctx)?;
    let (version, version_text) = exec::version_text_of(&bin, &ctx.search).unzip();
    Some(Tool {
        bin,
        version,
        version_text,
    })
}

/// A manager's status before its setting is read: found, and `Ok` so far.
fn blank(m: &dyn Manager, tool: &Tool, ctx: &Ctx) -> ManagerStatus {
    let spec = m.spec();
    let mut status = ManagerStatus {
        id: spec.id,
        name: spec.name,
        binary: tilde(&tool.bin),
        version: tool.version.map(|v| v.to_string()),
        min_version: spec.min_version.to_string(),
        setting: spec.setting,
        location: String::new(),
        path: m.location(tool),
        current: None,
        current_age: None,
        target: m.target(ctx.days),
        state: State::Ok,
        detail: None,
        note: None,
    };
    status.location = tilde(&status.path);
    status
}

/// What is shown for a manager whose check crashed: an error, not nothing.
pub fn crashed(m: &dyn Manager, tool: &Tool, ctx: &Ctx) -> ManagerStatus {
    let mut status = blank(m, tool, ctx);
    status.state = State::Error;
    status.detail = Some("the check crashed".to_string());
    status
}

pub fn inspect(m: &dyn Manager, tool: &Tool, ctx: &Ctx) -> ManagerStatus {
    let spec = m.spec();
    let target_secs = i64::from(ctx.days) * DAY;
    let mut status = blank(m, tool, ctx);
    match m.gate(tool.version) {
        Gate::TooOld => {
            status.state = State::Outdated;
            status.detail = Some(format!("needs {} {} or newer", spec.name, spec.min_version));
            return status;
        }
        Gate::Note(note) => status.note = Some(note),
        Gate::Supported => {}
    }
    if !m.reads_what_counts()
        && let Some(why) = m.refuses()
    {
        status.state = State::Error;
        status.detail = Some(why);
        return status;
    }
    match m.read(tool, ctx) {
        Err(e) => {
            status.state = State::Error;
            status.detail = Some(format!("{e:#}"));
        }
        Ok(None) => status.state = State::Missing,
        Ok(Some(raw)) => {
            let secs = parse_age(&raw, spec.bare_unit, ctx.now);
            status.current_age = secs.map(humanize);
            status.current = Some(raw);
            status.state = match secs {
                None => {
                    status.detail = Some("value not recognised".to_string());
                    State::Error
                }
                Some(_) if !m.accepts(status.current.as_deref().unwrap_or_default()) => {
                    status.detail = Some(format!(
                        "{} does not understand this value; it expects {}",
                        spec.name,
                        m.target(ctx.days)
                    ));
                    State::Error
                }
                Some(0) => State::Missing,
                Some(s) if s < target_secs => State::Weaker,
                Some(s) if s > target_secs => State::Stronger,
                Some(_) => State::Ok,
            };
        }
    }
    status
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Make every manager enforce exactly the configured age.
    Exact,
    /// Only fix managers that enforce less than the configured age.
    ProblemsOnly,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum Action {
    Changed { from: Option<String>, to: String },
    WouldChange { from: Option<String>, to: String },
    Unchanged,
    Skipped { reason: String },
    Failed { error: String },
}

#[derive(Debug, Clone, Serialize)]
pub struct Outcome {
    pub id: ManagerId,
    pub name: &'static str,
    pub location: String,
    #[serde(flatten)]
    pub action: Action,
}

pub fn apply(m: &dyn Manager, ctx: &Ctx, mode: Mode, dry_run: bool) -> Option<Outcome> {
    let tool = locate(m, ctx)?;
    let before = inspect(m, &tool, ctx);
    let target = before.target.clone();
    let wanted = match before.state {
        State::Outdated => {
            let reason = before.detail.clone().unwrap_or_default();
            return Some(outcome(&before, Action::Skipped { reason }));
        }
        State::Ok => false,
        State::Stronger => mode == Mode::Exact,
        State::Missing | State::Weaker | State::Error => true,
    };
    let from = before.current.clone();
    let action = if !wanted {
        Action::Unchanged
    } else if let Some(error) = m.refuses() {
        Action::Failed { error }
    } else if dry_run {
        Action::WouldChange { from, to: target }
    } else {
        // Problems are fixed without being asked only while `auto_apply` is on,
        // and never by replacing a value that is stronger, or not understood.
        let weaker = |value: &&str| {
            parse_age(value, m.spec().bare_unit, ctx.now)
                .is_some_and(|secs| secs <= i64::from(ctx.days) * DAY)
        };
        let allowed = |cfg: &Config, held: &[&str]| {
            cfg.is_enabled(m.spec().id)
                && (mode == Mode::Exact || (cfg.monitor.auto_apply && held.iter().all(weaker)))
        };
        let set = undo::set(
            Setting::Cooldown(m.spec().id),
            &m.location(&tool),
            &m.literal(&target),
            allowed,
        );
        match set {
            Err(e) => Action::Failed {
                error: format!("{e:#}"),
            },
            Ok(()) => {
                let after = inspect(m, &tool, ctx);
                if after.state == State::Ok {
                    Action::Changed { from, to: target }
                } else {
                    Action::Failed {
                        error: format!(
                            "wrote {target}, but {} now reports {}{}",
                            m.spec().name,
                            after.current.as_deref().unwrap_or("nothing"),
                            after.detail.map_or_else(String::new, |d| format!(" ({d})"))
                        ),
                    }
                }
            }
        }
    };
    Some(outcome(&before, action))
}

fn outcome(status: &ManagerStatus, action: Action) -> Outcome {
    Outcome {
        id: status.id,
        name: status.name,
        location: status.location.clone(),
        action,
    }
}

/// Apply to every enabled manager (or the `only` subset) in parallel.
pub fn apply_all(
    cfg: &Config,
    ctx: &Ctx,
    only: &[ManagerId],
    mode: Mode,
    dry_run: bool,
) -> Vec<Outcome> {
    let selected: Vec<&'static dyn Manager> = all()
        .into_iter()
        .filter(|m| cfg.is_enabled(m.spec().id))
        .filter(|m| only.is_empty() || only.contains(&m.spec().id))
        .collect();
    std::thread::scope(|s| {
        let handles: Vec<_> = selected
            .iter()
            .map(|&m| (m, s.spawn(move || apply(m, ctx, mode, dry_run))))
            .collect();
        handles
            .into_iter()
            .filter_map(|(m, h)| {
                // A manager whose thread panicked is reported, not dropped.
                h.join().unwrap_or_else(|_| {
                    Some(Outcome {
                        id: m.spec().id,
                        name: m.spec().name,
                        location: String::new(),
                        action: Action::Failed {
                            error: "crashed while applying the setting".to_string(),
                        },
                    })
                })
            })
            .collect()
    })
}

/// `config get` answers that mean "not set".
pub(crate) fn unset_marker(value: &str) -> bool {
    matches!(value.trim(), "" | "null" | "undefined" | "None")
}

/// `N days` / `1 day`, the duration syntax uv and Cargo read.
pub(crate) fn days_text(days: u32) -> String {
    format!("{days} {}", if days == 1 { "day" } else { "days" })
}

fn program(bin: &Path) -> String {
    bin.file_stem().map_or_else(
        || bin.display().to_string(),
        |s| s.to_string_lossy().into_owned(),
    )
}

/// A setting the tool prints with `args` (`npm config get x`): its last
/// line, `None` when unset. `missing` is the tool's error for an unset key,
/// for tools that fail instead of printing nothing.
pub(crate) fn cli_get(
    tool: &Tool,
    ctx: &Ctx,
    args: &[&str],
    missing: Option<&str>,
) -> Result<Option<String>> {
    let out = exec::run(&tool.bin, args, &ctx.search)?;
    if !out.success {
        if missing.is_some_and(|m| out.stderr.contains(m)) {
            return Ok(None);
        }
        bail!(
            "`{} {}` failed: {}",
            program(&tool.bin),
            args.join(" "),
            out.error_text()
        );
    }
    Ok(out
        .last_line()
        .filter(|v| !unset_marker(v))
        .map(str::to_string))
}

/// Read `keys` from a TOML settings file; `None` when the file or key is missing.
pub(crate) fn toml_file_get(path: &Path, keys: &[&str]) -> Result<Option<String>> {
    use anyhow::Context as _;
    match crate::files::read_optional(path)? {
        Some(src) => crate::files::toml_get(&src, keys).with_context(|| path.display().to_string()),
        None => Ok(None),
    }
}
