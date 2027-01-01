//! The few things macOS needs that Windows does differently.
use objc2::{msg_send, runtime::AnyObject, sel};
use wry::{WebView, WebViewExtMacOS};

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
