//! What the menu library (muda, through Tauri) cannot ask AppKit for, added
//! where every menu item gets its image (`-[NSMenuItem setImage:]`, which
//! muda calls for every item it builds, with an image or none):
//!
//! - **Images shown on macOS 27.** It hides menu item images unless each item
//!   asks to show them (`preferredImageVisibility = .visible`); without this
//!   the menu's coloured dots and icons are gone. Earlier versions show them
//!   anyway.
//! - **Template icons.** Icons drawn [`TEMPLATE_PX`] wide (the category
//!   icons, Copy prompt) are marked as templates, so AppKit draws them in the
//!   menu's text colour, light or dark, as the window's sidebar draws its
//!   icons. The coloured dots keep their colours.

use std::sync::OnceLock;

use objc2::msg_send;
use objc2::runtime::{AnyClass, AnyObject, Imp, Sel};
use objc2::sel;

/// `NSMenuItemImageVisibilityVisible` (AppKit, macOS 27).
const VISIBLE: isize = 1;
/// The pixel width that marks a menu icon as a template (see `icon.rs`).
pub const TEMPLATE_PX: isize = 72;
type SetImage = unsafe extern "C-unwind" fn(*mut AnyObject, Sel, *mut AnyObject);

static ORIGINAL: OnceLock<SetImage> = OnceLock::new();

unsafe extern "C-unwind" fn set_image(item: *mut AnyObject, cmd: Sel, image: *mut AnyObject) {
    if !image.is_null() {
        // SAFETY: `image` is the NSImage being set; these are its own methods.
        unsafe {
            let reps: *mut AnyObject = msg_send![image, representations];
            let first: *mut AnyObject = if reps.is_null() {
                reps
            } else {
                msg_send![reps, firstObject]
            };
            if !first.is_null() {
                let wide: isize = msg_send![first, pixelsWide];
                if wide == TEMPLATE_PX {
                    let _: () = msg_send![image, setTemplate: true];
                }
            }
        }
    }
    if let Some(original) = ORIGINAL.get() {
        // SAFETY: the method this replaced, called with its own arguments.
        unsafe { original(item, cmd, image) };
    }
    // SAFETY: `item` is an NSMenuItem; each call is checked to exist first.
    unsafe {
        let shows: bool = msg_send![item, respondsToSelector: sel!(setPreferredImageVisibility:)];
        if !image.is_null() && shows {
            let _: () = msg_send![item, setPreferredImageVisibility: VISIBLE];
        }
    }
}

/// Wrap `-[NSMenuItem setImage:]`. Call once, on the main thread, before any
/// menu is built.
pub fn install() {
    let Some(class) = AnyClass::get(c"NSMenuItem") else {
        return;
    };
    let Some(method) = class.instance_method(sel!(setImage:)) else {
        return;
    };
    ORIGINAL.get_or_init(|| {
        let ours: SetImage = set_image;
        // SAFETY: `set_image` has `setImage:`'s signature (an object, the
        // selector, one object argument, no result), and the previous
        // implementation is kept and called by it.
        unsafe {
            let previous = method.set_implementation(std::mem::transmute::<SetImage, Imp>(ours));
            std::mem::transmute::<Imp, SetImage>(previous)
        }
    });
}

#[cfg(test)]
mod tests {
    use objc2::rc::Retained;
    use objc2::runtime::{AnyClass, AnyObject};
    use objc2::{msg_send, sel};

    use super::*;

    #[test]
    fn an_item_with_an_image_shows_it() {
        install();
        // SAFETY: plain AppKit calls on objects created here.
        unsafe {
            let item_class = AnyClass::get(c"NSMenuItem").expect("AppKit");
            let item: Retained<AnyObject> = msg_send![item_class, new];
            let image: Retained<AnyObject> =
                msg_send![AnyClass::get(c"NSImage").expect("AppKit"), new];
            let _: () = msg_send![&*item, setImage: &*image];
            let set: *mut AnyObject = msg_send![&*item, image];
            assert!(!set.is_null(), "the image is still set");
            if item_class
                .instance_method(sel!(setPreferredImageVisibility:))
                .is_some()
            {
                let after: isize = msg_send![&*item, preferredImageVisibility];
                assert_eq!(after, VISIBLE);
            }
        }
    }
}
