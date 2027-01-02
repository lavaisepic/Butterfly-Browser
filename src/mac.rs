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

/// Shows the menu window without taking the keyboard from the window it belongs to.
pub fn show_popup(window: &Window) {
    let w: *mut AnyObject = window.ns_window().cast();
    if w.is_null() {
        return;
    }
    unsafe {
        let _: () = msg_send![w, orderFront: std::ptr::null_mut::<AnyObject>()];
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

/// The macOS menu bar: the app menu plus the menus other browsers have.
/// Each id is a shortcut name that main.rs turns into a command.
/// Hidden passwords and autofill have no place on macOS.
pub fn menu() -> Result<muda::Menu, muda::Error> {
    use muda::accelerator::{Accelerator, Code, Modifiers};
    use muda::{Menu, MenuItem, PredefinedMenuItem as P, Submenu};
    // An item with no shortcut passes None.
    let item = |id: &str, label: &str, keys: Option<(Modifiers, Code)>| {
        MenuItem::with_id(id, label, true, keys.map(|(mods, code)| Accelerator::new(Some(mods), code)))
    };
    let app = Submenu::with_items("Butterfly", true, &[
        &P::about(Some("About Butterfly"), None),
        &item("updates", "Check for Updates…", None),
        &item("whatsnew", "What's New…", None),
        &P::separator(),
        &item(",", "Settings…", Some((Modifiers::SUPER, Code::Comma))),
        &item("welcome", "Welcome…", None),
        &P::separator(),
        &P::services(Some("Services")),
        &P::separator(),
        &P::hide(Some("Hide Butterfly")),
        &P::hide_others(Some("Hide Others")),
        &P::show_all(Some("Show All")),
        &P::separator(),
        &P::quit(Some("Quit Butterfly")),
    ])?;
    let file = Submenu::with_items("File", true, &[
        &item("n", "New Window", Some((Modifiers::SUPER, Code::KeyN))),
        &item("t", "New Tab", Some((Modifiers::SUPER, Code::KeyT))),
        &item("private", "New Private Window", Some((Modifiers::SUPER | Modifiers::SHIFT, Code::KeyN))),
        &item("reopen", "Reopen Closed Tab", Some((Modifiers::SUPER | Modifiers::SHIFT, Code::KeyT))),
        &P::separator(),
        &item("l", "Open Address…", Some((Modifiers::SUPER, Code::KeyL))),
        &P::separator(),
        &item("w", "Close Tab", Some((Modifiers::SUPER, Code::KeyW))),
        &item("closewin", "Close Window", Some((Modifiers::SUPER | Modifiers::SHIFT, Code::KeyW))),
        &P::separator(),
        &item("p", "Print…", Some((Modifiers::SUPER, Code::KeyP))),
    ])?;
    let edit = Submenu::with_items("Edit", true, &[
        &P::undo(None),
        &P::redo(None),
        &P::separator(),
        &P::cut(None),
        &P::copy(None),
        &P::paste(None),
        &P::select_all(None),
        &P::separator(),
        &item("f", "Find on Page…", Some((Modifiers::SUPER, Code::KeyF))),
        &item("findnext", "Find Next", Some((Modifiers::SUPER, Code::KeyG))),
        &item("findprev", "Find Previous", Some((Modifiers::SUPER | Modifiers::SHIFT, Code::KeyG))),
    ])?;
    let view = Submenu::with_items("View", true, &[
        &item("vtabs", "Show Tabs in Sidebar", None),
        &P::separator(),
        &item("back", "Back", Some((Modifiers::SUPER, Code::BracketLeft))),
        &item("forward", "Forward", Some((Modifiers::SUPER, Code::BracketRight))),
        &item("r", "Reload Page", Some((Modifiers::SUPER, Code::KeyR))),
        &item("home", "Home", Some((Modifiers::SUPER | Modifiers::SHIFT, Code::KeyH))),
        &P::separator(),
        &item("zoomin", "Zoom In", Some((Modifiers::SUPER, Code::Equal))),
        &item("zoomout", "Zoom Out", Some((Modifiers::SUPER, Code::Minus))),
        &item("zoomreset", "Actual Size", Some((Modifiers::SUPER, Code::Digit0))),
        &P::separator(),
        &item("inspect", "Web Inspector", Some((Modifiers::SUPER | Modifiers::ALT, Code::KeyI))),
        &item("jsconsole", "JavaScript Console", Some((Modifiers::SUPER | Modifiers::ALT, Code::KeyJ))),
        &item("inspectel", "Inspect Element", Some((Modifiers::SUPER | Modifiers::ALT, Code::KeyC))),
        &P::separator(),
        &P::fullscreen(None),
    ])?;
    let history = Submenu::with_items("History", true, &[
        &item("hback", "Back", Some((Modifiers::SUPER, Code::BracketLeft))),
        &item("hforward", "Forward", Some((Modifiers::SUPER, Code::BracketRight))),
        &P::separator(),
        &item("h", "Show All History", Some((Modifiers::SUPER, Code::KeyY))),
        &item("j", "Downloads", Some((Modifiers::SUPER | Modifiers::SHIFT, Code::KeyJ))),
        &P::separator(),
        &item("clearhistory", "Clear History…", None),
    ])?;
    let bookmarks = Submenu::with_items("Bookmarks", true, &[
        &item("d", "Bookmark This Page", Some((Modifiers::SUPER, Code::KeyD))),
        &item("markall", "Bookmark All Tabs", None),
        &item("vpinpage", "Pin This Page to Sidebar", None),
        &P::separator(),
        &item("bookbar", "Show Bookmarks Bar", None),
    ])?;
    let tabs = Submenu::with_items("Tabs", true, &[
        &item("tab", "Next Tab", Some((Modifiers::CONTROL, Code::Tab))),
        &item("prev", "Previous Tab", Some((Modifiers::CONTROL | Modifiers::SHIFT, Code::Tab))),
        &P::separator(),
        &item("dupe", "Duplicate Tab", Some((Modifiers::SUPER | Modifiers::SHIFT, Code::KeyD))),
        &item("copyaddr", "Copy Address", None),
        &P::separator(),
        &item("moveleft", "Move Tab Left", None),
        &item("moveright", "Move Tab Right", None),
        &P::separator(),
        &item("closeothers", "Close Other Tabs", None),
        &item("closeabove", "Close Tabs Above", None),
        &item("closebelow", "Close Tabs Below", None),
    ])?;
    let resize = Submenu::with_items("Move & Resize", true, &[
        &item("winleft", "Left Half", None),
        &item("winright", "Right Half", None),
        &item("wintop", "Top Half", None),
        &item("winbottom", "Bottom Half", None),
        &P::separator(),
        &item("rsfill", "Fill", None),
        &item("rscenter", "Center", None),
    ])?;
    let tile = Submenu::with_items("Full Screen Tile", true, &[
        &item("tileleft", "Tile Left", None),
        &item("tileright", "Tile Right", None),
    ])?;
    let window = Submenu::with_items("Window", true, &[
        &P::minimize(None),
        &P::maximize(None),
        &P::separator(),
        &item("winfill", "Fill", None),
        &item("wincenter", "Center", None),
        &resize,
        &tile,
        &P::separator(),
        &item("ontop", "Keep Window on Top", None),
        &P::separator(),
        &P::bring_all_to_front(None),
    ])?;
    let help = Submenu::with_items("Help", true, &[
        &item("shortcuts", "Keyboard Shortcuts", None),
        &item("releasenotes", "What's New", None),
        &item("feedback", "Send Feedback…", None),
        &item("github", "Butterfly on GitHub", None),
    ])?;
    let menu = Menu::with_items(&[&app, &file, &edit, &view, &history, &bookmarks, &tabs, &window, &help])?;
    menu.init_for_nsapp();
    // Makes macOS add its own window list to the Window menu, and the search box to Help.
    window.set_as_windows_menu_for_nsapp();
    help.set_as_help_menu_for_nsapp();
    Ok(menu)
}
