//! The right-click menu. The engine says what is in it and carries out the pick; Butterfly only draws it.
use super::*;
use std::cell::RefCell;
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use windows_core::{Interface, BOOL, PWSTR};

/// Row and separator heights, matching .cm in toolbar.html.
const ROW: f64 = 30.0;
const LINE: f64 = 9.0;
/// Butterfly's own "Inspect element" entry, used when the engine leaves that entry out.
const INSPECT: i32 = -1001;

/// The menu that is waiting for a pick.
struct Open {
    seq: u32,
    /// The window showing it; 0 until the event loop has taken it.
    window: u32,
    from_toolbar: bool,
    args: ICoreWebView2ContextMenuRequestedEventArgs,
    deferral: ICoreWebView2Deferral,
    /// Where the mouse was, in screen pixels.
    at: (i32, i32),
    items: String,
    height: f64,
    wide: bool,
    /// The engine's "Print" entry, which Butterfly carries out itself.
    print: Option<i32>,
}

thread_local! {
    static OPEN: RefCell<Option<Open>> = Default::default();
}

pub fn attach(view: &WebView, proxy: &Tx) -> windows_core::Result<()> {
    let proxy = proxy.clone();
    let handler = webview2_com::ContextMenuRequestedEventHandler::create(Box::new(move |_, args| {
        let Some(args) = args else { return Ok(()) };
        finish(None);
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);
        let seq = NEXT.fetch_add(1, Ordering::Relaxed);
        let (items, height, wide, print, deferral) = unsafe {
            let list = args.MenuItems()?;
            let items = read(&list)?;
            let print = print_command(&list)?;
            if items.is_empty() {
                return Ok(());
            }
            let (height, wide) = measure(&items);
            args.SetHandled(true)?;
            (Value::from(items).to_string(), height, wide, print, args.GetDeferral()?)
        };
        let mut at = Default::default();
        let _ = unsafe { windows::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut at) };
        let open = Open { seq, window: 0, from_toolbar: false, args, deferral, at: (at.x, at.y), items, height, wide, print };
        OPEN.with(|o| *o.borrow_mut() = Some(open));
        let _ = proxy.send_event(Msg::Context(seq));
        Ok(())
    }));
    unsafe { view.controller().CoreWebView2()?.cast::<ICoreWebView2_11>()?.add_ContextMenuRequested(&handler, &mut Default::default()) }
}

/// Each entry is null for a separator, or [label, shortcut, command, enabled, checked, submenu].
unsafe fn read(list: &ICoreWebView2ContextMenuItemCollection) -> windows_core::Result<Vec<Value>> {
    let mut count = 0;
    list.Count(&mut count)?;
    let mut out = Vec::new();
    let mut has_inspect = false;
    for i in 0..count {
        let item = list.GetValueAtIndex(i)?;
        let mut kind = COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND::default();
        item.Kind(&mut kind)?;
        if kind == COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SEPARATOR {
            out.push(Value::Null);
            continue;
        }
        let (mut label, mut keys, mut name) = (PWSTR::null(), PWSTR::null(), PWSTR::null());
        item.Label(&mut label)?;
        item.ShortcutKeyDescription(&mut keys)?;
        item.Name(&mut name)?;
        let name = webview2_com::take_pwstr(name);
        let mut label = webview2_com::take_pwstr(label);
        if name == "inspect" {
            has_inspect = true;
            label = "Inspect element".into();
        }
        let mut id = 0;
        item.CommandId(&mut id)?;
        let (mut on, mut checked) = (BOOL::default(), BOOL::default());
        item.IsEnabled(&mut on)?;
        item.IsChecked(&mut checked)?;
        let sub = if kind == COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SUBMENU { read(&item.Children()?)? } else { Vec::new() };
        out.push(serde_json::json!([label, webview2_com::take_pwstr(keys), id, on.as_bool(), checked.as_bool(), sub]));
    }
    if !out.is_empty() && !has_inspect {
        out.push(Value::Null);
        out.push(serde_json::json!(["Inspect element", "", INSPECT, true, false, []]));
    }
    Ok(out)
}

/// The number of the engine's own "Print" entry, if this menu has one.
unsafe fn print_command(list: &ICoreWebView2ContextMenuItemCollection) -> windows_core::Result<Option<i32>> {
    let mut count = 0;
    list.Count(&mut count)?;
    for i in 0..count {
        let item = list.GetValueAtIndex(i)?;
        let mut name = PWSTR::null();
        item.Name(&mut name)?;
        if webview2_com::take_pwstr(name) == "print" {
            let mut id = 0;
            item.CommandId(&mut id)?;
            return Ok(Some(id));
        }
    }
    Ok(None)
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

/// Gives the menu to a window. False if a newer one has replaced it.
pub fn claim(seq: u32, window: u32, from_toolbar: bool) -> bool {
    OPEN.with(|o| match o.borrow_mut().as_mut() {
        Some(open) if open.seq == seq => {
            (open.window, open.from_toolbar) = (window, from_toolbar);
            true
        }
        _ => false,
    })
}

pub fn is_open(window: u32) -> bool {
    OPEN.with(|o| o.borrow().as_ref().is_some_and(|open| open.window == window))
}

pub fn from_toolbar() -> bool {
    OPEN.with(|o| o.borrow().as_ref().is_some_and(|open| open.from_toolbar))
}

/// Says what the caller has to do for this pick. None if the engine carries it out itself.
pub fn choose(seq: u32, command: &str) -> Option<CtxAct> {
    let id = command.parse::<i32>().ok()?;
    let print = OPEN.with(|o| o.borrow().as_ref().filter(|open| open.seq == seq).map(|open| open.print == Some(id)))?;
    if id == INSPECT {
        finish(None);
        return Some(CtxAct::Devtools);
    }
    // Telling the engine nothing was picked stops its own print window.
    finish((!print).then_some(id));
    print.then_some(CtxAct::Print)
}

pub fn cancel(window: u32) {
    if is_open(window) {
        finish(None);
    }
}

/// The engine waits until it hears back, so every menu must end here.
fn finish(command: Option<i32>) {
    let Some(open) = OPEN.with(|o| o.borrow_mut().take()) else { return };
    let done = unsafe {
        command.map_or(Ok(()), |id| open.args.SetSelectedCommandId(id)).and_then(|_| open.deferral.Complete())
    };
    if let Err(e) = done {
        eprintln!("could not close the right-click menu: {e}");
    }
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
