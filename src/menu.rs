//! Butterfly's own right-click menu on macOS and Linux. A page script asks for it;
//! Butterfly draws it in its menu window and carries out the pick.
use super::*;
use std::cell::RefCell;

/// Row and separator heights, matching .cm in toolbar.html.
const ROW: f64 = 30.0;
const LINE: f64 = 9.0;

struct Open {
    seq: u32,
    /// The window showing it.
    window: u32,
    from_toolbar: bool,
    /// Where the mouse was, in screen pixels.
    at: (i32, i32),
    items: String,
    height: f64,
    wide: bool,
    /// The link under the mouse, for "Open link in new tab" and "Copy link address".
    link: String,
}

thread_local! {
    static OPEN: RefCell<Option<Open>> = Default::default();
}

/// How tall the popup window must be, and whether it needs room for a submenu.
fn measure(items: &[Value]) -> (f64, bool) {
    let tall = |list: &[Value]| 10.0 + list.iter().map(|i| if i.is_null() { LINE } else { ROW }).sum::<f64>();
    let (mut height, mut wide, mut top) = (tall(items), false, 0.0);
    for item in items {
        if let Some(sub) = item[5].as_array().filter(|s| !s.is_empty()) {
            height = height.max(top + tall(sub));
            wide = true;
        }
        top += if item.is_null() { LINE } else { ROW };
    }
    // Room around the panel for its shadow.
    (height + 28.0, wide)
}

/// Starts a menu for a window at a screen pixel. The caller opens the menu window.
pub fn open(window: u32, at: (i32, i32), items: Vec<Value>, link: String) -> u32 {
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);
    let seq = NEXT.fetch_add(1, Ordering::Relaxed);
    let (height, wide) = measure(&items);
    OPEN.with(|o| *o.borrow_mut() = Some(Open { seq, window, from_toolbar: false, at, items: Value::from(items).to_string(), height, wide, link }));
    seq
}

pub fn is_open(window: u32) -> bool {
    OPEN.with(|o| o.borrow().as_ref().is_some_and(|open| open.window == window))
}

pub fn from_toolbar() -> bool {
    OPEN.with(|o| o.borrow().as_ref().is_some_and(|open| open.from_toolbar))
}

pub fn cancel(window: u32) {
    if is_open(window) {
        OPEN.with(|o| *o.borrow_mut() = None);
    }
}

/// Closes the menu and says what the pick asks for. None if the menu is no longer open.
pub fn choose(seq: u32, command: &str) -> Option<CtxAct> {
    if !OPEN.with(|o| o.borrow().as_ref().is_some_and(|open| open.seq == seq)) {
        return None;
    }
    let open = OPEN.with(|o| o.borrow_mut().take())?;
    Some(match command {
        "back" | "forward" | "reload" | "mark" => CtxAct::Command(command.to_string()),
        "selectall" => CtxAct::SelectAll,
        "devtools" | "inspect" => CtxAct::Devtools,
        "openlink" => CtxAct::Open(open.link),
        "copylink" => CtxAct::CopyLink(open.link),
        _ => CtxAct::Nothing,
    })
}

/// Puts the popup window at the mouse, and returns the script that fills it.
pub fn place(owner: &Window, pop: &Window) -> Option<String> {
    OPEN.with(|o| {
        let o = o.borrow();
        let open = o.as_ref()?;
        let scale = owner.scale_factor();
        let width = if open.wide { 532.0 } else { 288.0 };
        let mut height = open.height;
        let (x, y) = open.at;
        // Near the right or bottom edge of the screen it opens the other way.
        let (mut flip_x, mut flip_y) = (false, false);
        if let Some(screen) = owner.current_monitor() {
            let (origin, size) = (screen.position(), screen.size());
            height = height.min(size.height as f64 / scale);
            flip_x = x as f64 + (width - 14.0) * scale > (origin.x + size.width as i32) as f64;
            flip_y = y as f64 + (height - 6.0) * scale > (origin.y + size.height as i32) as f64;
        }
        let left = x - ((if flip_x { width - 14.0 } else { 14.0 }) * scale) as i32;
        let top = y - ((if flip_y { height - 22.0 } else { 6.0 }) * scale) as i32;
        pop.set_inner_size(LogicalSize::new(width, height));
        pop.set_outer_position(dpi::PhysicalPosition::new(left, top));
        Some(format!("showContext({},{},{flip_x},{flip_y})", open.seq, open.items))
    })
}
