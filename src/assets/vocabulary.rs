//! The words assets are described in: facts, tags, permissions and notes.
//! Each is a closed set of keys the window knows by id (in its types and
//! translations), with an English name to start a translation from.

use serde::{Serialize, Serializer};

/// An enum of keys, with `ALL`, each key's `id()` (what JSON and the
/// window's translations call it, and how it serializes) and what goes with it.
macro_rules! keys {
    (
        $(#[$meta:meta])*
        pub enum $name:ident, $what:ident -> $info:ty {
            $($(#[$vmeta:meta])* $variant:ident = $id:literal => $value:expr,)*
        }
    ) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum $name {
            $($(#[$vmeta])* $variant,)*
        }

        impl $name {
            /// Every key, in the table's order.
            #[cfg_attr(not(test), allow(dead_code))] // some only tests list
            pub const ALL: &[$name] = &[$($name::$variant,)*];

            /// What the window and its translations call it.
            pub fn id(self) -> &'static str {
                match self {
                    $($name::$variant => $id,)*
                }
            }

            pub fn $what(self) -> $info {
                match self {
                    $($name::$variant => $value,)*
                }
            }
        }

        impl Serialize for $name {
            fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
                s.serialize_str(self.id())
            }
        }
    };
}

keys! {
    /// Every fact an asset can state, with its English name; the window
    /// translates them under `assets.facts`.
    pub enum FactKey, label -> &'static str {
        Account = "account" => "Account",
        User = "user" => "User",
        Email = "email" => "Email",
        SetIn = "setIn" => "Set in",
        Host = "host" => "Host",
        SignIn = "signIn" => "Sign-in",
        Region = "region" => "Region",
        Role = "role" => "Role",
        Project = "project" => "Project",
        Cluster = "cluster" => "Cluster",
        Namespace = "namespace" => "Namespace",
        KeyType = "keyType" => "Key type",
        Comment = "comment" => "Comment",
        Signing = "signing" => "Commit signing",
        Organization = "organization" => "Organization",
        Subscriptions = "subscriptions" => "Subscriptions",
        KeptIn = "keptIn" => "Key kept in",
        Remote = "remote" => "Remote",
        Branch = "branch" => "Branch",
        Worktrees = "worktrees" => "Worktrees",
        Version = "version" => "Version",
        BundleId = "bundleId" => "Bundle ID",
        Image = "image" => "Image",
        State = "state" => "State",
        Ports = "ports" => "Ports",
        Created = "created" => "Created",
        Id = "id" => "ID",
        Arch = "arch" => "Architecture",
        Cpus = "cpus" => "CPUs",
        Memory = "memory" => "Memory",
        Disk = "disk" => "Disk",
        Type = "type" => "Type",
        System = "system" => "System",
        Address = "address" => "Address",
        Folder = "folder" => "Folder",
        Publisher = "publisher" => "Publisher",
        Profile = "profile" => "Profile",
        Updated = "updated" => "Updated",
        Installed = "installed" => "Installed",
    }
}

keys! {
    /// Every tag an asset can carry, with its English name (`assets.tags`).
    pub enum TagKey, label -> &'static str {
        Current = "current" => "In use",
        CredentialsInFile = "credentialsInFile" => "Credentials in a file",
        AllSites = "allSites" => "All sites",
        Disabled = "disabled" => "Turned off",
        Excluded = "excluded" => "Left out of checks",
        Elevated = "elevated" => "Elevated permissions",
        NotFound = "notFound" => "Not found",
    }
}

/// What a permission is beyond its name.
#[derive(Clone, Copy, Debug)]
pub struct PermissionInfo {
    /// As System Settings or Flatpak names it.
    pub label: &'static str,
    /// Whether it reaches beyond the app itself: other apps, every file,
    /// the screen, the keyboard, the system.
    pub elevated: bool,
    /// On macOS, the System Settings pane that changes it.
    pub pane: Option<&'static str>,
}

const fn permission(
    label: &'static str,
    elevated: bool,
    pane: Option<&'static str>,
) -> PermissionInfo {
    PermissionInfo {
        label,
        elevated,
        pane,
    }
}

keys! {
    /// Every permission an app can hold. The window translates them under
    /// `assets.permissions`, with a line on what each allows.
    pub enum PermissionKey, info -> PermissionInfo {
        // macOS: Privacy & Security.
        FullDiskAccess = "fullDiskAccess" => permission("Full Disk Access", true, Some("Privacy_AllFiles")),
        Accessibility = "accessibility" => permission("Accessibility", true, Some("Privacy_Accessibility")),
        ScreenRecording = "screenRecording" => permission("Screen & System Audio Recording", true, Some("Privacy_ScreenCapture")),
        InputMonitoring = "inputMonitoring" => permission("Input Monitoring", true, Some("Privacy_ListenEvent")),
        Automation = "automation" => permission("Automation", true, Some("Privacy_Automation")),
        DeveloperTools = "developerTools" => permission("Developer Tools", true, Some("Privacy_DevTools")),
        AppManagement = "appManagement" => permission("App Management", true, Some("Privacy_AppBundles")),
        AppData = "appData" => permission("Other apps' data", true, Some("Privacy_AppData")),
        RemoteDesktop = "remoteDesktop" => permission("Remote Desktop", true, Some("Privacy_RemoteDesktop")),
        Camera = "camera" => permission("Camera", false, Some("Privacy_Camera")),
        Microphone = "microphone" => permission("Microphone", false, Some("Privacy_Microphone")),
        Contacts = "contacts" => permission("Contacts", false, Some("Privacy_Contacts")),
        Calendars = "calendars" => permission("Calendars", false, Some("Privacy_Calendars")),
        Reminders = "reminders" => permission("Reminders", false, Some("Privacy_Reminders")),
        Photos = "photos" => permission("Photos", false, Some("Privacy_Photos")),
        DesktopFolder = "desktopFolder" => permission("Desktop folder", false, Some("Privacy_FilesAndFolders")),
        DocumentsFolder = "documentsFolder" => permission("Documents folder", false, Some("Privacy_FilesAndFolders")),
        DownloadsFolder = "downloadsFolder" => permission("Downloads folder", false, Some("Privacy_FilesAndFolders")),
        NetworkVolumes = "networkVolumes" => permission("Network volumes", false, Some("Privacy_FilesAndFolders")),
        RemovableVolumes = "removableVolumes" => permission("Removable volumes", false, Some("Privacy_FilesAndFolders")),
        MediaLibrary = "mediaLibrary" => permission("Media & Apple Music", false, Some("Privacy_Media")),
        SpeechRecognition = "speechRecognition" => permission("Speech Recognition", false, Some("Privacy_SpeechRecognition")),
        Bluetooth = "bluetooth" => permission("Bluetooth", false, Some("Privacy_Bluetooth")),
        Motion = "motion" => permission("Motion & Fitness", false, Some("Privacy_Motion")),
        Focus = "focus" => permission("Focus", false, Some("Privacy_Focus")),
        Home = "home" => permission("Home", false, Some("Privacy_HomeKit")),
        Passkeys = "passkeys" => permission("Passkeys Access for Web Browsers", false, Some("Privacy_PasskeyAccess")),
        // macOS: Login Items & Extensions.
        NetworkExtension = "networkExtension" => permission("Network extension", true, Some("LoginItems")),
        EndpointSecurity = "endpointSecurity" => permission("Endpoint security extension", true, Some("LoginItems")),
        DriverExtension = "driverExtension" => permission("Driver extension", true, Some("LoginItems")),
        CameraExtension = "cameraExtension" => permission("Camera extension", false, Some("LoginItems")),
        // Linux: what a Flatpak's sandbox lets through, and AppImages, which have none.
        Unsandboxed = "unsandboxed" => permission("Not sandboxed", true, None),
        AllFiles = "allFiles" => permission("All files", true, None),
        HomeFolder = "homeFolder" => permission("Home folder", true, None),
        SystemFolders = "systemFolders" => permission("System folders", true, None),
        Folders = "folders" => permission("Folders", false, None),
        SandboxEscape = "sandboxEscape" => permission("Run commands outside the sandbox", true, None),
        SessionBus = "sessionBus" => permission("Every app on the session bus", true, None),
        SystemBus = "systemBus" => permission("The system bus", true, None),
        Keyring = "keyring" => permission("Passwords in the keyring", true, None),
        SshAgent = "sshAgent" => permission("Your SSH keys", true, None),
        GpgAgent = "gpgAgent" => permission("Your GPG keys", true, None),
        X11 = "x11" => permission("X11 display", true, None),
        AllDevices = "allDevices" => permission("All devices", true, None),
        InputDevices = "inputDevices" => permission("Input devices", true, None),
        Debugging = "debugging" => permission("Debugging other processes", true, None),
        Network = "network" => permission("Network", false, None),
        Audio = "audio" => permission("Sound and microphone", false, None),
        Usb = "usb" => permission("USB devices", false, None),
        SmartCards = "smartCards" => permission("Smart cards", false, None),
        Printing = "printing" => permission("Printing", false, None),
    }
}

keys! {
    /// Things worth knowing about what a look could not include, with their
    /// English text (the window translates them under `assets.notes`).
    pub enum NoteKey, text -> &'static str {
        UserPermissionsHidden = "userPermissionsHidden" => "macOS keeps the permissions you give apps yourself (camera, microphone, contacts, photos, folders, Automation and the like) where no other app can read them, even with Full Disk Access. System Settings → Privacy & Security shows them.",
    }
}
