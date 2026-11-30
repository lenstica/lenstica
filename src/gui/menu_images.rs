//! macOS 27 hides menu item images unless each item asks to show them
//! (`NSMenuItem.preferredImageVisibility = .visible`), and the menu library
//! (muda, through Tauri) does not ask yet. Without this the menu's coloured
//! dots and severity icons are gone. At start-up, `-[NSMenuItem setImage:]` is
//! wrapped so that every item given an image also asks for it to be visible.
//! On earlier macOS versions, which show images anyway, nothing changes.

use std::sync::OnceLock;

use objc2::runtime::{AnyClass, AnyObject, Imp, Sel};
use objc2::{msg_send, sel};

/// `NSMenuItemImageVisibilityVisible` (AppKit, macOS 27).
const VISIBLE: isize = 1;

type SetImage = unsafe extern "C-unwind" fn(*mut AnyObject, Sel, *mut AnyObject);

static ORIGINAL: OnceLock<SetImage> = OnceLock::new();

unsafe extern "C-unwind" fn set_image(item: *mut AnyObject, cmd: Sel, image: *mut AnyObject) {
    if let Some(original) = ORIGINAL.get() {
        // SAFETY: the method this replaced, called with its own arguments.
        unsafe { original(item, cmd, image) };
    }
    if !image.is_null() {
        // SAFETY: only installed when NSMenuItem has this setter (macOS 27+).
        let _: () = unsafe { msg_send![item, setPreferredImageVisibility: VISIBLE] };
    }
}

/// Make menu item images visible on macOS 27 and later. Call once, on the main
/// thread, before any menu is built.
pub fn show() {
    let Some(class) = AnyClass::get(c"NSMenuItem") else {
        return;
    };
    if class
        .instance_method(sel!(setPreferredImageVisibility:))
        .is_none()
    {
        return;
    }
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

    #[test]
    fn an_item_given_an_image_asks_to_show_it() {
        let item_class = AnyClass::get(c"NSMenuItem").expect("AppKit");
        if item_class
            .instance_method(sel!(setPreferredImageVisibility:))
            .is_none()
        {
            return; // before macOS 27: images show anyway
        }
        super::show();
        // SAFETY: plain AppKit calls on objects created here.
        unsafe {
            let item: Retained<AnyObject> = msg_send![item_class, new];
            let image_class = AnyClass::get(c"NSImage").expect("AppKit");
            let image: Retained<AnyObject> = msg_send![image_class, new];
            let before: isize = msg_send![&*item, preferredImageVisibility];
            assert_eq!(before, 0, "Automatic until an image is set");
            let _: () = msg_send![&*item, setImage: &*image];
            let after: isize = msg_send![&*item, preferredImageVisibility];
            assert_eq!(after, super::VISIBLE);
        }
    }
}
