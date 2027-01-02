//! What Lenstica changed in the user's own tools, and putting it back.
//!
//! Every write goes through [`noting`], which keeps what was there before in
//! `changes.json`: the value of each key, not a copy of the file, as some of
//! these files hold tokens and are edited by their owner in between. Undoing
//! puts those values back and leaves the setting alone from then on. A
//! setting someone changed after Lenstica did is theirs, and stays.

use std::collections::BTreeMap;
use std::fmt;
use std::path::PathBuf;
use std::str::FromStr;

use anyhow::{Context as _, Result, bail};
use serde::{Deserialize, Serialize};

use crate::config::{self, Config, ListSetting};
use crate::duration::unquote;
use crate::files::{self, Key};
use crate::lenses;
use crate::managers::{self, Ctx, ManagerId, Tool};
use crate::paths;

/// A setting outside Lenstica's own files that Lenstica writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub enum Setting {
    /// A package manager's minimum release age.
    Cooldown(ManagerId),
    NpmScripts,
    YarnScripts,
    HomebrewUpdates,
}

const NPM_SCRIPTS: &str = "npm-scripts";
const YARN_SCRIPTS: &str = "yarn-scripts";
const HOMEBREW: &str = "homebrew";

impl Setting {
    pub fn all() -> impl Iterator<Item = Self> {
        ManagerId::ALL.into_iter().map(Self::Cooldown).chain([
            Self::NpmScripts,
            Self::YarnScripts,
            Self::HomebrewUpdates,
        ])
    }

    /// The tool's name, and the setting's as the tool spells it.
    pub fn names(self) -> (&'static str, &'static str) {
        match self {
            Self::Cooldown(id) => {
                let spec = managers::get(id).spec();
                (spec.name, spec.setting)
            }
            Self::NpmScripts => ("npm", "ignore-scripts"),
            Self::YarnScripts => ("Yarn", "enableScripts"),
            Self::HomebrewUpdates => ("Homebrew", lenses::homebrew::VAR),
        }
    }

    /// Stop Lenstica setting it again.
    fn leave_alone(self) -> Result<()> {
        match self {
            Self::Cooldown(id) => {
                config::add_to_list(ListSetting::DisabledManagers, id.as_str()).map(|_| ())
            }
            Self::NpmScripts | Self::YarnScripts => {
                config::set_value(&["install_scripts", "block"], false.into())
            }
            Self::HomebrewUpdates => {
                config::set_value(&["homebrew", "no_auto_update"], false.into())
            }
        }
    }
}

impl fmt::Display for Setting {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Cooldown(id) => id.as_str(),
            Self::NpmScripts => NPM_SCRIPTS,
            Self::YarnScripts => YARN_SCRIPTS,
            Self::HomebrewUpdates => HOMEBREW,
        })
    }
}

impl From<Setting> for String {
    fn from(s: Setting) -> Self {
        s.to_string()
    }
}

impl FromStr for Setting {
    type Err = UnknownSetting;

    fn from_str(s: &str) -> Result<Self, UnknownSetting> {
        Self::all()
            .find(|known| known.to_string() == s)
            .ok_or_else(|| UnknownSetting(s.to_string()))
    }
}

impl TryFrom<String> for Setting {
    type Error = UnknownSetting;

    fn try_from(s: String) -> Result<Self, UnknownSetting> {
        s.parse()
    }
}

/// A name that is not a setting Lenstica writes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnknownSetting(String);

impl fmt::Display for UnknownSetting {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let known: Vec<String> = Setting::all().map(|s| s.to_string()).collect();
        write!(
            f,
            "`{}` is not a setting Lenstica writes (known: {})",
            self.0,
            known.join(", ")
        )
    }
}

impl std::error::Error for UnknownSetting {}

/// Where a setting is kept: a file, and its key there (Cargo has two).
pub struct Place {
    pub path: PathBuf,
    pub keys: Vec<Key>,
}

/// What a [`Place`]'s keys hold, each as its file writes it.
type Values = Vec<Option<String>>;

impl Place {
    fn values(&self) -> Result<Values> {
        self.values_in(&files::read_optional(&self.path)?.unwrap_or_default())
    }

    fn values_in(&self, src: &str) -> Result<Values> {
        self.keys
            .iter()
            .map(|key| key.get(src))
            .collect::<Result<_>>()
            .with_context(|| self.path.display().to_string())
    }

    /// Write these values into the file, and nothing else.
    pub fn put(&self, values: &[Option<String>]) -> Result<()> {
        let mut text = files::read_optional(&self.path)?.unwrap_or_default();
        for (key, value) in self.keys.iter().zip(values) {
            text = key
                .put(&text, value.as_deref())
                .with_context(|| self.path.display().to_string())?;
        }
        files::put_back(&self.path, &text)
    }
}

/// One change Lenstica made and has not undone.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Change {
    before: Values,
    after: Values,
    /// Made by a version that set it without asking.
    #[serde(default)]
    unasked: bool,
}

impl Change {
    /// What was there before, as a person reads it; `None` when it was not set.
    pub fn before(&self) -> Option<&str> {
        first(&self.before)
    }

    /// What undoing it would do.
    pub fn preview(&self) -> Outcome {
        Outcome::WouldUndo {
            from: first(&self.after).map(str::to_string),
            to: self.before().map(str::to_string),
        }
    }
}

fn first(values: &Values) -> Option<&str> {
    values.iter().flatten().next().map(|v| unquote(v))
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Changes {
    /// Whether what versions before this file existed had set was looked for.
    earlier: bool,
    /// Whether what was set without asking was told, and kept or undone.
    told: bool,
    made: BTreeMap<Setting, Change>,
}

fn path() -> PathBuf {
    paths::state_dir().join("changes.json")
}

fn load() -> Changes {
    files::read_state_or_default(&path())
}

fn update(edit: impl FnOnce(&mut Changes)) -> Result<()> {
    files::with_state_lock(|| {
        let mut changes = load();
        edit(&mut changes);
        files::save_json(&path(), &changes).context("cannot save what Lenstica changed")
    })
}

/// Every change Lenstica made and has not undone.
pub fn changes() -> BTreeMap<Setting, Change> {
    load().made
}

/// The cooldowns an earlier version set without asking, until [`told`].
pub fn unasked() -> Vec<ManagerId> {
    let changes = load();
    if changes.told {
        return Vec::new();
    }
    changes
        .made
        .iter()
        .filter_map(|(setting, change)| match setting {
            Setting::Cooldown(id) if change.unasked => Some(*id),
            _ => None,
        })
        .collect()
}

/// The user has seen what was set without asking: say it no more.
pub fn told() -> Result<()> {
    update(|changes| changes.told = true)
}

/// Run `write`, which sets `setting` at `place`, and keep what was there before.
pub fn noting<T>(setting: Setting, place: &Place, write: impl FnOnce() -> Result<T>) -> Result<T> {
    let before = place.values()?;
    let done = write();
    let after = place.values()?;
    if after != before {
        update(|changes| {
            // Lenstica changing its own value (another age) keeps the first
            // one; a value someone set since then is what there was before.
            let change = match changes.made.remove(&setting) {
                Some(earlier) if earlier.after == before => Change { after, ..earlier },
                _ => Change {
                    before,
                    after,
                    unasked: false,
                },
            };
            if change.before != change.after {
                changes.made.insert(setting, change);
            }
        })?;
    }
    done
}

/// What undoing a setting did.
#[derive(Clone, Debug, Serialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum Outcome {
    /// Put back what was there before: `None`, no setting.
    Undone {
        from: Option<String>,
        to: Option<String>,
    },
    /// Someone changed it after Lenstica did, so it was left as it is.
    ChangedSince {
        now: Option<String>,
    },
    /// What undoing would put back.
    WouldUndo {
        from: Option<String>,
        to: Option<String>,
    },
    Failed {
        error: String,
    },
}

/// A setting, and what undoing it did.
#[derive(Clone, Debug, Serialize)]
pub struct Undone {
    pub setting: Setting,
    /// The tool, and the setting as the tool spells it.
    pub name: &'static str,
    pub key: &'static str,
    #[serde(flatten)]
    pub outcome: Outcome,
}

impl Undone {
    fn new(setting: Setting, outcome: Outcome) -> Self {
        let (name, key) = setting.names();
        Self {
            setting,
            name,
            key,
            outcome,
        }
    }
}

/// The changes to `only` these settings, or all of them when it is empty. An
/// error for one Lenstica has not changed.
fn chosen(only: &[Setting]) -> Result<Vec<(Setting, Change)>> {
    let mut made = changes();
    if only.is_empty() {
        return Ok(made.into_iter().collect());
    }
    only.iter()
        .map(|&setting| {
            let (name, key) = setting.names();
            let change = made
                .remove(&setting)
                .with_context(|| format!("Lenstica has not changed {name}'s {key}"))?;
            Ok((setting, change))
        })
        .collect()
}

/// What [`undo_all`] would do.
pub fn preview(only: &[Setting]) -> Result<Vec<Undone>> {
    let chosen = chosen(only)?;
    Ok(chosen
        .iter()
        .map(|(setting, change)| Undone::new(*setting, change.preview()))
        .collect())
}

/// Put these settings back as they were, or every one when `only` is empty,
/// and stop setting them.
pub fn undo_all(only: &[Setting], ctx: &Ctx) -> Result<Vec<Undone>> {
    let chosen = chosen(only)?;
    if only.is_empty() && !chosen.is_empty() {
        // Nor a package manager installed later.
        config::set_value(&["monitor", "auto_apply"], false.into())?;
    }
    Ok(chosen
        .iter()
        .map(|(setting, change)| {
            let outcome = put_back(*setting, change, ctx).unwrap_or_else(|e| Outcome::Failed {
                error: format!("{e:#}"),
            });
            Undone::new(*setting, outcome)
        })
        .collect())
}

fn put_back(setting: Setting, change: &Change, ctx: &Ctx) -> Result<Outcome> {
    // First, so a running app does not set it again in between.
    setting.leave_alone()?;
    let (place, tool) = find(setting, ctx);
    let now = place.values()?;
    let outcome = if now == change.after {
        match (setting, &tool) {
            (Setting::Cooldown(id), tool) => {
                managers::get(id).restore(tool, &change.before, ctx)?;
            }
            (Setting::NpmScripts, tool) => {
                lenses::scripts::restore_npm(&tool.bin, &ctx.search, change.before())?;
            }
            (Setting::YarnScripts | Setting::HomebrewUpdates, _) => place.put(&change.before)?,
        }
        let left = place.values()?;
        if left != change.before {
            bail!(
                "{} still has {}",
                paths::tilde(&place.path),
                first(&left).unwrap_or("no setting")
            );
        }
        Outcome::Undone {
            from: first(&now).map(str::to_string),
            to: change.before().map(str::to_string),
        }
    } else {
        Outcome::ChangedSince {
            now: first(&now).map(str::to_string),
        }
    };
    update(|changes| {
        changes.made.remove(&setting);
    })?;
    Ok(outcome)
}

/// Where `setting` is on this machine, and the program it belongs to. One
/// that is gone still has its file.
fn find(setting: Setting, ctx: &Ctx) -> (Place, Tool) {
    let tool = |id| managers::locate(managers::get(id), ctx).unwrap_or_else(Tool::missing);
    match setting {
        Setting::Cooldown(id) => {
            let tool = tool(id);
            (managers::get(id).place(&tool), tool)
        }
        Setting::NpmScripts => (lenses::scripts::npm_place(), tool(ManagerId::Npm)),
        Setting::YarnScripts => (lenses::scripts::yarn_place(), Tool::missing()),
        Setting::HomebrewUpdates => (lenses::homebrew::place(), Tool::missing()),
    }
}

/// Once, where Lenstica ran before it kept its changes: note the settings
/// that hold exactly what it sets. A file it edited itself has its backup to
/// say what was there; for the rest, nothing was.
pub fn note_earlier(cfg: &Config, ctx: &Ctx) -> Result<()> {
    if load().earlier {
        return Ok(());
    }
    let mut found = Vec::new();
    if cfg.monitor.auto_apply && !lenses::store::load().is_empty() {
        for setting in Setting::all() {
            // A file that does not read has nothing to undo here.
            if let Ok(Some(change)) = earlier_change(setting, ctx) {
                found.push((setting, change));
            }
        }
    }
    update(|changes| {
        for (setting, change) in found {
            changes.made.entry(setting).or_insert(change);
        }
        changes.earlier = true;
    })
}

fn earlier_change(setting: Setting, ctx: &Ctx) -> Result<Option<Change>> {
    let (place, _) = find(setting, ctx);
    let (sets, by_itself) = match setting {
        Setting::Cooldown(id) => (
            managers::get(id).target(ctx.days),
            !managers::get(id).spec().own_command,
        ),
        Setting::NpmScripts => ("true".to_string(), false),
        Setting::YarnScripts => ("false".to_string(), true),
        Setting::HomebrewUpdates => ("1".to_string(), true),
    };
    let after = place.values()?;
    if first(&after) != Some(sets.as_str()) {
        return Ok(None);
    }
    let before = if by_itself {
        match files::read_backup(&place.path)? {
            Some(original) => place.values_in(&original)?,
            None => return Ok(None),
        }
    } else {
        vec![None; after.len()]
    };
    Ok((before != after).then_some(Change {
        before,
        after,
        unasked: true,
    }))
}
