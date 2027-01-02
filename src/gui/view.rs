//! What the window is sent, as types: the `state` event and the answers to
//! its commands. The names are the window's own, in `ui/src/lib/types.ts`.

use std::path::PathBuf;

use chrono::{DateTime, Utc};
use lenstica_lens::{Category, Severity};
use serde::{Serialize, Serializer};

use super::apps::Installed;
use super::updates;
use crate::config::Config;
use crate::lenses::{self, Registered, store::RunResult};
use crate::managers::{Manager, ManagerId};
use crate::network::{Listening, Reach};
use crate::paths::tilde;
use crate::prompt;
use crate::scan::Repo;
use crate::undo::{Change, Setting};

/// Everything the window shows, sent as the `state` event.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowState<'a> {
    pub version: &'static str,
    pub repository: &'static str,
    /// macOS draws its window buttons over the page's top bar.
    pub platform: &'static str,
    pub system_languages: &'static [String],
    /// Every category with its topics; the window shows those some lens covers.
    pub categories: Vec<CategoryView>,
    pub prompts: PromptsView,
    pub managers: Vec<ManagerView>,
    /// The settings of the user's tools that Lenstica changed.
    pub changes: Vec<ChangeView>,
    /// Those an earlier version set without asking, until that was told.
    pub unasked: Vec<ChangeView>,
    /// The first screen is still to be answered.
    pub welcome: bool,
    pub agent: AgentView,
    pub config_path: String,
    pub config_error: Option<String>,
    pub alert_severity: Severity,
    pub settings: &'a Config,
    /// The editors, terminals and file managers Settings offers.
    pub apps: Installed,
    pub lenses: Vec<LensView<'a>>,
    pub autostart: bool,
    pub updates: updates::Status,
    pub now: DateTime<Utc>,
}

#[derive(Serialize)]
pub struct CategoryView {
    pub id: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    pub topics: Vec<Named>,
}

impl From<Category> for CategoryView {
    fn from(c: Category) -> Self {
        Self {
            id: c.id(),
            title: c.title(),
            description: c.description(),
            topics: c
                .topics()
                .iter()
                .map(|&(id, title)| Named { id, title })
                .collect(),
        }
    }
}

#[derive(Serialize)]
pub struct Named {
    pub id: &'static str,
    pub title: &'static str,
}

/// Lenstica's own prompt templates, and the values each can insert.
#[derive(Serialize)]
pub struct PromptsView {
    pub defaults: ByPrompt<&'static str>,
    pub values: ByPrompt<Vec<PromptValue>>,
}

impl PromptsView {
    pub fn new() -> Self {
        let values = |lists: &[&[(&'static str, &'static str)]]| -> Vec<PromptValue> {
            lists
                .iter()
                .flat_map(|l| l.iter())
                .map(|&(name, about)| PromptValue { name, about })
                .collect()
        };
        Self {
            defaults: ByPrompt {
                finding: prompt::DEFAULT_FINDING,
                findings: prompt::DEFAULT_FINDINGS,
                item: prompt::DEFAULT_ITEM,
            },
            values: ByPrompt {
                finding: values(&[prompt::FINDING_VALUES]),
                findings: values(&[prompt::FINDINGS_VALUES]),
                item: values(&[prompt::FINDING_VALUES, prompt::ITEM_VALUES]),
            },
        }
    }
}

/// One of each kind of prompt template.
#[derive(Serialize)]
pub struct ByPrompt<T> {
    pub finding: T,
    pub findings: T,
    pub item: T,
}

#[derive(Serialize)]
pub struct PromptValue {
    pub name: &'static str,
    pub about: &'static str,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ManagerView {
    pub id: ManagerId,
    pub name: &'static str,
    pub enabled: bool,
    /// Left alone unless chosen, as its cooldown has a catch.
    pub by_choice: bool,
}

impl ManagerView {
    pub fn new(cfg: &Config, m: &dyn Manager) -> Self {
        let spec = m.spec();
        Self {
            id: spec.id,
            name: spec.name,
            enabled: cfg.is_enabled(spec.id),
            by_choice: !Config::default().is_enabled(spec.id),
        }
    }
}

#[derive(Serialize)]
pub struct ChangeView {
    pub setting: Setting,
    pub name: &'static str,
    pub key: &'static str,
    /// The file, and how it is shown.
    pub file: PathBuf,
    pub shown: String,
    /// What was there before; none when it was not set.
    pub before: Option<String>,
    /// An earlier version's, most likely: not sure enough for Undo all.
    pub unsure: bool,
}

impl From<&Change> for ChangeView {
    fn from(change: &Change) -> Self {
        let (name, key) = change.setting.names();
        Self {
            setting: change.setting,
            name,
            key,
            file: change.file.clone(),
            shown: crate::paths::tilde(&change.file),
            before: change.before().map(str::to_string),
            unsure: change.unsure,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentView {
    pub skill_installed: bool,
    pub skill_path: String,
    pub mcp_command: String,
    pub mcp_json: String,
}

impl AgentView {
    /// `look`: whether to look for the skill, or say there is none.
    pub fn new(look: bool) -> Self {
        use crate::agent;
        Self {
            skill_installed: look && agent::skill_installed(),
            skill_path: tilde(&agent::default_skill_dir().join("SKILL.md")),
            mcp_command: agent::mcp_command(),
            mcp_json: agent::mcp_json(),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LensView<'a> {
    pub id: &'a str,
    pub title: &'a str,
    pub description: &'a str,
    pub origin: &'static str,
    pub categories: &'a [Category],
    pub third_party: Option<&'a str>,
    pub enabled: bool,
    pub notify: bool,
    pub interval_minutes: u64,
    pub running: bool,
    pub result: Option<&'a RunResult>,
}

impl<'a> LensView<'a> {
    pub fn new(
        cfg: &Config,
        r: &'a Registered,
        running: bool,
        result: Option<&'a RunResult>,
    ) -> Self {
        Self {
            id: r.id(),
            title: r.lens.title(),
            description: r.lens.description(),
            origin: r.origin.label(),
            categories: r.lens.categories(),
            third_party: r.lens.third_party(),
            enabled: lenses::enabled(cfg, r),
            notify: lenses::notifies(cfg, r.id()),
            interval_minutes: lenses::interval(cfg, r).as_secs() / 60,
            running,
            result,
        }
    }
}

/// A repository or worktree under the search roots, for Settings.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoView {
    pub path: PathBuf,
    pub label: String,
    pub worktree_of: Option<String>,
    /// The main checkout's path, so findings in a worktree count for its project.
    pub main_path: PathBuf,
    pub excluded: bool,
    /// Excluded through a parent folder or the main checkout, not by itself.
    pub inherited: bool,
}

impl RepoView {
    pub fn new(r: Repo, excluded: bool, by_itself: bool) -> Self {
        Self {
            label: tilde(&r.path),
            worktree_of: r.worktree_of.as_deref().map(tilde),
            main_path: r.worktree_of.clone().unwrap_or_else(|| r.path.clone()),
            excluded,
            inherited: excluded && !by_itself,
            path: r.path,
        }
    }
}

/// A program listening for connections, for the Network page.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListeningView {
    pub process: String,
    pub path: String,
    pub pids: Vec<u32>,
    pub port: u16,
    pub sockets: String,
    pub reach: Reach,
    pub all_interfaces: bool,
    /// The `listening-ports` finding that covers it.
    pub finding_key: Option<String>,
}

impl From<Listening> for ListeningView {
    fn from(l: Listening) -> Self {
        Self {
            sockets: l.sockets(),
            reach: l.reach(),
            all_interfaces: l.all_interfaces(),
            finding_key: lenses::ports::finding_key(&l),
            process: l.process,
            path: l.path,
            pids: l.pids,
            port: l.port,
        }
    }
}

/// A short message the window shows for a moment: done, or what went wrong.
#[derive(Clone, Serialize)]
pub struct Toast {
    pub text: String,
    pub ok: bool,
}

/// The prompt Copy Prompt for AI Agent would copy.
#[derive(Serialize)]
pub struct PromptText {
    pub text: String,
    pub count: usize,
}

/// What templates being edited would write.
#[derive(Serialize)]
pub struct PromptPreview {
    /// For one finding.
    pub one: String,
    /// For several.
    pub many: String,
    /// Written from real findings, not samples.
    pub real: bool,
}

/// A command's error as the window gets it: the message and its causes,
/// one line. `?` turns any error into one.
pub struct CommandError(anyhow::Error);

impl<E: Into<anyhow::Error>> From<E> for CommandError {
    fn from(e: E) -> Self {
        Self(e.into())
    }
}

impl Serialize for CommandError {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&format!("{:#}", self.0))
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use serde_json::Value;

    use super::*;
    use crate::managers;

    /// The keys of a JSON object.
    fn keys(value: &Value) -> BTreeSet<&str> {
        value
            .as_object()
            .expect("an object")
            .keys()
            .map(String::as_str)
            .collect()
    }

    fn set<'a>(names: &[&'a str]) -> BTreeSet<&'a str> {
        names.iter().copied().collect()
    }

    /// What the window reads, by the names in `ui/src/lib/types.ts`.
    #[test]
    fn the_window_gets_its_own_names() {
        let cfg = Config::default();
        let registry = lenses::registry(&cfg);
        let state = WindowState {
            version: "0",
            repository: "",
            platform: "macos",
            system_languages: &[],
            categories: Category::ALL.map(CategoryView::from).into(),
            prompts: PromptsView::new(),
            managers: managers::all()
                .into_iter()
                .map(|m| ManagerView::new(&cfg, m))
                .collect(),
            changes: Vec::new(),
            unasked: Vec::new(),
            welcome: false,
            agent: AgentView::new(true),
            config_path: String::new(),
            config_error: None,
            alert_severity: Severity::Medium,
            settings: &cfg,
            apps: Installed {
                editors: Vec::new(),
                terminals: Vec::new(),
                files: Vec::new(),
            },
            lenses: registry
                .iter()
                .map(|r| LensView::new(&cfg, r, false, None))
                .collect(),
            autostart: false,
            updates: updates::Status::Idle,
            now: Utc::now(),
        };
        let v = serde_json::to_value(&state).unwrap();
        assert_eq!(
            keys(&v),
            set(&[
                "version",
                "repository",
                "platform",
                "systemLanguages",
                "categories",
                "prompts",
                "managers",
                "changes",
                "unasked",
                "welcome",
                "agent",
                "configPath",
                "configError",
                "alertSeverity",
                "settings",
                "apps",
                "lenses",
                "autostart",
                "updates",
                "now",
            ])
        );
        assert_eq!(v["alertSeverity"], "medium");
        assert_eq!(v["configError"], Value::Null);
        assert_eq!(v["settings"]["monitor"]["notify_severity"], "");
        assert_eq!(
            keys(&v["lenses"][0]),
            set(&[
                "id",
                "title",
                "description",
                "origin",
                "categories",
                "thirdParty",
                "enabled",
                "notify",
                "intervalMinutes",
                "running",
                "result",
            ])
        );
        assert!(v["lenses"][0]["categories"][0].is_string());
        assert_eq!(
            keys(&v["categories"][0]),
            set(&["id", "title", "description", "topics"])
        );
        assert_eq!(
            keys(&v["categories"][0]["topics"][0]),
            set(&["id", "title"])
        );
        assert_eq!(
            v["managers"][0],
            serde_json::json!({"id": "npm", "name": "npm", "enabled": true, "byChoice": false})
        );
        assert_eq!(
            keys(&v["agent"]),
            set(&["skillInstalled", "skillPath", "mcpCommand", "mcpJson"])
        );
        for part in ["defaults", "values"] {
            assert_eq!(
                keys(&v["prompts"][part]),
                set(&["finding", "findings", "item"])
            );
        }
        assert!(v["prompts"]["defaults"]["item"].is_string());
        assert_eq!(
            keys(&v["prompts"]["values"]["item"][0]),
            set(&["name", "about"])
        );
        assert_eq!(keys(&v["apps"]), set(&["editors", "terminals", "files"]));
        assert_eq!(v["updates"]["kind"], "idle");
    }

    #[test]
    fn command_answers_use_the_window_names() {
        let repo = Repo {
            path: PathBuf::from("/code/app-wt"),
            worktree_of: Some(PathBuf::from("/code/app")),
        };
        let v = serde_json::to_value(RepoView::new(repo, true, false)).unwrap();
        assert_eq!(
            keys(&v),
            set(&[
                "path",
                "label",
                "worktreeOf",
                "mainPath",
                "excluded",
                "inherited"
            ])
        );
        assert_eq!(
            (&v["mainPath"], &v["inherited"]),
            (&Value::from("/code/app"), &Value::from(true))
        );
        let listening = Listening {
            process: "node".into(),
            path: String::new(),
            pids: vec![1],
            port: 3000,
            addresses: vec!["127.0.0.1".parse().unwrap()],
        };
        let v = serde_json::to_value(ListeningView::from(listening)).unwrap();
        assert_eq!(
            keys(&v),
            set(&[
                "process",
                "path",
                "pids",
                "port",
                "sockets",
                "reach",
                "allInterfaces",
                "findingKey"
            ])
        );
        assert_eq!(v["reach"], "local");
        let error = CommandError::from(anyhow::anyhow!("inner").context("outer"));
        assert_eq!(serde_json::to_value(error).unwrap(), "outer: inner");
    }
}
