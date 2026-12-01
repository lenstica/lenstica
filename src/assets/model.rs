//! What an asset is, as the window, the CLI and AI agents receive it.

use std::path::PathBuf;

use serde::Serialize;

use super::vocabulary::{FactKey, NoteKey, PermissionKey, TagKey};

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
    pub(super) fn parse(text: &str) -> Option<Status> {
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
