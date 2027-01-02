//! The desktop app, built on Tauri: the menu bar / tray icon and the window
//! in one process, packaged as a native app (`cargo tauri build`: .app/.dmg,
//! .msi/.exe, .deb/.rpm/.AppImage). The window is `assets/ui`, rendered by the
//! system web view, so it looks the same on every platform.
//!
//! - [`schedule`] decides which lenses are due and runs them on threads.
//! - [`menu`] builds the tray menu and icon from the latest results.
//! - [`commands`] answers what the window asks for.
//! - [`settings`] keeps the settings as last read, and the last good ones.
//! - [`updates`] keeps the app up to date from Lenstica's releases.
//!
//! A second launch (`lenstica window`, or opening the app again) hands over to
//! the running instance, which opens the window.

mod apps;
mod commands;
mod menu;
#[cfg(target_os = "macos")]
mod menu_images;
#[cfg(target_os = "macos")]
mod menu_tracking;
mod schedule;
mod seen;
mod settings;
mod updates;
mod view;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use anyhow::{Result, anyhow};
use serde_json::Value;
use tauri::{
    AppHandle, Emitter, Manager, RunEvent, Theme, WebviewUrl, WebviewWindowBuilder, WindowEvent,
};

use lenstica_lens::Category;

use crate::autostart;
use crate::config::{self, Appearance, Config};
use crate::lenses::{self, store::RunResult};
use crate::paths;
use crate::prompt::FindingRef;
use crate::system::{self, InstanceLock};
use crate::undo::{self, Setting};
use apps::Installed;
use view::{
    AgentView, CategoryView, ChangeView, LensView, ManagerView, PromptsView, Toast, WindowState,
};

/// What the scheduler is asked to do.
pub enum Request {
    /// Run every enabled lens now.
    CheckAll,
    /// Run these lenses now; `offline` uses caches only (after an ignore).
    Run {
        lenses: Vec<String>,
        offline: bool,
    },
    ApplyAll,
    /// Put back these settings Lenstica changed, or all of them when empty; in
    /// one file, or wherever it changed them.
    Undo(Vec<Setting>, Option<PathBuf>),
    Fix {
        lens: String,
        key: String,
    },
}

#[derive(Default)]
pub struct Shared {
    /// The latest result of each lens. A snapshot is a cheap clone; a new
    /// result copies the map only while an older snapshot is still in use.
    pub results: Arc<BTreeMap<String, RunResult>>,
    pub running: BTreeSet<String>,
    /// Tray menu item id -> what clicking it does; rebuilt with the menu.
    pub clicks: HashMap<String, menu::Click>,
    /// The appearance last applied, so it is set again only when it changes.
    pub appearance: Option<Appearance>,
}

pub struct AppState {
    shared: Mutex<Shared>,
    requests: Sender<Request>,
    /// Held while this process is the monitor, so `lenstica watch` cannot run alongside.
    monitor_lock: OnceLock<InstanceLock>,
}

/// `LENSTICA_DEBUG=1` logs what the window asks for and the menu as text.
pub fn debug() -> bool {
    std::env::var_os("LENSTICA_DEBUG").is_some_and(|v| v != "0")
}

impl AppState {
    /// The shared state. A thread that panicked while holding it left it
    /// usable: every update is a whole-field assignment.
    pub fn lock(&self) -> MutexGuard<'_, Shared> {
        self.shared.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Hand a request to the scheduler; an error when there's none to take
    /// it (another monitor holds the lock, so this app only shows results).
    pub fn send(&self, request: Request) -> Result<()> {
        self.requests
            .send(request)
            .map_err(|_| anyhow!("{}", crate::i18n::t!("toast.noScheduler")))
    }
}

// `generate_context!` embeds `assets/ui` (built from `ui/` by `bun run build`),
// but the compiler does not see those files as inputs, so a rebuilt page alone
// would ship the old one. Including them makes any change rebuild the crate.
const _: &[u8] = include_bytes!("../../assets/ui/index.html");
const _: &[u8] = include_bytes!("../../assets/ui/app.js");
const _: &[u8] = include_bytes!("../../assets/ui/app.css");

/// The window's pages, as `lenstica window <page>` and the page's `#hash` name
/// them: the overview, one per category, and settings.
pub fn pages() -> Vec<&'static str> {
    // `assets/<kind>` opens one kind of asset.
    let mut all = vec!["overview", "assets"];
    all.extend(Category::ALL.map(Category::id));
    all.push("settings");
    all
}

/// What a second launch asked for: its arguments after the program name.
fn hand_over(app: &AppHandle, args: &[String]) {
    let args: Vec<&str> = args
        .iter()
        .map(String::as_str)
        .filter(|a| !a.starts_with("-psn"))
        .collect();
    match args.as_slice() {
        // Opening the app again (Finder, Spotlight, Explorer) shows the window.
        [] | ["window"] => show_window(app),
        ["window", page] if pages().contains(&page.split_once('/').map_or(*page, |(p, _)| p)) => {
            show_page(app, page);
        }
        _ => {}
    }
}

/// `None`: the menu bar app only; `Some(page)`: also open the window on that page.
pub fn run(open_window: Option<String>) -> Result<()> {
    #[cfg(windows)]
    detach_console();
    let (requests, inbox) = mpsc::channel();
    let mut inbox = Some(inbox);
    let app = tauri::Builder::default()
        // First, so a second launch forwards to this one and exits before doing anything.
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            hand_over(app, argv.get(1..).unwrap_or_default());
        }))
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(updates::Updates::default())
        .manage(AppState {
            shared: Mutex::new(Shared {
                results: Arc::new(lenses::store::load()),
                ..Default::default()
            }),
            requests,
            monitor_lock: OnceLock::new(),
        })
        .invoke_handler(tauri::generate_handler![
            commands::action,
            commands::get_state,
            commands::list_repos,
            commands::preview_prompt,
            commands::prompt_text,
            commands::list_listening,
            commands::list_assets,
            commands::start_engine,
            commands::welcome_offer,
            commands::start
        ])
        .setup(move |app| {
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);
            // A clicked notification opens what it's about.
            let handle = app.handle().clone();
            crate::notify::on_click(move |opens| {
                let app = handle.clone();
                let _ = handle.run_on_main_thread(move || match opens {
                    crate::notify::Opens::Finding {
                        category,
                        lens,
                        key,
                    } => show_finding(&app, category, &lens, &key),
                    crate::notify::Opens::Category(category) => show_page(&app, category.id()),
                });
            });
            apply_appearance(app.handle());
            #[cfg(target_os = "macos")]
            menu_images::install();
            // A refresh while the menu is open waits until it closes.
            #[cfg(target_os = "macos")]
            {
                let handle = app.handle().clone();
                menu_tracking::install(move || menu::refresh(&handle));
            }
            #[cfg(target_os = "macos")]
            crate::autostart::move_agent_to_login_item();
            menu::create(app.handle())?;
            updates::start(app.handle());
            match system::acquire_lock()? {
                Some(lock) => {
                    let _ = app.state::<AppState>().monitor_lock.set(lock);
                    if let Some(inbox) = inbox.take() {
                        schedule::start(app.handle().clone(), inbox);
                    }
                }
                // `lenstica watch` is monitoring; this instance only shows results.
                None => eprintln!("lenstica: another monitor is running; showing its results only"),
            }
            // The first start of a new version opens the window where the update is told.
            if updates::after_update(app.handle()) {
                show_page(app.handle(), "settings");
            } else if settings::get().is_ok_and(|cfg| !cfg.monitor.started) {
                show_window(app.handle());
            } else if let Some(page) = &open_window {
                show_page(app.handle(), page);
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::Destroyed = event {
                // Back to a menu bar app: no Dock icon without a window.
                #[cfg(target_os = "macos")]
                let _ = window
                    .app_handle()
                    .set_activation_policy(tauri::ActivationPolicy::Accessory);
                let _ = window;
            }
        })
        .build(tauri::generate_context!())?;
    app.run(|app, event| match event {
        // Closing the window must not quit the menu bar app; only Quit (an explicit exit code) does.
        RunEvent::ExitRequested { api, code, .. } if code.is_none() => api.prevent_exit(),
        // macOS: opening the app again (Finder, Spotlight, `open`) reuses this process.
        #[cfg(target_os = "macos")]
        RunEvent::Reopen { .. } => show_window(app),
        // However Lenstica quits, an update that is ready is installed first.
        RunEvent::Exit => updates::on_exit(app),
        _ => {
            let _ = app;
        }
    });
    Ok(())
}

/// Open the window, or bring it to the front.
pub fn show_window(app: &AppHandle) {
    open_at(app, None);
}

/// Open the window on one page (`overview`, a category such as `packages`, `settings`).
pub fn show_page(app: &AppHandle, page: &str) {
    open_at(app, Some(page));
}

fn open_at(app: &AppHandle, page: Option<&str>) {
    #[cfg(target_os = "macos")]
    let _ = app.set_activation_policy(tauri::ActivationPolicy::Regular);
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
        if let Some(page) = page {
            let _ = window.emit("navigate", page);
        }
        return;
    }
    // A new window reads its first page from the address, so nothing depends on
    // an event arriving before the page is listening.
    let url = match page {
        Some(page) => format!("index.html#{page}"),
        None => "index.html".to_string(),
    };
    let builder = WebviewWindowBuilder::new(app, "main", WebviewUrl::App(url.into()))
        .title(crate::flavor::NAME)
        .theme(apply_appearance(app))
        .inner_size(1180.0, 780.0)
        .min_inner_size(880.0, 560.0);
    // macOS: no separate title bar. The page runs to the top of the window and
    // the window buttons sit over the top of the sidebar, as in Zed and Orca.
    #[cfg(target_os = "macos")]
    let builder = builder
        .title_bar_style(tauri::TitleBarStyle::Overlay)
        .hidden_title(true)
        .traffic_light_position(tauri::LogicalPosition::new(
            TRAFFIC_LIGHTS.0,
            TRAFFIC_LIGHTS.1,
        ));
    let built = builder.build();
    match built {
        Ok(window) => {
            let _ = window.set_focus();
        }
        Err(e) => notify_error(&crate::i18n::t!("notify.windowFailed", error = e)),
    }
}

/// Where the window buttons sit (left, top), centred in the sidebar's 40px top strip.
#[cfg(target_os = "macos")]
const TRAFFIC_LIGHTS: (f64, f64) = (16.0, 22.5);

/// Open the window on a finding's category with the finding selected.
pub fn show_finding(app: &AppHandle, category: Category, lens: &str, key: &str) {
    open_at(
        app,
        Some(&format!(
            "{}/{}",
            category.id(),
            url_encode(&format!("{lens}|{key}"))
        )),
    );
}

/// Percent-encode everything but unreserved characters, for an address fragment.
fn url_encode(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// Put a prompt for an AI agent on the clipboard.
pub fn copy_prompt(app: &AppHandle, items: &[FindingRef]) -> Result<()> {
    use tauri_plugin_clipboard_manager::ClipboardExt;
    let (text, count) = prompt_text(app, items)?;
    app.clipboard()
        .write_text(text)
        .map_err(|e| anyhow::anyhow!("cannot copy to the clipboard: {e}"))?;
    toast(
        app,
        if count == 1 {
            crate::i18n::t!("toast.copiedOne")
        } else {
            crate::i18n::t!("toast.copiedMany", count = count)
        },
        true,
    );
    Ok(())
}

/// The prompt for these findings, written with the user's templates, and how
/// many findings it covers.
pub fn prompt_text(app: &AppHandle, items: &[FindingRef]) -> Result<(String, usize)> {
    let cfg = settings::get()?;
    let results = {
        let shared = app.state::<AppState>();
        let shared = shared.lock();
        shared.results.clone()
    };
    let pairs = crate::prompt::collect(&cfg, &results, items);
    if pairs.is_empty() {
        anyhow::bail!("those findings are no longer reported");
    }
    Ok((crate::prompt::for_findings(&cfg, &pairs), pairs.len()))
}

pub fn notify_error(text: &str) {
    eprintln!("lenstica: {text}");
    if settings::get().map_or(true, |c| c.monitor.notify) {
        let _ = crate::notify::send(&crate::i18n::t!("notify.title"), text);
    }
}

pub fn toast(app: &AppHandle, text: impl Into<String>, ok: bool) {
    let _ = app.emit(
        "toast",
        Toast {
            text: text.into(),
            ok,
        },
    );
}

/// The apps Settings offers, the agent skill, and whether the app starts at
/// login. Not looked for before the first screen is answered, nor while no
/// settings could be read to say so.
fn found_here(cfg: Option<&Config>) -> (Installed, AgentView, bool) {
    let look = cfg.is_some_and(|cfg| cfg.monitor.started);
    (
        if look {
            apps::installed()
        } else {
            Installed::default()
        },
        AgentView::new(look),
        look && autostart::installed().is_some(),
    )
}

/// Everything the window shows, sent as the `state` event.
fn state(app: &AppHandle) -> Value {
    let loaded = settings::get().ok();
    let (apps, agent, autostart) = found_here(loaded.as_deref());
    let cfg = loaded.unwrap_or_default();
    let (results, running) = {
        let shared = app.state::<AppState>();
        let shared = shared.lock();
        (shared.results.clone(), shared.running.clone())
    };
    let registry = lenses::registry(&cfg);
    let state = WindowState {
        version: env!("CARGO_PKG_VERSION"),
        repository: env!("CARGO_PKG_REPOSITORY"),
        platform: std::env::consts::OS,
        system_languages: crate::i18n::system_languages(),
        categories: Category::ALL.map(CategoryView::from).into(),
        prompts: PromptsView::new(),
        managers: crate::managers::all()
            .into_iter()
            .map(|m| ManagerView::new(&cfg, m))
            .collect(),
        changes: undo::changes().iter().map(ChangeView::from).collect(),
        unasked: undo::unasked().iter().map(ChangeView::from).collect(),
        welcome: !cfg.monitor.started,
        agent,
        config_path: paths::tilde(&config::path()),
        config_error: settings::problem(),
        alert_severity: lenses::threshold(&cfg),
        settings: &cfg,
        apps,
        lenses: registry
            .iter()
            .map(|r| LensView::new(&cfg, r, running.contains(r.id()), results.get(r.id())))
            .collect(),
        autostart,
        updates: updates::status(app),
        now: chrono::Utc::now(),
    };
    serde_json::to_value(state).unwrap_or_default()
}

/// Light or dark, as `window.appearance` says (while the settings file is
/// broken, the last good one). Returns the theme for a new window (`None`
/// follows the system). The title bar follows it, and the page's
/// `prefers-color-scheme` with it.
fn apply_appearance(app: &AppHandle) -> Option<Theme> {
    let cfg = settings::get().unwrap_or_default();
    // The menu, notifications and messages to the window speak the chosen language.
    crate::i18n::choose(&cfg.window.language);
    let wanted = cfg.window.appearance;
    if app.state::<AppState>().lock().appearance.replace(wanted) != Some(wanted) {
        app.set_theme(theme(wanted));
    }
    theme(wanted)
}

fn theme(appearance: Appearance) -> Option<Theme> {
    match appearance {
        Appearance::System => None,
        Appearance::Light => Some(Theme::Light),
        Appearance::Dark => Some(Theme::Dark),
    }
}

/// Rebuild the tray and, if the window is open, send it fresh state.
pub fn refresh(app: &AppHandle) {
    menu::refresh(app);
    apply_appearance(app);
    if app.get_webview_window("main").is_some() {
        let _ = app.emit("state", state(app));
    }
}

#[cfg(windows)]
fn detach_console() {
    unsafe extern "system" {
        fn FreeConsole() -> i32;
    }
    // SAFETY: FreeConsole takes no arguments and only detaches this process from its console.
    unsafe {
        FreeConsole();
    }
}
