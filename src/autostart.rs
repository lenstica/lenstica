//! Start the monitor at login. On macOS the menu bar app is a login item
//! (`SMAppService.mainApp`: listed under Open at Login with the app's name and
//! icon), and `watch`, or a binary outside Lenstica.app, a launchd agent. On
//! Linux an XDG autostart entry (menu bar) or systemd user unit (headless), and
//! on Windows the Run key.

use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};

#[cfg(not(windows))]
use crate::files;
#[cfg(not(windows))]
use crate::paths;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// The menu bar / tray app.
    Tray,
    /// `lenstica watch`, notifications only.
    Headless,
}

impl Kind {
    fn subcommand(self) -> &'static str {
        match self {
            Kind::Tray => "tray",
            Kind::Headless => "watch",
        }
    }
}

pub fn executable() -> Result<PathBuf> {
    let exe = std::env::current_exe().context("cannot find the Lenstica executable")?;
    Ok(exe.canonicalize().unwrap_or(exe))
}

/// True when the executable lives in a cargo build directory that a
/// `cargo clean` would delete out from under the login item.
pub fn is_build_artifact(exe: &Path) -> bool {
    let s = exe.to_string_lossy();
    [
        "/target/debug/",
        "/target/release/",
        "\\target\\debug\\",
        "\\target\\release\\",
    ]
    .iter()
    .any(|p| s.contains(p))
}

fn run_checked(cmd: &mut Command) -> Result<()> {
    let out = cmd
        .output()
        .with_context(|| format!("cannot run {cmd:?}"))?;
    if !out.status.success() {
        bail!(
            "{:?} failed: {}",
            cmd,
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(())
}

/// One argument of a desktop entry's `Exec`, quoted: `"`, `` ` ``, `$` and `\`
/// are backslash-escaped inside the quotes, then every backslash is escaped
/// again as the file's string rules require, and `%` (a field code) doubled.
#[cfg(any(test, all(unix, not(target_os = "macos"))))]
fn desktop_exec_arg(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '\\' => out.push_str(r"\\\\"),
            '"' | '`' | '$' => {
                out.push_str(r"\\");
                out.push(c);
            }
            '%' => out.push_str("%%"),
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

/// A double-quoted systemd value: `\` and `"` escaped, `%` (a specifier)
/// doubled, and in a command line `$` (a variable) doubled too.
#[cfg(any(test, all(unix, not(target_os = "macos"))))]
fn systemd_arg(s: &str, command: bool) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '\\' | '"' => {
                out.push('\\');
                out.push(c);
            }
            '%' => out.push_str("%%"),
            '$' if command => out.push_str("$$"),
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

// ---- macOS ------------------------------------------------------------------

#[cfg(target_os = "macos")]
const LABEL: &str = crate::flavor::AGENT;

#[cfg(target_os = "macos")]
fn plist_path() -> PathBuf {
    paths::home()
        .join("Library")
        .join("LaunchAgents")
        .join(format!("{LABEL}.plist"))
}

/// The launchd domain of the logged-in user's session: `gui/<uid>`.
#[cfg(target_os = "macos")]
pub(crate) fn gui_domain() -> String {
    // SAFETY: getuid has no preconditions and cannot fail.
    format!("gui/{}", unsafe { libc::getuid() })
}

#[cfg(target_os = "macos")]
fn xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// The menu bar app as a login item, through ServiceManagement.
#[cfg(all(target_os = "macos", feature = "tray"))]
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
#[cfg(target_os = "macos")]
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
#[cfg(target_os = "macos")]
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
#[cfg(target_os = "macos")]
#[cfg_attr(not(feature = "tray"), allow(dead_code))]
enum Via {
    /// This process is the app: register it.
    LoginItem(PathBuf),
    /// Another binary; the installed app registers itself.
    App(PathBuf),
    /// No app bundle: a launchd agent.
    Agent,
}

#[cfg(target_os = "macos")]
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
#[cfg(target_os = "macos")]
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

#[cfg(target_os = "macos")]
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
#[cfg(target_os = "macos")]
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

#[cfg(target_os = "macos")]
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
#[cfg(all(target_os = "macos", feature = "tray"))]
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

#[cfg(target_os = "macos")]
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
#[cfg(target_os = "macos")]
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

// ---- Linux and other Unix ---------------------------------------------------

#[cfg(all(unix, not(target_os = "macos")))]
fn desktop_path() -> PathBuf {
    paths::config_root()
        .join("autostart")
        .join("lenstica.desktop")
}

#[cfg(all(unix, not(target_os = "macos")))]
fn unit_path() -> PathBuf {
    paths::config_root()
        .join("systemd")
        .join("user")
        .join("lenstica.service")
}

#[cfg(all(unix, not(target_os = "macos")))]
fn remove_unit(stop: bool) -> Result<Option<PathBuf>> {
    let unit = unit_path();
    if !unit.exists() {
        return Ok(None);
    }
    let mut disable = Command::new("systemctl");
    disable.args(["--user", "disable"]);
    if stop {
        disable.arg("--now");
    }
    let _ = disable.arg("lenstica.service").output();
    std::fs::remove_file(&unit).with_context(|| format!("cannot remove {}", unit.display()))?;
    let _ = Command::new("systemctl")
        .args(["--user", "daemon-reload"])
        .output();
    Ok(Some(unit))
}

#[cfg(all(unix, not(target_os = "macos")))]
fn remove_desktop_entry() -> Result<Option<PathBuf>> {
    let desktop = desktop_path();
    if !desktop.exists() {
        return Ok(None);
    }
    std::fs::remove_file(&desktop)
        .with_context(|| format!("cannot remove {}", desktop.display()))?;
    Ok(Some(desktop))
}

/// One login item at a time: installing one kind removes the other, which
/// would otherwise start a second monitor that cannot get the lock.
#[cfg(all(unix, not(target_os = "macos")))]
pub fn install(kind: Kind, start_now: bool) -> Result<PathBuf> {
    let exe = executable()?;
    let exe_str = exe.to_string_lossy();
    if exe_str.chars().any(char::is_control) {
        bail!(
            "cannot start {} at login: its path has a control character",
            exe.display()
        );
    }
    match kind {
        Kind::Tray => remove_unit(start_now)?,
        Kind::Headless => remove_desktop_entry()?,
    };
    match kind {
        Kind::Tray => {
            let path = desktop_path();
            let entry = format!(
                "[Desktop Entry]\nType=Application\nName=Lenstica\nComment=Lenstica security monitor\nExec={exe} {sub}\nNoDisplay=true\nX-GNOME-Autostart-enabled=true\n",
                exe = desktop_exec_arg(&exe_str),
                sub = kind.subcommand()
            );
            files::write_state(&path, &entry)?;
            if start_now {
                Command::new(&exe)
                    .arg("tray")
                    .stdin(std::process::Stdio::null())
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .spawn()
                    .context("cannot start lenstica tray")?;
            }
            Ok(path)
        }
        Kind::Headless => {
            let path = unit_path();
            let path_env = std::env::var("PATH").unwrap_or_default();
            let unit = format!(
                "[Unit]\nDescription=Lenstica security monitor\n\n[Service]\nExecStart={exe} {sub}\nEnvironment={path}\nRestart=on-failure\n\n[Install]\nWantedBy=default.target\n",
                exe = systemd_arg(&exe_str, true),
                path = systemd_arg(&format!("PATH={path_env}"), false),
                sub = kind.subcommand()
            );
            files::write_state(&path, &unit)?;
            run_checked(Command::new("systemctl").args(["--user", "daemon-reload"]))?;
            let mut enable = Command::new("systemctl");
            enable.args(["--user", "enable"]);
            if start_now {
                enable.arg("--now");
            }
            run_checked(enable.arg("lenstica.service"))?;
            Ok(path)
        }
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
pub fn uninstall(stop: bool) -> Result<Vec<PathBuf>> {
    Ok([remove_unit(stop)?, remove_desktop_entry()?]
        .into_iter()
        .flatten()
        .collect())
}

#[cfg(all(unix, not(target_os = "macos")))]
pub fn installed() -> Option<PathBuf> {
    [unit_path(), desktop_path()]
        .into_iter()
        .find(|p| p.exists())
}

// ---- Windows ----------------------------------------------------------------

#[cfg(windows)]
pub(crate) const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";

#[cfg(windows)]
pub fn install(kind: Kind, start_now: bool) -> Result<PathBuf> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let exe = executable()?;
    let command = format!("\"{}\" {}", exe.display(), kind.subcommand());
    run_checked(Command::new("reg").args([
        "add",
        RUN_KEY,
        "/v",
        crate::flavor::NAME,
        "/t",
        "REG_SZ",
        "/d",
        &command,
        "/f",
    ]))?;
    if start_now {
        Command::new(&exe)
            .arg(kind.subcommand())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .context("cannot start Lenstica")?;
    }
    Ok(PathBuf::from(format!(r"{RUN_KEY}\Lenstica")))
}

/// The Run key starts the app at the next login only; `stop` has nothing to stop.
#[cfg(windows)]
pub fn uninstall(_stop: bool) -> Result<Vec<PathBuf>> {
    if installed().is_none() {
        return Ok(Vec::new());
    }
    run_checked(Command::new("reg").args(["delete", RUN_KEY, "/v", crate::flavor::NAME, "/f"]))?;
    Ok(vec![PathBuf::from(format!(r"{RUN_KEY}\Lenstica"))])
}

#[cfg(windows)]
pub fn installed() -> Option<PathBuf> {
    let ok = Command::new("reg")
        .args(["query", RUN_KEY, "/v", crate::flavor::NAME])
        .output()
        .is_ok_and(|o| o.status.success());
    ok.then(|| PathBuf::from(format!(r"{RUN_KEY}\Lenstica")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn login_entries_keep_an_odd_path_one_argument() {
        assert_eq!(
            desktop_exec_arg(r#"/opt/a b/$x`y"z\w 100%/lenstica"#),
            r#""/opt/a b/\\$x\\`y\\"z\\\\w 100%%/lenstica""#
        );
        assert_eq!(
            systemd_arg(r#"/opt/a b/$x"z\w 100%/lenstica"#, true),
            r#""/opt/a b/$$x\"z\\w 100%%/lenstica""#
        );
        assert_eq!(
            systemd_arg("PATH=/bin:$HOME", false),
            r#""PATH=/bin:$HOME""#
        );
    }
}
