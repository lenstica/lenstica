//! Desktop notifications, and opening what one is about when it is clicked.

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

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
use macos as imp;

#[cfg(not(target_os = "macos"))]
mod desktop;
#[cfg(not(target_os = "macos"))]
use desktop as imp;

/// `send_about(title, body, opens)`: show a desktop notification that opens
/// `opens` when clicked, where the platform tells of clicks. `route()`: how
/// notifications are delivered from this process.
pub use imp::{route, send_about};
