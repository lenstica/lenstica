//! Notifications on Linux and Windows, through the desktop's notification service.

use anyhow::Result;

use super::Opens;

/// How notifications are delivered from this process, for `lenstica test-notification`.
pub fn route() -> &'static str {
    "through the desktop notification service"
}

/// Elsewhere a click opens nothing yet: `opens` is unused.
pub fn send_about(title: &str, body: &str, _opens: Option<Opens>) -> Result<()> {
    notify_rust::Notification::new()
        .appname(crate::flavor::NAME)
        .summary(title)
        .body(body)
        .show()?;
    Ok(())
}
