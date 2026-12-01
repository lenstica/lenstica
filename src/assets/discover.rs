//! Looking for each kind of asset: the tools a look runs, and what it
//! collects as it goes.

use std::collections::HashSet;
use std::ffi::OsString;
use std::fmt::Display;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::Result;

use super::model::{Asset, Discovery, Kind};
use super::vocabulary::NoteKey;
use super::{applications, containers, engines, extensions, identities, machines, repositories};
use crate::config::Config;
use crate::exec::{self, Output};
use crate::paths::home;

/// What a kind's discovery collects as it goes.
#[derive(Default)]
pub(super) struct Found {
    pub assets: Vec<Asset>,
    pub not_running: Vec<String>,
    pub errors: Vec<String>,
    pub blocked: Vec<String>,
    pub notes: Vec<NoteKey>,
}

impl Found {
    pub fn error(&mut self, source: &str, e: impl Display) {
        self.errors.push(format!("{source}: {e}"));
    }

    /// Whether a folder can be listed. One the system refuses (macOS keeps
    /// browser profiles from apps without Full Disk Access, without asking)
    /// is noted as blocked; one that is missing is simply not there.
    pub fn readable(&mut self, dir: &Path, source: &str) -> bool {
        match std::fs::read_dir(dir) {
            Ok(_) => true,
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
                if !self.blocked.iter().any(|b| b == source) {
                    self.blocked.push(source.to_string());
                }
                false
            }
            Err(_) => false,
        }
    }
}

/// Whether this app may read what macOS protects. Checked on the system's
/// TCC database, which every macOS keeps in the same place and which only
/// Full Disk Access opens (quietly failing without it); other apps'
/// sandboxes are only read with it, since reading them otherwise makes macOS
/// ask the user.
pub(super) fn full_disk_access() -> bool {
    !cfg!(target_os = "macos")
        || std::fs::File::open("/Library/Application Support/com.apple.TCC/TCC.db").is_ok()
}

/// How a discovery runs tools: the search path a login agent needs, and a
/// short time limit, since a tool that hangs must not hold up the window.
pub(super) struct Ctx<'a> {
    pub cfg: &'a Config,
    pub search: OsString,
}

const TOOL_TIMEOUT: Duration = Duration::from_secs(10);

impl<'a> Ctx<'a> {
    pub fn new(cfg: &'a Config) -> Self {
        let mut extra = cfg.extra_path();
        // Where container and VM apps keep their command-line tools.
        let h = home();
        extra.extend([
            h.join(".docker/bin"),
            h.join(".orbstack/bin"),
            h.join(".rd/bin"),
            PathBuf::from("/Applications/Docker.app/Contents/Resources/bin"),
            PathBuf::from("/opt/podman/bin"),
            PathBuf::from("/Applications/VirtualBox.app/Contents/MacOS"),
            PathBuf::from("/Applications/VMware Fusion.app/Contents/Library"),
            PathBuf::from("/Applications/Parallels Desktop.app/Contents/MacOS"),
        ]);
        Self {
            cfg,
            search: exec::search_path(&extra),
        }
    }

    pub fn find(&self, binary: &str) -> Option<PathBuf> {
        exec::find(binary, &self.search)
    }

    pub fn run(&self, program: &Path, args: &[&str]) -> Result<Output> {
        exec::run_timeout(program, args, &self.search, TOOL_TIMEOUT)
    }
}

/// Start a container engine a look found not running (one of a
/// [`Discovery`]'s `startable`), and wait until it answers.
#[cfg_attr(not(feature = "tray"), allow(dead_code))]
pub fn start_engine(cfg: &Config, engine: &str) -> Result<()> {
    engines::start(cfg, engine)
}

/// Look for each kind, all at once.
pub fn discover(cfg: &Config, kinds: &[Kind]) -> Vec<Discovery> {
    let ctx = Ctx::new(cfg);
    std::thread::scope(|s| {
        let handles: Vec<_> = kinds
            .iter()
            .map(|&kind| {
                let ctx = &ctx;
                (kind, s.spawn(move || discover_one(ctx, kind)))
            })
            .collect();
        handles
            .into_iter()
            .map(|(kind, h)| {
                h.join().unwrap_or_else(|_| Discovery {
                    kind,
                    supported: kind.supported(),
                    assets: Vec::new(),
                    not_running: Vec::new(),
                    startable: Vec::new(),
                    errors: vec!["the search stopped unexpectedly".to_string()],
                    blocked: Vec::new(),
                    notes: Vec::new(),
                    seconds: 0.0,
                })
            })
            .collect()
    })
}

fn discover_one(ctx: &Ctx, kind: Kind) -> Discovery {
    let started = Instant::now();
    let mut found = Found::default();
    if kind.supported() {
        look(kind, ctx, &mut found);
    }
    let Found {
        mut assets,
        not_running,
        errors,
        blocked,
        notes,
    } = found;
    // Those without a source ("Other", "No remote") last.
    assets.sort_by(|a, b| {
        (a.source.is_empty(), a.source.to_lowercase())
            .cmp(&(b.source.is_empty(), b.source.to_lowercase()))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            .then_with(|| a.id.cmp(&b.id))
    });
    // One per id, wherever the sort put its copies (dedup_by only drops
    // neighbours): the window keys its rows by id.
    let mut ids = HashSet::new();
    assets.retain(|a| ids.insert(a.id.clone()));
    let startable = not_running
        .iter()
        .filter(|engine| engines::can_start(ctx, engine))
        .cloned()
        .collect();
    Discovery {
        kind,
        supported: kind.supported(),
        assets,
        not_running,
        startable,
        errors,
        blocked,
        notes,
        seconds: started.elapsed().as_secs_f64(),
    }
}

/// Look for one kind of asset.
fn look(kind: Kind, ctx: &Ctx, found: &mut Found) {
    match kind {
        Kind::Identities => identities::discover(ctx, found),
        Kind::Repositories => repositories::discover(ctx, found),
        Kind::Applications => applications::discover(ctx, found),
        Kind::Containers => containers::discover(ctx, found),
        Kind::VirtualMachines => machines::discover(ctx, found),
        Kind::Extensions => extensions::discover(ctx, found),
    }
}

/// Run a tool that lists something; `None` (with the reason noted) when it
/// failed. A failure that says the tool's engine is not running is noted as
/// such, not as an error.
pub(super) fn list_with(
    ctx: &Ctx,
    found: &mut Found,
    source: &str,
    program: &Path,
    args: &[&str],
) -> Option<String> {
    match ctx.run(program, args) {
        Ok(out) if out.success => Some(out.stdout),
        Ok(out) => {
            if not_running(&out.stderr) || not_running(&out.stdout) {
                found.not_running.push(source.to_string());
            } else {
                found.error(source, out.error_text());
            }
            None
        }
        Err(e) => {
            found.error(source, format!("{e:#}"));
            None
        }
    }
}

fn not_running(text: &str) -> bool {
    let t = text.to_ascii_lowercase();
    [
        "cannot connect",
        "is the docker daemon running",
        "connection refused",
        "no such file or directory",
        "not running",
        "failed to connect",
        "unable to connect",
    ]
    .iter()
    .any(|s| t.contains(s))
}
