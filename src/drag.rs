//! One program owns every window, so a tab can move between them with its live page.
use super::*;
use std::time::{Duration, Instant};
use tao::event_loop::EventLoopWindowTarget;

/// Everything that belongs to one browser window.
pub struct Win {
    pub key: u32,
    pub window: Window,
    pub toolbar: WebView,
    pub popup: Option<(WebView, Window)>,
    /// Live pages, least recently used first. The last one is on screen.
    pub views: Vec<(u32, WebView)>,
    pub tabs: Vec<Tab>,
    pub active: usize,
    pub menu: bool,
    pub section: String,
    pub full: bool,
    /// How tall the toolbar must be to show suggestions; 0 when there are none.
    pub dropped: f64,
    /// A login waiting for "Save password", and which saved one to fill next.
    pub pending: Option<passwords::Login>,
    pub next_fill: usize,
    /// The page that last opened the password panel by itself.
    pub asked: String,
    /// Until then the previous page stays under the new one.
    pub held: Option<Instant>,
}

impl Win {
    /// A window with no tabs yet.
    pub fn new(target: &EventLoopWindowTarget<Msg>, proxy: &EventLoopProxy<Msg>, key: u32, cfg: &Value) -> Result<Win, Box<dyn std::error::Error>> {
        let window = WindowBuilder::new()
            .with_title("Butterfly")
            // Linux keeps its own title bar, so the window can be moved and resized.
            .with_decorations(!cfg!(windows))
            .with_inner_size(LogicalSize::new(1100.0, 750.0));
        // On a Mac, keep the real red, yellow and green buttons over the tab strip.
        #[cfg(target_os = "macos")]
        let window = {
            use tao::platform::macos::WindowBuilderExtMacOS;
            window.with_titlebar_transparent(true).with_fullsize_content_view(true).with_title_hidden(true)
        };
        let window = window.build(target)?;
        window.set_background_color(Some(backdrop(&window, cfg)));
        #[cfg(windows)]
        {
            use tao::platform::windows::{IconExtWindows, WindowExtWindows};
            // 1 is the icon build.rs puts in the program.
            if let Ok(icon) = tao::window::Icon::from_resource(1, None) {
                window.set_window_icon(Some(icon.clone()));
                window.set_taskbar_icon(Some(icon));
            }
        }
        #[cfg(windows)]
        {
            use tao::platform::windows::WindowExtWindows;
            #[link(name = "dwmapi")]
            extern "system" {
                fn DwmSetWindowAttribute(window: *mut std::ffi::c_void, attribute: u32, value: *const u32, size: u32) -> i32;
            }
            // 33 is the corner preference and 2 is "round". Older Windows ignores it.
            unsafe { DwmSetWindowAttribute(window.hwnd() as _, 33, &2, 4) };
        }
        let tx = Tx { proxy: proxy.clone(), from: key };
        let toolbar = chrome(&window, &tx, layout(&window).0, "", backdrop(&window, cfg))?;
        #[cfg(windows)]
        if let Err(e) = context::attach(&toolbar, &tx) {
            eprintln!("the right-click menu is unavailable: {e}");
        }
        Ok(Win {
            key, window, toolbar, popup: None, views: Vec::new(), tabs: Vec::new(), active: 0, menu: false,
            section: String::new(), full: false, dropped: 0.0, pending: None, next_fill: 0, asked: String::new(), held: None,
        })
    }

    fn script(&self, js: &str) {
        if let Err(e) = self.toolbar.evaluate_script(js) {
            eprintln!("webview error: {e}");
        }
    }
}

/// A tab being dragged after it has been pulled off its strip.
pub struct Drag {
    tab: u32,
    /// The window that holds the tab right now.
    win: u32,
    /// That window holds only this tab and is following the mouse.
    floating: bool,
    last: Instant,
}

/// Height of the tab strip, and where the mouse holds a window that follows it.
const STRIP: f64 = 36.0;
const GRAB: (f64, f64) = (110.0, 18.0);

/// Which place in the strip is under x. Matches the widths in toolbar.html.
pub fn slot(x: f64, width: f64, count: usize) -> usize {
    let tab = ((width - 170.0) / count.max(1) as f64).clamp(1.0, 212.0);
    (((x - 8.0) / tab).max(0.0) as usize).min(count.saturating_sub(1))
}

/// Mouse position on screen, and whether the main button is still held.
#[cfg(windows)]
fn mouse() -> Option<(i32, i32, bool)> {
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
    use windows::Win32::UI::WindowsAndMessaging::{GetCursorPos, GetSystemMetrics, SM_SWAPBUTTON};
    let mut at = Default::default();
    unsafe {
        GetCursorPos(&mut at).ok()?;
        let main = if GetSystemMetrics(SM_SWAPBUTTON) != 0 { VK_RBUTTON } else { VK_LBUTTON };
        Some((at.x, at.y, GetAsyncKeyState(main.0 as i32) < 0))
    }
}

/// How many windows are in front of this one, to pick the top one where two overlap.
#[cfg(windows)]
pub(super) fn depth(window: &Window) -> usize {
    use tao::platform::windows::WindowExtWindows;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{GetWindow, GW_HWNDPREV};
    let first = HWND(window.hwnd() as _);
    std::iter::successors(Some(first), |h| unsafe { GetWindow(*h, GW_HWNDPREV).ok() }).take(5000).count()
}
/// macOS lists its windows from front to back.
#[cfg(target_os = "macos")]
pub(super) fn depth(window: &Window) -> usize {
    use tao::platform::macos::WindowExtMacOS;
    let target = window.ns_window() as usize;
    unsafe {
        let Some(cls) = objc2::runtime::AnyClass::get(c"NSApplication") else { return 0 };
        let app: *mut objc2::runtime::AnyObject = objc2::msg_send![cls, sharedApplication];
        if app.is_null() {
            return 0;
        }
        let list: *mut objc2::runtime::AnyObject = objc2::msg_send![app, orderedWindows];
        if list.is_null() {
            return 0;
        }
        let count: usize = objc2::msg_send![list, count];
        for i in 0..count {
            let w: *mut objc2::runtime::AnyObject = objc2::msg_send![list, objectAtIndex: i];
            if w as usize == target {
                return i;
            }
        }
        0
    }
}
#[cfg(not(any(windows, target_os = "macos")))]
pub(super) fn depth(_: &Window) -> usize {
    0
}

/// Where along a window's strip the mouse is, or None when it is not on the strip.
/// Top tabs use the top row (x); side tabs use the left column (y).
fn over(window: &Window, at: (i32, i32), slack: f64) -> Option<f64> {
    if window.is_minimized() {
        return None;
    }
    let origin = window.inner_position().ok()?;
    let scale = window.scale_factor();
    let (x, y) = ((at.0 - origin.x) as f64 / scale, (at.1 - origin.y) as f64 / scale);
    let size = window.inner_size();
    let (width, height) = (size.width as f64 / scale, size.height as f64 / scale);
    if side() > 0.0 {
        return (x >= -slack && x <= side() + slack && y >= -slack && y <= height + slack).then_some(y);
    }
    (x >= -slack && x <= width + slack && y >= -slack && y <= STRIP + slack).then_some(x)
}

/// Which place in a window's strip is at `pos` (x for top tabs, y for side tabs).
fn place_in(w: &Win, pos: f64, extra: usize) -> usize {
    let count = w.tabs.len() + extra;
    if side() > 0.0 {
        // Side tabs start under the traffic lights on a Mac, or at the sidebar padding.
        let top = if cfg!(target_os = "macos") { 40.0 } else { 12.0 };
        let row = 40.0;
        (((pos - top) / row).max(0.0) as usize).min(count.saturating_sub(1))
    } else {
        let width = w.window.inner_size().width as f64 / w.window.scale_factor();
        slot(pos, width, count)
    }
}

fn follow(window: &Window, at: (i32, i32)) {
    let scale = window.scale_factor();
    window.set_outer_position(dpi::PhysicalPosition::new(at.0 - (GRAB.0 * scale) as i32, at.1 - (GRAB.1 * scale) as i32));
}

/// Moves a tab to another window. Its page moves too, so nothing reloads.
fn transfer(wins: &mut Vec<Win>, proxy: &EventLoopProxy<Msg>, tab: u32, from: u32, to: u32, place: usize) {
    let index = |wins: &[Win], key| wins.iter().position(|w| w.key == key);
    let (Some(f), Some(t)) = (index(wins, from), index(wins, to)) else { return };
    let Some(i) = wins[f].tabs.iter().position(|x| x.id == tab) else { return };
    let select = |key, i: usize| {
        let _ = proxy.send_event(Msg::From(key, Box::new(Msg::Command(format!("sel:{i}")))));
    };
    if let Some(v) = wins[f].views.iter().position(|v| v.0 == tab) {
        let (id, view) = wins[f].views.remove(v);
        #[cfg(windows)]
        {
            use tao::platform::windows::WindowExtWindows;
            if let Err(e) = view.reparent(wins[t].window.hwnd() as _) {
                eprintln!("could not move the page: {e}");
            }
        }
        #[cfg(target_os = "macos")]
        {
            use tao::platform::macos::WindowExtMacOS;
            use wry::WebViewExtMacOS;
            if let Err(e) = view.reparent(wins[t].window.ns_window() as *mut _) {
                eprintln!("could not move the page: {e}");
            }
        }
        wins[t].views.push((id, view));
    }
    let moved = wins[f].tabs.remove(i);
    let place = place.min(wins[t].tabs.len());
    wins[t].tabs.insert(place, moved);
    wins[t].active = place;
    select(to, place);
    let source = &mut wins[f];
    if source.tabs.is_empty() {
        // The page has left, so closing the window can't destroy it.
        wins.remove(f);
    } else {
        if i < source.active || source.active == source.tabs.len() {
            source.active -= 1;
        }
        select(from, source.active);
    }
}

/// Gives the dragged tab a window of its own under the mouse.
fn float(d: &mut Drag, wins: &mut Vec<Win>, target: &EventLoopWindowTarget<Msg>, proxy: &EventLoopProxy<Msg>, next_id: &mut u32, cfg: &Value, at: (i32, i32)) {
    float_live(d, wins, target, proxy, next_id, cfg, at);
    if let Some(w) = wins.iter().find(|w| w.key == d.win) {
        // The window the tab left takes focus as it shows its next tab. Stay above it until the drop.
        w.window.set_focus();
        w.script("window.release&&release()");
    }
}

/// Like `float`, but leaves the keyboard where it is, so a pointer drag keeps its events.
fn float_live(d: &mut Drag, wins: &mut Vec<Win>, target: &EventLoopWindowTarget<Msg>, proxy: &EventLoopProxy<Msg>, next_id: &mut u32, cfg: &Value, at: (i32, i32)) {
    let Some(home) = wins.iter().position(|w| w.key == d.win) else { return };
    if wins[home].tabs.len() > 1 {
        let new = match Win::new(target, proxy, *next_id, cfg) {
            Ok(new) => new,
            Err(e) => return eprintln!("could not open window: {e}"),
        };
        *next_id += 1;
        let key = new.key;
        if !wins[home].window.is_maximized() {
            new.window.set_inner_size(wins[home].window.inner_size());
        }
        follow(&new.window, at);
        new.window.set_always_on_top(true);
        wins.push(new);
        transfer(wins, proxy, d.tab, d.win, key, 0);
        d.win = key;
    } else {
        let Some(w) = wins.iter().find(|w| w.key == d.win) else { return };
        w.window.set_maximized(false);
        follow(&w.window, at);
        w.window.set_always_on_top(true);
    }
    d.floating = true;
}

/// Called when the toolbar reports a tab pulled off its strip on Windows.
#[cfg(windows)]
pub fn start(tab: u32, win: u32, wins: &mut Vec<Win>, target: &EventLoopWindowTarget<Msg>, proxy: &EventLoopProxy<Msg>, next_id: &mut u32, cfg: &Value) -> Option<Drag> {
    let (x, y, _) = mouse()?;
    let mut d = Drag { tab, win, floating: false, last: Instant::now() };
    float(&mut d, wins, target, proxy, next_id, cfg, (x, y));
    Some(d)
}

/// Follows the mouse until the button is let go.
#[cfg(windows)]
pub fn tick(drag: &mut Option<Drag>, wins: &mut Vec<Win>, target: &EventLoopWindowTarget<Msg>, proxy: &EventLoopProxy<Msg>, next_id: &mut u32, cfg: &Value) {
    let Some(d) = drag else { return };
    if d.last.elapsed() < Duration::from_millis(10) {
        return;
    }
    d.last = Instant::now();
    let held = mouse().filter(|m| m.2);
    let home = wins.iter().position(|w| w.key == d.win);
    let (Some((x, y, _)), Some(home)) = (held, home) else {
        wins.iter().for_each(|w| w.script("window.release&&release()"));
        if let Some(i) = home {
            wins[i].window.set_always_on_top(false);
            wins[i].window.set_focus();
        }
        *drag = None;
        return;
    };
    let at = (x, y);
    let (tab, win) = (d.tab, d.win);
    // Still on the strip it belongs to: slide along it.
    if !d.floating {
        if let Some(pos) = over(&wins[home].window, at, 24.0) {
            let w = &mut wins[home];
            let Some(from) = w.tabs.iter().position(|t| t.id == tab) else { return };
            let to = place_in(w, pos, 0);
            if move_tab(&mut w.tabs, from, to) {
                w.active = to;
                let _ = proxy.send_event(Msg::From(win, Box::new(Msg::Command(format!("sel:{to}")))));
            }
            w.script(&format!("window.hold&&hold({tab},{pos})"));
            return;
        }
    }
    // Over another window's strip: join it.
    let other = wins.iter().filter(|w| w.key != win)
        .filter_map(|w| over(&w.window, at, 8.0).map(|pos| (depth(&w.window), w.key, place_in(w, pos, 1))))
        .min_by_key(|found| found.0);
    if let Some((_, key, place)) = other {
        wins[home].script("window.release&&release()");
        transfer(wins, proxy, tab, win, key, place);
        d.win = key;
        d.floating = false;
        if let Some(w) = wins.iter().find(|w| w.key == key) {
            w.window.set_focus();
        }
    } else if d.floating {
        follow(&wins[home].window, at);
    } else {
        float(d, wins, target, proxy, next_id, cfg, at);
    }
}

/// Starts a live drag on Mac and Linux. The toolbar keeps sending the mouse position.
#[cfg(not(windows))]
pub fn begin(tab: u32, src: u32, at: (i32, i32), wins: &mut Vec<Win>, target: &EventLoopWindowTarget<Msg>, proxy: &EventLoopProxy<Msg>, next_id: &mut u32, cfg: &Value) -> Option<Drag> {
    let home = wins.iter().position(|w| w.key == src)?;
    if !wins[home].tabs.iter().any(|t| t.id == tab) {
        return None;
    }
    let mut d = Drag { tab, win: src, floating: false, last: Instant::now() };
    float_live(&mut d, wins, target, proxy, next_id, cfg, at);
    Some(d)
}

/// Moves the dragged tab with the mouse, and joins another window when over its strip.
#[cfg(not(windows))]
pub fn moved(d: &mut Drag, at: (i32, i32), wins: &mut Vec<Win>, target: &EventLoopWindowTarget<Msg>, proxy: &EventLoopProxy<Msg>, next_id: &mut u32, cfg: &Value) {
    let Some(home) = wins.iter().position(|w| w.key == d.win) else { return };
    let (tab, win) = (d.tab, d.win);
    // Back on the strip it belongs to: slide along it.
    if !d.floating {
        if let Some(pos) = over(&wins[home].window, at, 24.0) {
            let w = &mut wins[home];
            let Some(from) = w.tabs.iter().position(|t| t.id == tab) else { return };
            let to = place_in(w, pos, 0);
            if move_tab(&mut w.tabs, from, to) {
                w.active = to;
                let _ = proxy.send_event(Msg::From(win, Box::new(Msg::Command(format!("sel:{to}")))));
            }
            w.script(&format!("window.hold&&hold({tab},{pos})"));
            return;
        }
    }
    // Over another window's strip: join it.
    let other = wins.iter().filter(|w| w.key != win)
        .filter_map(|w| over(&w.window, at, 10.0).map(|pos| (depth(&w.window), w.key, place_in(w, pos, 1))))
        .min_by_key(|found| found.0);
    if let Some((_, key, place)) = other {
        if let Some(w) = wins.iter().find(|w| w.key == win) {
            w.script("window.release&&release()");
        }
        if let Some(w) = wins.iter().find(|w| w.key == key) {
            w.window.set_always_on_top(false);
        }
        transfer(wins, proxy, tab, win, key, place);
        d.win = key;
        d.floating = false;
        if let Some(w) = wins.iter().find(|w| w.key == key) {
            w.script(&format!("window.hold&&hold({tab},0)"));
        }
    } else if d.floating {
        if let Some(w) = wins.iter().find(|w| w.key == win) {
            follow(&w.window, at);
        }
    } else {
        float_live(d, wins, target, proxy, next_id, cfg, at);
    }
}

/// Lets go of the dragged tab where it is.
#[cfg(not(windows))]
pub fn end(d: Drag, at: Option<(i32, i32)>, wins: &mut Vec<Win>, proxy: &EventLoopProxy<Msg>) {
    if let (Some(at), Some(w)) = (at, wins.iter().find(|w| w.key == d.win)) {
        if d.floating {
            follow(&w.window, at);
        }
    }
    for w in wins.iter() {
        w.script("window.release&&release()");
    }
    if let Some(w) = wins.iter().find(|w| w.key == d.win) {
        w.window.set_always_on_top(false);
        w.window.set_focus();
        let _ = proxy.send_event(Msg::From(w.key, Box::new(Msg::Refresh(false))));
    }
}
