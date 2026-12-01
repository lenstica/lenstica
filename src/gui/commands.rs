//! What the window can ask for, through one `action` command. Slow work goes
//! to the scheduler or a thread; results come back as `state` and `toast` events.

use std::path::PathBuf;

use anyhow::{Context, Result, bail};
use serde::Deserialize;
use serde_json::Value;
use tauri::{AppHandle, Manager};

use super::{AppState, Request, settings};
use crate::autostart::{self, Kind};
use crate::config::{self, ListSetting};
use crate::i18n::t;
use crate::prompt::FindingRef;
use crate::system;

/// The window's state, returned directly so the first paint never depends on an event.
#[tauri::command]
pub async fn get_state(app: AppHandle) -> Result<Value, String> {
    blocking(move || Ok(super::state(&app))).await
}

/// Run a command's work on Tauri's blocking pool: never on the main thread,
/// where it would freeze the menu bar and the window, nor on the async threads
/// the updater and the window's messages share. Listing assets runs tools with
/// long timeouts; the state reads files and asks about the login item.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|e| e.to_string())?
}

/// Every repository and worktree under the search roots, with whether
/// `scan.exclude` leaves it out. Async: walking the roots takes a moment, and
/// must not block the window.
#[tauri::command]
pub async fn list_repos() -> Result<Value, String> {
    blocking(list_repos_now).await
}

fn list_repos_now() -> Result<Value, String> {
    let cfg = settings::get().map_err(|e| format!("{e:#}"))?;
    let search = crate::exec::search_path(&cfg.extra_path());
    let exclude = cfg.exclude();
    let repos = crate::scan::repositories(&cfg.scan_roots(), cfg.scan.max_depth, &search);
    Ok(Value::Array(
        repos
            .into_iter()
            .map(|r| {
                let excluded = exclude.skips(&r.path)
                    || r.worktree_of.as_deref().is_some_and(|m| exclude.skips(m));
                serde_json::json!({
                    "path": r.path,
                    "label": crate::paths::tilde(&r.path),
                    "worktreeOf": r.worktree_of.as_deref().map(crate::paths::tilde),
                    // The main checkout's path, so findings in a worktree count for its project.
                    "mainPath": r.worktree_of.as_deref().unwrap_or(&r.path),
                    "excluded": excluded,
                    // Excluded through a parent folder or the main checkout, not by itself.
                    "inherited": excluded && !exclude.paths.contains(&r.path),
                })
            })
            .collect(),
    ))
}

/// What prompt templates being edited in Settings would write: for one
/// finding and for several, from the current alerts (samples when there are
/// fewer than two). An empty template means Lenstica's own.
#[tauri::command]
pub fn preview_prompt(
    app: AppHandle,
    finding: String,
    findings: String,
    item: String,
) -> Result<Value, String> {
    use crate::prompt::{self, Templates};
    let or = |custom: &str, default: &'static str| {
        if custom.trim().is_empty() {
            default.to_string()
        } else {
            custom.to_string()
        }
    };
    let (finding, findings, item) = (
        or(&finding, prompt::DEFAULT_FINDING),
        or(&findings, prompt::DEFAULT_FINDINGS),
        or(&item, prompt::DEFAULT_ITEM),
    );
    let t = Templates {
        finding: &finding,
        findings: &findings,
        item: &item,
    };
    t.check().map_err(|e| format!("{e:#}"))?;
    let cfg = settings::get().unwrap_or_default();
    let results = app.state::<AppState>().lock().results.clone();
    let alerts = prompt::collect(&cfg, &results, &[]);
    let samples = prompt::samples();
    let list: Vec<(&lenstica_lens::Finding, &str)> = if alerts.len() >= 2 {
        alerts.into_iter().take(3).collect()
    } else {
        samples.iter().map(|(f, title)| (f, *title)).collect()
    };
    Ok(serde_json::json!({
        "one": prompt::write_one(&t, list[0].0, list[0].1),
        "many": prompt::write_many(&t, &list),
        "real": list[0].0.key != samples[0].0.key,
    }))
}

/// The prompt Copy Prompt for AI Agent would copy, to show before copying.
#[tauri::command]
pub fn prompt_text(app: AppHandle, items: Vec<FindingRef>) -> Result<Value, String> {
    let (text, count) = super::prompt_text(&app, &items).map_err(|e| format!("{e:#}"))?;
    Ok(serde_json::json!({ "text": text, "count": count }))
}

/// What is listening for connections right now, for the Network page, with
/// the key of the `listening-ports` finding that covers each one. Async:
/// the OS is asked afresh each time the page refreshes.
#[tauri::command]
pub async fn list_listening() -> Result<Value, String> {
    blocking(list_listening_now).await
}

fn list_listening_now() -> Result<Value, String> {
    let list = crate::network::listening().map_err(|e| format!("{e:#}"))?;
    Ok(Value::Array(
        list.iter()
            .map(|l| {
                serde_json::json!({
                    "process": l.process,
                    "path": l.path,
                    "pids": l.pids,
                    "port": l.port,
                    "sockets": l.sockets(),
                    "reach": l.reach(),
                    "allInterfaces": l.all_interfaces(),
                    "findingKey": crate::lenses::ports::finding_key(l),
                })
            })
            .collect(),
    ))
}

/// What is on this machine, for the sidebar's Assets: every kind, or only
/// `kinds` (`identities`, `virtual-machines`). Async: it runs listing tools.
#[tauri::command]
pub async fn list_assets(kinds: Option<Vec<String>>) -> Result<Value, String> {
    blocking(move || list_assets_now(kinds)).await
}

fn list_assets_now(kinds: Option<Vec<String>>) -> Result<Value, String> {
    use crate::assets::{self, Kind};
    let cfg = settings::get().map_err(|e| format!("{e:#}"))?;
    let kinds: Vec<Kind> = match kinds {
        Some(ids) => ids
            .iter()
            .map(|id| Kind::from_id(id).ok_or_else(|| format!("unknown kind `{id}`")))
            .collect::<Result<_, _>>()?,
        None => Kind::ALL.to_vec(),
    };
    serde_json::to_value(assets::discover(&cfg, &kinds)).map_err(|e| e.to_string())
}

/// Start a container engine an Assets page found not running (its Start
/// button), and wait until it answers, so the page can list what it holds.
#[tauri::command]
pub async fn start_engine(engine: String) -> Result<(), String> {
    let cfg = settings::get().map_err(|e| format!("{e:#}"))?;
    tauri::async_runtime::spawn_blocking(move || crate::assets::start_engine(&cfg, &engine))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| format!("{e:#}"))
}

/// What the window asks for: `{"type": "<action>", ...fields}`, as `post`
/// in `ui/src/lib/api.ts` sends it.
#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
enum Action {
    /// A page was drawn (only traced).
    Rendered,
    /// One lens, several (a category's), or every enabled lens.
    Run {
        lens: Option<String>,
        #[serde(default)]
        lenses: Vec<String>,
    },
    Fix {
        lens: String,
        key: String,
    },
    /// In the editor, the file manager or a terminal, with the app picked in Settings.
    Open {
        path: PathBuf,
        with: Option<String>,
    },
    OpenUrl {
        url: String,
    },
    /// Check for Updates, or Install Now (`now`): a newer release however new.
    CheckUpdates {
        #[serde(default)]
        now: bool,
    },
    RestartToUpdate,
    /// The System Settings pane where a permission is changed (Full Disk
    /// Access, Camera…); `privacy` is Privacy & Security itself.
    OpenPermissionSettings {
        key: String,
    },
    /// A finding opened in the window: no longer new.
    OpenedFinding {
        lens: String,
        key: String,
    },
    OpenConfig,
    IgnorePackage {
        entry: String,
        lens: String,
    },
    IgnoreAdvisory {
        id: String,
    },
    IgnoreListener {
        entry: String,
    },
    Setting {
        path: Vec<String>,
        value: Value,
    },
    ToggleLens {
        id: String,
        enabled: bool,
    },
    ToggleManager {
        id: String,
        enabled: bool,
    },
    ToggleExclude {
        path: PathBuf,
        excluded: bool,
    },
    Autostart {
        enabled: bool,
    },
    Apply,
    TestNotification,
    InstallSkill,
    CopyText {
        text: String,
        toast: Option<String>,
    },
}

#[tauri::command]
pub async fn action(app: AppHandle, msg: Value) -> Result<(), String> {
    blocking(move || action_now(&app, msg)).await
}

fn action_now(app: &AppHandle, msg: Value) -> Result<(), String> {
    if super::debug() {
        eprintln!("lenstica window: {msg}");
    }
    let action: Action =
        serde_json::from_value(msg).map_err(|e| format!("not an action the app knows: {e}"))?;
    handle(app, action).map_err(|e| format!("{e:#}"))
}

fn toml_value(v: &Value) -> Result<toml_edit::Value> {
    Ok(match v {
        Value::Bool(b) => (*b).into(),
        Value::Number(n) => n
            .as_i64()
            .context("settings take whole numbers only")?
            .into(),
        Value::String(s) => s.as_str().into(),
        Value::Array(items) => {
            let mut array = toml_edit::Array::new();
            for item in items {
                array.push(item.as_str().context("lists hold text only")?);
            }
            toml_edit::Value::Array(array)
        }
        other => bail!("unsupported setting value {other}"),
    })
}

fn handle(app: &AppHandle, action: Action) -> Result<()> {
    let state = app.state::<AppState>();
    match action {
        Action::Rendered => {}
        Action::Run { lens, lenses } => {
            let ids: Vec<String> = lens.map_or(lenses, |id| vec![id]);
            if ids.is_empty() {
                state.send(Request::CheckAll)?;
            } else {
                state.send(Request::Run {
                    lenses: ids,
                    offline: false,
                })?;
            }
        }
        Action::Fix { lens, key } => state.send(Request::Fix { lens, key })?,
        Action::Open { path, with } => {
            // Only a place that exists, named in full: nothing a tool could
            // read as an option, nothing relative to wherever the app runs.
            if !path.is_absolute() || !path.exists() {
                bail!(
                    "cannot open {}: not an existing absolute path",
                    path.display()
                );
            }
            let role = match with.as_deref() {
                Some(with) => crate::apps::Role::parse(with)
                    .with_context(|| format!("cannot open with `{with}`"))?,
                None => crate::apps::Role::Editor,
            };
            crate::apps::open(&settings::get().unwrap_or_default().apps, role, &path)?;
        }
        Action::OpenUrl { url } => system::open_url(&url)?,
        Action::CheckUpdates { now } => {
            let look = if now {
                super::updates::Look::Now
            } else {
                super::updates::Look::Regular
            };
            let app = app.clone();
            std::thread::spawn(move || super::updates::check(&app, look));
        }
        Action::RestartToUpdate => {
            let app = app.clone();
            std::thread::spawn(move || super::updates::restart(&app));
        }
        Action::OpenPermissionSettings { key } => {
            let pane = if key == "privacy" {
                "Privacy"
            } else {
                crate::assets::settings_pane(&key)
                    .with_context(|| format!("no System Settings pane for `{key}`"))?
            };
            system::open_settings_pane(pane)?;
        }
        Action::OpenedFinding { lens, key } => super::menu::opened(app, &lens, &key),
        Action::OpenConfig => {
            // With no settings loaded, the system's own editor: the file
            // must still open for repair.
            let apps = &settings::get().unwrap_or_default().apps;
            crate::apps::open(apps, crate::apps::Role::Editor, &config::ensure_exists()?)?;
        }
        Action::IgnorePackage { entry, lens } => {
            config::add_to_list(ListSetting::AuditIgnore, &entry)?;
            super::toast(app, t!("toast.ignoredPackage", entry = entry), true);
            state.send(Request::Run {
                lenses: vec![lens],
                offline: true,
            })?;
        }
        Action::IgnoreAdvisory { id } => {
            config::add_to_list(ListSetting::IgnoredAdvisories, &id)?;
            super::toast(app, t!("toast.ignoredAdvisory", id = id), true);
            state.send(Request::Run {
                lenses: vec!["vulnerabilities".to_string()],
                offline: true,
            })?;
        }
        Action::IgnoreListener { entry } => {
            config::add_to_list(ListSetting::PortsIgnore, &entry)?;
            super::toast(app, t!("toast.ignoredListener", entry = entry), true);
            state.send(Request::Run {
                lenses: vec![crate::lenses::ports::ID.to_string()],
                offline: true,
            })?;
        }
        Action::Setting { path, value } => {
            let keys: Vec<&str> = path.iter().map(String::as_str).collect();
            // The apps Lenstica opens things with are run as programs: from the
            // window, only the system's own or one of those installed here.
            // (A custom one can still be written into the settings file by hand.)
            if let ["apps", role] = keys.as_slice() {
                let choice = value.as_str().context("an app is named by text")?;
                let installed = crate::apps::installed();
                let offered = match *role {
                    "editor" => &installed.editors,
                    "terminal" => &installed.terminals,
                    "files" => &installed.files,
                    other => bail!("no app setting `{other}`"),
                };
                if !(choice.is_empty() || choice == "system" || offered.contains(&choice)) {
                    bail!("`{choice}` isn't an app Lenstica found here");
                }
            }
            config::set_value(&keys, toml_value(&value)?)?;
            super::toast(app, t!("toast.saved", setting = path.join(".")), true);
            super::refresh(app);
            if keys == ["updates", "automatic"] {
                if value.as_bool() == Some(true) {
                    let app = app.clone();
                    std::thread::spawn(move || {
                        super::updates::check(&app, super::updates::Look::Regular)
                    });
                } else {
                    super::updates::forget(app);
                }
            }
        }
        Action::ToggleLens { id, enabled } => {
            config::set_value(&["lenses", &id, "enabled"], enabled.into())?;
            super::refresh(app);
        }
        Action::ToggleManager { id, enabled } => {
            if crate::managers::by_id(&id).is_none() {
                bail!("unknown package manager `{id}`");
            }
            if enabled {
                config::remove_from_list(ListSetting::DisabledManagers, &id)?;
            } else {
                config::add_to_list(ListSetting::DisabledManagers, &id)?;
            }
            super::toast(
                app,
                if enabled {
                    t!("toast.manage", name = id)
                } else {
                    t!("toast.leaveAlone", name = id)
                },
                true,
            );
            super::refresh(app);
        }
        Action::ToggleExclude { path, excluded } => {
            let shown = crate::paths::tilde(&path);
            let raw = path.to_string_lossy().into_owned();
            if excluded {
                config::add_to_list(ListSetting::ScanExclude, &shown)?;
                super::toast(app, t!("toast.leavingOut", path = shown), true);
            } else {
                // The entry may be written either way; remove both spellings.
                let a = config::remove_from_list(ListSetting::ScanExclude, &shown)?;
                let b = config::remove_from_list(ListSetting::ScanExclude, &raw)?;
                if !(a || b) {
                    bail!(
                        "{shown} is left out through a parent folder or a name in scan.exclude; edit that entry instead"
                    );
                }
                super::toast(app, t!("toast.searchingAgain", path = shown), true);
            }
            super::refresh(app);
        }
        Action::Autostart { enabled } => {
            if enabled {
                autostart::install(Kind::Tray, false)?;
            } else {
                // Not stopped: the running app is the one whose switch was turned off.
                autostart::uninstall(false)?;
            }
            super::refresh(app);
        }
        Action::Apply => state.send(Request::ApplyAll)?,
        Action::TestNotification => {
            crate::notify::send(&t!("notify.title"), &t!("notify.test"))?;
        }
        Action::InstallSkill => {
            let path = crate::agent::install_skill(None)?;
            super::toast(
                app,
                t!("toast.installedSkill", path = crate::paths::tilde(&path)),
                true,
            );
        }
        Action::CopyText { text, toast } => {
            use tauri_plugin_clipboard_manager::ClipboardExt;
            app.clipboard()
                .write_text(text)
                .map_err(|e| anyhow::anyhow!("cannot copy: {e}"))?;
            super::toast(app, toast.unwrap_or_else(|| t!("toast.copied")), true);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// One of each message `ui/src` posts.
    #[test]
    fn every_message_the_window_sends_parses() {
        let sent = [
            json!({"type": "rendered", "page": "overview"}),
            json!({"type": "run"}),
            json!({"type": "run", "lens": "secrets"}),
            json!({"type": "run", "lenses": ["secrets", "ports"]}),
            json!({"type": "fix", "lens": "npm", "key": "k"}),
            json!({"type": "open", "path": "/tmp", "with": "terminal"}),
            json!({"type": "openUrl", "url": "https://lenstica.com"}),
            json!({"type": "checkUpdates"}),
            json!({"type": "checkUpdates", "now": true}),
            json!({"type": "restartToUpdate"}),
            json!({"type": "openPermissionSettings", "key": "privacy"}),
            json!({"type": "openedFinding", "lens": "npm", "key": "k"}),
            json!({"type": "openConfig"}),
            json!({"type": "ignorePackage", "entry": "left-pad", "lens": "packages"}),
            json!({"type": "ignoreAdvisory", "id": "GHSA-1"}),
            json!({"type": "ignoreListener", "entry": "node"}),
            json!({"type": "setting", "path": ["monitor", "notify"], "value": true}),
            json!({"type": "toggleLens", "id": "secrets", "enabled": false}),
            json!({"type": "toggleManager", "id": "npm", "enabled": true}),
            json!({"type": "toggleExclude", "path": "/tmp", "excluded": true}),
            json!({"type": "autostart", "enabled": true}),
            json!({"type": "apply"}),
            json!({"type": "testNotification"}),
            json!({"type": "installSkill"}),
            json!({"type": "copyText", "text": "x"}),
            json!({"type": "copyText", "text": "x", "toast": "Copied"}),
        ];
        for msg in sent {
            let parsed = serde_json::from_value::<Action>(msg.clone());
            assert!(parsed.is_ok(), "{msg}: {parsed:?}");
        }
        assert!(serde_json::from_value::<Action>(json!({"type": "format"})).is_err());
        assert!(serde_json::from_value::<Action>(json!({"type": "fix", "lens": "npm"})).is_err());
    }
}
