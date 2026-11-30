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
//! - **A count at the right.** A title with a tab ("Packages\t278") becomes
//!   the name with the rest aligned to the right, in the secondary text
//!   colour; text between [`RED`] and [`END`] is in red ("● 27"), as the
//!   sidebar shows its counts.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};

use objc2::encode::{Encode, Encoding};
use objc2::rc::{Allocated, Retained};
use objc2::runtime::{AnyClass, AnyObject, Imp, Sel};
use objc2::{msg_send, sel};

/// `NSMenuItemImageVisibilityVisible` (AppKit, macOS 27).
const VISIBLE: isize = 1;
/// The pixel width that marks a menu icon as a template (see `icon.rs`).
pub const TEMPLATE_PX: isize = 72;
/// Marks the start and end of text drawn in red in a tabbed title.
pub const RED: char = '\u{E000}';
pub const END: char = '\u{E001}';
/// Where the right-aligned part of a tabbed title ends, in points: set by
/// [`fit`] for each menu, as its f64 bits.
static TAB_AT: AtomicU64 = AtomicU64::new(0);
/// How far a count reaches into the shortcut and arrow column, in points.
const SHIFT: f64 = 22.0;
/// The least room between a name and its count, in points.
const GAP: f64 = 18.0;
/// A dot's size in points, and how far it is lifted to sit mid-text.
const DOT_SIZE: f64 = 8.0;
const DOT_LIFT: f64 = 1.0;
/// `NSTextAlignmentRight`: 1 on Intel Macs, 2 on Apple silicon (which uses
/// iOS's values, where 1 is centred).
const ALIGN_RIGHT: isize = if cfg!(target_arch = "x86_64") { 1 } else { 2 };

type SetImage = unsafe extern "C-unwind" fn(*mut AnyObject, Sel, *mut AnyObject);

static ORIGINAL: OnceLock<SetImage> = OnceLock::new();

#[repr(C)]
#[derive(Clone, Copy)]
struct NSSize {
    width: f64,
    height: f64,
}

// SAFETY: matches CoreGraphics' `struct CGSize { CGFloat width, height; }` on 64-bit.
unsafe impl Encode for NSSize {
    const ENCODING: Encoding = Encoding::Struct("CGSize", &[f64::ENCODING, f64::ENCODING]);
}

#[repr(C)]
#[derive(Clone, Copy)]
struct NSRange {
    location: usize,
    length: usize,
}

// SAFETY: matches Foundation's `struct _NSRange { NSUInteger location, length; }`.
unsafe impl Encode for NSRange {
    const ENCODING: Encoding = Encoding::Struct("_NSRange", &[usize::ENCODING, usize::ENCODING]);
}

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
        let title: *mut AnyObject = msg_send![item, title];
        if let Some(attributed) = string(title)
            .filter(|t| t.contains('\t'))
            .and_then(|t| tabbed(&t))
        {
            let _: () = msg_send![item, setAttributedTitle: &*attributed];
        }
    }
}

/// An NSString's text.
unsafe fn string(s: *mut AnyObject) -> Option<String> {
    if s.is_null() {
        return None;
    }
    // SAFETY: `s` is an NSString; UTF8String lives as long as it does.
    unsafe {
        let p: *const std::ffi::c_char = msg_send![s, UTF8String];
        (!p.is_null()).then(|| std::ffi::CStr::from_ptr(p).to_string_lossy().into_owned())
    }
}

fn class(name: &std::ffi::CStr) -> &'static AnyClass {
    AnyClass::get(name).expect("AppKit is loaded")
}

fn nsstring(text: &str) -> Retained<AnyObject> {
    // SAFETY: a new NSString from UTF-8 bytes (NSUTF8StringEncoding = 4).
    unsafe {
        let s: Allocated<AnyObject> = msg_send![class(c"NSString"), alloc];
        let s: Option<Retained<AnyObject>> = msg_send![s, initWithBytes: text.as_ptr().cast::<std::ffi::c_void>(), length: text.len(), encoding: 4usize];
        s.expect("valid UTF-8")
    }
}

/// The text without its colour marks, the UTF-16 range after the tab, and
/// the UTF-16 ranges between [`RED`] and [`END`].
fn parts(text: &str) -> (String, (usize, usize), Vec<(usize, usize)>) {
    let mut plain = String::new();
    let mut at = 0; // UTF-16 offset in `plain`
    let mut after_tab = None;
    let mut red = Vec::new();
    let mut red_from = None;
    for c in text.chars() {
        match c {
            RED => red_from = Some(at),
            END => {
                if let Some(from) = red_from.take() {
                    red.push((from, at - from));
                }
            }
            _ => {
                if c == '\t' && after_tab.is_none() {
                    after_tab = Some(at + 1);
                }
                plain.push(c);
                at += c.len_utf16();
            }
        }
    }
    let from = after_tab.unwrap_or(at);
    (plain, (from, at - from), red)
}

/// The title as the menu's font with a right tab stop, the part after the tab
/// in the secondary colour and the marked parts in red.
fn tabbed(text: &str) -> Option<Retained<AnyObject>> {
    let (plain, rest, red) = parts(text);
    let length = plain.encode_utf16().count();
    // SAFETY: AppKit and Foundation classes, each used through its documented
    // methods; the attribute names are the documented keys' values.
    unsafe {
        let s: Allocated<AnyObject> = msg_send![class(c"NSMutableAttributedString"), alloc];
        let s: Option<Retained<AnyObject>> = msg_send![s, initWithString: &*nsstring(&plain)];
        let s = s?;
        let all = NSRange {
            location: 0,
            length,
        };
        let font: *mut AnyObject = msg_send![class(c"NSFont"), menuFontOfSize: 0.0f64];
        let options: *mut AnyObject = msg_send![class(c"NSDictionary"), dictionary];
        let tab: Allocated<AnyObject> = msg_send![class(c"NSTextTab"), alloc];
        let tab: Option<Retained<AnyObject>> = msg_send![tab, initWithTextAlignment: ALIGN_RIGHT, location: tab_at(), options: options];
        let tabs: *mut AnyObject = msg_send![class(c"NSArray"), arrayWithObject: &*tab?];
        let style: Retained<AnyObject> = msg_send![class(c"NSMutableParagraphStyle"), new];
        let _: () = msg_send![&*style, setTabStops: tabs];
        let _: () = msg_send![&*s, addAttribute: &*nsstring("NSFont"), value: font, range: all];
        let _: () = msg_send![&*s, addAttribute: &*nsstring("NSParagraphStyle"), value: &*style, range: all];
        let secondary: *mut AnyObject = msg_send![class(c"NSColor"), secondaryLabelColor];
        let range = NSRange {
            location: rest.0,
            length: rest.1,
        };
        let _: () =
            msg_send![&*s, addAttribute: &*nsstring("NSColor"), value: secondary, range: range];
        let red_color: *mut AnyObject = msg_send![class(c"NSColor"), systemRedColor];
        for (location, length) in red {
            let range = NSRange { location, length };
            let _: () =
                msg_send![&*s, addAttribute: &*nsstring("NSColor"), value: red_color, range: range];
        }
        // The count reaches into the column AppKit keeps on the right for
        // shortcuts and submenu arrows: a negative kern on its last character
        // makes the title measure SHIFT narrower than it draws, so AppKit
        // places that column SHIFT further left of the text's end.
        if rest.1 > 0 {
            let back: Retained<AnyObject> = msg_send![class(c"NSNumber"), numberWithDouble: -SHIFT];
            let last = NSRange {
                location: length - 1,
                length: 1,
            };
            let _: () =
                msg_send![&*s, addAttribute: &*nsstring("NSKern"), value: &*back, range: last];
        }
        // A dot ("●") is drawn smaller than the text, as the sidebar's is.
        let small: *mut AnyObject = msg_send![class(c"NSFont"), menuFontOfSize: DOT_SIZE];
        let lift: Retained<AnyObject> = msg_send![class(c"NSNumber"), numberWithDouble: DOT_LIFT];
        let dots = plain
            .encode_utf16()
            .enumerate()
            .filter(|(_, c)| *c == 0x25CF);
        for (location, _) in dots {
            let range = NSRange {
                location,
                length: 1,
            };
            let _: () =
                msg_send![&*s, addAttribute: &*nsstring("NSFont"), value: small, range: range];
            let _: () = msg_send![&*s, addAttribute: &*nsstring("NSBaselineOffset"), value: &*lift, range: range];
        }
        Some(s)
    }
}

fn tab_at() -> f64 {
    match f64::from_bits(TAB_AT.load(Ordering::Relaxed)) {
        0.0 => 200.0,
        at => at,
    }
}

/// How wide `text` is in the menu's font, in points.
fn width(text: &str) -> f64 {
    // SAFETY: Foundation and AppKit calls on objects made here; string
    // measuring is thread-safe.
    unsafe {
        let font: *mut AnyObject = msg_send![class(c"NSFont"), menuFontOfSize: 0.0f64];
        let key = nsstring("NSFont");
        let attrs: *mut AnyObject =
            msg_send![class(c"NSDictionary"), dictionaryWithObject: font, forKey: &*key];
        let size: NSSize = msg_send![&*nsstring(text), sizeWithAttributes: attrs];
        size.width
    }
}

/// Size the count column for a menu's tabbed titles: the widest name, a
/// gap, and the widest count. Call before building the menu.
pub fn fit(titles: &[String]) {
    let (mut names, mut counts) = (0.0f64, 0.0f64);
    for title in titles {
        let (plain, _, _) = parts(title);
        if let Some((name, count)) = plain.split_once('\t') {
            names = names.max(width(name));
            counts = counts.max(width(count));
        }
    }
    if names > 0.0 {
        TAB_AT.store((names + GAP + counts).ceil().to_bits(), Ordering::Relaxed);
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
    fn the_count_column_fits_the_longest_name_and_count() {
        fit(&[
            "AI agents\t2".to_string(),
            format!("Packages\t{RED}\u{25CF} 27{END}   278"),
        ]);
        let at = tab_at();
        assert!(at >= width("Packages") + GAP + width("\u{25CF} 27   278") - 1.0);
        assert!(at < 200.0, "no wider than it needs: {at}");
    }

    #[test]
    fn marks_are_removed_and_ranges_count_utf16() {
        let (plain, rest, red) = parts(&format!("Packages\t{RED}● 27{END}  278"));
        assert_eq!(plain, "Packages\t● 27  278");
        assert_eq!(rest, (9, 9));
        assert_eq!(red, vec![(9, 4)]);
    }

    #[test]
    fn an_item_with_an_image_shows_it_and_its_count_on_the_right() {
        install();
        // SAFETY: plain AppKit calls on objects created here.
        unsafe {
            let item_class = AnyClass::get(c"NSMenuItem").expect("AppKit");
            let item: Retained<AnyObject> = msg_send![item_class, new];
            let _: () = msg_send![&*item, setTitle: &*nsstring("Packages\t278")];
            let image: Retained<AnyObject> = msg_send![class(c"NSImage"), new];
            let _: () = msg_send![&*item, setImage: &*image];
            let attributed: *mut AnyObject = msg_send![&*item, attributedTitle];
            assert!(
                !attributed.is_null(),
                "the tabbed title became an attributed one"
            );
            if item_class
                .instance_method(sel!(setPreferredImageVisibility:))
                .is_some()
            {
                let after: isize = msg_send![&*item, preferredImageVisibility];
                assert_eq!(after, VISIBLE);
            }
        }
    }

    mod parts_properties {
        use super::super::{END, RED, parts};
        use proptest::prelude::*;

        /// Menu titles: any text, with tabs and colour marks mixed in
        /// anywhere, balanced or not.
        fn title() -> impl Strategy<Value = String> {
            prop::collection::vec(
                prop_oneof![
                    4 => any::<char>().prop_map(String::from),
                    1 => Just("\t".to_string()),
                    1 => Just(RED.to_string()),
                    1 => Just(END.to_string()),
                    1 => Just("\u{25CF}".to_string()),
                    1 => Just("\u{1F600}".to_string()),
                ],
                0..24,
            )
            .prop_map(|parts| parts.concat())
        }

        proptest! {
            /// AppKit raises on a range past the end of the string, so every
            /// range must fit the plain text, counted in UTF-16.
            #[test]
            fn ranges_stay_inside_the_text(text in title()) {
                let (plain, (from, len), red) = parts(&text);
                let total = plain.encode_utf16().count();
                prop_assert!(from + len == total, "{text:?}");
                let mut end_of_last = 0;
                for &(at, n) in &red {
                    prop_assert!(at + n <= total, "{text:?}: {red:?}");
                    // In order and not overlapping.
                    prop_assert!(at >= end_of_last, "{text:?}: {red:?}");
                    end_of_last = at + n;
                }
            }

            /// The marks are removed and nothing else is.
            #[test]
            fn only_the_marks_are_removed(text in title()) {
                let (plain, ..) = parts(&text);
                let expected: String = text.chars().filter(|&c| c != RED && c != END).collect();
                prop_assert_eq!(plain, expected);
            }

            /// The secondary part starts right after the first tab, or is
            /// empty at the end when there is none.
            #[test]
            fn the_count_starts_after_the_first_tab(text in title()) {
                let (plain, (from, _), _) = parts(&text);
                let want = match plain.find('\t') {
                    Some(i) => plain[..i].encode_utf16().count() + 1,
                    None => plain.encode_utf16().count(),
                };
                prop_assert_eq!(from, want);
            }

            /// A marked part covers exactly the text between its marks.
            #[test]
            fn a_red_part_covers_its_text(before in "[a-z\t ]{0,8}", red in "[0-9\u{25CF}\u{1F600} ]{0,6}", after in "[a-z ]{0,8}") {
                let (plain, _, ranges) = parts(&format!("{before}{RED}{red}{END}{after}"));
                let utf16: Vec<u16> = plain.encode_utf16().collect();
                prop_assert_eq!(ranges.len(), 1);
                let (at, n) = ranges[0];
                prop_assert_eq!(String::from_utf16(&utf16[at..at + n]).unwrap(), red);
            }
        }
    }
}
