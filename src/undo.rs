//! What Lenstica changed in the user's own tools, and putting it back.
//!
//! Every setting is written by [`set`], which first keeps what was there in
//! `changes.json`: the value of each key and the file it is in, not a copy of
//! the file, as some of these files hold tokens and are edited by their owner
//! in between. Setting and undoing both change that one value in the file's
//! text, without running the tool, and leave alone a file written in a way that
//! is not read safely here. What is undone is left alone from then on, and a
//! setting someone changed after Lenstica did is theirs, and stays.

use std::fmt;
use std::path::{Path, PathBuf};
use std::str::FromStr;

use anyhow::{Context as _, Result, bail};
use serde::{Deserialize, Serialize};

use crate::config::{self, Config, ListSetting};
use crate::duration::unquote;
use crate::files::{self, Key};
use crate::lenses;
use crate::managers::{self, Ctx, ManagerId};
use crate::paths;
use crate::system;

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
            Self::NpmScripts => ("npm", lenses::scripts::NPM_KEY),
            Self::YarnScripts => ("Yarn", lenses::scripts::YARN_KEY),
            Self::HomebrewUpdates => ("Homebrew", lenses::homebrew::VAR),
        }
    }

    /// Its keys in `file`.
    fn keys(self, file: &Path) -> Vec<Key> {
        match self {
            Self::Cooldown(id) => managers::get(id).keys(file),
            Self::NpmScripts => vec![Key::Ini(None, lenses::scripts::NPM_KEY)],
            Self::YarnScripts => vec![Key::Yaml(lenses::scripts::YARN_KEY)],
            Self::HomebrewUpdates => vec![Key::Env(lenses::homebrew::VAR)],
        }
    }

    /// Whether its file keeps a backup beside it.
    fn backup(self) -> bool {
        match self {
            Self::Cooldown(id) => managers::get(id).spec().backup,
            Self::NpmScripts => false,
            Self::YarnScripts | Self::HomebrewUpdates => true,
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

/// Held by whoever changes the user's tools' settings, so that what is noted is
/// what was there, and nothing is set with settings an undo has just replaced.
const LOCK: &str = "tools";

/// What a setting's keys hold, each as its file writes it.
type Values = Vec<Option<String>>;

fn values(keys: &[Key], text: &str) -> Result<Values> {
    keys.iter()
        .map(|key| key.check(text).and_then(|()| key.get(text)))
        .collect()
}

/// The value as a person reads it: of the first key that has one.
fn first(values: &Values) -> Option<&str> {
    values.iter().flatten().next().map(|v| unquote(v))
}

/// `text` with its `keys` changed from what they hold `now` to `wanted`.
/// `made`: whose section or table Lenstica made, to go with its last key.
fn with(keys: &[Key], text: &str, now: &Values, wanted: &Values, made: &[bool]) -> Result<String> {
    let mut new = text.to_string();
    for (i, key) in keys.iter().enumerate() {
        if now[i] != wanted[i] {
            new = key.put(&new, wanted[i].as_deref(), made.get(i) == Some(&true))?;
        }
    }
    let got = values(keys, &new)?;
    if got != *wanted {
        bail!("it would have {}", first(&got).unwrap_or("no setting"));
    }
    Ok(new)
}

/// Write a file's new text, or remove it, unless it is no longer as it was read.
fn write(file: &Path, read: Option<&str>, write: impl FnOnce() -> Result<()>) -> Result<()> {
    if files::read_optional(file)?.as_deref() != read {
        bail!("{} has just changed; try again", paths::tilde(file));
    }
    write()
}

/// One change Lenstica made and has not undone.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Change {
    pub setting: Setting,
    /// The file it was made in, links followed.
    pub file: PathBuf,
    /// The same as the tool names it, which says how it is written.
    path: PathBuf,
    /// Whether that file was there before.
    existed: bool,
    /// Whether each key's section or table is there only since.
    made_table: Vec<bool>,
    before: Values,
    /// What Lenstica left there. Two while it is being written: what it left
    /// the last time, and what it is writing, as either may be there if it stops.
    after: Vec<Values>,
    /// Set by an earlier version, most likely: it kept no note, and someone
    /// may have chosen the same value themself.
    #[serde(default)]
    pub unsure: bool,
    /// Set by an earlier version, which didn't ask.
    #[serde(default)]
    unasked: bool,
}

/// What undoing a change would do.
enum Plan {
    /// Someone changed it since.
    Leave { now: Option<String> },
    Restore {
        from: Option<String>,
        /// The file's text, as read and as it is to be; none to remove a file
        /// there was none of before.
        read: String,
        new: Option<String>,
    },
}

impl Change {
    /// What was there before, as a person reads it; `None` when it was not set.
    pub fn before(&self) -> Option<&str> {
        first(&self.before).map(|v| if v.is_empty() { "(empty)" } else { v })
    }

    fn plan(&self) -> Result<Plan> {
        let shown = paths::tilde(&self.file);
        if files::resolve(&self.file)? != self.file {
            bail!("{shown} is somewhere else now: put the setting back by hand");
        }
        let keys = self.setting.keys(&self.path);
        let Some(read) = files::read_optional(&self.file)? else {
            return Ok(Plan::Leave { now: None });
        };
        let now = values(&keys, &read).with_context(|| shown.clone())?;
        let from = first(&now).map(str::to_string);
        if !self.after.contains(&now) {
            return Ok(Plan::Leave { now: from });
        }
        let new = with(&keys, &read, &now, &self.before, &self.made_table).context(shown)?;
        Ok(Plan::Restore {
            from,
            new: (self.existed || !new.trim().is_empty()).then_some(new),
            read,
        })
    }

    fn undone(&self, outcome: Outcome) -> Undone {
        let (name, key) = self.setting.names();
        Undone {
            setting: self.setting,
            name,
            key,
            file: paths::tilde(&self.file),
            outcome,
        }
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Changes {
    /// Whether what versions before this file existed had set was looked for.
    earlier: bool,
    /// Whether what was set without asking was told, and kept or undone.
    told: bool,
    made: Vec<Change>,
}

impl Changes {
    fn take(&mut self, setting: Setting, file: &Path) -> Option<Change> {
        let at = self
            .made
            .iter()
            .position(|c| c.setting == setting && c.file == file)?;
        Some(self.made.remove(at))
    }

    /// Keep `change` in place of an earlier one to the same setting and file.
    fn put(&mut self, change: Change) {
        self.take(change.setting, &change.file);
        self.made.push(change);
        self.made.sort_by_key(|c| c.setting);
    }

    /// Add the cooldowns an earlier version set, unless that was done before.
    fn add(&mut self, earlier: Vec<Change>) {
        if !std::mem::replace(&mut self.earlier, true) {
            for change in earlier {
                if !self.made.iter().any(|c| c.setting == change.setting) {
                    self.put(change);
                }
            }
        }
    }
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

/// Every change Lenstica made and has not undone, for Settings.
#[cfg(feature = "tray")]
pub fn changes() -> Vec<Change> {
    load().made
}

/// The package managers whose cooldown an earlier version set without asking,
/// until [`told`].
pub fn unasked() -> Vec<ManagerId> {
    let changes = load();
    if changes.told {
        return Vec::new();
    }
    changes
        .made
        .iter()
        .filter(|c| c.unasked)
        .filter_map(|c| match c.setting {
            Setting::Cooldown(id) => Some(id),
            _ => None,
        })
        .collect()
}

/// The user has seen what was set without asking: say it no more.
pub fn told() -> Result<()> {
    update(|changes| changes.told = true)
}

/// Set `setting` to `value`, as its file at `path` writes it, after keeping
/// what was there. Not if that isn't `allowed`, given the settings, which may
/// have changed since the caller read them, and the values the file has now.
pub fn set(
    setting: Setting,
    path: &Path,
    value: &str,
    allowed: impl FnOnce(&Config, &[&str]) -> bool,
) -> Result<()> {
    system::exclusive(LOCK, || {
        let (name, key) = setting.names();
        let file = files::resolve(path)?;
        let shown = || format!("{} was left as it is", paths::tilde(&file));
        let keys = setting.keys(path);
        let read = files::read_optional(&file)?;
        let text = read.as_deref().unwrap_or_default();
        let now = values(&keys, text).with_context(shown)?;
        let held: Vec<&str> = now.iter().flatten().map(|v| unquote(v)).collect();
        if !allowed(&Config::load()?, &held) {
            bail!("{name}'s {key} is to be left as it is");
        }
        // The first key, and the others where they are used already.
        let wanted: Values = (now.iter().enumerate())
            .map(|(i, v)| (i == 0 || v.is_some()).then(|| value.to_string()))
            .collect();
        if now == wanted {
            return Ok(());
        }
        let new = with(&keys, text, &now, &wanted, &[]).with_context(shown)?;
        // Lenstica changing its own value (another age) keeps the first one; a
        // value someone set since then is what there was before.
        let earlier = load()
            .take(setting, &file)
            .filter(|c| c.after.contains(&now));
        let change = match earlier {
            Some(earlier) => Change {
                after: vec![now, wanted.clone()],
                ..earlier
            },
            None => Change {
                setting,
                file: file.clone(),
                path: path.to_path_buf(),
                existed: read.is_some(),
                made_table: keys
                    .iter()
                    .map(|key| key.has_table(text).map(|there| !there))
                    .collect::<Result<_>>()?,
                before: now,
                after: vec![wanted.clone()],
                unsure: false,
                unasked: false,
            },
        };
        // First, so that stopping half way loses nothing.
        update(|changes| changes.put(change.clone()))?;
        write(&file, read.as_deref(), || {
            if setting.backup() {
                files::write_atomic(&file, &new)
            } else {
                files::rewrite(&file, &new)
            }
        })?;
        update(|changes| {
            if change.before == wanted {
                changes.take(setting, &file);
            } else {
                changes.put(Change {
                    after: vec![wanted],
                    ..change
                });
            }
        })
    })
}

/// What undoing a setting did, or would do.
#[derive(Clone, Debug, Serialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum Outcome {
    /// Put back what was there before: `None`, no setting.
    Undone {
        from: Option<String>,
        to: Option<String>,
    },
    /// What undoing would put back.
    WouldUndo {
        from: Option<String>,
        to: Option<String>,
    },
    /// Someone changed it after Lenstica did, so it stays as it is.
    ChangedSince {
        now: Option<String>,
    },
    /// Most likely an earlier version's, but it may be the user's own: undone
    /// only when asked for by name.
    Unsure {
        now: String,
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
    pub file: String,
    #[serde(flatten)]
    pub outcome: Outcome,
}

/// The changes to `only` these settings, or all of them when it is empty. An
/// error for one Lenstica has not changed.
fn chosen(made: Vec<Change>, only: &[Setting]) -> Result<Vec<Change>> {
    for setting in only {
        if !made.iter().any(|c| c.setting == *setting) {
            let (name, key) = setting.names();
            bail!("Lenstica has not changed {name}'s {key}");
        }
    }
    Ok(made
        .into_iter()
        .filter(|c| only.is_empty() || only.contains(&c.setting))
        .collect())
}

/// What [`undo`] would do. Writes nothing, its own notes included.
pub fn preview(only: &[Setting], cfg: &Config, ctx: &Ctx) -> Result<Vec<Undone>> {
    let mut changes: Changes = files::read_json(&path()).unwrap_or_default();
    if !changes.earlier {
        changes.add(earlier(cfg, ctx));
    }
    Ok(chosen(changes.made, only)?
        .iter()
        .map(|c| {
            c.undone(look(c, only.is_empty(), |from, _, _| {
                Ok(Outcome::WouldUndo {
                    from,
                    to: c.before().map(str::to_string),
                })
            }))
        })
        .collect())
}

/// Put these settings back as they were, in `file` or wherever Lenstica changed
/// them, and stop setting them; or every one when `only` is empty, and keep no
/// package manager's cooldown set any more.
pub fn undo(only: &[Setting], file: Option<&Path>) -> Result<Vec<Undone>> {
    system::exclusive(LOCK, || {
        let mut chosen = chosen(load().made, only)?;
        chosen.retain(|c| file.is_none_or(|f| c.file == f));
        if only.is_empty() {
            // Nor one installed later.
            config::set_value(&["monitor", "auto_apply"], false.into())?;
        }
        Ok(chosen
            .iter()
            .map(|c| {
                let outcome = look(c, only.is_empty(), |from, read, new| {
                    put_back(c, from, &read, new)
                });
                c.undone(match outcome {
                    Outcome::ChangedSince { .. } => forget(c).map_or_else(failed, |()| outcome),
                    _ => outcome,
                })
            })
            .collect())
    })
}

fn failed(e: anyhow::Error) -> Outcome {
    Outcome::Failed {
        error: format!("{e:#}"),
    }
}

/// The outcome for one change: `restore` is given what the file holds, its text
/// and its new text, when undoing is right. `all`: it was not asked for by name.
fn look(
    change: &Change,
    all: bool,
    restore: impl FnOnce(Option<String>, String, Option<String>) -> Result<Outcome>,
) -> Outcome {
    let outcome = change.plan().and_then(|plan| match plan {
        Plan::Leave { now } => Ok(Outcome::ChangedSince { now }),
        Plan::Restore { from, .. } if all && change.unsure => Ok(Outcome::Unsure {
            now: from.unwrap_or_default(),
        }),
        Plan::Restore { from, read, new } => restore(from, read, new),
    });
    outcome.unwrap_or_else(failed)
}

fn put_back(
    change: &Change,
    from: Option<String>,
    read: &str,
    new: Option<String>,
) -> Result<Outcome> {
    write(&change.file, Some(read), || match &new {
        Some(new) => files::rewrite(&change.file, new),
        None => files::remove(&change.file),
    })?;
    if change.setting.backup() {
        files::drop_backup(&change.file, new.as_deref().unwrap_or_default());
    }
    // Nothing sets it again in between: that takes the lock held here.
    forget(change)?;
    Ok(Outcome::Undone {
        from,
        to: change.before().map(str::to_string),
    })
}

/// Leave a setting alone from now on, as it is.
fn forget(change: &Change) -> Result<()> {
    change.setting.leave_alone()?;
    update(|changes| {
        changes.take(change.setting, &change.file);
    })
}

/// Once, where Lenstica ran before it kept its changes: note the cooldowns
/// that version set.
pub fn note_earlier(cfg: &Config, ctx: &Ctx) -> Result<()> {
    if load().earlier {
        return Ok(());
    }
    // Before the lock: it asks each package manager its version.
    let found = earlier(cfg, ctx);
    update(|changes| changes.add(found))
}

/// The cooldowns that are exactly what an earlier version set where it looked.
/// Nothing else was set without being asked for.
fn earlier(cfg: &Config, ctx: &Ctx) -> Vec<Change> {
    if !cfg.monitor.auto_apply || !lenses::store::has(lenses::managers::ID) {
        return Vec::new();
    }
    ManagerId::ALL
        .into_iter()
        .filter(|id| cfg.is_enabled(*id))
        // A file that is not read safely has nothing to undo here.
        .filter_map(|id| earlier_change(id, ctx).ok().flatten())
        .collect()
}

fn earlier_change(id: ManagerId, ctx: &Ctx) -> Result<Option<Change>> {
    let manager = managers::get(id);
    let Some(tool) = managers::locate(manager, ctx) else {
        return Ok(None);
    };
    let path = manager.location(&tool);
    let file = files::resolve(&path)?;
    let keys = manager.keys(&path);
    let Some(text) = files::read_optional(&file)? else {
        return Ok(None);
    };
    let now = values(&keys, &text)?;
    let original = if manager.spec().backup {
        // Always made, so without one Lenstica did not write the file.
        let Some(original) = files::read_backup(&file)? else {
            return Ok(None);
        };
        Some(original)
    } else {
        None
    };
    let (before, made_table) = match &original {
        Some(original) => (
            values(&keys, original)?,
            keys.iter()
                .map(|key| key.has_table(original).map(|there| !there))
                .collect::<Result<_>>()?,
        ),
        None => (vec![None; keys.len()], vec![false; keys.len()]),
    };
    let target = manager.target(ctx.days);
    let ours = |v: &Option<String>| v.as_deref().map(unquote) == Some(target.as_str());
    if !ours(&now[0])
        || now == before
        || (1..keys.len()).any(|i| !ours(&now[i]) && now[i] != before[i])
    {
        return Ok(None);
    }
    // Proof is a backup that differs in nothing else. Otherwise the backup may
    // be from another change, and the value the user's own.
    let restored = with(&keys, &text, &now, &before, &made_table)?;
    let unsure = original.as_deref() != Some(restored.as_str());
    Ok(Some(Change {
        setting: Setting::Cooldown(id),
        file,
        path,
        // An empty backup doesn't say whether there was an empty file.
        existed: true,
        made_table,
        before,
        after: vec![now],
        unsure,
        unasked: true,
    }))
}
