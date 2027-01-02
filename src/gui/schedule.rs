//! Decide what is due every few seconds and run each due lens on its own
//! thread, so a slow one never holds up the others: interval elapsed, a file
//! it watches changed, the settings changed, or someone asked. Results
//! recorded by other processes (`lenstica check`) are picked up too.

use std::collections::{BTreeMap, HashMap};
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use anyhow::{Result, anyhow};
use chrono::{DateTime, Utc};
use tauri::{AppHandle, Manager};

use super::{AppState, Request, settings};
use crate::config::{self, Config};
use crate::lenses::{self, store::RunResult};
use crate::managers::{self, Action, Ctx, Mode};
use crate::paths;
use crate::undo::{self, Outcome, Undone};

fn mtime(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

fn log(lines: &[String]) {
    let stamp = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
    for line in lines {
        eprintln!("[{stamp}] {line}");
    }
}

fn with_shared(app: &AppHandle, f: impl FnOnce(&mut super::Shared)) {
    let state = app.state::<AppState>();
    let mut shared = state.lock();
    f(&mut shared);
}

struct Scheduler {
    app: AppHandle,
    done_tx: Sender<RunResult>,
    watched: HashMap<String, Vec<(PathBuf, Option<SystemTime>)>>,
    /// When each lens last ran, by the wall clock (time asleep counts).
    known: HashMap<String, DateTime<Utc>>,
    /// Lenses asked for explicitly, with whether to stay offline.
    forced: BTreeMap<String, bool>,
    force_all: bool,
}

pub fn start(app: AppHandle, inbox: Receiver<Request>) {
    thread::spawn(move || {
        let (done_tx, done_rx) = mpsc::channel();
        let mut s = Scheduler {
            app,
            done_tx,
            watched: HashMap::new(),
            known: HashMap::new(),
            forced: BTreeMap::new(),
            force_all: false,
        };
        // Results already on disk count as runs, so a restart does not redo
        // everything at once; those saved by an older version run again now.
        for r in lenses::store::load().values() {
            if r.format == lenses::store::FORMAT {
                s.remember(r);
            }
        }
        // Once, what versions before this kept no note of. On its own thread, as
        // it asks each package manager its version.
        let app = s.app.clone();
        thread::spawn(move || {
            let noted = settings::get().and_then(|cfg| {
                if cfg.monitor.started {
                    undo::note_earlier(&cfg, &Ctx::new(&cfg))?;
                }
                Ok(())
            });
            if let Err(e) = noted {
                eprintln!("lenstica: {e:#}");
            }
            super::refresh(&app);
        });
        super::refresh(&s.app);
        // A panic in the loop must not leave every Run and Check button dead:
        // report it and carry on with the same requests.
        loop {
            match panic::catch_unwind(AssertUnwindSafe(|| s.run(&inbox, &done_rx))) {
                Ok(()) => break,
                Err(_) => {
                    super::notify_error("the scheduler stopped unexpectedly, and was restarted");
                    thread::sleep(Duration::from_secs(5));
                }
            }
        }
    });
}

impl Scheduler {
    fn remember(&mut self, r: &RunResult) {
        self.known.insert(r.id.clone(), r.ran_at);
        // Taken after the run, so a lens's own writes do not look like an edit.
        self.watched.insert(
            r.id.clone(),
            r.watch.iter().map(|p| (p.clone(), mtime(p))).collect(),
        );
    }

    fn run(&mut self, inbox: &Receiver<Request>, done_rx: &Receiver<RunResult>) {
        let store_path = paths::state_dir().join("findings.json");
        let mut store_mtime = mtime(&store_path);
        // The settings last seen, and what in them changes what lenses find.
        let mut seen = settings::get().ok();
        let mut inputs = seen.as_deref().map(lens_inputs);
        loop {
            match inbox.recv_timeout(Duration::from_secs(3)) {
                Ok(request) => self.handle(request),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            while let Ok(result) = done_rx.try_recv() {
                self.remember(&result);
                with_shared(&self.app, |sh| {
                    sh.running.remove(&result.id);
                    Arc::make_mut(&mut sh.results).insert(result.id.clone(), result);
                });
                super::refresh(&self.app);
            }
            if mtime(&store_path) != store_mtime {
                store_mtime = mtime(&store_path);
                self.pick_up_foreign_results();
            }
            // While the settings file is broken, the last good settings.
            let Ok(cfg) = settings::get() else { continue };
            let mut settings_changed = false;
            if !seen.as_ref().is_some_and(|s| Arc::ptr_eq(s, &cfg)) {
                let now = Some(lens_inputs(&cfg));
                settings_changed = now != inputs;
                inputs = now;
                seen = Some(Arc::clone(&cfg));
            }
            self.launch_due(&cfg, settings_changed);
        }
    }

    fn running(&self) -> std::collections::BTreeSet<String> {
        self.app.state::<AppState>().lock().running.clone()
    }

    fn pick_up_foreign_results(&mut self) {
        let running = self.running();
        let mut changed = false;
        for (id, r) in lenses::store::load() {
            // Only newer results: an older one must never replace what is shown.
            if running.contains(&id) || self.known.get(&id).is_some_and(|k| *k >= r.ran_at) {
                continue;
            }
            self.remember(&r);
            with_shared(&self.app, |sh| {
                Arc::make_mut(&mut sh.results).insert(id, r);
            });
            changed = true;
        }
        if changed {
            super::refresh(&self.app);
        }
    }

    fn launch_due(&mut self, cfg: &Arc<Config>, settings_changed: bool) {
        let running = self.running();
        let now = Utc::now();
        let mut started = Vec::new();
        for r in runnable(cfg) {
            let id = r.id().to_string();
            if running.contains(&id) {
                continue;
            }
            let forced = self.forced.remove(&id);
            let interval_due = lenses::is_due(cfg, &r, self.known.get(&id).copied(), now);
            let file_changed = self
                .watched
                .get(&id)
                .is_some_and(|files| files.iter().any(|(p, m)| mtime(p) != *m));
            if !(self.force_all
                || forced.is_some()
                || settings_changed
                || interval_due
                || file_changed)
            {
                continue;
            }
            let offline = forced.unwrap_or(false);
            let (cfg, done) = (Arc::clone(cfg), self.done_tx.clone());
            started.push(id);
            thread::spawn(move || {
                // Whatever happens, a result goes back: without one the lens
                // would stay "running" and never be scheduled again.
                let started = Instant::now();
                let result =
                    panic::catch_unwind(AssertUnwindSafe(|| lenses::run(&cfg, &r, offline)))
                        .unwrap_or_else(|_| {
                            lenses::store::RunResult::new(
                                &r,
                                Err(anyhow!("the lens crashed")),
                                started.elapsed(),
                            )
                        });
                let _ = panic::catch_unwind(AssertUnwindSafe(|| {
                    log(&lenses::store::notify_new(&cfg, &result));
                }));
                if let Some(e) = &result.error {
                    log(&[format!("{} failed: {e}", result.title)]);
                }
                let _ = done.send(result);
            });
        }
        self.force_all = false;
        if !started.is_empty() {
            with_shared(&self.app, |sh| sh.running.extend(started));
            super::refresh(&self.app);
        }
    }

    fn handle(&mut self, request: Request) {
        if settings::get().is_ok_and(|cfg| !accepts(&cfg, &request)) {
            return;
        }
        match request {
            Request::CheckAll => self.force_all = true,
            Request::Run { lenses, offline } => {
                self.forced
                    .extend(lenses.into_iter().map(|id| (id, offline)));
            }
            Request::ApplyAll => {
                match apply_all() {
                    Ok((done, failed)) if failed.is_empty() => super::toast(&self.app, done, true),
                    Ok((done, failed)) => {
                        let text = format!("{done}; failed: {}", failed.join("; "));
                        super::toast(&self.app, text.clone(), false);
                        super::notify_error(&text);
                    }
                    Err(e) => super::notify_error(&format!("{e:#}")),
                }
                self.force_all = true;
            }
            Request::Fix { lens, key } => self.fix(lens, key),
            Request::Undo(settings, file) => {
                match undo::undo(&settings, file.as_deref()) {
                    Ok(done) => tell_undone(&self.app, &done),
                    Err(e) => super::toast(&self.app, format!("{e:#}"), false),
                }
                super::refresh(&self.app);
            }
        }
    }

    /// Fix a finding on its own thread. The lens counts as running until the
    /// fix has re-run it, so the scheduler never starts it alongside.
    fn fix(&mut self, lens: String, key: String) {
        if self.running().contains(&lens) {
            super::toast(&self.app, crate::i18n::t!("toast.lensBusy"), false);
            return;
        }
        with_shared(&self.app, |sh| {
            sh.running.insert(lens.clone());
        });
        let (app, done_tx) = (self.app.clone(), self.done_tx.clone());
        thread::spawn(move || {
            let fixed = panic::catch_unwind(AssertUnwindSafe(|| {
                settings::get().and_then(|cfg| lenses::fix(&cfg, &lens, &key))
            }))
            .unwrap_or_else(|_| Err(anyhow!("the fix crashed")));
            match fixed {
                Ok((done, result)) => {
                    log(std::slice::from_ref(&done));
                    super::toast(&app, done, true);
                    let _ = done_tx.send(result);
                }
                Err(e) => {
                    with_shared(&app, |sh| {
                        sh.running.remove(&lens);
                    });
                    super::refresh(&app);
                    super::toast(&app, format!("{e:#}"), false);
                    super::notify_error(&format!("{e:#}"));
                }
            }
        });
    }
}

/// Set every package manager to the cooldown: what changed, and what failed.
fn apply_all() -> Result<(String, Vec<String>)> {
    let cfg = settings::get()?;
    let outcomes = managers::apply_all(&cfg, &Ctx::new(&cfg), &[], Mode::Exact, false);
    let changed = outcomes
        .iter()
        .filter(|o| matches!(o.action, Action::Changed { .. }))
        .count();
    let failed = outcomes
        .iter()
        .filter_map(|o| match &o.action {
            Action::Failed { error } => Some(format!("{}: {error}", o.name)),
            _ => None,
        })
        .collect();
    Ok((
        crate::i18n::t!("toast.applied", count = changed, days = cfg.min_days),
        failed,
    ))
}

/// What undoing did: what went back, and, one by one, what did not.
fn tell_undone(app: &AppHandle, done: &[Undone]) {
    let back = done
        .iter()
        .filter(|u| matches!(u.outcome, Outcome::Undone { .. }))
        .count();
    if back > 0 {
        super::toast(app, crate::i18n::t!("toast.undone", count = back), true);
    }
    for u in done {
        match &u.outcome {
            Outcome::ChangedSince { .. } => super::toast(
                app,
                crate::i18n::t!("toast.changedSince", name = u.name, key = u.key),
                true,
            ),
            Outcome::Failed { error } => {
                super::toast(app, format!("{}: {error}", u.name), false);
            }
            // Those still listed in Settings say so themselves.
            Outcome::Undone { .. } | Outcome::WouldUndo { .. } | Outcome::Unsure { .. } => {}
        }
    }
}

/// Before the first screen is answered nothing is set, fixed or undone, whoever asks.
fn accepts(cfg: &Config, request: &Request) -> bool {
    cfg.monitor.started || matches!(request, Request::CheckAll)
}

/// The lenses that are on; none before the first screen is answered.
fn runnable(cfg: &Arc<Config>) -> Vec<lenses::Registered> {
    if !cfg.monitor.started {
        return Vec::new();
    }
    lenses::registry(cfg)
        .into_iter()
        .filter(|r| lenses::enabled(cfg, r))
        .collect()
}

/// The settings that change what lenses find: saving the theme, the editor,
/// how often to check or which severities notify doesn't rerun every lens.
fn lens_inputs(cfg: &Config) -> Config {
    let mut c = cfg.clone();
    c.window = config::Window {
        language: c.window.language,
        ..Default::default()
    };
    c.updates = Default::default();
    c.apps = Default::default();
    c.prompts = Default::default();
    c.monitor = config::Monitor {
        auto_apply: c.monitor.auto_apply,
        ..Default::default()
    };
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_written_before_the_first_screen_is_answered() {
        let writes = [
            Request::ApplyAll,
            Request::Undo(Vec::new(), None),
            Request::Fix {
                lens: "package-managers".into(),
                key: "npm".into(),
            },
        ];
        let mut cfg = Config::default();
        assert!(writes.iter().all(|r| accepts(&cfg, r)));
        cfg.monitor.started = false;
        assert!(!writes.iter().any(|r| accepts(&cfg, r)));
    }

    /// No lens runs, so nothing is searched, looked up or set.
    #[test]
    fn nothing_runs_before_the_first_screen_is_answered() {
        let mut cfg = Config::default();
        cfg.monitor.auto_apply = true;
        assert!(!runnable(&Arc::new(cfg.clone())).is_empty());
        cfg.monitor.started = false;
        assert!(runnable(&Arc::new(cfg)).is_empty());
    }

    #[test]
    fn only_settings_lenses_use_rerun_them() {
        let cfg = Config::default();
        let mut display = cfg.clone();
        display.window.appearance = config::Appearance::Dark;
        display.monitor.interval_minutes += 5;
        display.monitor.notify = !display.monitor.notify;
        assert_eq!(lens_inputs(&cfg), lens_inputs(&display));

        let mut lens = cfg.clone();
        lens.min_days += 1;
        assert_ne!(lens_inputs(&cfg), lens_inputs(&lens));
    }
}
