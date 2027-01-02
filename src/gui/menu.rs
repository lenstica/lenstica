//! The tray icon and its menu: one submenu per category, built from the
//! lenses' categories and their findings alone, so any lens (built-in, plugin
//! crate or external tool) shows up without changes here.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::Result;
use lenstica_lens::{Category, Finding, Severity};
use tauri::image::Image;
use tauri::menu::{
    IconMenuItem, IsMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu,
};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Manager, Wry};

use super::seen::{self, Seen};
use super::{AppState, settings};
use crate::config::Config;
use crate::i18n::{self, t};
use crate::icon::{self, Glyph, MenuIcon};
use crate::lenses::{self, store::RunResult};
use crate::prompt::FindingRef;

const TRAY_ID: &str = "lenstica";
/// Findings listed per category submenu; the window shows them all.
const MENU_LIMIT: usize = 25;
/// New findings listed at the top of the menu.
const NEW_LIMIT: usize = 8;

#[derive(Clone)]
pub enum Click {
    /// Copy a prompt for an AI agent covering these findings.
    CopyPrompt(Vec<FindingRef>),
    ShowFinding {
        category: Category,
        lens: String,
        key: String,
    },
    ShowCategory(Category),
    OpenWindow,
    OpenSettings,
    /// Install the update that is ready and start again.
    RestartToUpdate,
    /// Download and install the newer version that is out, however new.
    InstallUpdate,
    Quit,
}

fn image(glyph: Glyph) -> Image<'static> {
    Image::new_owned(icon::rgba(glyph), icon::SIZE, icon::SIZE)
}

fn menu_image(icon: MenuIcon) -> Image<'static> {
    let size = icon::menu_size(icon);
    Image::new_owned(icon::menu_rgba(icon), size, size)
}

pub fn create(app: &AppHandle) -> Result<()> {
    let menu = Menu::new(app)?;
    TrayIconBuilder::with_id(TRAY_ID)
        .icon(image(Glyph::Checking))
        .icon_as_template(Glyph::Checking.is_template())
        .tooltip(crate::flavor::NAME)
        .menu(&menu)
        .show_menu_on_left_click(true)
        .on_menu_event(on_click)
        .build(app)?;
    refresh(app);
    Ok(())
}

fn on_click(app: &AppHandle, event: MenuEvent) {
    let state = app.state::<AppState>();
    let click = state.lock().clicks.get(&event.id.0).cloned();
    let outcome = match click {
        Some(Click::CopyPrompt(items)) => super::copy_prompt(app, &items),
        Some(Click::ShowFinding {
            category,
            lens,
            key,
        }) => {
            super::show_finding(app, category, &lens, &key);
            opened(app, &lens, &key);
            Ok(())
        }
        Some(Click::ShowCategory(category)) => {
            super::show_page(app, category.id());
            Ok(())
        }
        Some(Click::OpenWindow) => {
            super::show_window(app);
            Ok(())
        }
        Some(Click::OpenSettings) => {
            super::show_page(app, "settings");
            Ok(())
        }
        Some(Click::InstallUpdate) => {
            let app = app.clone();
            std::thread::spawn(move || super::updates::check(&app, super::updates::Look::Now));
            Ok(())
        }
        Some(Click::RestartToUpdate) => {
            let app = app.clone();
            std::thread::spawn(move || super::updates::restart(&app));
            Ok(())
        }
        Some(Click::Quit) => {
            app.exit(0);
            Ok(())
        }
        None => Ok(()),
    };
    if let Err(e) = outcome {
        super::notify_error(&format!("{e:#}"));
    }
}

/// How deep an item sits, from its id: `packages:l0` 1, `packages:f0:fix` 2.
fn depth(id: &str) -> usize {
    match id.matches(':').count() {
        0 => 0,
        1 => 1,
        _ => 2,
    }
}

fn truncate(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        text.to_string()
    } else {
        format!("{}…", text.chars().take(max - 1).collect::<String>())
    }
}

/// A severity's name in the app's language: "Medium".
fn severity_name(s: Severity) -> String {
    t!(&format!("severity.{}", s.label()))
}

/// A category's name in the app's language.
fn category_name(c: Category) -> String {
    i18n::message_or(&format!("categories.{}.title", c.id()), c.title(), &[])
}

/// A severity's row: its name, and how many in brackets, as the categories'.
fn severity_row(severity: Severity, count: usize) -> String {
    counted(&severity_name(severity), count)
}

/// A row's title with its count in brackets: "Packages (278)". (A count at the
/// right, as the sidebar has, would need AppKit's tab stops, which a menu
/// lays out unreliably.)
fn counted(name: &str, total: usize) -> String {
    match total {
        0 => name.to_string(),
        n => t!("menu.counted", name = name, count = n),
    }
}

/// Builds menu items while recording what each one does. Works from a
/// snapshot: every menu call waits for the main thread, which may itself be
/// waiting for the shared state, so the state is never locked while building.
struct Builder<'a> {
    app: &'a AppHandle,
    results: &'a BTreeMap<String, RunResult>,
    /// The current alerts not opened yet, by lens.
    unseen: &'a Seen,
    running: &'a BTreeSet<String>,
    clicks: HashMap<String, Click>,
    /// With `LENSTICA_DEBUG`, the menu as text (indent = depth), logged on rebuild.
    trace: Option<Vec<String>>,
}

impl Builder<'_> {
    fn trace(&mut self, depth: usize, text: &str, icon: Option<MenuIcon>) {
        if let Some(t) = &mut self.trace {
            let icon = icon.map(|i| format!("[{i:?}] ")).unwrap_or_default();
            t.push(format!("{}{icon}{text}", "  ".repeat(depth)));
        }
    }

    fn record(&mut self, id: &str, click: Option<Click>) {
        if let Some(click) = click {
            self.clicks.insert(id.to_string(), click);
        }
    }

    fn item(
        &mut self,
        id: String,
        text: &str,
        enabled: bool,
        click: Option<Click>,
    ) -> Result<MenuItem<Wry>> {
        self.trace(depth(&id), text, None);
        self.record(&id, click);
        Ok(MenuItem::with_id(
            self.app,
            id,
            text,
            enabled,
            None::<&str>,
        )?)
    }

    fn icon_item(
        &mut self,
        id: String,
        text: &str,
        icon: MenuIcon,
        enabled: bool,
        click: Option<Click>,
    ) -> Result<IconMenuItem<Wry>> {
        self.trace(depth(&id), text, Some(icon));
        self.record(&id, click);
        Ok(IconMenuItem::with_id(
            self.app,
            id,
            text,
            enabled,
            Some(menu_image(icon)),
            None::<&str>,
        )?)
    }

    fn shortcut(
        &mut self,
        id: &str,
        text: &str,
        accelerator: &str,
        click: Click,
    ) -> Result<MenuItem<Wry>> {
        self.trace(0, text, None);
        self.record(id, Some(click));
        Ok(MenuItem::with_id(
            self.app,
            id,
            text,
            true,
            Some(accelerator),
        )?)
    }

    /// One finding: a submenu with what can be done about it.
    /// A finding: its severity icon and title; clicking it opens it in the
    /// window, where it can be fixed, opened or copied as a prompt. (An item
    /// with a submenu can't also be clicked on macOS.)
    fn finding(&mut self, id: &str, f: &Finding) -> Result<IconMenuItem<Wry>> {
        self.icon_item(
            id.to_string(),
            &truncate(&f.title, 80),
            MenuIcon::Severity(f.severity),
            true,
            Some(Click::ShowFinding {
                category: f.category,
                lens: f.lens.clone(),
                key: f.key.clone(),
            }),
        )
    }

    /// A lens's state: running, never run, failed, or the worst of its alerts.
    fn lens_state(&self, cfg: &Config, id: &str) -> MenuIcon {
        let result = self.results.get(id);
        if self.running.contains(id) {
            return MenuIcon::Running;
        }
        match result {
            None => MenuIcon::NotRun,
            Some(res) if res.error.is_some() => MenuIcon::Failed,
            Some(res) => res
                .findings
                .iter()
                .filter(|f| lenses::is_alert(cfg, f))
                .map(|f| f.severity)
                .max()
                .map_or(MenuIcon::Ok, MenuIcon::Problem),
        }
    }

    /// A category's row: its name, and how many need attention in brackets.
    fn title(&self, cfg: &Config, category: Category, members: &[&lenses::Registered]) -> String {
        let alerts: Vec<&Finding> = members
            .iter()
            .filter(|r| lenses::enabled(cfg, r))
            .filter_map(|r| self.results.get(r.id()))
            .flat_map(|res| res.findings.iter())
            .filter(|f| f.category == category && lenses::is_alert(cfg, f))
            .collect();
        counted(&category_name(category), alerts.len())
    }

    /// One category: its lenses' state, then its findings that need attention.
    fn category(
        &mut self,
        cfg: &Config,
        category: Category,
        members: &[&lenses::Registered],
    ) -> Result<Submenu<Wry>> {
        let id = category.id();
        let on: Vec<&lenses::Registered> = members
            .iter()
            .copied()
            .filter(|r| lenses::enabled(cfg, r))
            .collect();
        let mut alerts: Vec<(&Finding, &str)> = on
            .iter()
            .filter_map(|r| self.results.get(r.id()))
            .flat_map(|res| res.findings.iter().map(move |f| (f, res.title.as_str())))
            .filter(|(f, _)| f.category == category && lenses::is_alert(cfg, f))
            .collect();
        alerts.sort_by(|a, b| lenses::by_severity(a.0, b.0));
        let name = category_name(category);
        let label = self.title(cfg, category, members);
        self.trace(0, &name, None);
        let sub = Submenu::with_id_and_icon(
            self.app,
            format!("{id}:menu"),
            label,
            true,
            Some(menu_image(MenuIcon::Category(category))),
        )?;
        let open = Click::ShowCategory(category);
        for (i, r) in members.iter().enumerate() {
            let (icon, status) = if lenses::enabled(cfg, r) {
                let status = self.results.get(r.id()).map_or_else(
                    || t!("menu.notRun"),
                    |res| {
                        res.error
                            .as_ref()
                            .map_or_else(|| res.summary.clone(), |e| t!("lens.failed", error = e))
                    },
                );
                (self.lens_state(cfg, r.id()), status)
            } else if r.lens.third_party().is_some() {
                (MenuIcon::NotRun, t!("menu.offThirdParty"))
            } else {
                (MenuIcon::NotRun, t!("menu.off"))
            };
            let text = truncate(
                &t!("menu.lensLine", lens = r.lens.title(), status = status),
                90,
            );
            sub.append(&self.icon_item(
                format!("{id}:l{i}"),
                &text,
                icon,
                true,
                Some(open.clone()),
            )?)?;
        }
        if !alerts.is_empty() {
            sub.append(&PredefinedMenuItem::separator(self.app)?)?;
        }
        for (i, (f, _)) in alerts.iter().take(MENU_LIMIT).enumerate() {
            sub.append(&self.finding(&format!("{id}:f{i}"), f)?)?;
        }
        sub.append(&PredefinedMenuItem::separator(self.app)?)?;
        if alerts.len() > 1 {
            let items = alerts
                .iter()
                .map(|(f, _)| FindingRef {
                    lens: f.lens.clone(),
                    key: Some(f.key.clone()),
                })
                .collect();
            sub.append(&self.icon_item(
                format!("{id}:prompt"),
                &t!("menu.copyAll", count = alerts.len()),
                MenuIcon::Copy,
                true,
                Some(Click::CopyPrompt(items)),
            )?)?;
        }
        let more = if alerts.len() > MENU_LIMIT {
            t!("menu.showAll", count = alerts.len())
        } else {
            t!("menu.openCategory", category = name)
        };
        sub.append(&self.item(format!("{id}:open"), &more, true, Some(open))?)?;
        Ok(sub)
    }

    /// The alerts not opened yet (those a notification told of), most severe
    /// first, each as in its category; then a separator. Nothing when none are.
    fn new_findings(&mut self, items: &mut Vec<Box<dyn IsMenuItem<Wry>>>) -> Result<()> {
        let unseen = self.unseen;
        let mut new: Vec<(&Finding, &str)> = self
            .results
            .iter()
            .filter_map(|(id, res)| Some((unseen.get(id)?, res)))
            .flat_map(|(keys, res)| {
                res.findings
                    .iter()
                    .filter(|f| keys.contains(&f.key))
                    .map(move |f| (f, res.title.as_str()))
            })
            .collect();
        if new.is_empty() {
            return Ok(());
        }
        new.sort_by(|a, b| lenses::by_severity(a.0, b.0));
        self.trace(0, &t!("menu.new"), None);
        items.push(Box::new(self.item(
            "new".to_string(),
            &t!("menu.new"),
            false,
            None,
        )?));
        for (i, (f, _)) in new.iter().take(NEW_LIMIT).enumerate() {
            items.push(Box::new(self.finding(&format!("new:f{i}"), f)?));
        }
        if new.len() > NEW_LIMIT {
            items.push(Box::new(self.item(
                "new:more".to_string(),
                &t!("menu.newMore", count = new.len() - NEW_LIMIT),
                true,
                Some(Click::OpenWindow),
            )?));
        }
        items.push(Box::new(PredefinedMenuItem::separator(self.app)?));
        Ok(())
    }

    fn menu(
        &mut self,
        cfg: &Config,
        alerts: &[Severity],
        counts: &[(Severity, usize)],
    ) -> Result<Menu<Wry>> {
        let app = self.app;
        let mut items: Vec<Box<dyn IsMenuItem<Wry>>> = Vec::new();
        let registry = lenses::registry(cfg);
        // A newer version, first: out, downloading or ready to install.
        let update = match super::updates::status(app) {
            super::updates::Status::Available { version, .. } => Some((
                t!("menu.updateTo", version = version),
                Some(Click::InstallUpdate),
            )),
            super::updates::Status::Downloading { version, .. } => {
                Some((t!("menu.downloadingUpdate", version = version), None))
            }
            super::updates::Status::Ready { version } => Some((
                t!("menu.restartToUpdate", version = version),
                Some(Click::RestartToUpdate),
            )),
            _ => None,
        };
        if let Some((text, click)) = update {
            let enabled = click.is_some();
            items.push(Box::new(self.item(
                "update".to_string(),
                &text,
                enabled,
                click,
            )?));
            items.push(Box::new(PredefinedMenuItem::separator(app)?));
        }
        if !cfg.monitor.started {
            items.push(Box::new(self.item(
                "headline".into(),
                &t!("menu.finishSetup"),
                true,
                Some(Click::OpenWindow),
            )?));
        } else if self.results.is_empty() {
            items.push(Box::new(self.icon_item(
                "headline".into(),
                &t!("menu.checking"),
                MenuIcon::Running,
                false,
                None,
            )?));
        } else if alerts.is_empty() {
            items.push(Box::new(self.icon_item(
                "headline".into(),
                &t!("menu.clear", days = cfg.min_days),
                MenuIcon::Ok,
                false,
                None,
            )?));
        } else {
            self.new_findings(&mut items)?;
            // How many findings of each severity, with its coloured dot; each opens the window.
            for &(severity, count) in counts {
                items.push(Box::new(self.icon_item(
                    format!("severity-{}", severity.label()),
                    &severity_row(severity, count),
                    MenuIcon::Problem(severity),
                    true,
                    Some(Click::OpenWindow),
                )?));
            }
        }
        items.push(Box::new(PredefinedMenuItem::separator(app)?));
        for category in Category::ALL {
            let members = lenses::in_category(&registry, category);
            // A category no lens covers (yet) is left out.
            if !members.is_empty() {
                items.push(Box::new(self.category(cfg, category, &members)?));
            }
        }
        items.push(Box::new(PredefinedMenuItem::separator(app)?));
        items.push(Box::new(self.shortcut(
            "window",
            &t!("menu.openLenstica"),
            "CmdOrCtrl+O",
            Click::OpenWindow,
        )?));
        items.push(Box::new(self.shortcut(
            "settings",
            &t!("menu.settings"),
            "CmdOrCtrl+,",
            Click::OpenSettings,
        )?));
        items.push(Box::new(PredefinedMenuItem::separator(app)?));
        items.push(Box::new(self.shortcut(
            "quit",
            &t!("menu.quit"),
            "CmdOrCtrl+Q",
            Click::Quit,
        )?));
        let menu = Menu::new(app)?;
        for item in &items {
            menu.append(item.as_ref())?;
        }
        Ok(menu)
    }
}

/// Rebuild the menu, icon, count and tooltip from the latest results.
/// Rebuild the menu from the latest results, from any thread. Every rebuild
/// runs on the main thread, one at a time: two at once could leave one's menu
/// with the other's click table, so a click would act on the wrong finding.
/// Asks that come while one is waiting are folded into it.
pub fn refresh(app: &AppHandle) {
    static PENDING: AtomicBool = AtomicBool::new(false);
    if PENDING.swap(true, Ordering::SeqCst) {
        return;
    }
    let handle = app.clone();
    let queued = app.run_on_main_thread(move || {
        PENDING.store(false, Ordering::SeqCst);
        // Replacing the menu while it's open would close it under the pointer:
        // the refresh is applied when it closes.
        #[cfg(target_os = "macos")]
        if super::menu_tracking::is_open() && super::menu_tracking::defer() {
            return;
        }
        if let Err(e) = try_refresh(&handle) {
            eprintln!("lenstica: cannot update the menu: {e:#}");
        }
    });
    if queued.is_err() {
        PENDING.store(false, Ordering::SeqCst);
    }
}

fn try_refresh(app: &AppHandle) -> Result<()> {
    let Some(tray) = app.tray_by_id(TRAY_ID) else {
        return Ok(());
    };
    let cfg = settings::get().unwrap_or_default();
    let state = app.state::<AppState>();
    let (results, running) = {
        let shared = state.lock();
        (shared.results.clone(), shared.running.clone())
    };
    // Lenses turned off since their last run are not counted, as in their menus.
    let live: Vec<&Finding> = lenses::live_results(&cfg, &results)
        .flat_map(|r| &r.findings)
        .collect();
    let alerts: Vec<Severity> = live
        .iter()
        .filter(|f| lenses::is_alert(&cfg, f))
        .map(|f| f.severity)
        .collect();
    // Findings per severity, Critical to Low, for the rows at the top of the menu.
    let counts: Vec<(Severity, usize)> = [
        Severity::Critical,
        Severity::High,
        Severity::Medium,
        Severity::Low,
    ]
    .into_iter()
    .map(|s| {
        let n = live.iter().filter(|f| f.severity == s).count();
        (s, n)
    })
    .filter(|&(_, n)| n > 0)
    .collect();
    seen::start(&cfg, &results);
    let unseen = seen::unseen(&cfg, &results);
    let mut builder = Builder {
        app,
        results: &results,
        unseen: &unseen,
        running: &running,
        clicks: HashMap::new(),
        trace: super::debug().then(Vec::new),
    };
    let menu = builder.menu(&cfg, &alerts, &counts)?;
    if let Some(lines) = builder.trace.take() {
        eprintln!("lenstica menu:\n{}", lines.join("\n"));
    }
    state.lock().clicks = builder.clicks;
    tray.set_menu(Some(menu))?;
    set_icon(app, &results, &unseen, &alerts)
}

/// The user opened one finding, from the menu or in the window: it's no longer
/// new, so it leaves the menu's New and, with the last, the icon's orange.
pub fn opened(app: &AppHandle, lens: &str, key: &str) {
    let cfg = settings::get().unwrap_or_default();
    let results = app.state::<AppState>().lock().results.clone();
    let was_new = seen::unseen(&cfg, &results)
        .get(lens)
        .is_some_and(|keys| keys.contains(key));
    if was_new {
        seen::open(&cfg, &results, lens, key);
        refresh(app);
    }
}

/// The menu bar icon and tooltip: orange while an alert is new (not yet
/// opened); the tooltip always counts every alert.
fn set_icon(
    app: &AppHandle,
    results: &BTreeMap<String, RunResult>,
    unseen: &Seen,
    alerts: &[Severity],
) -> Result<()> {
    let Some(tray) = app.tray_by_id(TRAY_ID) else {
        return Ok(());
    };
    let empty = results.is_empty();
    let glyph = if empty && alerts.is_empty() {
        Glyph::Checking
    } else if !unseen.is_empty() {
        Glyph::Problem
    } else {
        Glyph::Protected
    };
    let critical = alerts.contains(&Severity::Critical);
    let tooltip = match alerts.len() {
        0 if empty => t!("menu.tooltipChecking"),
        0 => t!("menu.tooltipClear"),
        n if critical => t!("menu.tooltipCritical", count = n),
        n => t!("menu.tooltipNeed", count = n),
    };
    // "Lenstica: …" is "Lenstica Dev: …" in the dev build.
    let tooltip = tooltip.replacen("Lenstica", crate::flavor::NAME, 1);
    tray.set_icon_with_as_template(Some(image(glyph)), glyph.is_template())?;
    tray.set_tooltip(Some(tooltip))?;
    Ok(())
}
