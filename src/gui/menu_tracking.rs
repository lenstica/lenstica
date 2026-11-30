//! Whether a menu is open, on macOS. Replacing the menu bar menu while it is
//! open closes it, so a refresh that comes in then (a check finishing, a file
//! changing) waits until the menu closes, and the latest one is applied then.
//! AppKit posts `NSMenuDidBeginTrackingNotification` and
//! `NSMenuDidEndTrackingNotification` around every time a menu is open.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

use block2::RcBlock;
use objc2::msg_send;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject};

static OPEN: AtomicBool = AtomicBool::new(false);
static PENDING: AtomicBool = AtomicBool::new(false);
static ON_CLOSE: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();

/// Whether a menu is open now.
pub fn is_open() -> bool {
    OPEN.load(Ordering::SeqCst)
}

/// Note a refresh to apply when the menu closes. Returns false when no menu
/// is open any more, so the caller applies it now.
pub fn defer() -> bool {
    PENDING.store(true, Ordering::SeqCst);
    // Closed in between: take the refresh back.
    if !is_open() && PENDING.swap(false, Ordering::SeqCst) {
        return false;
    }
    true
}

fn closed() {
    OPEN.store(false, Ordering::SeqCst);
    if PENDING.swap(false, Ordering::SeqCst)
        && let Some(on_close) = ON_CLOSE.get()
    {
        on_close();
    }
}

/// Start following menus; `on_close` applies a deferred refresh. Call once,
/// on the main thread.
pub fn install(on_close: impl Fn() + Send + Sync + 'static) {
    if ON_CLOSE.set(Box::new(on_close)).is_err() {
        return;
    }
    let (Some(center_class), Some(string)) = (
        AnyClass::get(c"NSNotificationCenter"),
        AnyClass::get(c"NSString"),
    ) else {
        return;
    };
    // SAFETY: plain Foundation calls; the names are C strings that outlive the
    // calls, and the observers are kept for the life of the process.
    unsafe {
        let center: *mut AnyObject = msg_send![center_class, defaultCenter];
        let observe = |name: &std::ffi::CStr, block: &RcBlock<dyn Fn(*mut AnyObject)>| {
            let name: Retained<AnyObject> = msg_send![string, stringWithUTF8String: name.as_ptr()];
            let observer: Option<Retained<AnyObject>> = msg_send![
                center,
                addObserverForName: &*name,
                object: std::ptr::null::<AnyObject>(),
                queue: std::ptr::null::<AnyObject>(),
                usingBlock: &**block
            ];
            std::mem::forget(observer);
        };
        let began: RcBlock<dyn Fn(*mut AnyObject)> =
            RcBlock::new(|_: *mut AnyObject| OPEN.store(true, Ordering::SeqCst));
        let ended: RcBlock<dyn Fn(*mut AnyObject)> = RcBlock::new(|_: *mut AnyObject| closed());
        observe(c"NSMenuDidBeginTrackingNotification", &began);
        observe(c"NSMenuDidEndTrackingNotification", &ended);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Post one of AppKit's menu notifications, as a menu opening or closing does.
    fn post(name: &std::ffi::CStr) {
        // SAFETY: plain Foundation calls on objects made here.
        unsafe {
            let center: *mut AnyObject = msg_send![
                AnyClass::get(c"NSNotificationCenter").unwrap(),
                defaultCenter
            ];
            let name: Retained<AnyObject> =
                msg_send![AnyClass::get(c"NSString").unwrap(), stringWithUTF8String: name.as_ptr()];
            let _: () = msg_send![center, postNotificationName: &*name, object: std::ptr::null::<AnyObject>()];
        }
    }

    // One test, as the state is process-wide.
    #[test]
    fn a_refresh_while_a_menu_is_open_waits_for_it_to_close() {
        let applied = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let count = applied.clone();
        install(move || {
            count.fetch_add(1, Ordering::SeqCst);
        });
        assert!(!is_open());
        assert!(!defer(), "no menu open: applied at once");

        post(c"NSMenuDidBeginTrackingNotification");
        assert!(is_open());
        assert!(defer(), "held while the menu is open");
        assert!(defer(), "and a second one too");
        assert_eq!(applied.load(Ordering::SeqCst), 0);

        post(c"NSMenuDidEndTrackingNotification");
        assert!(!is_open());
        assert_eq!(
            applied.load(Ordering::SeqCst),
            1,
            "applied once, when it closed"
        );

        post(c"NSMenuDidEndTrackingNotification");
        assert_eq!(applied.load(Ordering::SeqCst), 1, "nothing left to apply");
    }
}
