//! The few things macOS needs that Windows does differently.
use objc2::{msg_send, runtime::AnyObject, sel};
use objc2_foundation::{NSEdgeInsets, NSPoint, NSRect};
use tao::window::Window;
use tao::platform::macos::WindowExtMacOS;
use wry::{WebView, WebViewExtMacOS};

/// How far the top of the window is covered in full screen.
/// In full screen the menu bar and the title bar slide down over the content when the mouse
/// goes to the top of the screen. This is their height then, or 0 while they are hidden.
pub fn top_inset(window: &Window) -> f64 {
    let w: *mut AnyObject = window.ns_window().cast();
    if w.is_null() {
        return 0.0;
    }
    unsafe {
        // Only native full screen puts the title bar over the content.
        // NSWindowStyleMaskFullScreen is 1 << 14.
        let mask: usize = msg_send![w, styleMask];
        if mask & (1 << 14) == 0 {
            return 0.0;
        }
        // In full screen AppKit moves the title bar into a window of its own. It slides down
        // from above the screen together with the menu bar. Its bottom edge tells how far the
        // bars reach over this window: 0 while hidden, their full height when shown.
        let button: *mut AnyObject = msg_send![w, standardWindowButton: 0isize];
        if !button.is_null() {
            let parent: *mut AnyObject = msg_send![button, superview];
            let titlebar: *mut AnyObject = if parent.is_null() { std::ptr::null_mut() } else { msg_send![parent, superview] };
            if !titlebar.is_null() {
                let host: *mut AnyObject = msg_send![titlebar, window];
                if !host.is_null() && host != w {
                    let origin = NSPoint::new(0.0, 0.0);
                    let inside: NSPoint = msg_send![titlebar, convertPoint: origin, toView: std::ptr::null_mut::<AnyObject>()];
                    let on_screen: NSPoint = msg_send![host, convertPointToScreen: inside];
                    let frame: NSRect = msg_send![w, frame];
                    return (frame.origin.y + frame.size.height - on_screen.y).max(0.0);
                }
            }
        }
        // Fallback: older macOS keeps the title bar in the window itself.
        let view: *mut AnyObject = msg_send![w, contentView];
        if view.is_null() {
            return 0.0;
        }
        let known: bool = msg_send![view, respondsToSelector: sel!(safeAreaInsets)];
        let bounds: NSRect = msg_send![view, bounds];
        // The content layout rect is what is not covered by the title bar.
        let layout: NSRect = msg_send![w, contentLayoutRect];
        let mut inset = (bounds.size.height - layout.size.height).max(0.0);
        // Newer macOS also reports the covered part as a safe area inset.
        if known {
            let safe: NSEdgeInsets = msg_send![view, safeAreaInsets];
            inset = inset.max(safe.top);
        }
        inset
    }
}

/// Whether the page is making sound, in any of its frames. WebKit has no public call for this
/// or for muting, so these are the ones Safari uses. Each is checked for first.
pub fn playing(view: &WebView) -> bool {
    let v = view.webview();
    unsafe {
        let known: bool = msg_send![&*v, respondsToSelector: sel!(_isPlayingAudio)];
        if !known {
            return false;
        }
        let on: bool = msg_send![&*v, _isPlayingAudio];
        on
    }
}

pub fn set_muted(view: &WebView, on: bool) {
    let v = view.webview();
    unsafe {
        let known: bool = msg_send![&*v, respondsToSelector: sel!(_setPageMuted:)];
        if known {
            // 1 means "audio muted", 0 means nothing is.
            let _: () = msg_send![&*v, _setPageMuted: usize::from(on)];
        }
    }
}

/// Puts a page under the toolbar, so suggestions can hang over it.
pub fn lower(view: &WebView) {
    let v = view.webview();
    unsafe {
        let parent: *mut AnyObject = msg_send![&*v, superview];
        // -1 is "below"; no neighbour means below everything.
        let _: () = msg_send![parent, addSubview: &*v, positioned: -1isize, relativeTo: std::ptr::null_mut::<AnyObject>()];
    }
}

/// Moves a page above or below the toolbar. It stays put if already there, so it keeps the keyboard.
pub fn stack(page: &WebView, toolbar: &WebView, above: bool) {
    let (p, t) = (page.webview(), toolbar.webview());
    unsafe {
        let parent: *mut AnyObject = msg_send![&*p, superview];
        let views: *mut AnyObject = msg_send![parent, subviews];
        let at: usize = msg_send![views, indexOfObject: &*p];
        let bar: usize = msg_send![views, indexOfObject: &*t];
        if (at > bar) != above {
            let side: isize = if above { 1 } else { -1 };
            let _: () = msg_send![parent, addSubview: &*p, positioned: side, relativeTo: &*t];
        }
    }
}

/// Rounds a page's top left corner, where it meets the side tabs and the top row.
pub fn round_corner(page: &WebView, radius: f64) {
    let v = page.webview();
    unsafe {
        let _: () = msg_send![&*v, setWantsLayer: true];
        let layer: *mut AnyObject = msg_send![&*v, layer];
        // Which corner bit means "top left" depends on whether the view counts from the top.
        let flipped: bool = msg_send![&*v, isFlipped];
        let top_left: usize = if flipped { 1 } else { 4 };
        let _: () = msg_send![layer, setMaskedCorners: top_left];
        let _: () = msg_send![layer, setCornerRadius: radius];
        let _: () = msg_send![layer, setMasksToBounds: radius > 0.0];
    }
}

/// Without an Edit menu, Cmd+C, V, X and A do nothing on macOS.
pub fn menu() -> Result<muda::Menu, muda::Error> {
    use muda::accelerator::{Accelerator, Code, Modifiers};
    use muda::{Menu, MenuItem, PredefinedMenuItem as P, Submenu};
    let app = Submenu::with_items("Butterfly", true, &[&P::hide(None), &P::separator(), &P::quit(None)])?;
    let edit = Submenu::with_items("Edit", true, &[&P::undo(None), &P::redo(None), &P::separator(), &P::cut(None), &P::copy(None), &P::paste(None), &P::select_all(None)])?;
    // Each id is the name of the shortcut it stands for.
    let item = |id: &str, label: &str, keys: Modifiers, code: Code| MenuItem::with_id(id, label, true, Some(Accelerator::new(Some(keys), code)));
    let file = Submenu::with_items("File", true, &[
        &item("t", "New Tab", Modifiers::SUPER, Code::KeyT),
        &item("n", "New Window", Modifiers::SUPER, Code::KeyN),
        &item("reopen", "Reopen Closed Tab", Modifiers::SUPER | Modifiers::SHIFT, Code::KeyT),
        &item("w", "Close Tab", Modifiers::SUPER, Code::KeyW),
    ])?;
    let menu = Menu::with_items(&[&app, &file, &edit])?;
    menu.init_for_nsapp();
    Ok(menu)
}
