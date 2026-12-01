//! macOS: the menu bar app as a login item (`SMAppService.mainApp`), and a
//! launchd agent for `watch` or a binary outside Lenstica.app.

use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};

use super::{Kind, executable, run_checked};
use crate::{files, paths};

const LABEL: &str = crate::flavor::AGENT;

fn plist_path() -> PathBuf {
    paths::home()
        .join("Library")
        .join("LaunchAgents")
        .join(format!("{LABEL}.plist"))
}

/// The launchd domain of the logged-in user's session: `gui/<uid>`.
pub(crate) fn gui_domain() -> String {
    // SAFETY: getuid has no preconditions and cannot fail.
    format!("gui/{}", unsafe { libc::getuid() })
}

fn xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// The menu bar app as a login item, through ServiceManagement.
#[cfg(feature = "tray")]
mod login_item {
    use std::ffi::CStr;

    use anyhow::{Result, anyhow};
    use objc2::msg_send;
    use objc2::rc::Retained;
    use objc2::runtime::{AnyClass, AnyObject, NSObject};

    #[link(name = "ServiceManagement", kind = "framework")]
    unsafe extern "C" {}

    /// `SMAppServiceStatus`.
    pub const ENABLED: isize = 1;
    pub const REQUIRES_APPROVAL: isize = 2;

    fn class() -> Option<&'static AnyClass> {
        AnyClass::get(c"SMAppService")
    }

    /// The service for the app this process runs from (`+mainAppService`).
    fn main_app() -> Result<Retained<AnyObject>> {
        let class = class().ok_or_else(|| anyhow!("login items need macOS 13 or later"))?;
        // SAFETY: a class method with no arguments returning an object.
        let service: Option<Retained<AnyObject>> = unsafe { msg_send![class, mainAppService] };
        service.ok_or_else(|| anyhow!("macOS gave no login item service for this app"))
    }

    fn describe(error: &NSObject) -> String {
        // SAFETY: NSError's description, as UTF-8 owned by the string object.
        unsafe {
            let text: Option<Retained<AnyObject>> = msg_send![error, localizedDescription];
            text.map(|t| {
                let utf8: *const std::ffi::c_char = msg_send![&*t, UTF8String];
                if utf8.is_null() {
                    String::new()
                } else {
                    CStr::from_ptr(utf8).to_string_lossy().into_owned()
                }
            })
            .unwrap_or_default()
        }
    }

    pub fn status() -> Option<isize> {
        let service = main_app().ok()?;
        // SAFETY: `status` is a property returning NSInteger.
        Some(unsafe { msg_send![&*service, status] })
    }

    pub fn register() -> Result<()> {
        let service = main_app()?;
        // SAFETY: `registerAndReturnError:` returns BOOL and fills an NSError.
        let done: Result<(), Retained<NSObject>> =
            unsafe { msg_send![&*service, registerAndReturnError: _] };
        done.map_err(|e| anyhow!("macOS refused the login item: {}", describe(&e)))
    }

    pub fn unregister() -> Result<()> {
        let service = main_app()?;
        // SAFETY: `unregisterAndReturnError:` returns BOOL and fills an NSError.
        let done: Result<(), Retained<NSObject>> =
            unsafe { msg_send![&*service, unregisterAndReturnError: _] };
        done.map_err(|e| anyhow!("macOS could not remove the login item: {}", describe(&e)))
    }

    /// System Settings → General → Login Items, where the user approves it.
    pub fn open_settings() {
        if let Some(class) = class() {
            // SAFETY: a class method with no arguments and no result.
            let _: () = unsafe { msg_send![class, openSystemSettingsLoginItems] };
        }
    }
}

/// The app bundle this process runs from: `…/Lenstica.app` for
/// `…/Lenstica.app/Contents/MacOS/lenstica`.
fn bundle_of(exe: &Path) -> Option<PathBuf> {
    let macos = exe.parent()?;
    let contents = macos.parent()?;
    let app = contents.parent()?;
    (macos.file_name()? == "MacOS"
        && contents.file_name()? == "Contents"
        && app.extension()? == "app")
        .then(|| app.to_path_buf())
}

/// Lenstica.app in /Applications or ~/Applications, for a binary run from
/// elsewhere (`~/.cargo/bin`) to hand the login item to.
fn installed_app() -> Option<PathBuf> {
    let app = format!("{}.app", crate::flavor::NAME);
    [
        PathBuf::from("/Applications").join(&app),
        paths::home().join("Applications").join(&app),
    ]
    .into_iter()
    .find(|app| app.join("Contents/MacOS/lenstica").is_file())
}

/// How the menu bar app starts at login from here.
#[cfg_attr(not(feature = "tray"), allow(dead_code))]
enum Via {
    /// This process is the app: register it.
    LoginItem(PathBuf),
    /// Another binary; the installed app registers itself.
    App(PathBuf),
    /// No app bundle: a launchd agent.
    Agent,
}

fn via(kind: Kind) -> Via {
    if kind == Kind::Headless || !cfg!(feature = "tray") {
        return Via::Agent;
    }
    if let Some(app) = executable().ok().as_deref().and_then(bundle_of) {
        return Via::LoginItem(app);
    }
    installed_app().map_or(Via::Agent, Via::App)
}

/// Run the installed app's own binary with these arguments (`autostart install`).
fn in_app(app: &Path, args: &[&str]) -> Result<String> {
    let exe = app.join("Contents/MacOS/lenstica");
    let out = Command::new(&exe)
        .args(args)
        .output()
        .with_context(|| format!("cannot run {}", exe.display()))?;
    if !out.status.success() {
        bail!(
            "{} {} failed: {}",
            exe.display(),
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

pub fn install(kind: Kind, start_now: bool) -> Result<PathBuf> {
    match via(kind) {
        #[cfg(feature = "tray")]
        Via::LoginItem(app) => {
            login_item::register()?;
            if login_item::status() == Some(login_item::REQUIRES_APPROVAL) {
                login_item::open_settings();
                bail!("turn Lenstica on in System Settings → General → Login Items to finish");
            }
            // A launch agent from an earlier version would start a second copy.
            // Not stopped: it may be this very process.
            remove_agent(false)?;
            // Start it now unless a monitor is already running.
            if start_now && crate::system::acquire_lock().ok().flatten().is_some() {
                let _ = Command::new("open").arg(&app).output();
            }
            Ok(app)
        }
        #[cfg(not(feature = "tray"))]
        Via::LoginItem(_) => install_agent(kind, start_now),
        Via::App(app) => {
            in_app(&app, &["autostart", "install"])?;
            remove_agent(start_now)?;
            Ok(app)
        }
        Via::Agent => install_agent(kind, start_now),
    }
}

/// Remove the login item and any launch agent. With `stop`, also stop what
/// they started: not wanted when that process is the one asking (the
/// window's switch).
pub fn uninstall(stop: bool) -> Result<Vec<PathBuf>> {
    let mut removed = Vec::new();
    match via(Kind::Tray) {
        #[cfg(feature = "tray")]
        Via::LoginItem(app) => {
            if login_item::status() == Some(login_item::ENABLED) {
                login_item::unregister()?;
                removed.push(app);
            }
        }
        Via::App(app) => {
            let on = in_app(&app, &["autostart", "status"])?.starts_with("Installed");
            if on {
                in_app(&app, &["autostart", "uninstall"])?;
                removed.push(app);
            }
        }
        _ => {}
    }
    // The agent first: it would restart the app stopped below.
    let agent = remove_agent(stop)?;
    if stop && !removed.is_empty() {
        // The app it started; not this command (its arguments differ).
        let exe = removed[0].join("Contents/MacOS/lenstica");
        let _ = Command::new("pkill")
            .args([
                "-f",
                &format!("^{}( tray)?$", regex::escape(&exe.to_string_lossy())),
            ])
            .output();
    }
    removed.extend(agent);
    Ok(removed)
}

pub fn installed() -> Option<PathBuf> {
    let app = match via(Kind::Tray) {
        #[cfg(feature = "tray")]
        Via::LoginItem(app) => (login_item::status() == Some(login_item::ENABLED)).then_some(app),
        Via::App(app) => in_app(&app, &["autostart", "status"])
            .ok()
            .filter(|out| out.starts_with("Installed"))
            .map(|_| app),
        _ => None,
    };
    app.or_else(|| Some(plist_path()).filter(|p| p.exists()))
}

/// An earlier version's launch agent for the menu bar app, moved to a login
/// item the first time the app runs from its bundle.
#[cfg(feature = "tray")]
pub fn move_agent_to_login_item() {
    let plist = plist_path();
    let Ok(text) = std::fs::read_to_string(&plist) else {
        return;
    };
    if !text.contains("<string>tray</string>") || !matches!(via(Kind::Tray), Via::LoginItem(_)) {
        return;
    }
    match install(Kind::Tray, false) {
        Ok(app) => eprintln!(
            "lenstica: moved Start at login from {} to a login item for {}",
            plist.display(),
            app.display()
        ),
        Err(e) => eprintln!("lenstica: cannot move Start at login to a login item: {e:#}"),
    }
}

fn install_agent(kind: Kind, start_now: bool) -> Result<PathBuf> {
    let exe = executable()?;
    let log = paths::home()
        .join("Library")
        .join("Logs")
        .join("lenstica.log");
    let path_env = std::env::var("PATH").unwrap_or_default();
    let session = if kind == Kind::Tray {
        "\n  <key>LimitLoadToSessionType</key>\n  <string>Aqua</string>"
    } else {
        ""
    };
    let plist = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key>
  <string>{label}</string>
  <key>ProgramArguments</key>
  <array>
    <string>{exe}</string>
    <string>{sub}</string>
  </array>
  <key>RunAtLoad</key>
  <true/>
  <key>KeepAlive</key>
  <dict>
    <key>SuccessfulExit</key>
    <false/>
  </dict>
  <key>ProcessType</key>
  <string>Interactive</string>{session}
  <key>EnvironmentVariables</key>
  <dict>
    <key>PATH</key>
    <string>{path}</string>
  </dict>
  <key>StandardOutPath</key>
  <string>{log}</string>
  <key>StandardErrorPath</key>
  <string>{log}</string>
</dict>
</plist>
"#,
        label = LABEL,
        exe = xml(&exe.to_string_lossy()),
        sub = kind.subcommand(),
        path = xml(&path_env),
        log = xml(&log.to_string_lossy()),
    );
    let path = plist_path();
    files::write_state(&path, &plist)?;
    if start_now {
        let domain = gui_domain();
        // Not loaded yet is the normal case for a first install.
        let _ = Command::new("launchctl")
            .args(["bootout", &format!("{domain}/{LABEL}")])
            .output();
        run_checked(
            Command::new("launchctl")
                .args(["bootstrap", &domain])
                .arg(&path),
        )?;
    }
    Ok(path)
}

/// Remove the launch agent, stopping what it started with `stop`.
fn remove_agent(stop: bool) -> Result<Vec<PathBuf>> {
    if stop {
        // bootout stops the running agent; it fails harmlessly when it is not
        // loaded. Done even without the plist: an agent moved to a login item
        // stays loaded until logout, and would restart what `stop` stops.
        let _ = Command::new("launchctl")
            .args(["bootout", &format!("{}/{LABEL}", gui_domain())])
            .output();
    }
    let path = plist_path();
    if !path.exists() {
        return Ok(Vec::new());
    }
    std::fs::remove_file(&path).with_context(|| format!("cannot remove {}", path.display()))?;
    Ok(vec![path])
}
