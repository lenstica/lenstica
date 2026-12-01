//! What is on this machine: the accounts it can act as, its repositories,
//! applications, containers, virtual machines and extensions.
//!
//! An inventory, not a check. Lenses judge what is risky; assets say what
//! there is, so the window, the CLI and AI agents can show it, and the window
//! can link each asset to the findings about it. Everything is read locally
//! and nothing is sent anywhere. Credentials are never read for their value:
//! an identity is an account's name and where its key is kept, never the key.

mod applications;
mod containers;
mod engines;
mod extensions;
mod identities;
mod machines;
mod permissions;
mod repositories;
mod vocabulary;

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use anyhow::Result;
use serde::Serialize;

use crate::config::Config;
use crate::exec::{self, Output};
use crate::paths::home;
pub use vocabulary::{FactKey, NoteKey, PermissionKey, TagKey};

/// A kind of asset: one page in the window's sidebar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, clap::ValueEnum)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    Identities,
    Repositories,
    Applications,
    Containers,
    VirtualMachines,
    Extensions,
}

impl Kind {
    pub const ALL: [Kind; 6] = [
        Kind::Identities,
        Kind::Repositories,
        Kind::Applications,
        Kind::Containers,
        Kind::VirtualMachines,
        Kind::Extensions,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Kind::Identities => "identities",
            Kind::Repositories => "repositories",
            Kind::Applications => "applications",
            Kind::Containers => "containers",
            Kind::VirtualMachines => "virtual-machines",
            Kind::Extensions => "extensions",
        }
    }

    /// The English name; the window shows its own translation.
    pub fn title(self) -> &'static str {
        match self {
            Kind::Identities => "Identities",
            Kind::Repositories => "Repositories",
            Kind::Applications => "Applications",
            Kind::Containers => "Containers",
            Kind::VirtualMachines => "Virtual machines",
            Kind::Extensions => "Extensions",
        }
    }

    /// `virtual-machines` -> [`Kind::VirtualMachines`].
    pub fn from_id(id: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.id() == id)
    }

    /// The heading for assets with no source: a repository without a remote,
    /// an app installed by hand.
    pub fn unsourced(self) -> &'static str {
        match self {
            Kind::Repositories => "No remote",
            _ => "Other",
        }
    }

    /// Whether this system has a way to list it yet.
    pub fn supported(self) -> bool {
        match self {
            // Windows keeps installed programs in the registry: not read yet.
            Kind::Applications => cfg!(any(target_os = "macos", target_os = "linux")),
            _ => true,
        }
    }

    fn discover(self, ctx: &Ctx, found: &mut Found) {
        match self {
            Kind::Identities => identities::discover(ctx, found),
            Kind::Repositories => repositories::discover(ctx, found),
            Kind::Applications => applications::discover(ctx, found),
            Kind::Containers => containers::discover(ctx, found),
            Kind::VirtualMachines => machines::discover(ctx, found),
            Kind::Extensions => extensions::discover(ctx, found),
        }
    }
}

/// Running or not, for what can be either.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Running,
    Paused,
    Stopped,
}

impl Status {
    /// From the words container and VM tools use: `running`, `Up 3 hours`, `exited`.
    fn parse(text: &str) -> Option<Status> {
        let t = text.trim().to_ascii_lowercase();
        if t.is_empty() {
            return None;
        }
        Some(
            if t.starts_with("running") || t.starts_with("up") || t.starts_with("restarting") {
                Status::Running
            } else if t.starts_with("paused")
                || t.starts_with("suspended")
                || t.starts_with("saved")
            {
                Status::Paused
            } else {
                Status::Stopped
            },
        )
    }

    pub fn label(self) -> &'static str {
        match self {
            Status::Running => "running",
            Status::Paused => "paused",
            Status::Stopped => "stopped",
        }
    }
}

/// Who set a permission.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum SetBy {
    User,
    /// A management profile from an organisation.
    Organization,
    System,
}

/// One permission an app holds, or was refused.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Permission {
    pub key: PermissionKey,
    pub label: &'static str,
    pub elevated: bool,
    pub allowed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub by: Option<SetBy>,
    /// What it applies to: the app an Automation grant controls, a
    /// Flatpak's folders, a system extension's name.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub detail: String,
    /// Whether System Settings has a pane for it ([`settings_pane`]).
    pub settings: bool,
}

impl Permission {
    pub fn new(key: PermissionKey, allowed: bool) -> Self {
        let info = key.info();
        Self {
            key,
            label: info.label,
            elevated: info.elevated,
            allowed,
            by: None,
            detail: String::new(),
            settings: info.pane.is_some(),
        }
    }

    pub fn detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = detail.into();
        self
    }

    pub fn by(mut self, by: Option<SetBy>) -> Self {
        self.by = by;
        self
    }
}

/// The System Settings pane for a permission (macOS), by its id.
#[cfg_attr(not(feature = "tray"), allow(dead_code))]
pub fn settings_pane(key: &str) -> Option<&'static str> {
    let key = PermissionKey::ALL.iter().find(|k| k.id() == key)?;
    key.info().pane
}

/// One thing a fact says: `Region: eu-west-1`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Fact {
    pub key: FactKey,
    pub label: &'static str,
    pub value: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Tag {
    pub key: TagKey,
    pub label: &'static str,
}

/// One asset.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Asset {
    /// Unique within its kind: a path, `aws:prod`, a container's id.
    pub id: String,
    pub name: String,
    /// What it comes from or runs on (`AWS`, `Docker Desktop`, `Lima`, `Chrome`);
    /// empty when there is nothing to say (an app installed by hand).
    pub source: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<Status>,
    /// Its file or folder, to open or reveal, and to match findings against.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<PathBuf>,
    pub facts: Vec<Fact>,
    pub tags: Vec<Tag>,
    /// What an app may do beyond its own files (Applications only), allowed first.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub permissions: Vec<Permission>,
}

impl Asset {
    pub fn new(id: impl Into<String>, name: impl Into<String>, source: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            source: source.into(),
            status: None,
            path: None,
            facts: Vec::new(),
            tags: Vec::new(),
            permissions: Vec::new(),
        }
    }

    pub fn path(mut self, path: impl Into<PathBuf>) -> Self {
        self.path = Some(path.into());
        self
    }

    pub fn status(mut self, status: Option<Status>) -> Self {
        self.status = status;
        self
    }

    /// A fact; an empty value is left out.
    pub fn fact(mut self, key: FactKey, value: impl Into<String>) -> Self {
        let value = value.into();
        let value = value.trim();
        if !value.is_empty() {
            self.facts.push(Fact {
                key,
                label: key.label(),
                value: value.to_string(),
            });
        }
        self
    }

    /// The value of one of its facts.
    pub fn fact_value(&self, key: FactKey) -> Option<&str> {
        self.facts
            .iter()
            .find(|f| f.key == key)
            .map(|f| f.value.as_str())
    }

    pub fn fact_opt(self, key: FactKey, value: Option<impl Into<String>>) -> Self {
        match value {
            Some(v) => self.fact(key, v),
            None => self,
        }
    }

    pub fn tag_if(mut self, on: bool, key: TagKey) -> Self {
        if on {
            self.tag(key);
        }
        self
    }

    fn tag(&mut self, key: TagKey) {
        if !self.tags.iter().any(|t| t.key == key) {
            self.tags.push(Tag {
                key,
                label: key.label(),
            });
        }
    }

    /// Add a permission (one already there for the same thing is replaced),
    /// tagging the app when an elevated one is allowed.
    pub fn permit(&mut self, p: Permission) {
        self.permissions
            .retain(|q| !(q.key == p.key && q.detail == p.detail));
        if p.allowed && p.elevated {
            self.tag(TagKey::Elevated);
        }
        self.permissions.push(p);
        // Allowed first, elevated first, then as System Settings lists them.
        let order = |p: &Permission| PermissionKey::ALL.iter().position(|k| *k == p.key);
        self.permissions
            .sort_by_key(|p| (!p.allowed, !p.elevated, order(p), p.detail.clone()));
    }
}

/// What one look for a kind of asset found.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Discovery {
    pub kind: Kind,
    pub supported: bool,
    /// Sorted by source (those without one last), then name.
    pub assets: Vec<Asset>,
    /// Tools that are installed but did not answer because they are not
    /// running (Docker without its engine started), so what they hold is missing.
    pub not_running: Vec<String>,
    /// Those of `not_running` Lenstica can start when asked ([`start_engine`]).
    pub startable: Vec<String>,
    /// Sources that could not be read: `limactl: …`.
    pub errors: Vec<String>,
    /// Sources macOS keeps from apps without Full Disk Access (browser
    /// profiles, other apps' data), so what they hold is missing.
    pub blocked: Vec<String>,
    pub notes: Vec<NoteKey>,
    pub seconds: f64,
}

impl Discovery {
    /// The compact form the CLI's `--json` and the MCP server give: facts as
    /// `{key: value}`, tags by key.
    pub fn brief(&self) -> serde_json::Value {
        serde_json::json!({
            "kind": self.kind,
            "supported": self.supported,
            "assets": self.assets.iter().map(|a| serde_json::json!({
                "id": a.id,
                "name": a.name,
                "source": a.source,
                "status": a.status,
                "path": a.path,
                "facts": a.facts.iter().map(|f| (f.key.id().to_string(), serde_json::Value::from(f.value.clone()))).collect::<serde_json::Map<_, _>>(),
                "tags": a.tags.iter().map(|t| t.key).collect::<Vec<_>>(),
                "permissions": a.permissions.iter().map(|p| serde_json::json!({
                    "key": p.key,
                    "allowed": p.allowed,
                    "elevated": p.elevated,
                    "by": p.by,
                    "detail": p.detail,
                })).collect::<Vec<_>>(),
            })).collect::<Vec<_>>(),
            "notRunning": self.not_running,
            "startable": self.startable,
            "errors": self.errors,
            "blocked": self.blocked,
            "notes": self.notes,
        })
    }
}

/// What a kind's discovery collects as it goes.
#[derive(Default)]
struct Found {
    assets: Vec<Asset>,
    not_running: Vec<String>,
    errors: Vec<String>,
    blocked: Vec<String>,
    notes: Vec<NoteKey>,
}

impl Found {
    fn add(&mut self, asset: Asset) {
        self.assets.push(asset);
    }

    fn error(&mut self, source: &str, e: impl std::fmt::Display) {
        self.errors.push(format!("{source}: {e}"));
    }

    /// Whether a folder can be listed. One the system refuses (macOS keeps
    /// browser profiles from apps without Full Disk Access, without asking)
    /// is noted as blocked; one that is missing is simply not there.
    fn readable(&mut self, dir: &Path, source: &str) -> bool {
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
fn full_disk_access() -> bool {
    !cfg!(target_os = "macos")
        || std::fs::File::open("/Library/Application Support/com.apple.TCC/TCC.db").is_ok()
}

/// How a discovery runs tools: the search path a login agent needs, and a
/// short time limit, since a tool that hangs must not hold up the window.
struct Ctx<'a> {
    cfg: &'a Config,
    search: OsString,
}

const TOOL_TIMEOUT: Duration = Duration::from_secs(10);

impl<'a> Ctx<'a> {
    fn new(cfg: &'a Config) -> Self {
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

    fn find(&self, binary: &str) -> Option<PathBuf> {
        exec::find(binary, &self.search)
    }

    fn run(&self, program: &Path, args: &[&str]) -> Result<Output> {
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
    let started = std::time::Instant::now();
    let mut found = Found::default();
    if kind.supported() {
        kind.discover(ctx, &mut found);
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
    let mut ids = std::collections::HashSet::new();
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

// ---- helpers shared by the kinds ------------------------------------------------

/// `2026-10-01`, the day a file or folder last changed. Archives often keep
/// a placeholder time (1980, 1970): that says nothing, so it is left out.
fn modified_day(path: &Path) -> Option<String> {
    let time = std::fs::metadata(path).and_then(|m| m.modified()).ok()?;
    let since_2001 = time.duration_since(SystemTime::UNIX_EPOCH).ok()?.as_secs() > 978_307_200;
    since_2001.then(|| day(time))
}

fn day(time: SystemTime) -> String {
    chrono::DateTime::<chrono::Utc>::from(time)
        .format("%Y-%m-%d")
        .to_string()
}

/// `2026-10-01` from milliseconds or seconds since 1970.
fn day_from_epoch(n: i64) -> Option<String> {
    let secs = if n > 100_000_000_000 { n / 1000 } else { n };
    chrono::DateTime::<chrono::Utc>::from_timestamp(secs, 0)
        .map(|t| t.format("%Y-%m-%d").to_string())
}

/// `4 GB`, `512 MB`.
fn bytes(n: u64) -> String {
    const GB: u64 = 1 << 30;
    const MB: u64 = 1 << 20;
    if n >= GB {
        let g = n as f64 / GB as f64;
        if (g - g.round()).abs() < 0.05 {
            format!("{} GB", g.round() as u64)
        } else {
            format!("{g:.1} GB")
        }
    } else {
        format!("{} MB", n / MB)
    }
}

/// The folders directly inside `dir`, sorted; hidden ones left out.
fn subdirs(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<PathBuf> = entries
        .flatten()
        .filter(|e| !e.file_name().to_string_lossy().starts_with('.'))
        .filter(|e| e.path().is_dir())
        .map(|e| e.path())
        .collect();
    out.sort();
    out
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// The sections of an INI file (`~/.aws/config`, `.pypirc`, gcloud
/// configurations), in order, each with its `key = value` pairs. Keys outside
/// any section go in a section named "".
fn ini_sections(src: &str) -> Vec<(String, Vec<(String, String)>)> {
    let mut out: Vec<(String, Vec<(String, String)>)> = vec![(String::new(), Vec::new())];
    for raw in src.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            out.push((name.trim().to_string(), Vec::new()));
            continue;
        }
        if let Some((k, v)) = line.split_once(['=', ':']) {
            let v = v.trim().trim_matches(|c| c == '"' || c == '\'');
            out.last_mut()
                .expect("starts with one section")
                .1
                .push((k.trim().to_string(), v.to_string()));
        }
    }
    out.retain(|(name, pairs)| !name.is_empty() || !pairs.is_empty());
    out
}

fn ini_value<'a>(pairs: &'a [(String, String)], key: &str) -> Option<&'a str> {
    pairs
        .iter()
        .rev()
        .find(|(k, _)| k.eq_ignore_ascii_case(key))
        .map(|(_, v)| v.as_str())
        .filter(|v| !v.is_empty())
}

/// A URL without a user name or password in it: `https://tok@host/x` -> `https://host/x`.
fn without_credentials(url: &str) -> String {
    let Some((scheme, rest)) = url.split_once("://") else {
        return url.to_string();
    };
    let end = rest.find('/').unwrap_or(rest.len());
    match rest[..end].rfind('@') {
        Some(at) => format!("{scheme}://{}", &rest[at + 1..]),
        None => url.to_string(),
    }
}

/// Run a tool that lists something; `None` (with the reason noted) when it
/// failed. A failure that says the tool's engine is not running is noted as
/// such, not as an error.
fn list_with(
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

/// Each line of output that is a JSON object (`docker ps --format '{{json .}}'`,
/// `limactl list --format json`), or the items of one JSON array.
fn json_items(text: &str) -> Vec<serde_json::Value> {
    let trimmed = text.trim();
    if trimmed.starts_with('[') {
        return serde_json::from_str::<Vec<serde_json::Value>>(trimmed).unwrap_or_default();
    }
    trimmed
        .lines()
        .filter_map(|l| serde_json::from_str::<serde_json::Value>(l.trim()).ok())
        .filter(serde_json::Value::is_object)
        .collect()
}

/// A JSON value as text: strings as they are, numbers written out.
fn text(v: &serde_json::Value) -> Option<String> {
    match v {
        serde_json::Value::String(s) if !s.is_empty() => Some(s.clone()),
        serde_json::Value::Number(n) => Some(n.to_string()),
        serde_json::Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

/// The first of several keys a tool may use for the same thing (`Name`, `name`).
fn field(v: &serde_json::Value, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|k| v.get(*k).and_then(text))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn statuses_from_tool_words() {
        assert_eq!(Status::parse("Up 5 weeks"), Some(Status::Running));
        assert_eq!(Status::parse("Running"), Some(Status::Running));
        assert_eq!(Status::parse("exited"), Some(Status::Stopped));
        assert_eq!(
            Status::parse("Exited (0) 2 days ago"),
            Some(Status::Stopped)
        );
        assert_eq!(Status::parse("paused"), Some(Status::Paused));
        assert_eq!(Status::parse(""), None);
    }

    #[test]
    fn credentials_never_stay_in_a_url() {
        assert_eq!(
            without_credentials("https://x-access-token:ghp_abc@github.com/o/r.git"),
            "https://github.com/o/r.git"
        );
        assert_eq!(
            without_credentials("git@github.com:o/r.git"),
            "git@github.com:o/r.git"
        );
        assert_eq!(
            without_credentials("https://github.com/o/r@v1"),
            "https://github.com/o/r@v1"
        );
    }

    #[test]
    fn ini_sections_in_order() {
        let s = ini_sections(
            "top = 1\n[default]\nregion = eu-west-1\n# c\n[profile prod]\nsso_account_id = \"123\"\n",
        );
        assert_eq!(s[0].0, "");
        assert_eq!(s[1].0, "default");
        assert_eq!(ini_value(&s[2].1, "sso_account_id"), Some("123"));
    }

    #[test]
    fn sizes_and_days() {
        assert_eq!(bytes(4 * (1 << 30)), "4 GB");
        assert_eq!(bytes(3 * (1 << 29)), "1.5 GB");
        assert_eq!(bytes(512 * (1 << 20)), "512 MB");
        assert_eq!(day_from_epoch(1_792_610_529).as_deref(), Some("2026-10-21"));
        assert_eq!(
            day_from_epoch(1_792_610_529_000).as_deref(),
            Some("2026-10-21")
        );
    }

    #[test]
    fn json_lines_or_array() {
        assert_eq!(json_items("{\"a\":1}\n{\"a\":2}\nnot json\n").len(), 2);
        assert_eq!(json_items("[{\"a\":1},{\"a\":2}]").len(), 2);
        assert!(json_items("").is_empty());
    }

    /// The window names every kind, fact, tag and status in English, so a
    /// translation has something to translate.
    #[test]
    fn the_window_names_every_kind_fact_and_tag() {
        let en: serde_json::Value =
            serde_json::from_str(include_str!("../../i18n/en.json")).unwrap();
        let has = |path: &str| {
            en.pointer(path)
                .and_then(serde_json::Value::as_str)
                .is_some()
        };
        for k in Kind::ALL {
            assert!(
                has(&format!("/assets/kinds/{}/title", k.id())),
                "{}",
                k.id()
            );
            assert!(
                has(&format!("/assets/kinds/{}/description", k.id())),
                "{}",
                k.id()
            );
            assert_eq!(Kind::from_id(k.id()), Some(k));
        }
        for key in FactKey::ALL {
            assert_eq!(
                en.pointer(&format!("/assets/facts/{}", key.id()))
                    .and_then(|v| v.as_str()),
                Some(key.label())
            );
        }
        for key in TagKey::ALL {
            assert_eq!(
                en.pointer(&format!("/assets/tags/{}", key.id()))
                    .and_then(|v| v.as_str()),
                Some(key.label())
            );
        }
        for s in [Status::Running, Status::Paused, Status::Stopped] {
            assert!(has(&format!("/assets/status/{}", s.label())));
        }
        assert!(has("/assets/kinds/repositories/noSource") && has("/assets/noSource"));
        for key in NoteKey::ALL {
            assert_eq!(
                en.pointer(&format!("/assets/notes/{}", key.id()))
                    .and_then(|v| v.as_str()),
                Some(key.text())
            );
        }
        for key in PermissionKey::ALL {
            let id = key.id();
            assert_eq!(
                en.pointer(&format!("/assets/permissions/{id}/title"))
                    .and_then(|v| v.as_str()),
                Some(key.info().label)
            );
            assert!(has(&format!("/assets/permissions/{id}/about")), "{id}");
        }
    }

    #[test]
    fn a_fact_needs_a_value_and_a_tag_comes_once() {
        let a = Asset::new("x", "x", "")
            .fact(FactKey::Region, " ")
            .fact(FactKey::Region, "eu")
            .tag_if(true, TagKey::Current)
            .tag_if(true, TagKey::Current);
        assert_eq!(a.facts.len(), 1);
        assert_eq!(a.tags.len(), 1);
    }

    /// The window reads this JSON (ui/src/lib/types.ts); keys are its ids.
    #[test]
    fn assets_reach_the_window_as_before() {
        let mut a = Asset::new("aws:prod", "prod", "AWS")
            .fact(FactKey::Region, "eu-west-1")
            .fact(FactKey::KeptIn, "this file")
            .tag_if(true, TagKey::Current)
            .tag_if(true, TagKey::CredentialsInFile);
        a.permit(Permission::new(PermissionKey::Camera, true).by(Some(SetBy::User)));
        a.permit(Permission::new(PermissionKey::FullDiskAccess, true).detail("x"));
        a.permit(Permission::new(PermissionKey::X11, false));
        let d = Discovery {
            kind: Kind::Applications,
            supported: true,
            assets: vec![a],
            not_running: vec![],
            startable: vec![],
            errors: vec![],
            blocked: vec![],
            notes: vec![NoteKey::UserPermissionsHidden],
            seconds: 0.0,
        };
        assert_eq!(
            serde_json::to_string(&d).unwrap(),
            r#"{"kind":"applications","supported":true,"assets":[{"id":"aws:prod","name":"prod","source":"AWS","facts":[{"key":"region","label":"Region","value":"eu-west-1"},{"key":"keptIn","label":"Key kept in","value":"this file"}],"tags":[{"key":"current","label":"In use"},{"key":"credentialsInFile","label":"Credentials in a file"},{"key":"elevated","label":"Elevated permissions"}],"permissions":[{"key":"fullDiskAccess","label":"Full Disk Access","elevated":true,"allowed":true,"detail":"x","settings":true},{"key":"camera","label":"Camera","elevated":false,"allowed":true,"by":"user","settings":true},{"key":"x11","label":"X11 display","elevated":true,"allowed":false,"settings":false}]}],"notRunning":[],"startable":[],"errors":[],"blocked":[],"notes":["userPermissionsHidden"],"seconds":0.0}"#
        );
        assert_eq!(
            d.brief().to_string(),
            r#"{"assets":[{"facts":{"keptIn":"this file","region":"eu-west-1"},"id":"aws:prod","name":"prod","path":null,"permissions":[{"allowed":true,"by":null,"detail":"x","elevated":true,"key":"fullDiskAccess"},{"allowed":true,"by":"user","detail":"","elevated":false,"key":"camera"},{"allowed":false,"by":null,"detail":"","elevated":true,"key":"x11"}],"source":"AWS","status":null,"tags":["current","credentialsInFile","elevated"]}],"blocked":[],"errors":[],"kind":"applications","notRunning":[],"notes":["userPermissionsHidden"],"startable":[],"supported":true}"#
        );
        assert_eq!(
            settings_pane("downloadsFolder"),
            Some("Privacy_FilesAndFolders")
        );
        assert_eq!(settings_pane("unsandboxed"), None);
    }
}
