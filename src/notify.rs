use std::sync::OnceLock;

use anyhow::Result;
use lenstica_lens::Category;

/// What a notification is about, so clicking it can open it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Opens {
    /// One finding, in its category's page.
    Finding {
        category: Category,
        lens: String,
        key: String,
    },
    /// Several findings: their category's page.
    Category(Category),
}

type Handler = Box<dyn Fn(Opens) + Send + Sync>;
static ON_CLICK: OnceLock<Handler> = OnceLock::new();

/// What to do when a notification is clicked; set once, by the menu bar app,
/// which opens it in the window. Without it (the CLI) clicks open nothing.
#[cfg_attr(not(feature = "tray"), allow(dead_code))]
pub fn on_click(handler: impl Fn(Opens) + Send + Sync + 'static) {
    let _ = ON_CLICK.set(Box::new(handler));
}

/// Show a desktop notification that opens nothing when clicked.
pub fn send(title: &str, body: &str) -> Result<()> {
    send_about(title, body, None)
}

/// Show a desktop notification.
///
/// On macOS a notification shows the icon of the app it is attributed to.
/// When `Lenstica.app` is installed (anywhere LaunchServices knows about,
/// e.g. ~/Applications), notifications are posted as that app, so they carry
/// its name and icon and are managed under System Settings → Notifications →
/// Lenstica, whether they come from the menu bar app or the CLI.
///
/// Apple's newer User Notifications API would need the app signed with an
/// Apple Developer ID; for an ad-hoc signed build it refuses ("Notifications
/// are not allowed for this application"), so this uses the older
/// NSUserNotification path, which posts on behalf of a bundle identifier.
/// Without the app, `osascript` is the fallback; it shows no icon.
///
/// With `opens` and a click handler ([`on_click`]), the notification is
/// watched on a thread of its own until it is clicked or dismissed, and a
/// click calls the handler.
#[cfg(target_os = "macos")]
pub fn send_about(title: &str, body: &str, opens: Option<Opens>) -> Result<()> {
    if let (Some(opens), Some(_)) = (opens, ON_CLICK.get())
        && app_installed()
    {
        let (title, body) = (title.to_string(), body.to_string());
        std::thread::spawn(move || {
            let clicked = mac_notification_sys::Notification::new()
                .title(&title)
                .message(&body)
                .default_sound()
                .wait_for_click(true)
                .send();
            match clicked {
                Ok(mac_notification_sys::NotificationResponse::Click) => {
                    if let Some(handler) = ON_CLICK.get() {
                        handler(opens);
                    }
                }
                Ok(_) => {}
                Err(e) => eprintln!("lenstica: notification as Lenstica.app failed ({e})"),
            }
        });
        return Ok(());
    }
    match as_app(title, body) {
        Ok(true) => Ok(()),
        Ok(false) => osascript(title, body),
        Err(e) => {
            eprintln!("lenstica: notification as Lenstica.app failed ({e}); using osascript");
            osascript(title, body)
        }
    }
}

/// How notifications are delivered from this process, for `lenstica test-notification`.
#[cfg(target_os = "macos")]
pub fn route() -> &'static str {
    if app_installed() {
        "as Lenstica.app, with its icon"
    } else {
        "with osascript, without an icon: install Lenstica.app (e.g. in ~/Applications) to get one"
    }
}

#[cfg(not(target_os = "macos"))]
pub fn route() -> &'static str {
    "through the desktop notification service"
}

#[cfg(target_os = "macos")]
fn app_installed() -> bool {
    use std::sync::OnceLock;
    // Attribution is process-wide and can be set once.
    static APP: OnceLock<bool> = OnceLock::new();
    *APP.get_or_init(|| {
        let found = mac_notification_sys::get_bundle_identifier(crate::flavor::NAME);
        found.as_deref() == Some(BUNDLE_ID)
            && mac_notification_sys::set_application(BUNDLE_ID).is_ok()
    })
}

/// The bundle identifier in tauri.conf.json (or tauri.dev.conf.json).
#[cfg(target_os = "macos")]
const BUNDLE_ID: &str = crate::flavor::BUNDLE_ID;

/// Post as Lenstica.app; `Ok(false)` when the app is not installed.
#[cfg(target_os = "macos")]
fn as_app(title: &str, body: &str) -> Result<bool> {
    let installed = app_installed();
    if !installed {
        return Ok(false);
    }
    mac_notification_sys::Notification::new()
        .title(title)
        .message(body)
        .default_sound()
        .asynchronous(true)
        .send()?;
    Ok(true)
}

#[cfg(target_os = "macos")]
fn osascript(title: &str, body: &str) -> Result<()> {
    use anyhow::{Context, bail};
    // osascript ships with every macOS and needs no app bundle or entitlement.
    let quote = |s: &str| format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""));
    let script = format!(
        "display notification {} with title {}",
        quote(body),
        quote(title)
    );
    let out = std::process::Command::new("/usr/bin/osascript")
        .arg("-e")
        .arg(script)
        .output()
        .context("cannot run osascript")?;
    if !out.status.success() {
        bail!("osascript: {}", String::from_utf8_lossy(&out.stderr).trim());
    }
    Ok(())
}

/// Elsewhere a click opens nothing yet: `opens` is unused.
#[cfg(not(target_os = "macos"))]
pub fn send_about(title: &str, body: &str, _opens: Option<Opens>) -> Result<()> {
    notify_rust::Notification::new()
        .appname(crate::flavor::NAME)
        .summary(title)
        .body(body)
        .show()?;
    Ok(())
}
