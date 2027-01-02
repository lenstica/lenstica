//! What Lenstica changed in the user's own tools, and putting it back.
//!
//! Every write goes through [`noting`], which first keeps what was there in
//! `changes.json`: the value of each key and the file it is in, not a copy of
//! the file, as some of these files hold tokens and are edited by their owner
//! in between. Undoing puts those values back in that file's text, without
//! running the tool, and leaves the setting alone from then on. A setting
//! someone changed after Lenstica did is theirs, and stays.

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

/// Held by whoever writes the user's tools' settings, so no change is noted
/// wrongly, and none is made with settings that an undo has just replaced.
const LOCK: &str = "tools";

/// What a setting's keys hold, each as its file writes it.
type Values = Vec<Option<String>>;

fn values(keys: &[Key], text: &str) -> Result<Values> {
    keys.iter().map(|key| key.get(text)).collect()
}

/// The value as a person reads it: of the first key that has one.
fn first(values: &Values) -> Option<&str> {
    values.iter().flatten().next().map(|v| unquote(v))
}

/// One change Lenstica made and has not undone.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Change {
    pub setting: Setting,
    /// The file it was made in, links followed.
    pub file: PathBuf,
    /// Whether that file was there before.
    existed: bool,
    /// Whether the key's section or table was.
    had_table: bool,
    before: Values,
    /// What Lenstica set, as a person reads it.
    wanted: String,
    /// The same as the file writes it; none until it is known to be written.
    after: Option<Values>,
    /// Set by an earlier version, most likely: it kept no note, and someone
    /// may have chosen the same value themself.
    #[serde(default)]
    pub unsure: bool,
    /// Set by an earlier version, which didn't ask.
    #[serde(default)]
    unasked: bool,
}

impl Change {
    /// What was there before, as a person reads it; `None` when it was not set.
    pub fn before(&self) -> Option<&str> {
        first(&self.before)
    }

    /// Whether `now` is what Lenstica left there.
    fn is_ours(&self, now: &Values) -> bool {
        match &self.after {
            Some(after) => after == now,
            // Lenstica stopped in the middle of writing it.
            None => first(now) == Some(self.wanted.as_str()),
        }
    }

    /// What undoing it would do, from what its file holds now.
    fn plan(&self) -> Result<Plan> {
        let keys = self.setting.keys(&self.file);
        let text = files::read_optional(&self.file)?;
        let now = values(&keys, text.as_deref().unwrap_or_default())?;
        let now_is = first(&now).map(str::to_string);
        if !self.is_ours(&now) {
            return Ok(Plan::Leave { now: now_is });
        }
        let mut text = text.unwrap_or_default();
        for (key, value) in keys.iter().zip(&self.before) {
            text = key.put(&text, value.as_deref(), !self.had_table)?;
        }
        let left = values(&keys, &text)?;
        if left != self.before {
            bail!(
                "{} would still have {}",
                paths::tilde(&self.file),
                first(&left).unwrap_or("no setting")
            );
        }
        Ok(Plan::Restore {
            from: now_is,
            text: (self.existed || !text.trim().is_empty()).then_some(text),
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

enum Plan {
    /// Someone changed it since.
    Leave { now: Option<String> },
    /// The file's new text; none to remove a file there was none of before.
    Restore {
        from: Option<String>,
        text: Option<String>,
    },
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

/// Run `write`, which sets `setting` to `wanted` in `path`, after keeping what
/// was there. Not if the settings no longer have it `allowed`: they may have
/// changed since the caller read them.
pub fn noting(
    setting: Setting,
    path: &Path,
    wanted: &str,
    allowed: impl FnOnce(&Config) -> bool,
    write: impl FnOnce() -> Result<()>,
) -> Result<()> {
    system::exclusive(LOCK, || {
        let (name, key) = setting.names();
        if Config::load().is_ok_and(|cfg| !allowed(&cfg)) {
            bail!("{name}'s {key} is to be left alone now");
        }
        let file = files::follow(path)?;
        let keys = setting.keys(&file);
        let text = files::read_optional(&file)?;
        let src = text.as_deref().unwrap_or_default();
        let before = values(&keys, src).with_context(|| file.display().to_string())?;
        // Lenstica changing its own value (another age) keeps the first one; a
        // value someone set since then is what there was before.
        let earlier = load()
            .take(setting, &file)
            .filter(|c| !c.unsure && c.is_ours(&before));
        let change = match earlier {
            Some(earlier) => Change {
                wanted: wanted.to_string(),
                after: None,
                ..earlier
            },
            None => Change {
                setting,
                had_table: keys.first().map_or(Ok(true), |key| key.has_table(src))?,
                file: file.clone(),
                existed: text.is_some(),
                before,
                wanted: wanted.to_string(),
                after: None,
                unsure: false,
                unasked: false,
            },
        };
        // First, so that stopping half way loses nothing.
        update(|changes| changes.put(change.clone()))?;
        let done = write();
        let text = files::read_optional(&file)?.unwrap_or_default();
        let after = values(&keys, &text).with_context(|| file.display().to_string())?;
        let written = first(&after) == Some(wanted);
        update(|changes| {
            if after == change.before {
                changes.take(setting, &file);
            } else {
                changes.put(Change {
                    after: Some(after),
                    ..change
                });
            }
        })?;
        done?;
        if !written {
            bail!(
                "{name} did not write {key} to {}, so Lenstica can't put it back: look where it is set",
                paths::tilde(&file)
            );
        }
        Ok(())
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

/// What [`undo_all`] would do. Writes nothing.
pub fn preview(only: &[Setting], cfg: &Config, ctx: &Ctx) -> Result<Vec<Undone>> {
    let mut changes = load();
    add_earlier(&mut changes, cfg, ctx);
    Ok(chosen(changes.made, only)?
        .iter()
        .map(|c| {
            c.undone(look(c, only.is_empty(), |from, _| {
                Ok(Outcome::WouldUndo {
                    from,
                    to: c.before().map(str::to_string),
                })
            }))
        })
        .collect())
}

/// Put these settings back as they were, and stop setting them; or every one
/// when `only` is empty, and keep no package manager's cooldown set any more.
pub fn undo_all(only: &[Setting]) -> Result<Vec<Undone>> {
    system::exclusive(LOCK, || {
        let chosen = chosen(load().made, only)?;
        if only.is_empty() {
            // Nor one installed later.
            config::set_value(&["monitor", "auto_apply"], false.into())?;
        }
        Ok(chosen
            .iter()
            .map(|c| {
                let outcome = look(c, only.is_empty(), |from, text| put_back(c, from, text));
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

/// Leave a setting alone from now on, as its owner has it.
fn forget(change: &Change) -> Result<()> {
    change.setting.leave_alone()?;
    update(|changes| {
        changes.take(change.setting, &change.file);
    })
}

/// The outcome for one change: `restore` is given what the file holds and its
/// new text, when undoing is right. `all`: it was not asked for by name.
fn look(
    change: &Change,
    all: bool,
    restore: impl FnOnce(Option<String>, Option<String>) -> Result<Outcome>,
) -> Outcome {
    let outcome = change.plan().and_then(|plan| match plan {
        Plan::Leave { now } => Ok(Outcome::ChangedSince { now }),
        Plan::Restore { .. } if all && change.unsure => Ok(Outcome::Unsure {
            now: change.wanted.clone(),
        }),
        Plan::Restore { from, text } => restore(from, text),
    });
    outcome.unwrap_or_else(failed)
}

fn put_back(change: &Change, from: Option<String>, text: Option<String>) -> Result<Outcome> {
    match text {
        Some(text) => files::replace(&change.file, &text)?,
        None => files::remove(&change.file)?,
    }
    // Nothing sets it again in between: that takes the lock held here.
    forget(change)?;
    Ok(Outcome::Undone {
        from,
        to: change.before().map(str::to_string),
    })
}

/// Once, where Lenstica ran before it kept its changes: note the cooldowns
/// that version set.
pub fn note_earlier(cfg: &Config, ctx: &Ctx) -> Result<()> {
    if load().earlier {
        return Ok(());
    }
    update(|changes| add_earlier(changes, cfg, ctx))
}

/// A cooldown that is exactly what an earlier version set where it looked. A
/// file it edited itself has a backup without it, which proves it; for the
/// rest it may be the user's own. Nothing else was set without being asked for.
fn add_earlier(changes: &mut Changes, cfg: &Config, ctx: &Ctx) {
    if std::mem::replace(&mut changes.earlier, true)
        || !cfg.monitor.auto_apply
        || !lenses::store::load().contains_key(lenses::managers::ID)
    {
        return;
    }
    for id in ManagerId::ALL {
        // A file that does not read has nothing to undo here.
        if cfg.is_enabled(id)
            && let Ok(Some(change)) = earlier_change(id, ctx)
            && !changes.made.iter().any(|c| c.setting == change.setting)
        {
            changes.put(change);
        }
    }
}

fn earlier_change(id: ManagerId, ctx: &Ctx) -> Result<Option<Change>> {
    let manager = managers::get(id);
    let Some(tool) = managers::locate(manager, ctx) else {
        return Ok(None);
    };
    let file = files::follow(&manager.location(&tool))?;
    let keys = manager.keys(&file);
    let wanted = manager.target(ctx.days);
    let after = values(&keys, &files::read_optional(&file)?.unwrap_or_default())?;
    if first(&after) != Some(wanted.as_str()) {
        return Ok(None);
    }
    let unsure = manager.spec().own_command;
    let (before, had_table) = if unsure {
        (vec![None; keys.len()], true)
    } else {
        let Some(original) = files::read_backup(&file)? else {
            return Ok(None);
        };
        let had_table = keys.first().map_or(Ok(true), |k| k.has_table(&original))?;
        (values(&keys, &original)?, had_table)
    };
    Ok((before != after).then_some(Change {
        setting: Setting::Cooldown(id),
        file,
        // An empty backup doesn't say whether there was an empty file.
        existed: true,
        had_table,
        before,
        wanted,
        after: Some(after),
        unsure,
        unasked: true,
    }))
}
