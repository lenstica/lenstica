//! Keeps the app up to date from Lenstica's releases on GitHub
//! (docs/releasing.md#updates).
//!
//! Lenstica holds itself to the rule it sets for packages. A check lists the
//! releases and picks the newest one newer than this build that has been out
//! for the cooldown (`min_days`, 7 days by default), so a release with a
//! problem can be found and replaced before it reaches most people. Its
//! package is downloaded in the background, checked against the public key in
//! tauri.conf.json, and installed as Lenstica quits, or at once with Restart to
//! Update. A newer release still inside the cooldown shows in Settings, which
//! can install it sooner. The window hears how it is going as `updates` events.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration as StdDuration;

use anyhow::{Context, Result};
use chrono::{DateTime, Duration, Utc};
use semver::Version;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, Url};
use tauri_plugin_updater::{Update, UpdaterExt};

use super::settings;
use crate::config::Config;

/// Lenstica's releases, newest first (drafts are left out for a caller without access).
const RELEASES: &str = "https://api.github.com/repos/lenstica/lenstica/releases?per_page=30";
/// The asset each release describes its packages and their signatures in (release.yml writes it).
const MANIFEST: &str = "latest.json";
const EVENT: &str = "updates";
/// The first look, a little after starting, and how often after that.
const FIRST_LOOK: StdDuration = StdDuration::from_secs(90);
const EVERY: StdDuration = StdDuration::from_secs(6 * 60 * 60);

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Status {
    /// Not an app installed from a release (a development build, or the
    /// binary from `cargo install`), so there is nothing to replace.
    Unsupported,
    #[default]
    Idle,
    Checking,
    UpToDate,
    /// A newer version is out. `due` is when it will have been out for the
    /// cooldown and installs by itself; `None` when it will not (automatic
    /// updates are off).
    Available {
        version: String,
        due: Option<DateTime<Utc>>,
    },
    /// `progress` from 0 to 1, once the size is known.
    Downloading {
        version: String,
        progress: Option<f64>,
    },
    /// Downloaded and checked: it is installed when Lenstica quits.
    Ready {
        version: String,
    },
    Failed {
        error: String,
    },
    /// This start is the first of a new version: `from` is the one it replaced.
    Updated {
        version: String,
        from: String,
    },
}

struct Downloaded {
    update: Update,
    package: PathBuf,
}

pub struct Updates {
    status: Mutex<Status>,
    ready: Mutex<Option<Downloaded>>,
    /// Whether a downloaded update is kept to install: automatic updates are
    /// on, or one was asked for.
    wanted: AtomicBool,
}

impl Default for Updates {
    fn default() -> Self {
        let status = if installed() {
            Status::Idle
        } else {
            Status::Unsupported
        };
        Self {
            status: Mutex::new(status),
            ready: Mutex::default(),
            wanted: AtomicBool::new(false),
        }
    }
}

impl Updates {
    fn status(&self) -> MutexGuard<'_, Status> {
        self.status.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn ready(&self) -> MutexGuard<'_, Option<Downloaded>> {
        self.ready.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Whether this is an app installed from a release, which a newer one can
/// replace. A debug build is not, nor a bare binary: on a Mac Tauri takes any
/// build for an app bundle, so look for one around it.
fn installed() -> bool {
    // A dev build never replaces itself with a release.
    if cfg!(debug_assertions) || crate::flavor::DEV {
        return false;
    }
    if cfg!(target_os = "macos") {
        return std::env::current_exe().is_ok_and(|exe| {
            exe.parent()
                .is_some_and(|dir| dir.ends_with("Contents/MacOS"))
        });
    }
    tauri::utils::platform::bundle_type().is_some()
}

/// How things stand, for the window's state and the menu.
pub fn status(app: &AppHandle) -> Status {
    app.state::<Updates>().status().clone()
}

fn set(app: &AppHandle, status: Status) {
    let was = std::mem::replace(&mut *app.state::<Updates>().status(), status.clone());
    let _ = app.emit(EVENT, &status);
    // The menu shows an update that is out, downloading or ready: rebuilt when
    // that changes, not for each step of a download's progress.
    if std::mem::discriminant(&was) != std::mem::discriminant(&status) {
        super::menu::refresh(app);
    }
}

/// Where the version being replaced is noted as an update is installed, so
/// the next start can say it worked.
fn updating_from() -> PathBuf {
    crate::paths::state_dir().join("updating-from")
}

/// Note this version as the one an update is replacing.
fn note_updating() {
    let noted = crate::files::write_state(&updating_from(), env!("CARGO_PKG_VERSION"));
    if let Err(e) = noted {
        eprintln!("lenstica: cannot note the version being updated: {e:#}");
    }
}

/// The first start after an update: says so in the window's Updates section
/// and returns true, so the window opens there. Otherwise false.
pub fn after_update(app: &AppHandle) -> bool {
    let version = env!("CARGO_PKG_VERSION");
    let Some(from) = take_replaced(&updating_from(), version) else {
        return false;
    };
    set(
        app,
        Status::Updated {
            version: version.to_string(),
            from,
        },
    );
    true
}

/// The version an update replaced, from the note left as it was installed.
/// The note is read once, so only the first start after an update says so.
fn take_replaced(note: &Path, current: &str) -> Option<String> {
    let noted = std::fs::read_to_string(note).ok()?;
    let _ = std::fs::remove_file(note);
    replaced(&noted, current)
}

/// The version an update replaced, from what was noted before installing it;
/// none when it's this version still (the update failed, or was put back).
fn replaced(noted: &str, current: &str) -> Option<String> {
    let from = noted.trim();
    (!from.is_empty() && from != current).then(|| from.to_string())
}

/// What a look for updates is for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Look {
    /// The regular look, or Check for Updates: fetch the newest release out
    /// for the cooldown if updates are automatic, otherwise only say what is out.
    Regular,
    /// Install Now: fetch the newest release, however new.
    Now,
}

/// Looks soon after starting and every six hours, while automatic updates
/// are on; with them off, Lenstica looks only when asked.
pub fn start(app: &AppHandle) {
    clean_up(app);
    if matches!(status(app), Status::Unsupported) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(FIRST_LOOK);
        loop {
            // Nothing is asked of anyone before the first screen is answered,
            // or while there are no settings to say so.
            let Some(cfg) = settings::get().ok().filter(|cfg| cfg.monitor.started) else {
                std::thread::sleep(FIRST_LOOK);
                continue;
            };
            if looks_by_itself(&cfg) {
                check(&app, Look::Regular);
            }
            // By the wall clock, in short naps: `sleep` stops counting while the
            // Mac sleeps, so six hours of it can take days on a laptop.
            let next = std::time::SystemTime::now() + EVERY;
            while std::time::SystemTime::now() < next {
                std::thread::sleep(std::time::Duration::from_secs(60));
            }
        }
    });
}

/// Not before the first screen is answered, which is where people learn that
/// Lenstica asks anyone anything.
fn looks_by_itself(cfg: &Config) -> bool {
    cfg.monitor.started && cfg.updates.automatic
}

/// Looks for a newer release and, as `look` and the settings say, downloads
/// it. Blocks while it works: call it off the main thread.
pub fn check(app: &AppHandle, look: Look) {
    let cfg = settings::get().unwrap_or_default();
    let download = look == Look::Now || cfg.updates.automatic;
    {
        let updates = app.state::<Updates>();
        let mut status = updates.status();
        // One look at a time; and once an update is ready, it is the one installed.
        // Checking is claimed under the same lock that tested it, so two looks
        // started together (a double click, the timer, the menu) can't both go.
        if matches!(
            *status,
            Status::Unsupported
                | Status::Checking
                | Status::Downloading { .. }
                | Status::Ready { .. }
        ) {
            return;
        }
        *status = Status::Checking;
        drop(status);
        updates.wanted.store(download, Ordering::Relaxed);
    }
    // Tell the window and the menu.
    set(app, Status::Checking);
    let wait = match look {
        Look::Now => Duration::zero(),
        Look::Regular => Duration::days(cfg.min_days.into()),
    };
    let status = look_for(app, &cfg, wait, download).unwrap_or_else(|e| Status::Failed {
        error: format!("{e:#}"),
    });
    set(app, status);
}

fn look_for(app: &AppHandle, cfg: &Config, wait: Duration, download: bool) -> Result<Status> {
    let search = crate::exec::search_path(&cfg.extra_path());
    let body = crate::http::get(
        RELEASES,
        &search,
        &["--header", "Accept: application/vnd.github+json"],
    )
    .context("cannot list Lenstica's releases")?;
    let releases: Vec<Release> =
        serde_json::from_str(&body).context("unexpected answer listing Lenstica's releases")?;
    let current = app.package_info().version.clone();
    let choice = choose(releases, &current, wait, Utc::now());
    Ok(match (choice.due, choice.newest) {
        (Some(due), _) if download => fetch(app, due)?,
        (_, Some(newest)) => Status::Available {
            version: newest.version.to_string(),
            due: download.then(|| newest.published + wait),
        },
        _ => Status::UpToDate,
    })
}

/// Downloads a release's package for this platform and keeps it for when Lenstica quits.
fn fetch(app: &AppHandle, release: Candidate) -> Result<Status> {
    let update = tauri::async_runtime::block_on(async {
        app.updater_builder()
            .endpoints(vec![release.manifest])?
            .build()?
            .check()
            .await
    })?;
    let Some(update) = update else {
        return Ok(Status::UpToDate);
    };
    let version = update.version.clone();
    set(
        app,
        Status::Downloading {
            version: version.clone(),
            progress: None,
        },
    );
    let (mut received, mut shown) = (0u64, 0u64);
    let bytes = tauri::async_runtime::block_on(update.download(
        |chunk, total| {
            received += chunk as u64;
            // A step at each percent, not at every chunk.
            let Some(total) = total.filter(|&t| t > 0) else {
                return;
            };
            let percent = received * 100 / total;
            if percent > shown {
                shown = percent;
                set(
                    app,
                    Status::Downloading {
                        version: version.clone(),
                        progress: Some(percent as f64 / 100.0),
                    },
                );
            }
        },
        || {},
    ))?;
    // Kept on disk, not in memory, until Lenstica quits, which may be days away.
    let package = package_path(app)?;
    if let Some(dir) = package.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(&package, bytes)
        .with_context(|| format!("cannot write {}", package.display()))?;
    let updates = app.state::<Updates>();
    // Automatic updates were turned off while it downloaded.
    if !updates.wanted.load(Ordering::Relaxed) {
        let _ = std::fs::remove_file(&package);
        return Ok(Status::Available { version, due: None });
    }
    *updates.ready() = Some(Downloaded { update, package });
    Ok(Status::Ready { version })
}

fn package_path(app: &AppHandle) -> Result<PathBuf> {
    Ok(app.path().app_cache_dir()?.join("update"))
}

/// Removes a package left behind by a run that ended before installing it.
fn clean_up(app: &AppHandle) {
    if let Ok(package) = package_path(app) {
        let _ = std::fs::remove_file(package);
    }
}

/// Puts the update in place of this app. On Windows its installer takes
/// over and Lenstica exits (starting again after if `relaunch`); elsewhere
/// the new version opens next time.
fn install(downloaded: Downloaded, relaunch: bool) -> Result<()> {
    note_updating();
    let bytes = std::fs::read(&downloaded.package)?;
    let _ = std::fs::remove_file(&downloaded.package);
    downloaded
        .update
        .restart_after_install(relaunch)
        .install(bytes)?;
    Ok(())
}

/// Automatic updates were turned off: forget an update downloaded, or
/// downloading, to install as Lenstica quits; it is offered instead.
pub fn forget(app: &AppHandle) {
    let updates = app.state::<Updates>();
    updates.wanted.store(false, Ordering::Relaxed);
    let Some(downloaded) = updates.ready().take() else {
        return;
    };
    let _ = std::fs::remove_file(downloaded.package);
    set(app, Status::Idle);
}

/// Installs the update that is ready and starts Lenstica again, as the new
/// version. Blocks while it installs: call it off the main thread.
pub fn restart(app: &AppHandle) {
    let Some(downloaded) = app.state::<Updates>().ready().take() else {
        return;
    };
    if let Err(e) = install(downloaded, true) {
        set(
            app,
            Status::Failed {
                error: format!("{e:#}"),
            },
        );
        return;
    }
    app.restart();
}

/// As Lenstica quits, installs an update that is ready, before the process
/// ends. Every way of quitting ends here, on the main thread, where the
/// Mac's password prompt for an app its user cannot replace runs too.
pub fn on_exit(app: &AppHandle) {
    let Some(downloaded) = app.state::<Updates>().ready().take() else {
        return;
    };
    for window in app.webview_windows().values() {
        let _ = window.hide();
    }
    if let Err(e) = install(downloaded, false) {
        eprintln!("lenstica: cannot install the update: {e:#}");
    }
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    published_at: Option<DateTime<Utc>>,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: Url,
}

/// A release this build could update to.
#[derive(Clone, Debug, PartialEq)]
struct Candidate {
    version: Version,
    published: DateTime<Utc>,
    manifest: Url,
}

#[derive(Debug, Default, PartialEq)]
struct Choice {
    /// The newest release newer than this build.
    newest: Option<Candidate>,
    /// The newest of those that has been out for the wait or longer.
    due: Option<Candidate>,
}

/// A release's version from its tag: `v1.2.3`, or an alpha such as
/// `v0.1.0-alpha.2`, which comes before `v0.1.0`; nothing for any other tag.
fn tag_version(tag: &str) -> Option<Version> {
    let version = Version::parse(tag.strip_prefix('v')?).ok()?;
    version.build.is_empty().then_some(version)
}

/// Of `releases`, those newer than `current` that are published and have a
/// manifest: the newest, and the newest that has been out for `wait` at `now`.
fn choose(releases: Vec<Release>, current: &Version, wait: Duration, now: DateTime<Utc>) -> Choice {
    let newer: Vec<Candidate> = releases
        .into_iter()
        .filter(|r| !r.draft && !r.prerelease)
        .filter_map(|r| {
            Some(Candidate {
                version: tag_version(&r.tag_name)?,
                published: r.published_at?,
                manifest: r
                    .assets
                    .into_iter()
                    .find(|a| a.name == MANIFEST)?
                    .browser_download_url,
            })
        })
        .filter(|c| c.version > *current)
        .collect();
    let newest = newer
        .iter()
        .max_by(|a, b| a.version.cmp(&b.version))
        .cloned();
    let due = newer
        .into_iter()
        .filter(|c| c.published + wait <= now)
        .max_by(|a, b| a.version.cmp(&b.version));
    Choice { newest, due }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_update_is_looked_for_before_the_first_screen_is_answered() {
        let mut cfg = Config::default();
        assert!(looks_by_itself(&cfg));
        cfg.monitor.started = false;
        assert!(!looks_by_itself(&cfg));
    }

    #[test]
    fn the_first_start_of_a_new_version_says_what_it_replaced() {
        assert_eq!(
            replaced("0.1.0-alpha.1\n", "0.1.0-alpha.2").as_deref(),
            Some("0.1.0-alpha.1")
        );
        // Still the same version: the update didn't happen.
        assert_eq!(replaced("0.1.0-alpha.2", "0.1.0-alpha.2"), None);
        assert_eq!(replaced("  ", "0.1.0-alpha.2"), None);
    }

    #[test]
    fn only_the_first_start_after_an_update_opens_the_window() {
        let dir = std::env::temp_dir().join(format!("lenstica-updated-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let note = dir.join("updating-from");

        // Updated: said once, then never again.
        std::fs::write(&note, "0.1.0-alpha.3").unwrap();
        assert_eq!(
            take_replaced(&note, "0.1.0-alpha.4").as_deref(),
            Some("0.1.0-alpha.3")
        );
        assert!(!note.exists());
        assert_eq!(take_replaced(&note, "0.1.0-alpha.4"), None);

        // The install failed, or the old version was put back: this version
        // noted itself, so nothing opens, and the note is gone.
        std::fs::write(&note, "0.1.0-alpha.3").unwrap();
        assert_eq!(take_replaced(&note, "0.1.0-alpha.3"), None);
        assert!(!note.exists());

        // Nothing noted: an ordinary start.
        assert_eq!(take_replaced(&note, "0.1.0-alpha.4"), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_window_is_told_of_an_update_as_updated() {
        let told = serde_json::to_value(Status::Updated {
            version: "2".into(),
            from: "1".into(),
        })
        .unwrap();
        assert_eq!(
            told,
            serde_json::json!({ "kind": "updated", "version": "2", "from": "1" })
        );
    }
    use proptest::prelude::*;

    fn now() -> DateTime<Utc> {
        "2026-11-20T12:00:00Z".parse().unwrap()
    }

    fn release(tag: &str, published: DateTime<Utc>) -> Release {
        Release {
            tag_name: tag.into(),
            draft: false,
            prerelease: false,
            published_at: Some(published),
            assets: vec![Asset {
                name: MANIFEST.into(),
                browser_download_url: format!(
                    "https://github.com/lenstica/lenstica/releases/download/{tag}/latest.json"
                )
                .parse()
                .unwrap(),
            }],
        }
    }

    /// The newest version and the one due, "-" for none.
    fn chosen(choice: Choice) -> [String; 2] {
        let version = |c: Option<Candidate>| c.map_or("-".into(), |c| c.version.to_string());
        [version(choice.newest), version(choice.due)]
    }

    #[test]
    fn waits_for_a_release_to_have_been_out_for_the_cooldown() {
        let releases = || {
            vec![
                release("v0.4.0", now() - Duration::days(2)),
                release("v0.3.0", now() - Duration::days(9)),
                release("v0.2.0", now() - Duration::days(20)),
            ]
        };
        let current = Version::new(0, 2, 0);
        let pick = |days| chosen(choose(releases(), &current, Duration::days(days), now()));
        assert_eq!(pick(7), ["0.4.0", "0.3.0"]);
        assert_eq!(pick(14), ["0.4.0", "-"]);
        assert_eq!(pick(0), ["0.4.0", "0.4.0"]);
    }

    #[test]
    fn nothing_when_up_to_date() {
        let releases = vec![
            release("v0.2.0", now() - Duration::days(20)),
            release("v0.1.0", now() - Duration::days(30)),
        ];
        assert_eq!(
            choose(releases, &Version::new(0, 2, 0), Duration::days(7), now()),
            Choice::default()
        );
    }

    #[test]
    fn skips_drafts_prereleases_odd_tags_and_releases_without_a_manifest() {
        let old = now() - Duration::days(30);
        let mut draft = release("v0.6.0", old);
        draft.draft = true;
        let mut prerelease = release("v0.5.0", old);
        prerelease.prerelease = true;
        let mut bare = release("v0.4.0", old);
        bare.assets.clear();
        let mut unpublished = release("v0.3.5", old);
        unpublished.published_at = None;
        let releases = vec![
            draft,
            prerelease,
            bare,
            unpublished,
            release("v0.3.0+nightly", old),
            release("nightly", old),
            release("v0.2.1", old),
        ];
        assert_eq!(
            chosen(choose(
                releases,
                &Version::new(0, 2, 0),
                Duration::days(7),
                now()
            )),
            ["0.2.1", "0.2.1"]
        );
    }

    #[test]
    fn reads_github_s_release_list() {
        let body = r#"[{"tag_name":"v0.2.0","draft":false,"prerelease":false,
            "published_at":"2026-11-01T10:00:00Z","name":"Lenstica 0.2.0",
            "assets":[{"name":"latest.json","size":1234,
            "browser_download_url":"https://github.com/lenstica/lenstica/releases/download/v0.2.0/latest.json"}]},
            {"tag_name":"v0.1.0","draft":true,"prerelease":false,"published_at":null,"assets":[]}]"#;
        let releases: Vec<Release> = serde_json::from_str(body).unwrap();
        let choice = choose(releases, &Version::new(0, 1, 0), Duration::days(7), now());
        let due = choice.due.expect("0.2.0 has been out for 19 days");
        assert_eq!(due.version, Version::new(0, 2, 0));
        assert!(due.manifest.as_str().ends_with("/v0.2.0/latest.json"));
    }

    #[test]
    fn alphas_come_in_order_and_before_their_release() {
        let old = now() - Duration::days(30);
        let releases = || {
            vec![
                release("v0.1.0-alpha.2", old),
                release("v0.1.0-alpha.10", old),
                release("v0.1.0-alpha.9", now()),
            ]
        };
        let alpha = |n: u64| Version::parse(&format!("0.1.0-alpha.{n}")).unwrap();
        let pick =
            |current: Version| chosen(choose(releases(), &current, Duration::days(7), now()));
        assert_eq!(pick(alpha(1)), ["0.1.0-alpha.10", "0.1.0-alpha.10"]);
        assert_eq!(pick(alpha(10)), ["-", "-"]);
        assert_eq!(pick(Version::new(0, 1, 0)), ["-", "-"]);
    }

    #[test]
    fn tags_are_versions() {
        assert_eq!(tag_version("v1.2.3"), Some(Version::new(1, 2, 3)));
        assert_eq!(tag_version("1.2.3"), None);
        assert_eq!(
            tag_version("v0.1.0-alpha.1"),
            Some(Version::parse("0.1.0-alpha.1").unwrap())
        );
        assert_eq!(tag_version("v1.2.3+build.1"), None);
        assert_eq!(tag_version("v1.2"), None);
        assert_eq!(tag_version("release-1.2.3"), None);
        assert_eq!(tag_version("v1.2.3.4"), None);
        assert_eq!(tag_version("v1..3"), None);
        assert_eq!(tag_version("v+1.2.3"), None);
    }

    #[test]
    fn the_status_is_tagged_for_the_window() {
        let status = Status::Available {
            version: "0.2.0".into(),
            due: Some(now()),
        };
        assert_eq!(
            serde_json::to_value(&status).unwrap(),
            serde_json::json!({ "kind": "available", "version": "0.2.0", "due": "2026-11-20T12:00:00Z" })
        );
        assert_eq!(
            serde_json::to_value(Status::UpToDate).unwrap(),
            serde_json::json!({ "kind": "upToDate" })
        );
    }

    /// A version's numbers, and its alpha's if it is one.
    type Parts = (u64, u64, u64, Option<u64>);

    /// A version from its parts, an alpha when `alpha` is set: `0.1.0-alpha.2`.
    fn version((ma, mi, pa, alpha): Parts) -> Version {
        let pre = alpha.map_or(String::new(), |n| format!("-alpha.{n}"));
        Version::parse(&format!("{ma}.{mi}.{pa}{pre}")).unwrap()
    }

    fn arb_version() -> impl Strategy<Value = Parts> {
        (0..3u64, 0..4u64, 0..4u64, proptest::option::of(1..4u64))
    }

    fn arb_release() -> impl Strategy<Value = (Parts, i64, bool, bool, bool)> {
        (
            arb_version(),
            0..40i64,
            any::<bool>(),
            any::<bool>(),
            any::<bool>(),
        )
    }

    proptest! {
        /// Whatever GitHub lists: the release chosen is newer than this build,
        /// published, has been out for the wait, and nothing due is newer; the
        /// one due is never newer than the newest.
        #[test]
        fn the_choice_respects_the_wait(
            list in proptest::collection::vec(arb_release(), 0..12),
            current in arb_version(),
            wait in 0..30i64,
        ) {
            let current = version(current);
            let wait = Duration::days(wait);
            let releases = || list.iter().map(|&(v, age, draft, pre, manifest)| {
                let mut r = release(&format!("v{}", version(v)), now() - Duration::days(age));
                r.draft = draft;
                r.prerelease = pre;
                if !manifest { r.assets.clear(); }
                r
            }).collect::<Vec<_>>();
            let choice = choose(releases(), &current, wait, now());
            let eligible: Vec<_> = list.iter()
                .filter(|&&(_, _, draft, pre, manifest)| !draft && !pre && manifest)
                .map(|&(v, age, ..)| (version(v), age))
                .filter(|(v, _)| *v > current)
                .collect();
            prop_assert_eq!(choice.newest.as_ref().map(|c| c.version.clone()), eligible.iter().map(|(v, _)| v.clone()).max());
            let due = eligible.iter().filter(|(_, age)| Duration::days(*age) >= wait).map(|(v, _)| v.clone()).max();
            prop_assert_eq!(choice.due.as_ref().map(|c| c.version.clone()), due);
            if let (Some(due), Some(newest)) = (&choice.due, &choice.newest) {
                prop_assert!(due.version <= newest.version);
                prop_assert!(due.published + wait <= now());
            }
        }

        #[test]
        fn tag_version_round_trips(major in 0..1000u64, minor in 0..1000u64, patch in 0..1000u64) {
            let v = Version::new(major, minor, patch);
            prop_assert_eq!(tag_version(&format!("v{v}")), Some(v));
        }

        #[test]
        fn tag_version_never_panics(tag in ".*") {
            let _ = tag_version(&tag);
        }
    }
}
