// No extra console window in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

// Much of the code is for Windows features, which other systems skip.
#![cfg_attr(not(windows), allow(dead_code, unused_variables, unused_imports, unused_mut))]

mod passwords;
#[cfg(windows)]
mod signin;
mod store;
mod drag;
#[cfg(windows)]
mod win;
#[cfg(windows)]
mod context;
#[cfg(not(windows))]
mod menu;
#[cfg(windows)]
use context as ctxmenu;
#[cfg(not(windows))]
use menu as ctxmenu;
mod ask;
mod update;
#[cfg(target_os = "macos")]
mod mac;
/// Opens a folder or file with whatever the system uses for it.
const OPENER: &str = if cfg!(windows) { "explorer" } else if cfg!(target_os = "macos") { "open" } else { "xdg-open" };

use std::sync::atomic::{AtomicBool, Ordering};
use tao::{
    dpi::LogicalSize,
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy},
    window::{Window, WindowBuilder},
};
use serde_json::Value;
use wry::{dpi, PageLoadEvent, Rect, WebView, WebViewBuilder};

const START: &str = include_str!("start.html");
const BAR: f64 = 84.0;
/// How long the old page stays underneath while the next one paints.
const HOLD: std::time::Duration = std::time::Duration::from_millis(150);
static BOOKBAR: AtomicBool = AtomicBool::new(false);
/// Width of the side tabs, from Settings.
fn side() -> f64 {
    if cfg!(any(windows, target_os = "macos")) && VTABS.load(Ordering::Relaxed) {
        VTABSW.load(Ordering::Relaxed).clamp(140, 420) as f64
    } else {
        0.0
    }
}
static VTABS: AtomicBool = AtomicBool::new(false);
static VTABSW: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(220);
thread_local!(static CLOSED: std::cell::RefCell<Vec<String>> = Default::default());
/// Height of the rows above the page, without bookmarks. Vertical tabs need only one row.
fn head() -> f64 {
    if side() > 0.0 { 52.0 } else { BAR }
}
fn bar() -> f64 {
    if BOOKBAR.load(Ordering::Relaxed) && side() == 0.0 { head() + 32.0 } else { head() }
}
/// Width of the menu window: the menu plus room for a submenu on its left.
const MENU: f64 = 632.0;
const FONT: &str = include_str!("font.css");
/// Colours, corners and controls shared by every view of our own.
const THEME: &str = include_str!("theme.css");
/// The settings tab is our own UI, so it must never load a web page.
/// Only these exact addresses get the trusted view.
fn internal(url: &str) -> Option<&'static str> {
    ["settings", "history", "downloads", "welcome"].into_iter().find(|p| url.strip_prefix("rusty:") == Some(p))
}

/// Painted before our UI loads, so opening it doesn't flash white.
fn backdrop(window: &Window, cfg: &Value) -> (u8, u8, u8, u8) {
    let theme = text(cfg, "theme", "");
    if theme == "dark" || (theme != "light" && window.theme() == tao::window::Theme::Dark) {
        (13, 15, 20, 255)
    } else {
        (246, 248, 251, 255)
    }
}
#[cfg(windows)]
use wry::{MemoryUsageLevel, WebViewExtWindows};
/// Shortcuts. Web pages can reach this channel too, so it only ever accepts these few keys.
#[cfg(not(target_os = "macos"))]
const KEYS: &str = "addEventListener('keydown',e=>{const k=e.key.toLowerCase();if(e.isTrusted&&e.ctrlKey&&!e.altKey&&!(k==='n'&&(e.shiftKey||e.repeat))&&(['n','t','w','l','tab','h','j','d','f','1','2','3','4','5','6','7','8','9',','].includes(k)||(k==='delete'&&e.shiftKey)||((k==='pageup'||k==='pagedown')&&e.shiftKey))){e.preventDefault();window.ipc.postMessage('key:'+(k==='tab'&&e.shiftKey?'prev':k==='t'&&e.shiftKey?'reopen':k))}},true)";
#[cfg(target_os = "macos")]
const KEYS: &str = "addEventListener('keydown',e=>{if(e.isTrusted&&e.key==='F5'){e.preventDefault();window.ipc.postMessage('key:reload');return}const k=e.key.toLowerCase();if(e.isTrusted&&!(e.repeat&&k==='t')&&(e.ctrlKey||e.metaKey)&&!e.altKey&&!(k==='n'&&(e.shiftKey||e.repeat))&&(['n','t','w','l','r','tab','h','j','d','f','1','2','3','4','5','6','7','8','9',','].includes(k)||(k==='delete'&&e.shiftKey)||((k==='pageup'||k==='pagedown')&&e.shiftKey))){e.preventDefault();window.ipc.postMessage('key:'+(k==='tab'&&e.shiftKey?'prev':k==='t'&&e.shiftKey?'reopen':k))}},true)";
/// Engine switches built from the settings. They only change on restart.
fn engine_args(cfg: &Value) -> String {
    let mut args = vec!["--disable-background-networking"];
    let rules: Vec<String> = AD_HOSTS.split_whitespace().flat_map(|h| [format!("MAP {h} ~NOTFOUND"), format!("MAP *.{h} ~NOTFOUND")]).collect();
    let rules = format!("--host-resolver-rules=\"{}\"", rules.join(", "));
    if text(cfg, "ads", "on") == "on" {
        args.push(&rules);
    }
    if text(cfg, "gpu", "on") == "off" {
        args.push("--disable-gpu");
    }
    if text(cfg, "smooth", "on") == "off" {
        args.push("--disable-smooth-scrolling");
    }
    if text(cfg, "forcedark", "off") == "on" {
        args.push("--enable-features=WebContentsForceDark");
    }
    if text(cfg, "saver", "on") == "on" {
        args.extend([
            "--renderer-process-limit=2",
            "--process-per-site",
        ]);
    }
    // This replaces wry's own list, so its three entries are repeated.
    // FedCM is the engine's own account picker (Edge design). Off, sites open their normal sign-in popup instead,
    // which Butterfly shows in its own sign-in window.
    let mut off = "--disable-features=msWebOOUI,msPdfOOUI,FedCm".to_string();
    args.push("--disable-blink-features=FedCm");
    if text(cfg, "saver", "on") == "on" {
        // Video sites buffer up to 150 MB of picture and 12 MB of sound by default.
        args.extend(["--mse-video-buffer-size-limit-mb=30", "--mse-audio-buffer-size-limit-mb=4"]);
        // Don't keep the previous page alive just to make Back instant.
        off.push_str(",BackForwardCache");
    }
    // Off unless asked: sites then share processes, which protects them less from each other.
    if text(cfg, "fewer", "off") == "on" {
        args.push("--disable-site-isolation-trials");
        off.push_str(",IsolateOrigins,site-per-process");
    }
    format!("{} {off}", args.join(" "))
}

/// Every Butterfly process shares one engine, so all must start it with the same switches.
/// While one is open, later ones copy what it used.
fn engine_state(cfg: &Value) -> String {
    let file = session_path().map(|p| p.with_file_name("rusty-engine.txt"));
    #[cfg(windows)]
    if win::already_running() {
        if let Some(used) = file.as_ref().and_then(|f| std::fs::read_to_string(f).ok()) {
            return used;
        }
    }
    let args = engine_args(cfg);
    if let Some(f) = file {
        if let Err(e) = std::fs::write(f, &args) {
            eprintln!("could not save engine settings: {e}");
        }
    }
    args
}

/// A background tab is only this: no web page is kept in memory for it.
struct Tab {
    id: u32,
    url: String, // empty means the start page
    title: String,
    group: u8, // 0 means none; not saved between runs
    muted: bool, // by the speaker on the tab; not saved between runs
    icon: String, // empty until the engine reports one
    at: Option<u32>, // seconds into its YouTube video, if known
}

impl Tab {
    fn new(id: u32, url: &str) -> Self {
        Tab { id, url: url.to_string(), title: "New tab".to_string(), group: 0, muted: false, at: None, icon: String::new() }
    }
}

enum Msg {
    /// Who sent it: a window's key or a tab's id, from the same counter.
    From(u32, Box<Msg>),
    /// Something shared changed in another window; true if the layout may have too.
    Refresh(bool),
    Command(String),
    /// (what was typed, what the search engine suggests)
    Suggest(String, Vec<String>),
    Url(u32, String),
    /// From YouTube: the tab, its address, and how many seconds in the video is.
    Video(u32, String, Option<u32>),
    Title(u32, String),
    /// The tab and the address of its site's icon, as the engine found it.
    Favicon(u32, String),
    /// A page started or stopped playing sound.
    Audio,
    /// Time to check which pages are making sound.
    #[cfg(target_os = "macos")]
    Tick,
    /// The Web Store's install button was pressed in this tab.
    AddStore(u32),
    /// What the "Add to Butterfly?" prompt shows.
    Offer(Value),
    /// A page's Back and Forward list changed.
    History,
    /// The new page has had time to paint, so the one under it can go.
    Settle,
    /// Time to check whether a menu's window lost the keyboard to another window.
    Away,
    /// A right-click menu is waiting to be drawn.
    Context(u32),
    /// One of Butterfly's own prompts is waiting.
    Prompt(u32),
    /// Something happened to the sign-in window.
    #[cfg(windows)]
    SignIn(signin::Step),
    Open(String),
    /// A link clicked in another program, passed on by a second launch.
    Link(String),
    /// Where to save a tab as a PDF.
    #[cfg(windows)]
    SavePdf(u32, std::path::PathBuf),
    Key(String),
    /// A File menu item. It isn't tied to a page, so it works when none has the keyboard.
    #[cfg(target_os = "macos")]
    Menu(String),
    /// A finished file: what the Downloads page keeps about it.
    Done(Value),
    VideoFull(bool),
    /// (id, file name, bytes so far, total bytes, 0 running / 1 done / 2 failed)
    Progress(usize, String, i64, i64, u8),
    /// A login field on this origin got focus.
    Ask(String),
    ExtPicked(std::path::PathBuf),
    ExtLoaded(String, std::path::PathBuf),
    /// (id, name, enabled)
    Extensions(Vec<(String, String, bool)>),
    ExtState(String, bool),
    ExtRemoved(String),
    Notice(String),
    /// A newer release is on GitHub.
    Update(update::Release),
    /// The answer to a manual "Check for updates".
    UpdateCheck(Result<Option<update::Release>, String>),
    /// Save everything and close, so the update can be installed.
    Quit,
    /// (origin, username, password) typed into a page
    Login(String, String, String),
    Import(std::path::PathBuf),
    Folder(std::path::PathBuf),
    /// (address, title, icon addresses as JSON)
    Install(String, String, String),
    /// A page asked for Butterfly's own right-click menu (macOS and Linux).
    #[cfg(not(windows))]
    ContextReq(String),
}

/// What a pick from Butterfly's own right-click menu asks for.
#[allow(dead_code)]
enum CtxAct {
    Nothing,
    Print,
    Command(String),
    Open(String),
    CopyLink(String),
    SelectAll,
    Devtools,
}

/// A sender that says which window or tab is talking.
#[derive(Clone)]
struct Tx {
    proxy: EventLoopProxy<Msg>,
    from: u32,
}

impl Tx {
    fn send_event(&self, msg: Msg) -> Result<(), ()> {
        self.proxy.send_event(Msg::From(self.from, Box::new(msg))).map_err(drop)
    }
}

/// The folder with settings, history, session and extensions.
fn data_dir() -> Option<std::path::PathBuf> {
    #[cfg(target_os = "linux")]
    {
        // Follows the usual Linux data folder: ~/.local/share/butterfly
        let base = std::env::var_os("XDG_DATA_HOME")
            .map(std::path::PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".local/share")))?;
        let dir = base.join("butterfly");
        std::fs::create_dir_all(&dir).ok()?;
        return Some(dir);
    }
    #[cfg(not(target_os = "linux"))]
    {
        let dir = std::env::var_os("APPDATA").or_else(|| std::env::var_os("HOME"))?;
        let mut dir = std::path::PathBuf::from(dir);
        if cfg!(target_os = "macos") {
            dir.push("Library/Application Support/Butterfly");
            std::fs::create_dir_all(&dir).ok()?;
        }
        Some(dir)
    }
}

fn session_path() -> Option<std::path::PathBuf> {
    data_dir().map(|d| d.join("rusty-browser-session.txt"))
}

/// First line is the active tab, then one "url<TAB>title" line per tab.
fn encode<'a>(tabs: impl IntoIterator<Item = &'a Tab>, active: usize) -> String {
    let mut out = format!("{active}\n");
    for t in tabs {
        let title = t.title.replace(char::is_control, " ");
        out.push_str(&format!("{}\t{title}\n", resume_url(&t.url, t.at)));
    }
    out
}

fn decode(text: &str) -> (Vec<Tab>, usize) {
    let mut lines = text.lines();
    let active: usize = lines.next().and_then(|l| l.parse().ok()).unwrap_or(0);
    let mut tabs: Vec<Tab> = lines
        .filter_map(|l| l.split_once('\t'))
        .enumerate()
        .map(|(i, (url, title))| Tab { id: i as u32, url: url.into(), title: title.into(), group: 0, muted: false, at: None, icon: String::new() })
        .collect();
    if tabs.is_empty() {
        tabs.push(Tab::new(0, ""));
    }
    let mut active = active.min(tabs.len() - 1);
    // A runaway page can leave hundreds of copies behind. Past 100 tabs, keep one of each.
    if tabs.len() > 100 {
        let current = tabs[active].url.clone();
        let mut seen = std::collections::HashSet::new();
        tabs.retain(|t| seen.insert(t.url.clone()));
        for (i, t) in tabs.iter_mut().enumerate() {
            t.id = i as u32;
        }
        active = tabs.iter().position(|t| t.url == current).unwrap_or(0);
    }
    (tabs, active)
}

fn save<'a>(tabs: impl IntoIterator<Item = &'a Tab>, active: usize) {
    if extra() {
        return;
    }
    if let Some(path) = session_path() {
        // Write then rename, so a crash can't leave half a file.
        let tmp = path.with_extension("tmp");
        if let Err(e) = std::fs::write(&tmp, encode(tabs, active)).and_then(|_| std::fs::rename(&tmp, &path)) {
            eprintln!("could not save session: {e}");
        }
    }
}

fn is_youtube(url: &str) -> bool {
    let host = url.strip_prefix("https://").and_then(|rest| rest.split(['/', '?', '#']).next());
    host.is_some_and(|h| h == "youtube.com" || h.ends_with(".youtube.com"))
}

/// The id of the video a YouTube watch address is for.
fn video_id(url: &str) -> Option<&str> {
    if !is_youtube(url) {
        return None;
    }
    let query = url.split_once("/watch?")?.1.split('#').next()?;
    query.split('&').find_map(|p| p.strip_prefix("v=")).filter(|v| !v.is_empty())
}

/// The address that starts a video `at` seconds in; 0 just removes any start time.
/// Anything that isn't a YouTube video comes back unchanged.
fn resume_url(url: &str, at: Option<u32>) -> String {
    let (Some(at), Some(_), Some((page, query))) = (at, video_id(url), url.split_once('?')) else {
        return url.to_string();
    };
    let query = query.split('#').next().unwrap_or(query);
    let time = format!("t={at}s");
    let mut parts: Vec<&str> = query.split('&').filter(|p| !p.starts_with("t=") && !p.starts_with("start=")).collect();
    if at > 0 {
        parts.push(&time);
    }
    format!("{page}?{}", parts.join("&"))
}

/// Turn whatever was typed into the address bar into a URL.
fn to_url(input: &str, search: &str) -> Option<String> {
    let s = input.trim();
    if s.is_empty() {
        return None;
    }
    let lower = s.to_ascii_lowercase();
    if ["http://", "https://", "file://", "about:"].iter().any(|p| lower.starts_with(p)) {
        return Some(s.to_string());
    }
    if !s.contains(char::is_whitespace) {
        let host = s.split(['/', '?', '#']).next().unwrap_or(s);
        let name = host.split(':').next().unwrap_or(host);
        // Local servers and routers rarely have HTTPS.
        let local = name.eq_ignore_ascii_case("localhost")
            || name.parse::<std::net::Ipv4Addr>().is_ok_and(|ip| ip.is_loopback() || ip.is_private());
        if local {
            return Some(format!("http://{s}"));
        }
        if s.contains('.') {
            return Some(format!("https://{s}"));
        }
    }
    let query: String = s
        .bytes()
        .map(|b| match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect();
    if search.contains("%s") {
        return Some(search.replacen("%s", &query, 1));
    }
    Some(format!("{search}{query}"))
}

/// Where the search engine lists suggestions. None for addresses, which are never sent,
/// and for engines without a supported list.
fn suggest_url(cfg: &Value, typed: &str) -> Option<String> {
    let base = match text(cfg, "search", "") {
        "" | "ddg" => "https://duckduckgo.com/ac/?type=list&q=",
        "google" => "https://suggestqueries.google.com/complete/search?client=firefox&ie=utf-8&oe=utf-8&q=",
        "bing" => "https://api.bing.com/osjson.aspx?query=",
        "brave" => "https://search.brave.com/api/suggest?q=",
        "ecosia" => "https://ac.ecosia.org/autocomplete?type=list&q=",
        _ => return None,
    };
    to_url(typed, &format!("{base}%s")).filter(|u| u.starts_with(base))
}

/// The usual reply is ["typed", ["first", "second"]].
fn parse_suggestions(body: &[u8]) -> Vec<String> {
    let reply: Value = serde_json::from_slice(body).unwrap_or_default();
    reply[1].as_array().into_iter().flatten().filter_map(|s| s.as_str().map(str::to_string)).take(8).collect()
}

/// Asks in the background with the curl that comes with Windows, so typing never waits.
fn fetch_suggestions(proxy: Tx, typed: String, url: String) {
    std::thread::spawn(move || {
        let mut curl = std::process::Command::new(if cfg!(windows) { "curl.exe" } else { "curl" });
        curl.args(["-sf", "--max-time", "3", "--max-filesize", "65536"]).arg(url);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            curl.creation_flags(NO_WINDOW);
        }
        match curl.output() {
            Ok(out) => {
                let _ = proxy.send_event(Msg::Suggest(typed, parse_suggestions(&out.stdout)));
            }
            Err(e) => eprintln!("could not get suggestions: {e}"),
        }
    });
}

fn move_tab(tabs: &mut Vec<Tab>, from: usize, to: usize) -> bool {
    if from >= tabs.len() || to >= tabs.len() || from == to {
        return false;
    }
    let tab = tabs.remove(from);
    tabs.insert(to, tab);
    true
}

fn open_window(flag: &str, url: &str) -> std::io::Result<()> {
    let mut command = std::process::Command::new(std::env::current_exe()?);
    command.arg(flag);
    if !url.is_empty() {
        command.arg(url);
    }
    command.spawn().map(drop)
}

/// Hands the keyboard to the front window, so the next shortcut reaches it.
fn focus_front(wins: &[drag::Win]) {
    if let Some(w) = wins.iter().min_by_key(|w| drag::depth(&w.window)) {
        w.window.set_focus();
    }
}

/// How far the top of the window is covered by the system in full screen.
/// Only macOS puts the menu bar and title bar over the content.
#[cfg(target_os = "macos")]
fn top_pad(window: &Window) -> f64 {
    mac::top_inset(window)
}
#[cfg(not(target_os = "macos"))]
fn top_pad(_: &Window) -> f64 {
    0.0
}

/// The toolbar, made taller while suggestions hang below it.
fn toolbar_area(window: &Window, drop: f64) -> Rect {
    let size = window.inner_size().to_logical::<f64>(window.scale_factor());
    let pad = top_pad(window);
    let room = (size.height - pad).max(0.0);
    Rect {
        position: dpi::LogicalPosition::new(0.0, pad).into(),
        size: dpi::LogicalSize::new(size.width, if side() > 0.0 { room } else { drop.min(room).max(bar()) }).into(),
    }
}

/// Puts a view above its neighbours, so the suggestions cover the page.
#[cfg(windows)]
fn raise(view: &WebView) -> windows_core::Result<()> {
    use windows::Win32::UI::WindowsAndMessaging::{SetWindowPos, HWND_TOP, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE};
    let mut hwnd = Default::default();
    unsafe {
        view.controller().ParentWindow(&mut hwnd)?;
        SetWindowPos(hwnd, Some(HWND_TOP), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE)
    }
}

/// Full screen on or off. A maximised window without a frame stays clear of the taskbar even
/// when full screen, leaving a black strip, so it is un-maximised first and restored afterwards.
fn set_full(window: &Window, on: bool) {
    thread_local!(static WAS_MAX: std::cell::RefCell<std::collections::HashSet<tao::window::WindowId>> = Default::default());
    if on == window.fullscreen().is_some() {
        return;
    }
    if on {
        if window.is_maximized() {
            WAS_MAX.with(|w| w.borrow_mut().insert(window.id()));
            window.set_maximized(false);
        }
        window.set_fullscreen(Some(tao::window::Fullscreen::Borderless(None)));
    } else {
        window.set_fullscreen(None);
        if WAS_MAX.with(|w| w.borrow_mut().remove(&window.id())) {
            window.set_maximized(true);
        }
    }
}

/// Puts the window on a part of its screen: full, half, or the middle.
fn place_window(window: &Window, how: &str) {
    let Some(monitor) = window.current_monitor() else { return };
    let (mp, ms) = (monitor.position(), monitor.size());
    let outer = window.outer_size();
    let inner = window.inner_size();
    // The frame stays outside the inner size, so take it off the target size.
    let fw = outer.width.saturating_sub(inner.width);
    let fh = outer.height.saturating_sub(inner.height);
    let (x, y, w, h) = match how {
        "winfill" => (mp.x, mp.y, ms.width.saturating_sub(fw), ms.height.saturating_sub(fh)),
        "wincenter" => (mp.x + (ms.width.saturating_sub(outer.width) / 2) as i32, mp.y + (ms.height.saturating_sub(outer.height) / 2) as i32, inner.width, inner.height),
        "winleft" => (mp.x, mp.y, (ms.width / 2).saturating_sub(fw), ms.height.saturating_sub(fh)),
        "winright" => (mp.x + (ms.width / 2) as i32, mp.y, (ms.width / 2).saturating_sub(fw), ms.height.saturating_sub(fh)),
        "wintop" => (mp.x, mp.y, ms.width.saturating_sub(fw), (ms.height / 2).saturating_sub(fh)),
        "winbottom" => (mp.x, mp.y + (ms.height / 2) as i32, ms.width.saturating_sub(fw), (ms.height / 2).saturating_sub(fh)),
        _ => return,
    };
    if window.fullscreen().is_some() {
        window.set_fullscreen(None);
    }
    if window.is_maximized() {
        window.set_maximized(false);
    }
    window.set_inner_size(dpi::PhysicalSize::new(w.max(240), h.max(160)));
    window.set_outer_position(dpi::PhysicalPosition::new(x, y));
}

fn site_muted(url: &str, cfg: &Value) -> bool {
    passwords::origin(url).is_some_and(|o| cfg["mutedsites"].as_array().is_some_and(|l| l.iter().any(|s| *s == o.as_str())))
}

fn muted(tab: &Tab, cfg: &Value) -> bool {
    tab.muted || text(cfg, "mute", "off") == "on" || site_muted(&tab.url, cfg)
}

/// Mutes or unmutes every tab of one website, and remembers it.
fn mute_site(cfg: &mut Value, url: &str, on: bool) {
    let Some(site) = passwords::origin(url) else { return };
    let mut list = cfg["mutedsites"].as_array().cloned().unwrap_or_default();
    list.retain(|s| *s != site.as_str());
    if on {
        list.push(site.into());
    }
    cfg["mutedsites"] = list.into();
}

#[cfg(windows)]
fn set_muted(view: &WebView, on: bool) -> windows_core::Result<()> {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_8;
    use windows_core::Interface;
    unsafe { view.controller().CoreWebView2()?.cast::<ICoreWebView2_8>()?.SetIsMuted(on) }
}

/// Deletes this website's cookies and storage, then reloads it.
#[cfg(windows)]
fn clear_site(view: &WebView, url: &str) -> windows_core::Result<()> {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_2;
    use windows_core::{Interface, HSTRING};
    let core = unsafe { view.controller().CoreWebView2()? };
    let jar = unsafe { core.cast::<ICoreWebView2_2>()?.CookieManager()? };
    if let Err(e) = view.evaluate_script("localStorage.clear();sessionStorage.clear()") {
        eprintln!("could not clear site storage: {e}");
    }
    let (cookies, page) = (jar.clone(), core.clone());
    let done = webview2_com::GetCookiesCompletedHandler::create(Box::new(move |result, list| {
        result?;
        unsafe {
            if let Some(list) = list {
                let mut count = 0;
                list.Count(&mut count)?;
                for i in 0..count {
                    cookies.DeleteCookie(&list.GetValueAtIndex(i)?)?;
                }
            }
            page.Reload()
        }
    }));
    unsafe { jar.GetCookies(&HSTRING::from(url), &done) }
}

/// Cuts the toolbar's window down to the bar itself plus the suggestion box (x, y, width, height),
/// so the website stays visible around the box. With no box the window is whole again.
#[cfg(windows)]
fn shape(view: &WebView, scale: f64, panel: Option<[f64; 4]>) -> windows_core::Result<()> {
    use std::ffi::c_void;
    #[link(name = "gdi32")]
    extern "system" {
        fn CreateRectRgn(left: i32, top: i32, right: i32, bottom: i32) -> isize;
        fn CreateRoundRectRgn(left: i32, top: i32, right: i32, bottom: i32, width: i32, height: i32) -> isize;
        fn CombineRgn(into: isize, one: isize, two: isize, mode: i32) -> i32;
        fn DeleteObject(object: isize) -> i32;
    }
    #[link(name = "user32")]
    extern "system" {
        fn SetWindowRgn(window: *mut c_void, region: isize, redraw: i32) -> i32;
        fn GetWindowRgnBox(window: *mut c_void, rect: *mut [i32; 4]) -> i32;
    }
    const OR: i32 = 2;
    let mut hwnd = Default::default();
    unsafe { view.controller().ParentWindow(&mut hwnd)? };
    let px = |v: f64| (v * scale).round() as i32;
    unsafe {
        if panel.is_none() && side() > 0.0 {
            let region = CreateRectRgn(0, 0, 32767, px(bar()));
            let left = CreateRectRgn(0, 0, px(side()), 32767);
            CombineRgn(region, region, left, OR);
            DeleteObject(left);
            let corner = CreateRectRgn(px(side()), px(bar()), px(side() + 12.0), px(bar() + 12.0));
            CombineRgn(region, region, corner, OR);
            DeleteObject(corner);
            if SetWindowRgn(hwnd.0 as *mut c_void, region, 1) == 0 {
                DeleteObject(region);
            }
            return Ok(());
        }
        let Some([x, y, width, height]) = panel else {
            // 0 means there is no shape to lift; lifting one anyway repaints the whole strip.
            if GetWindowRgnBox(hwnd.0 as *mut c_void, &mut [0; 4]) != 0 {
                SetWindowRgn(hwnd.0 as *mut c_void, 0, 1);
            }
            return Ok(());
        };
        // Wider than any screen, so resizing the window never clips the bar.
        let region = CreateRectRgn(0, 0, 32767, px(bar()));
        // 24 is twice the box's corner radius.
        let list = CreateRoundRectRgn(px(x), px(y), px(x + width) + 1, px(y + height) + 1, px(24.0), px(24.0));
        CombineRgn(region, region, list, OR);
        DeleteObject(list);
        if side() > 0.0 {
            let left = CreateRectRgn(0, 0, px(side()), 32767);
            CombineRgn(region, region, left, OR);
            DeleteObject(left);
            let corner = CreateRectRgn(px(side()), px(bar()), px(side() + 12.0), px(bar() + 12.0));
            CombineRgn(region, region, corner, OR);
            DeleteObject(corner);
        }
        // Windows owns the region once it is set.
        if SetWindowRgn(hwnd.0 as *mut c_void, region, 1) == 0 {
            DeleteObject(region);
        }
    }
    Ok(())
}

/// Rounds the page's top left corner where it meets the side tabs and the bar.
#[cfg(windows)]
fn round_corner(view: &WebView, scale: f64, size: Option<(f64, f64)>) -> windows_core::Result<()> {
    use windows::Win32::Graphics::Gdi::{CreateRoundRectRgn, DeleteObject, SetWindowRgn};
    let mut hwnd = Default::default();
    unsafe {
        view.controller().ParentWindow(&mut hwnd)?;
        let px = |v: f64| (v * scale).ceil() as i32;
        // The other three corners are pushed outside the window, so they stay square.
        let region = size.map(|(w, h)| CreateRoundRectRgn(0, 0, px(w + 24.0), px(h + 24.0), px(24.0), px(24.0)));
        if SetWindowRgn(hwnd, region, true) == 0 {
            if let Some(r) = region {
                let _ = DeleteObject(r.into());
            }
        }
    }
    Ok(())
}

/// Areas for the toolbar and the page.
fn layout(window: &Window) -> (Rect, Rect) {
    let size = window.inner_size().to_logical::<f64>(window.scale_factor());
    let pad = top_pad(window);
    let top = bar() + pad;
    let mut page = Rect {
        position: dpi::LogicalPosition::new(side(), top).into(),
        size: dpi::LogicalSize::new((size.width - side()).max(0.0), (size.height - top).max(0.0)).into(),
    };
    page.position = dpi::LogicalPosition::new(side(), top).into();
    (toolbar_area(window, 0.0), page)
}

/// Covers a loading page until its structure is ready. No innerHTML or <style>: some sites forbid them.
const LOADER: &str = r#"((bg,fg)=>{if(top!==self||!location.protocol.startsWith('http'))return;
const make=()=>document.createElement('div'),cover=make(),box=make(),ring=make();
cover.style.cssText='position:fixed;inset:0;z-index:2147483647;display:flex;align-items:center;justify-content:center;pointer-events:none;background:'+bg;
box.style.cssText='padding:22px;border-radius:12px;background:rgba(128,128,128,.18)';
ring.style.cssText='width:34px;height:34px;border-radius:50%;border:4px solid rgba(128,128,128,.35);border-top-color:'+fg;
box.append(ring);cover.append(box);
const add=()=>{document.documentElement.append(cover);ring.animate([{transform:'rotate(0deg)'},{transform:'rotate(360deg)'}],{duration:800,iterations:Infinity})};
const done=()=>cover.remove();
if(document.documentElement)add();else new MutationObserver((_,o)=>{if(document.documentElement){o.disconnect();add()}}).observe(document,{childList:true});
addEventListener('DOMContentLoaded',done);setTimeout(done,8000)})"#;

/// Drawn over the engine's error page, so the address and the Back button stay right.
const ERROR_PAGE: &str = include_str!("errorpage.js");

fn error_script(status: i32, url: &str, cfg: &Value) -> String {
    format!(
        "{ERROR_PAGE}({status},{},{},{},{})",
        serde_json::json!(url),
        serde_json::json!(text(cfg, "theme", "light dark")),
        serde_json::json!(text(cfg, "accent", "#3a76e0")),
        serde_json::json!(format!("{FONT}{THEME}")),
    )
}

const FIND: &str = include_str!("find.js");
const ADS: &str = include_str!("adblock.js");
/// Ad and tracker servers, one domain per line.
const AD_HOSTS: &str = include_str!("adhosts.txt");

/// Takes over the Web Store's install button, so Butterfly's prompt shows instead of the engine's.
const STORE: &str = r#"if(top===self&&location.host==='chromewebstore.google.com')addEventListener('click',e=>{const b=e.target.closest&&e.target.closest('button');
if(e.isTrusted&&b&&location.pathname.includes('/detail/')&&/add to (chrome|edge|desktop)|^\s*get\s*$/i.test(b.textContent)){e.preventDefault();e.stopImmediatePropagation();window.ipc.postMessage('addstore')}},true);"#;

/// macOS only. There wry reports every embedded frame as a "new window", so its handler
/// can't be used. This catches real ones: new-tab links, Cmd+click and window.open.
const NEW_TABS: &str = r#"if(top===self){const go=u=>{try{window.ipc.postMessage('open:'+new URL(u,location.href).href)}catch{}};
addEventListener('click',e=>{const a=e.target.closest&&e.target.closest('a[href]');if(e.isTrusted&&!e.defaultPrevented&&a&&(a.target==='_blank'||e.metaKey)){e.preventDefault();go(a.href)}});
window.open=u=>{if(u&&navigator.userActivation?.isActive!==false)go(u);return null}}"#;

/// How many tabs are open, for the limit on tabs that pages ask for.
static TAB_COUNT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Every page shares this one limit, so tabs that open tabs can't run away:
/// 8 in 10 seconds, the same address once in 2, and none once 100 are open.
fn may_open(url: Option<&str>) -> bool {
    use std::time::Instant;
    thread_local!(static RECENT: std::cell::RefCell<Vec<(Instant, String)>> = Default::default());
    if TAB_COUNT.load(std::sync::atomic::Ordering::Relaxed) >= 100 {
        return false;
    }
    RECENT.with(|r| {
        let mut r = r.borrow_mut();
        r.retain(|(t, _)| t.elapsed().as_secs() < 10);
        if r.len() >= 8 || url.is_some_and(|u| r.iter().any(|(t, old)| old == u && t.elapsed().as_secs() < 2)) {
            return false;
        }
        r.push((Instant::now(), url.unwrap_or("").to_string()));
        true
    })
}

/// Memory saver on macOS: YouTube starts each video at 720p at most. The quality menu still works.
/// Makes it harder for sites to tell who you are from your device details.
/// Values stay the same for one tab so sites keep working.
const FINGERPRINT: &str = r#"(function(){
const def=(o,k,v)=>{try{Object.defineProperty(o,k,{get:()=>v,configurable:true})}catch(e){}};
let seed=0;try{seed=+(sessionStorage.getItem('__bf_fp')||0);if(!seed){seed=Math.floor(Math.random()*1e9)+1;sessionStorage.setItem('__bf_fp',String(seed))}}catch(e){}
const rnd=()=>{seed=(seed*1664525+1013904223)>>>0;return seed/4294967296};
def(Navigator.prototype,'hardwareConcurrency',4);
def(Navigator.prototype,'deviceMemory',8);
def(Navigator.prototype,'webdriver',false);
def(Navigator.prototype,'maxTouchPoints',0);
try{Object.defineProperty(Navigator.prototype,'languages',{get:()=>Object.freeze(['en-US','en'])})}catch(e){}
try{Object.defineProperty(Navigator.prototype,'language',{get:()=>'en-US'})}catch(e){}
if(typeof Screen!=='undefined'){def(Screen.prototype,'colorDepth',24);def(Screen.prototype,'pixelDepth',24)}
const bit=()=>((rnd()*3|0)-1);
const speck=(d)=>{for(let i=0;i<d.length;i+=4){if(d[i+3]){d[i]=Math.max(0,Math.min(255,d[i]+bit()));d[i+1]=Math.max(0,Math.min(255,d[i+1]+bit()));d[i+2]=Math.max(0,Math.min(255,d[i+2]+bit()))}}return d};
const noisy=(c,w,h)=>{try{if(!w||!h||typeof document==='undefined')return c;const x=document.createElement('canvas');x.width=w;x.height=h;const g=x.getContext&&x.getContext('2d');if(!g)return c;g.drawImage(c,0,0);const mw=Math.min(24,w),mh=Math.min(24,h);const d=g.getImageData(0,0,mw,mh);speck(d.data);g.putImageData(d,0,0);return x}catch(e){return c}};
if(typeof CanvasRenderingContext2D!=='undefined'){
const gd=CanvasRenderingContext2D.prototype.getImageData;
if(gd)CanvasRenderingContext2D.prototype.getImageData=function(...a){const r=gd.apply(this,a);try{speck(r.data)}catch(e){}return r};
if(typeof HTMLCanvasElement!=='undefined'){
const du=HTMLCanvasElement.prototype.toDataURL;
if(du)HTMLCanvasElement.prototype.toDataURL=function(...a){try{const w=this.width,h=this.height;if(w&&h&&w*h<=16777216)return du.apply(noisy(this,w,h),a)}catch(e){}return du.apply(this,a)};
const tb=HTMLCanvasElement.prototype.toBlob;
if(tb)HTMLCanvasElement.prototype.toBlob=function(cb,...a){try{const w=this.width,h=this.height;if(w&&h&&w*h<=16777216)return tb.call(noisy(this,w,h),cb,...a)}catch(e){}return tb.call(this,cb,...a)};
}
}
const fakeGL=p=>p===37445?'Google Inc.':p===37446?'WebKit WebGL':undefined;
if(typeof WebGLRenderingContext!=='undefined'){const gl=WebGLRenderingContext.prototype.getParameter;if(gl)WebGLRenderingContext.prototype.getParameter=function(p){const v=fakeGL(p);return v!==undefined?v:gl.call(this,p)}}
if(typeof WebGL2RenderingContext!=='undefined'){const g2=WebGL2RenderingContext.prototype.getParameter;if(g2)WebGL2RenderingContext.prototype.getParameter=function(p){const v=fakeGL(p);return v!==undefined?v:g2.call(this,p)}}
if(typeof AudioContext!=='undefined'){const ac=AudioContext.prototype.createOscillator;if(ac)AudioContext.prototype.createOscillator=function(){const o=ac.call(this);try{o.detune.value=(rnd()*2-1)}catch(e){}return o}}
try{def(Navigator.prototype,'getBattery',()=>Promise.reject(new Error('Not allowed')))}catch(e){}
})();"#;

const SMALL_VIDEO: &str = r#"if(top===self&&/(^|\.)youtube\.com$/.test(location.hostname)){let done;
document.addEventListener('playing',()=>{const p=document.getElementById('movie_player');
if(done!==location.href&&p&&p.setPlaybackQualityRange){done=location.href;p.setPlaybackQualityRange('tiny','hd720')}},true)}"#;

/// Butterfly's autofill dropdown, used by tabs and the sign-in window. Empty when it is
/// turned off and in private windows.
fn autofill_script(cfg: &Value) -> String {
    // Autofill belongs to the Windows password manager. Other systems never collect it.
    if !cfg!(windows) || private() || text(cfg, "fill", "on") != "on" {
        return String::new();
    }
    let accent = serde_json::json!(text(cfg, "accent", "#3a76e0"));
    let theme = serde_json::json!(text(cfg, "theme", "light dark"));
    format!("{}({accent},{theme});", include_str!("autofill.js"))
}

/// Recolors Google's sign-in pages to Butterfly's design. Runs in every page; it does nothing
/// unless the page is on accounts.google.com.
fn google_skin(cfg: &Value, dark: bool) -> String {
    let accent = text(cfg, "accent", "#3a76e0");
    let (scheme, base, card, field, ink, line) = if dark {
        ("dark", "#0d0f14", "#161a22", "#08090d", "#e6ebf3", "#ffffff17")
    } else {
        ("light", "#f6f8fb", "#ffffff", "#ffffff", "#19202b", "#19202b1f")
    };
    let css = format!(
        ":root{{color-scheme:{scheme} !important}}html,body{{background:{base} !important;color:{ink} !important;font-family:Figtree,'Segoe UI',system-ui,sans-serif !important}}body *{{font-family:inherit !important}}c-wiz{{background:{base} !important}}[role=dialog],main,form{{background:{card} !important;border:1px solid {line} !important;border-radius:16px !important}}input,select,textarea{{background:{field} !important;color:{ink} !important;border:1px solid {line} !important;border-radius:8px !important}}a{{color:{accent} !important}}button,[role=button]{{border-radius:8px !important}}::-webkit-scrollbar{{width:10px;height:10px}}::-webkit-scrollbar-thumb{{background:{line};border-radius:5px}}::-webkit-scrollbar-track{{background:transparent}}"
    );
    format!(r#"(function(){{if(!/(^|\.)accounts\.google\.com$/.test(location.hostname))return;var css={c};function add(){{if(document.getElementById('bf-skin'))return;var s=document.createElement('style');s.id='bf-skin';s.textContent=css;(document.head||document.documentElement).append(s)}}add();document.addEventListener('DOMContentLoaded',add)}})();"#, c = serde_json::json!(css))
}

/// Tells Butterfly how far into a YouTube video you are, so a tab that was unloaded can carry on from there.
/// Nothing is reported during adverts or live streams.
const RESUME: &str = r#"if(top===self&&location.protocol==='https:'&&/(^|\.)youtube\.com$/.test(location.hostname)){let started,last;
const tell=at=>{last=at;window.ipc.postMessage('yt:'+JSON.stringify([location.href,at]))};
const look=e=>{const v=e.target,p=document.getElementById('movie_player');
if(!p||!p.getVideoData||!p.contains(v)||p.classList.contains('ad-showing'))return;
const id=new URLSearchParams(location.search).get('v'),data=p.getVideoData();
if(location.pathname!=='/watch'||!id||data.video_id!==id||data.isLive)return;
if(e.type==='playing')started=id;
if(started!==id)return;
const at=e.type==='ended'||v.duration-v.currentTime<5?0:Math.floor(v.currentTime);
if(e.type!=='timeupdate'||last==null||Math.abs(at-last)>=2)tell(at)};
for(const type of['playing','timeupdate','pause','seeked','ended'])document.addEventListener(type,look,true);
document.addEventListener('emptied',()=>{started=last=undefined},true);
document.addEventListener('yt-navigate-finish',()=>tell(null))}"#;

/// Where a link goes, shown in Butterfly's own bubble instead of the engine's status bar.
const LINKS: &str = r#";((bg,ink,accent)=>{if(top!==self)return;
const tip=document.createElement('div');
tip.style.cssText='position:fixed;left:8px;bottom:8px;z-index:2147483647;max-width:60vw;overflow:hidden;white-space:nowrap;text-overflow:ellipsis;pointer-events:none;padding:5px 12px;border-radius:10px;font:12px/18px system-ui,sans-serif;box-shadow:0 2px 10px rgba(0,0,0,.25);background:'+bg+';color:'+ink+';border:1px solid '+accent;
addEventListener('mouseover',e=>{const a=e.composedPath().find(n=>n.localName==='a'&&typeof n.href==='string'&&n.href);
if(!a||a.href.startsWith('javascript:'))return tip.remove();
tip.textContent=a.href.slice(0,300);document.documentElement.append(tip)},true);
document.addEventListener('mouseleave',()=>tip.remove());
addEventListener('pagehide',()=>tip.remove())})"#;

/// True at most once every 200 ms, across all pages. It stops a page from opening many
/// windows at once, but still lets you tap Cmd+N fast.
fn may_open_window() -> bool {
    use std::time::Instant;
    thread_local!(static LAST: std::cell::Cell<Option<Instant>> = Default::default());
    LAST.with(|last| {
        let ok = last.get().map_or(true, |t| t.elapsed().as_millis() >= 200);
        if ok {
            last.set(Some(Instant::now()));
        }
        ok
    })
}

/// Sign-in popups must be real windows: the page waits for them to report back.
/// Many start blank and are pointed at the sign-in page afterwards.
fn is_sign_in(url: &str) -> bool {
    if url.is_empty() || url.starts_with("about:blank") {
        return true;
    }
    let Some(rest) = url.strip_prefix("https://") else { return false };
    let path = rest.split(['?', '#']).next().unwrap_or("");
    let host = path.split('/').next().unwrap_or("");
    ["accounts.google.com", "appleid.apple.com", "login.microsoftonline.com", "login.live.com"].contains(&host)
        || path.starts_with("github.com/login")
        || path.contains("/oauth")
        || path.contains("/__/auth/")
}

/// Load a tab into a new page view. Web content gets no access to Rust.
fn build_page(window: &Window, proxy: &Tx, tab: &Tab, cfg: &Value) -> wry::Result<WebView> {
    let theme = text(cfg, "theme", "");
    let dark = theme == "dark" || (theme != "light" && window.theme() == tao::window::Theme::Dark);
    let id = tab.id;
    let load = proxy.clone();
    let title = proxy.clone();
    let popup = proxy.clone();
    let keys = proxy.clone();
    let builder = WebViewBuilder::new();
    let builder = if tab.url.is_empty() {
        let accent = format!("--accent:{}", text(cfg, "accent", "#3a76e0"));
        let page = START
            .replace("/*THEME*/", THEME)
            .replace("/*FONT*/", FONT)
            .replace("__OPTIONS__", &serde_json::json!({
                "engine": engine(cfg),
                "clock": text(cfg, "clock", "off") == "on",
                "links": text(cfg, "links", "on") == "on",
            }).to_string().replace('<', "\\u003c"))
            .replace("</style>", &format!(":root{{{accent}!important;color-scheme:{}!important}}</style>", text(cfg, "theme", "light dark")));
        builder.with_html(page)
    } else {
        builder.with_url(resume_url(&tab.url, tab.at))
    };
    let mut setup = String::new();
    // Saved passwords need Windows encryption, so nothing is collected elsewhere.
    if cfg!(windows) && !private() && text(cfg, "savepw", "on") == "on" {
        setup.push_str(passwords::CAPTURE);
        setup.push(';');
    }
    if text(cfg, "spell", "on") == "off" {
        setup.push_str("addEventListener('DOMContentLoaded',()=>document.documentElement.spellcheck=false);");
    }
    if text(cfg, "focus", "off") == "on" {
        setup.push_str("addEventListener('DOMContentLoaded',()=>{const s=document.createElement('style');s.textContent=':focus{outline:3px solid #ff9800 !important}';document.documentElement.append(s)});");
    }
    let (r, g, b, _) = backdrop(window, cfg);
    if text(cfg, "ads", "on") == "on" {
        setup.push_str(ADS);
    }
    setup.push_str(LINKS);
    let ink = if dark { "#e8eaf0" } else { "#1b1f27" };
    setup.push_str(&format!("('rgb({r},{g},{b})','{ink}',{});", serde_json::json!(text(cfg, "accent", "#3a76e0"))));
    if text(cfg, "spinner", "on") == "on" {
        setup.push_str(LOADER);
        setup.push_str(&format!("('rgb({r},{g},{b})',{});", serde_json::json!(text(cfg, "accent", "#3a76e0"))));
    }
    // Last, and after a ";" from the scripts above.
    setup.push_str(&autofill_script(cfg));
    setup.push_str(&google_skin(cfg, dark));
    if text(cfg, "fingerprint", "on") == "on" && is_web(&tab.url) {
        setup.push_str(FINGERPRINT);
    }
    // Linux has no engine extension support, so Butterfly adds the extensions' scripts itself.
    #[cfg(target_os = "linux")]
    setup.push_str(&linux_ext::injection());
    let builder = builder
        .with_initialization_script(&setup)
        .with_bounds(layout(window).1)
        .with_incognito(private())
        .with_devtools(true)
        .extensions()
        .with_background_color(if dark { (13, 15, 20, 255) } else { (246, 248, 251, 255) })
        .with_initialization_script(KEYS)
        .with_initialization_script(AWAY)
        .with_initialization_script(STORE)
        .with_initialization_script(RESUME)
        .with_initialization_script(if cfg!(target_os = "macos") { NEW_TABS } else { "" })
        .with_initialization_script(if cfg!(target_os = "macos") && text(cfg, "saver", "on") == "on" { SMALL_VIDEO } else { "" })
        .with_ipc_handler(move |req| {
            #[cfg(not(windows))]
            if let Some(msg) = ctx_request(req.body()) {
                let _ = keys.send_event(msg);
            }
            if let Some(k) = req.body().strip_prefix("key:") {
                // A page can forge this, so it can't open windows faster than one a second.
                if k != "n" || may_open_window() {
                    let _ = keys.send_event(Msg::Key(k.to_string()));
                }
            } else if let Some(url) = req.body().strip_prefix("open:").filter(|u| cfg!(target_os = "macos") && is_web(u)) {
                // A page can send this itself, so it is limited.
                if text(&load_cfg(), "popups", "tabs") != "block" && may_open(Some(url)) {
                    let _ = keys.send_event(Msg::Open(url.to_string()));
                }
            } else if let Some(data) = req.body().strip_prefix("yt:").filter(|d| d.len() < 4000) {
                // Only counts when YouTube sends it, about its own address.
                let from = passwords::origin(&req.uri().to_string());
                if let Ok((url, at)) = serde_json::from_str::<(String, Option<u32>)>(data) {
                    if from.as_deref().is_some_and(is_youtube) && passwords::origin(&url) == from {
                        let _ = keys.send_event(Msg::Video(id, url, at));
                    }
                }
            } else if req.body() == "addstore" {
                if req.uri().to_string().starts_with("https://chromewebstore.google.com/") {
                    let _ = keys.send_event(Msg::AddStore(id));
                }
            } else if req.body() == "pwask" {
                if let Some(site) = passwords::origin(&req.uri().to_string()) {
                    let _ = keys.send_event(Msg::Ask(site));
                }
            } else if let Some(data) = req.body().strip_prefix("pw:").filter(|d| d.len() < 4000) {
                // The site is taken from the sender's address, never from what the page says.
                let site = passwords::origin(&req.uri().to_string());
                if let (Some(site), Ok((user, pass))) = (site, serde_json::from_str::<(String, String)>(data)) {
                    let _ = keys.send_event(Msg::Login(site, user, pass));
                }
            }
        })
        .with_on_page_load_handler(move |_: PageLoadEvent, url| {
            let _ = load.send_event(Msg::Url(id, url));
        })
        .with_document_title_changed_handler(move |t| {
            let _ = title.send_event(Msg::Title(id, t));
        });
    #[cfg(not(windows))]
    let builder = builder.with_initialization_script_for_main_only(CTX, false);
    #[cfg(not(target_os = "macos"))]
    let builder = builder.with_new_window_req_handler(move |url| {
            if text(&load_cfg(), "popups", "tabs") != "block" {
                // true lets the engine open its own window, still linked to the page.
                if is_sign_in(&url) {
                    return true;
                }
                let _ = popup.send_event(Msg::Open(url));
            }
            false
        });
    #[cfg(not(windows))]
    let builder = {
        let done = proxy.clone();
        let builder = builder.with_download_started_handler(|_, path| {
            let name = path.file_name().map(|n| n.to_os_string()).unwrap_or_else(|| "download".into());
            if let Some(home) = std::env::var_os("HOME") {
                let dir = std::path::Path::new(&home).join("Downloads");
                // Never overwrite: add "2 ", "3 " and so on in front.
                let mut to = dir.join(&name);
                let mut n = 2;
                while to.exists() {
                    to = dir.join(format!("{n} {}", name.to_string_lossy()));
                    n += 1;
                }
                *path = to;
            }
            true
        });
        builder.with_download_completed_handler(move |_, path, ok| {
            if let (true, Some(p)) = (ok, path) {
                let _ = done.send_event(Msg::Done(p.display().to_string().into()));
            }
        })
    };
    let view = builder.build_as_child(window)?;
    #[cfg(target_os = "macos")]
    mac::lower(&view);
    Ok(view)
}

fn text<'a>(cfg: &'a Value, key: &str, default: &'a str) -> &'a str {
    cfg[key].as_str().unwrap_or(default)
}

fn engine(cfg: &Value) -> &str {
    let ddg = "https://html.duckduckgo.com/html/?q=%s";
    match text(cfg, "search", "") {
        "google" => "https://www.google.com/search?q=%s",
        "bing" => "https://www.bing.com/search?q=%s",
        "brave" => "https://search.brave.com/search?q=%s",
        "startpage" => "https://www.startpage.com/sp/search?query=%s",
        "ecosia" => "https://www.ecosia.org/search?q=%s",
        "yahoo" => "https://search.yahoo.com/search?p=%s",
        "custom" => Some(text(cfg, "searchurl", "")).filter(|u| is_web(u)).unwrap_or(ddg),
        _ => ddg,
    }
}

fn settings_path() -> Option<std::path::PathBuf> {
    session_path().map(|p| p.with_file_name("rusty-browser-settings.json"))
}

fn load_cfg() -> Value {
    settings_path()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|t| serde_json::from_str(&t).ok())
        .filter(Value::is_object)
        .unwrap_or_else(|| serde_json::json!({}))
}

fn store(cfg: &Value) {
    if let Some(p) = settings_path() {
        if let Err(e) = std::fs::write(p, cfg.to_string()) {
            eprintln!("could not save settings: {e}");
        }
    }
}

fn private() -> bool {
    std::env::args().any(|a| a == "--private")
}

/// Extra windows don't touch the saved session.
fn extra() -> bool {
    std::env::args().len() > 1
}

/// Asks Butterfly for its own right-click menu on every website and in every frame.
/// Typing fields keep the system menu, so Cut, Copy and Paste still work.
#[allow(dead_code)]
const CTX: &str = r#"if(!window.POPUP&&!window.__bfctx&&(window.top!==window.self||window.ipc)){window.__bfctx=1;const path=e=>e.composedPath?e.composedPath():[e.target];const edit=e=>path(e).some(n=>n&&n.nodeType===1&&(n.isContentEditable||/^(INPUT|TEXTAREA)$/.test(n.tagName)||(n.getAttribute&&(n.getAttribute('contenteditable')===''||n.getAttribute('contenteditable')==='true'))));const link=e=>{for(const n of path(e)){if(n&&n.tagName==='A'&&typeof n.href==='string'&&/^(https?|mailto):/i.test(n.href))return n.href}return ''};const send=(x,y,l)=>{const d={x:x,y:y,link:l||''};if(window.top===window.self){if(window.ipc)window.ipc.postMessage('ctxreq:'+JSON.stringify(d))}else{try{window.parent.postMessage({__bfctx:d},'*')}catch(e){}}};addEventListener('contextmenu',e=>{if(!e.isTrusted||edit(e))return;e.preventDefault();send(e.clientX,e.clientY,link(e))},true);addEventListener('message',e=>{const d=e.data&&e.data.__bfctx;if(!d)return;let f=null;try{for(const n of document.querySelectorAll('iframe,frame')){if(n.contentWindow===e.source){f=n;break}}}catch(x){}if(!f)return;const r=f.getBoundingClientRect();send((r.left||0)+(+d.x||0),(r.top||0)+(+d.y||0),d.link)})}"#;

/// A page's right-click request. Only macOS and Linux use it; Windows asks the engine.
fn ctx_request(body: &str) -> Option<Msg> {
    let _ = body;
    #[cfg(not(windows))]
    if let Some(data) = body.strip_prefix("ctxreq:").filter(|d| d.len() < 2000) {
        return Some(Msg::ContextReq(data.to_string()));
    }
    None
}

/// Clicking or pressing Escape in a page closes the menu.
const AWAY: &str = "addEventListener('keydown',e=>{if(e.isTrusted&&e.key==='F11'){e.preventDefault();window.ipc.postMessage('key:full')}},true);addEventListener('mousedown',e=>{if(e.isTrusted)window.ipc.postMessage('key:away')},true);addEventListener('keydown',e=>{if(e.isTrusted&&e.key==='Escape')window.ipc.postMessage('key:away')},true)";

/// Our own UI (tab bar or menu): the only views allowed to send commands to Rust.
fn chrome(window: &Window, proxy: &Tx, bounds: Rect, setup: &str, bg: (u8, u8, u8, u8)) -> wry::Result<WebView> {
    let view = ui(proxy, setup, include_str!("toolbar.html"));
    #[cfg(target_os = "macos")]
    let view = view.with_transparent(true);
    let view = view.with_background_color(bg).with_bounds(bounds).build_as_child(window)?;
    #[cfg(windows)]
    if let Err(e) = recover(&view, proxy).and_then(|_| quiet(&view, true)) {
        eprintln!("the toolbar is not fully set up: {e}");
    }
    Ok(view)
}

fn ui(proxy: &Tx, setup: &str, html: &str) -> WebViewBuilder<'static> {
    let commands = proxy.clone();
    WebViewBuilder::new()
        .with_html(html.replace("/*THEME*/", THEME).replace("/*FONT*/", FONT))
        // These views may send commands, so no web address may ever load in them.
        .with_navigation_handler(|url| !["http:", "https:", "file:", "ftp:"].iter().any(|p| url.starts_with(p)))
        .with_incognito(private())
        .with_devtools(true)
        .extensions()
        .with_initialization_script(KEYS)
        .with_initialization_script(setup)
        .with_ipc_handler(move |req| {
            let body = req.body();
            let msg = match ctx_request(body) {
                Some(msg) => msg,
                None => match body.strip_prefix("key:") {
                    Some(k) => Msg::Key(k.to_string()),
                    None => Msg::Command(body.clone()),
                },
            };
            let _ = commands.send_event(msg);
        })
}

/// The menu gets its own see-through window, so it can have round corners and a shadow.
fn menu_window(window: &Window, target: &tao::event_loop::EventLoopWindowTarget<Msg>, proxy: &Tx) -> Result<(WebView, Window), String> {
    let builder = WindowBuilder::new().with_decorations(false).with_transparent(true).with_resizable(false).with_visible(false);
    #[cfg(windows)]
    let builder = {
        use tao::platform::windows::{WindowBuilderExtWindows, WindowExtWindows};
        builder.with_owner_window(window.hwnd() as _).with_skip_taskbar(true).with_undecorated_shadow(false)
    };
    #[cfg(target_os = "macos")]
    let builder = {
        use tao::platform::macos::{WindowBuilderExtMacOS, WindowExtMacOS};
        builder.with_parent_window(window.ns_window()).with_has_shadow(false)
    };
    #[cfg(windows)]
    let builder = builder.with_focused(false);
    let pop = builder.build(target).map_err(|e| e.to_string())?;
    #[cfg(windows)]
    {
        // The menu never takes the keyboard from its window, even when it is clicked.
        use tao::platform::windows::WindowExtWindows;
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::WindowsAndMessaging::{GetWindowLongPtrW, SetWindowLongPtrW, GWL_EXSTYLE, WS_EX_NOACTIVATE};
        unsafe {
            let hwnd = HWND(pop.hwnd() as _);
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            let _ = SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex | WS_EX_NOACTIVATE.0 as isize);
        }
    }
    place(window, &pop, None);
    let view = ui(proxy, "window.POPUP=true", include_str!("toolbar.html"));
    // A click on the menu works even while its window is not the one with the keyboard.
    #[cfg(target_os = "macos")]
    let view = view.with_accept_first_mouse(true);
    let view = view.with_transparent(true).build(&pop).map_err(|e| e.to_string())?;
    #[cfg(windows)]
    if let Err(e) = recover(&view, proxy).and_then(|_| quiet(&view, false)) {
        eprintln!("the menu is not fully set up: {e}");
    }
    Ok((view, pop))
}

/// Shows the menu window without taking the keyboard from the window it belongs to.
fn show_popup(pop: &Window) {
    #[cfg(target_os = "macos")]
    mac::show_popup(pop);
    #[cfg(windows)]
    {
        use tao::platform::windows::WindowExtWindows;
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_SHOWNOACTIVATE};
        unsafe {
            let _ = ShowWindow(HWND(pop.hwnd() as _), SW_SHOWNOACTIVATE);
        }
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    pop.set_visible(true);
}

/// Hides the menu window.
fn hide_popup(pop: &Window) {
    #[cfg(windows)]
    {
        use tao::platform::windows::WindowExtWindows;
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_HIDE};
        unsafe {
            let _ = ShowWindow(HWND(pop.hwnd() as _), SW_HIDE);
        }
    }
    #[cfg(not(windows))]
    pop.set_visible(false);
}

/// Keeps the menu under the three dots, or the site panel (`left`) under the start of the address bar.
fn place(window: &Window, pop: &Window, left: Option<f64>) {
    let left = left.map(|l| l + side());
    let scale = window.scale_factor();
    let size = window.inner_size().to_logical::<f64>(scale);
    let pad = top_pad(window);
    let width = if left.is_some() { 348.0 } else { MENU };
    let x = left.unwrap_or(size.width - MENU);
    pop.set_inner_size(LogicalSize::new(width, (size.height - head() - pad).clamp(200.0, 700.0)));
    if let Ok(at) = window.inner_position() {
        pop.set_outer_position(dpi::PhysicalPosition::new(at.x + (x * scale) as i32, at.y + ((head() - 8.0 + pad) * scale) as i32));
    }
}

/// Shows a downloaded file in its folder. It is never run from here.
fn reveal(file: &str) {
    #[cfg(windows)]
    let spawned = {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("explorer").raw_arg(format!("/select,\"{file}\"")).spawn()
    };
    #[cfg(target_os = "macos")]
    let spawned = std::process::Command::new("open").arg("-R").arg(file).spawn();
    #[cfg(not(any(windows, target_os = "macos")))]
    let spawned = std::process::Command::new("xdg-open").arg(std::path::Path::new(file).parent().unwrap_or(std::path::Path::new("."))).spawn();
    if let Err(e) = spawned {
        eprintln!("could not show file: {e}");
    }
}

/// Every view shares one engine profile, so they must all agree on this.
trait Extensions {
    fn extensions(self) -> Self;
}

impl Extensions for WebViewBuilder<'_> {
    fn extensions(self) -> Self {
        #[cfg(windows)]
        return wry::WebViewBuilderExtWindows::with_browser_extensions_enabled(self, true);
        #[cfg(not(windows))]
        self
    }
}

fn extensions_dir() -> Option<std::path::PathBuf> {
    session_path().map(|p| p.with_file_name("rusty-extensions"))
}

fn open_page(window: &Window, proxy: &Tx, tab: &Tab, cfg: &Value) -> wry::Result<WebView> {
    // What this page says follows the tab, whichever window it is in.
    let proxy = &Tx { proxy: proxy.proxy.clone(), from: tab.id };
    if let Some(name) = internal(&tab.url) {
        let html = match name {
            "settings" => include_str!("settings.html"),
            "welcome" => include_str!("welcome.html"),
            _ => include_str!("toolbar.html"),
        };
        let builder = ui(proxy, &format!("window.PAGE='{name}';window.VERSION={}", serde_json::json!(env!("CARGO_PKG_VERSION"))), html);
        #[cfg(not(windows))]
        let builder = builder.with_initialization_script_for_main_only(CTX, false);
        let view = builder
            .with_background_color(backdrop(window, cfg))
            .with_bounds(layout(window).1)
            .build_as_child(window)?;
        #[cfg(target_os = "macos")]
        mac::lower(&view);
        #[cfg(windows)]
        if let Err(e) = recover(&view, proxy).and_then(|_| quiet(&view, true)) {
            eprintln!("this page is not fully set up: {e}");
        }
        #[cfg(windows)]
        if let Err(e) = load_extensions(&view, proxy) {
            eprintln!("extensions are unavailable: {e}");
        }
        #[cfg(windows)]
        if let Err(e) = context::attach(&view, proxy) {
            eprintln!("the right-click menu is unavailable: {e}");
        }
        return Ok(view);
    }
    let view = build_page(window, proxy, tab, cfg)?;
    // On its own, so another feature failing can't bring back the engine's prompts.
    #[cfg(windows)]
    if let Err(e) = ask::attach(&view, proxy, cfg) {
        eprintln!("Butterfly's prompts are unavailable: {e}");
    }
    #[cfg(windows)]
    if let Err(e) = native(&view, proxy, cfg).and_then(|_| follow_address(&view, proxy, tab.id)).and_then(|_| follow_favicon(&view, proxy, tab.id)).and_then(|_| follow_history(&view, proxy)).and_then(|_| context::attach(&view, proxy)).and_then(|_| signin::attach(&view, proxy)) {
        eprintln!("some browser features are unavailable: {e}");
    }
    Ok(view)
}

/// Reports the icon a page declares, which often isn't at /favicon.ico.
#[cfg(windows)]
fn follow_favicon(view: &WebView, proxy: &Tx, id: u32) -> windows_core::Result<()> {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_15;
    use windows_core::Interface;
    let proxy = proxy.clone();
    let changed = webview2_com::FaviconChangedEventHandler::create(Box::new(move |core, _| {
        let Some(core) = core else { return Ok(()) };
        let mut uri = windows_core::PWSTR::null();
        unsafe { core.cast::<ICoreWebView2_15>()?.FaviconUri(&mut uri)? };
        let _ = proxy.send_event(Msg::Favicon(id, webview2_com::take_pwstr(uri)));
        Ok(())
    }));
    unsafe { view.controller().CoreWebView2()?.cast::<ICoreWebView2_15>()?.add_FaviconChanged(&changed, &mut Default::default()) }
}

/// Features wry doesn't expose: video full screen, saved passwords, extensions.
#[cfg(windows)]
fn native(view: &WebView, proxy: &Tx, cfg: &Value) -> windows_core::Result<()> {
    use webview2_com::Microsoft::Web::WebView2::Win32::*;
    use webview2_com::ContainsFullScreenElementChangedEventHandler;
    use windows_core::{Interface, BOOL};
    let sender = proxy.clone();
    let audio = proxy.clone();
    let finder = proxy.clone();
    let proxy = proxy.clone();
    unsafe {
        let core = view.controller().CoreWebView2()?;
        let changed = ContainsFullScreenElementChangedEventHandler::create(Box::new(move |core, _| {
            if let Some(core) = core {
                let mut on = BOOL::default();
                core.ContainsFullScreenElement(&mut on)?;
                let _ = proxy.send_event(Msg::VideoFull(on.as_bool()));
            }
            Ok(())
        }));
        core.add_ContainsFullScreenElementChanged(&changed, &mut Default::default())?;
        let sound = webview2_com::IsDocumentPlayingAudioChangedEventHandler::create(Box::new(move |_, _| {
            let _ = audio.send_event(Msg::Audio);
            Ok(())
        }));
        core.cast::<ICoreWebView2_8>()?.add_IsDocumentPlayingAudioChanged(&sound, &mut Default::default())?;
        // JavaScript off applies to websites only; Butterfly's own pages need it.
        let starting = webview2_com::NavigationStartingEventHandler::create(Box::new(|core, args| {
            if let (Some(core), Some(args)) = (core, args) {
                let mut uri = windows_core::PWSTR::null();
                args.Uri(&mut uri)?;
                let web = is_web(&webview2_com::take_pwstr(uri));
                core.Settings()?.SetIsScriptEnabled(!web || text(&load_cfg(), "js", "on") == "on")?;
            }
            Ok(())
        }));
        core.add_NavigationStarting(&starting, &mut Default::default())?;
        let failed = webview2_com::NavigationCompletedEventHandler::create(Box::new(|core, args| {
            if let (Some(core), Some(args)) = (core, args) {
                let mut ok = BOOL::default();
                args.IsSuccess(&mut ok)?;
                if !ok.as_bool() {
                    let mut status = COREWEBVIEW2_WEB_ERROR_STATUS::default();
                    args.WebErrorStatus(&mut status)?;
                    let mut uri = windows_core::PWSTR::null();
                    core.Source(&mut uri)?;
                    let script = error_script(status.0, &webview2_com::take_pwstr(uri), &load_cfg());
                    let done = webview2_com::ExecuteScriptCompletedHandler::create(Box::new(|_, _| Ok(())));
                    core.ExecuteScript(&windows_core::HSTRING::from(script), &done)?;
                }
            }
            Ok(())
        }));
        core.add_NavigationCompleted(&failed, &mut Default::default())?;
        let permission = webview2_com::PermissionRequestedEventHandler::create(Box::new(|_, args| {
            if let Some(args) = args {
                let mut kind = COREWEBVIEW2_PERMISSION_KIND::default();
                args.PermissionKind(&mut kind)?;
                let key = if kind == COREWEBVIEW2_PERMISSION_KIND_CAMERA {
                    "camera"
                } else if kind == COREWEBVIEW2_PERMISSION_KIND_MICROPHONE {
                    "mic"
                } else if kind == COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION {
                    "location"
                } else if kind == COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS {
                    "notifications"
                } else {
                    return Ok(());
                };
                if text(&load_cfg(), key, "ask") == "block" {
                    args.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY)?;
                }
            }
            Ok(())
        }));
        core.add_PermissionRequested(&permission, &mut Default::default())?;
        let keys = webview2_com::AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
            use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_MENU, VK_SHIFT};
            if let Some(args) = args {
                let (mut kind, mut key) = (Default::default(), 0u32);
                args.KeyEventKind(&mut kind)?;
                args.VirtualKey(&mut key)?;
                let ctrl = GetKeyState(VK_CONTROL.0 as i32) < 0;
                // F7 would open the engine's "turn on caret browsing?" box.
                if key == 0x76 {
                    args.SetHandled(true)?;
                }
                if kind == webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN {
                    let shift = GetKeyState(VK_SHIFT.0 as i32) < 0;
                    // AltGr also reports Ctrl, so Alt has to be up.
                    let plain = ctrl && GetKeyState(VK_MENU.0 as i32) >= 0;
                    // Caught here, before the page, so they also work inside embedded frames and on error pages.
                    // 0x46 is F, 0x47 is G, 0x72 is F3, 0x54 is T, 0x57 is W, 0x4E is N.
                    let shortcut = match key {
                        0x46 | 0x47 if ctrl => Some("f"),
                        0x72 => Some("f"),
                        0x54 if plain => Some(if shift { "reopen" } else { "t" }),
                        0x57 if plain && !shift => Some("w"),
                        0x4E if plain && !shift => Some("n"),
                        // Ctrl+P
                        0x50 if plain && !shift => Some("p"),
                        _ => None,
                    };
                    if let Some(name) = shortcut {
                        args.SetHandled(true)?;
                        let mut status = Default::default();
                        args.PhysicalKeyStatus(&mut status)?;
                        // Holding Ctrl+N would otherwise open window after window.
                        if name != "n" || !status.WasKeyDown.as_bool() {
                            let _ = finder.send_event(Msg::Key(name.into()));
                        }
                    }
                }
            }
            Ok(())
        }));
        view.controller().add_AcceleratorKeyPressed(&keys, &mut Default::default())?;
        let progress = sender.clone();
        let download = webview2_com::DownloadStartingEventHandler::create(Box::new(move |_, args| {
            if let Some(args) = args {
                args.SetHandled(true)?;
                let op = args.DownloadOperation()?;
                static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
                let id = NEXT.fetch_add(1, Ordering::Relaxed);
                RUNNING.with(|r| r.borrow_mut().insert(id, op.clone()));
                let (one, two) = (progress.clone(), progress.clone());
                let mut uri = windows_core::PWSTR::null();
                op.Uri(&mut uri)?;
                // Only ordinary web links are kept; a data: address can be enormous.
                let url = Some(webview2_com::take_pwstr(uri)).filter(|u| u.starts_with("http") && u.len() <= 2000).unwrap_or_default();
                let info = std::rc::Rc::new((url, now_secs(), std::time::Instant::now()));
                let (first, second) = (info.clone(), info.clone());
                let bytes = webview2_com::BytesReceivedChangedEventHandler::create(Box::new(move |op, _| op.map_or(Ok(()), |op| report(&one, id, &first, &op))));
                op.add_BytesReceivedChanged(&bytes, &mut Default::default())?;
                let state = webview2_com::StateChangedEventHandler::create(Box::new(move |op, _| op.map_or(Ok(()), |op| report(&two, id, &second, &op))));
                op.add_StateChanged(&state, &mut Default::default())?;
                report(&progress, id, &info, &op)?;
            }
            Ok(())
        }));
        core.cast::<ICoreWebView2_4>()?.add_DownloadStarting(&download, &mut Default::default())?;
    }
    recover(view, &sender)?;
    apply(view, cfg)?;
    load_extensions(view, &sender)
}

/// A view whose engine process has died stays blank until something brings it back.
#[cfg(windows)]
fn recover(view: &WebView, proxy: &Tx) -> windows_core::Result<()> {
    use webview2_com::Microsoft::Web::WebView2::Win32::*;
    let proxy = proxy.clone();
    let started = std::time::Instant::now();
    let mut last: Option<std::time::Instant> = None;
    let failed = webview2_com::ProcessFailedEventHandler::create(Box::new(move |core, args| {
        let (Some(core), Some(args)) = (core, args) else { return Ok(()) };
        let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
        unsafe { args.ProcessFailedKind(&mut kind)? };
        eprintln!("an engine process failed (kind {})", kind.0);
        if kind == COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED {
            // The whole engine is gone, so only a restart helps. Once, and not straight after starting.
            static DONE: AtomicBool = AtomicBool::new(false);
            if !extra() && started.elapsed().as_secs() > 30 && !DONE.swap(true, Ordering::Relaxed) {
                let _ = proxy.send_event(Msg::Command("restart".into()));
            }
        } else if kind == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED && last.map_or(true, |t| t.elapsed().as_secs() > 30) {
            // At most once in 30 seconds, so it can't loop.
            last = Some(std::time::Instant::now());
            unsafe { core.Reload()? };
        }
        Ok(())
    }));
    unsafe { view.controller().CoreWebView2()?.add_ProcessFailed(&failed, &mut Default::default()) }
}

#[cfg(windows)]
thread_local! {
    /// Downloads still in progress. WebView2 calls us on the UI thread only.
    static RUNNING: std::cell::RefCell<std::collections::HashMap<usize, webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2DownloadOperation>> = Default::default();
}

#[cfg(windows)]
fn cancel_download(id: usize) {
    // Taken out first: cancelling can call straight back into `report`.
    if let Some(op) = RUNNING.with(|r| r.borrow_mut().remove(&id)) {
        if let Err(e) = unsafe { op.Cancel() } {
            eprintln!("could not cancel download: {e}");
        }
    }
}

#[cfg(windows)]
fn report(proxy: &Tx, id: usize, info: &(String, u64, std::time::Instant), op: &webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2DownloadOperation) -> windows_core::Result<()> {
    use webview2_com::Microsoft::Web::WebView2::Win32::*;
    use windows_core::PWSTR;
    let (mut got, mut total, mut state, mut file) = (0i64, 0i64, COREWEBVIEW2_DOWNLOAD_STATE::default(), PWSTR::null());
    unsafe {
        op.BytesReceived(&mut got)?;
        op.TotalBytesToReceive(&mut total)?;
        op.State(&mut state)?;
        op.ResultFilePath(&mut file)?;
    }
    let file = webview2_com::take_pwstr(file);
    let name = file.rsplit(['\\', '/']).next().unwrap_or("download").to_string();
    let state = if state == COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED || (total > 0 && got >= total) { 1 } else if state == COREWEBVIEW2_DOWNLOAD_STATE_INTERRUPTED { 2 } else { 0 };
    // Removing it succeeds only once, so each finished file is saved to the list once.
    if state != 0 && RUNNING.with(|r| r.borrow_mut().remove(&id)).is_some() && state == 1 {
        let _ = proxy.send_event(Msg::Done(serde_json::json!({
            "path": file, "url": info.0, "size": got.max(total),
            "started": info.1, "finished": now_secs(), "secs": info.2.elapsed().as_secs_f64(),
        })));
    }
    let _ = proxy.send_event(Msg::Progress(id, name, got, total, state));
    Ok(())
}

/// Older lists saved only the path.
fn saved_path(entry: &Value) -> Option<&str> {
    entry.as_str().or_else(|| entry["path"].as_str())
}

fn files_script(cfg: &Value) -> String {
    let rows: Vec<_> = cfg["downloads"].as_array().into_iter().flatten().map(|e| {
        let path = std::path::Path::new(saved_path(e).unwrap_or(""));
        let file = std::fs::metadata(path).ok();
        // Older entries take their size and time from the file itself.
        let size = e["size"].as_u64().or_else(|| file.as_ref().map(|m| m.len()));
        let finished = e["finished"].as_u64().or_else(|| file.as_ref()?.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok().map(|d| d.as_secs()));
        #[cfg(windows)]
        let icon = win::file_icon(path);
        #[cfg(not(windows))]
        let icon: Option<String> = None;
        serde_json::json!([path.to_string_lossy().rsplit(['\\', '/']).next(), e["url"], size, e["started"], finished, e["secs"], icon])
    }).collect();
    format!("setFiles({})", serde_json::json!(rows))
}

type Download = (usize, String, i64, i64, std::time::Instant, u8);

fn dl_script(list: &[Download]) -> String {
    let rows: Vec<_> = list.iter().map(|d| (&d.1, d.2, d.3, d.4.elapsed().as_secs_f64(), d.5, d.0)).collect();
    format!("setDownloads({})", serde_json::json!(rows))
}

/// Butterfly's own views never show the engine's shortcut boxes or status bar.
/// `right_click` keeps the menu that context.rs redraws.
#[cfg(windows)]
fn quiet(view: &WebView, right_click: bool) -> windows_core::Result<()> {
    use webview2_com::Microsoft::Web::WebView2::Win32::{ICoreWebView2Settings3, ICoreWebView2Settings4};
    use windows_core::Interface;
    unsafe {
        let settings = view.controller().CoreWebView2()?.Settings()?;
        settings.SetIsStatusBarEnabled(false)?;
        let forms = settings.cast::<ICoreWebView2Settings4>()?;
        forms.SetIsGeneralAutofillEnabled(false)?;
        forms.SetIsPasswordAutosaveEnabled(false)?;
        if !right_click {
            settings.SetAreDefaultContextMenusEnabled(false)?;
        }
        settings.cast::<ICoreWebView2Settings3>()?.SetAreBrowserAcceleratorKeysEnabled(false)
    }
}

#[cfg(windows)]
fn print_page(view: &WebView) -> windows_core::Result<()> {
    use webview2_com::Microsoft::Web::WebView2::Win32::{ICoreWebView2_16, COREWEBVIEW2_PRINT_DIALOG_KIND_SYSTEM};
    use windows_core::Interface;
    unsafe { view.controller().CoreWebView2()?.cast::<ICoreWebView2_16>()?.ShowPrintUI(COREWEBVIEW2_PRINT_DIALOG_KIND_SYSTEM) }
}

#[cfg(windows)]
fn save_pdf(view: &WebView, file: &std::path::Path, proxy: &Tx) -> windows_core::Result<()> {
    use webview2_com::Microsoft::Web::WebView2::Win32::{ICoreWebView2PrintSettings, ICoreWebView2_7};
    use windows_core::{Interface, HSTRING};
    let proxy = proxy.clone();
    let done = webview2_com::PrintToPdfCompletedHandler::create(Box::new(move |result, ok| {
        if result.is_err() || !bool::from(ok) {
            let _ = proxy.send_event(Msg::Notice("Could not save the PDF.".into()));
        }
        Ok(())
    }));
    unsafe {
        view.controller().CoreWebView2()?.cast::<ICoreWebView2_7>()?.PrintToPdf(&HSTRING::from(file.as_os_str()), None::<&ICoreWebView2PrintSettings>, &done)
    }
}

/// Sites like the Web Store change the address without loading a new page.
#[cfg(windows)]
fn follow_address(view: &WebView, proxy: &Tx, id: u32) -> windows_core::Result<()> {
    let proxy = proxy.clone();
    let changed = webview2_com::SourceChangedEventHandler::create(Box::new(move |core, _| {
        if let Some(core) = core {
            let mut uri = windows_core::PWSTR::null();
            unsafe { core.Source(&mut uri)? };
            let _ = proxy.send_event(Msg::Url(id, webview2_com::take_pwstr(uri)));
        }
        Ok(())
    }));
    unsafe { view.controller().CoreWebView2()?.add_SourceChanged(&changed, &mut Default::default()) }
}

#[cfg(windows)]
fn follow_history(view: &WebView, proxy: &Tx) -> windows_core::Result<()> {
    let proxy = proxy.clone();
    let changed = webview2_com::HistoryChangedEventHandler::create(Box::new(move |_, _| {
        let _ = proxy.send_event(Msg::History);
        Ok(())
    }));
    unsafe { view.controller().CoreWebView2()?.add_HistoryChanged(&changed, &mut Default::default()) }
}

/// Whether the page can go (back, forward).
#[cfg(windows)]
fn history(view: &WebView) -> (bool, bool) {
    use windows_core::BOOL;
    let (mut back, mut forward) = (BOOL::default(), BOOL::default());
    let asked = unsafe {
        view.controller().CoreWebView2().and_then(|core| {
            core.CanGoBack(&mut back)?;
            core.CanGoForward(&mut forward)
        })
    };
    if let Err(e) = asked {
        eprintln!("could not read the page history: {e}");
    }
    (back.as_bool(), forward.as_bool())
}

#[cfg(not(windows))]
fn history(_: &WebView) -> (bool, bool) {
    (true, true)
}

#[cfg(windows)]
fn suspend(view: &WebView) -> windows_core::Result<()> {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_3;
    use windows_core::Interface;
    let done = webview2_com::TrySuspendCompletedHandler::create(Box::new(|_, _| Ok(())));
    unsafe { view.controller().CoreWebView2()?.cast::<ICoreWebView2_3>()?.TrySuspend(&done) }
}

#[cfg(windows)]
fn playing(view: &WebView) -> bool {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_8;
    use windows_core::{Interface, BOOL};
    let mut on = BOOL::default();
    let asked = unsafe {
        view.controller()
            .CoreWebView2()
            .and_then(|core| core.cast::<ICoreWebView2_8>())
            .and_then(|core| core.IsDocumentPlayingAudio(&mut on))
    };
    asked.is_ok() && on.as_bool()
}

#[cfg(target_os = "macos")]
fn playing(view: &WebView) -> bool {
    mac::playing(view)
}

#[cfg(not(any(windows, target_os = "macos")))]
fn playing(_: &WebView) -> bool {
    false
}

/// The engine's own list of what is using memory.
#[cfg(windows)]
fn task_manager(view: &WebView) -> windows_core::Result<()> {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_6;
    use windows_core::Interface;
    unsafe { view.controller().CoreWebView2()?.cast::<ICoreWebView2_6>()?.OpenTaskManagerWindow() }
}

/// Settings that can change while a page is open.
#[cfg(windows)]
fn apply(view: &WebView, cfg: &Value) -> windows_core::Result<()> {
    use webview2_com::Microsoft::Web::WebView2::Win32::*;
    use windows_core::{Interface, HSTRING};
    let on = |key: &str, default: &str| cfg[key].as_str().unwrap_or(default) == "on";
    unsafe {
        let core = view.controller().CoreWebView2()?;
        let settings = core.Settings()?;
        // Butterfly shows link addresses itself (see LINKS).
        settings.SetIsStatusBarEnabled(false)?;
        let forms: ICoreWebView2Settings4 = settings.cast()?;
        // Butterfly has its own password manager and autofill, so the engine's stay off.
        forms.SetIsPasswordAutosaveEnabled(false)?;
        forms.SetIsGeneralAutofillEnabled(false)?;
        settings.cast::<ICoreWebView2Settings5>()?.SetIsPinchZoomEnabled(on("pinch", "on"))?;
        settings.cast::<ICoreWebView2Settings6>()?.SetIsSwipeNavigationEnabled(on("swipe", "on"))?;
        let profile = core.cast::<ICoreWebView2_13>()?.Profile()?;
        let level = match text(cfg, "tracking", "balanced") {
            "off" => COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_NONE,
            "basic" => COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_BASIC,
            "strict" => COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_STRICT,
            _ => COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_BALANCED,
        };
        profile.cast::<ICoreWebView2Profile3>()?.SetPreferredTrackingPreventionLevel(level)?;
        if let Some(dir) = cfg["dlfolder"].as_str() {
            profile.SetDefaultDownloadFolderPath(&HSTRING::from(dir))?;
        }
    }
    Ok(())
}

#[cfg(windows)]
use webview2_com::Microsoft::Web::WebView2::Win32::{ICoreWebView2BrowserExtension, ICoreWebView2Profile7};

#[cfg(windows)]
fn profile(view: &WebView) -> windows_core::Result<ICoreWebView2Profile7> {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_13;
    use windows_core::Interface;
    unsafe { view.controller().CoreWebView2()?.cast::<ICoreWebView2_13>()?.Profile()?.cast() }
}

/// Where the engine keeps an extension that was installed into its own profile.
#[cfg(windows)]
fn installed_folder(view: &WebView, id: &str) -> Option<String> {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Profile;
    use windows_core::{Interface, PWSTR};
    let mut path = PWSTR::null();
    unsafe { profile(view).ok()?.cast::<ICoreWebView2Profile>().ok()?.ProfilePath(&mut path).ok()? };
    let dir = std::path::Path::new(&webview2_com::take_pwstr(path)).join("Extensions").join(id);
    let versions = std::fs::read_dir(dir).ok()?.flatten().map(|e| e.path());
    versions.filter(|p| p.join("manifest.json").is_file()).max().map(|p| p.display().to_string())
}

/// Loads everything in the extensions folder, once per run.
#[cfg(windows)]
fn load_extensions(view: &WebView, proxy: &Tx) -> windows_core::Result<()> {
    static LOADED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if LOADED.swap(true, std::sync::atomic::Ordering::Relaxed) {
        return Ok(());
    }
    // Ask what is already installed, so the toolbar knows without being opened.
    if !private() {
        let _ = proxy.send_event(Msg::Command("extlist".into()));
    }
    if let Some(folders) = extensions_dir().and_then(|d| std::fs::read_dir(d).ok()) {
        let profile = profile(view)?;
        for folder in folders.flatten().filter(|f| f.path().is_dir()) {
            add_extension(&profile, folder.path(), false, proxy)?;
        }
    }
    Ok(())
}

/// `fresh` means we just copied it in, so a copy that fails to load is removed.
#[cfg(windows)]
fn add_extension(profile: &ICoreWebView2Profile7, folder: std::path::PathBuf, fresh: bool, proxy: &Tx) -> windows_core::Result<()> {
    use webview2_com::{take_pwstr, BrowserExtensionEnableCompletedHandler, ProfileAddBrowserExtensionCompletedHandler};
    use windows_core::{HSTRING, PWSTR};
    let proxy = proxy.clone();
    let path = HSTRING::from(folder.as_os_str());
    let done = ProfileAddBrowserExtensionCompletedHandler::create(Box::new(move |result, extension| {
        match (result, extension) {
            (Ok(()), Some(extension)) => {
                let mut id = PWSTR::null();
                unsafe { extension.Id(&mut id)? };
                let id = take_pwstr(id);
                // Keep it off if the user turned it off earlier.
                if load_cfg()["extoff"].as_array().is_some_and(|off| off.iter().any(|x| *x == id.as_str())) {
                    let ignore = BrowserExtensionEnableCompletedHandler::create(Box::new(|_| Ok(())));
                    unsafe { extension.Enable(false, &ignore)? };
                }
                let _ = proxy.send_event(Msg::ExtLoaded(id, folder.clone()));
            }
            (Err(e), _) => {
                if fresh {
                    let _ = std::fs::remove_dir_all(&folder);
                }
                let _ = proxy.send_event(Msg::Notice(format!("Could not load the extension: {e}")));
            }
            _ => {}
        }
        Ok(())
    }));
    unsafe { profile.AddBrowserExtension(&path, &done) }
}

#[cfg(windows)]
fn read_extension(extension: &ICoreWebView2BrowserExtension) -> windows_core::Result<(String, String, bool)> {
    use webview2_com::take_pwstr;
    use windows_core::{BOOL, PWSTR};
    let (mut id, mut name, mut on) = (PWSTR::null(), PWSTR::null(), BOOL::default());
    unsafe {
        extension.Id(&mut id)?;
        extension.Name(&mut name)?;
        extension.IsEnabled(&mut on)?;
    }
    Ok((take_pwstr(id), take_pwstr(name), on.as_bool()))
}

/// List, toggle or remove extensions. The engine answers later, through messages.
#[cfg(windows)]
fn extension_command(view: &WebView, proxy: &Tx, what: &str, id: &str) -> windows_core::Result<()> {
    use webview2_com::{BrowserExtensionEnableCompletedHandler, BrowserExtensionRemoveCompletedHandler, ProfileGetBrowserExtensionsCompletedHandler};
    let (proxy, what, id) = (proxy.clone(), what.to_string(), id.to_string());
    let handler = ProfileGetBrowserExtensionsCompletedHandler::create(Box::new(move |result, list| {
        result?;
        let mut found = Vec::new();
        if let Some(list) = list {
            let mut count = 0u32;
            unsafe {
                list.Count(&mut count)?;
                for i in 0..count {
                    found.push(list.GetValueAtIndex(i)?);
                }
            }
        }
        if what == "extlist" {
            let _ = proxy.send_event(Msg::Extensions(found.iter().filter_map(|x| read_extension(x).ok()).collect()));
            return Ok(());
        }
        let Some(extension) = found.into_iter().find(|x| read_extension(x).is_ok_and(|info| info.0 == id)) else {
            return Ok(());
        };
        if what == "exttoggle" {
            let on = !read_extension(&extension)?.2;
            let done = BrowserExtensionEnableCompletedHandler::create(Box::new(move |result| {
                result?;
                let _ = proxy.send_event(Msg::ExtState(id.clone(), on));
                Ok(())
            }));
            unsafe { extension.Enable(on, &done) }
        } else {
            let done = BrowserExtensionRemoveCompletedHandler::create(Box::new(move |result| {
                result?;
                let _ = proxy.send_event(Msg::ExtRemoved(id.clone()));
                Ok(())
            }));
            unsafe { extension.Remove(&done) }
        }
    }));
    unsafe { profile(view)?.GetBrowserExtensions(&handler) }
}

/// The page to show for an extension: WebView2 has no extension toolbar buttons.
fn extension_page(folder: &str) -> Option<String> {
    let manifest = std::fs::read_to_string(std::path::Path::new(folder).join("manifest.json")).ok()?;
    let m: Value = serde_json::from_str(&manifest).ok()?;
    // Bound to a name so the borrow of `m` ends before `m` is dropped.
    let page = [&m["options_page"], &m["options_ui"]["page"], &m["action"]["default_popup"], &m["browser_action"]["default_popup"]]
        .into_iter()
        .find_map(Value::as_str)
        .map(|p| p.trim_start_matches('/').to_string());
    page
}

/// Base64 for small pictures on systems without a Windows helper.
#[cfg(not(windows))]
fn b64(data: &[u8]) -> String {
    const SET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for c in data.chunks(3) {
        let n = c.iter().enumerate().fold(0u32, |n, (i, b)| n | (*b as u32) << (16 - 8 * i));
        for i in 0..4 {
            out.push(if i <= c.len() { SET[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    out
}

/// The extension's own picture and the sites it asks to read, from its manifest.
fn extension_looks(folder: &str) -> (Option<String>, Vec<Value>) {
    let dir = std::path::Path::new(folder);
    let m: Value = std::fs::read_to_string(dir.join("manifest.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let scripts = m["content_scripts"].as_array().into_iter().flatten().map(|s| &s["matches"]);
    let sites = [&m["host_permissions"], &m["permissions"]]
        .into_iter()
        .chain(scripts)
        .filter_map(Value::as_array)
        .flatten()
        .filter(|s| s.as_str().is_some_and(|s| s == "<all_urls>" || s.contains("://")))
        .cloned()
        .collect();
    let mut icons: Vec<(u32, &str)> = m["icons"].as_object().into_iter().flatten().filter_map(|(size, file)| Some((size.parse().ok()?, file.as_str()?))).collect();
    icons.sort();
    // The smallest one that is still sharp.
    let icon = icons.iter().find(|i| i.0 >= 32).or(icons.last()).and_then(|i| {
        let file = i.1.trim_start_matches('/');
        if file.contains("..") {
            return None;
        }
        let bytes = std::fs::read(dir.join(file)).ok().filter(|b| b.len() < 200_000)?;
        let kind = if file.ends_with(".svg") { "svg+xml" } else { "png" };
        #[cfg(windows)]
        return Some(format!("data:image/{kind};base64,{}", win::base64(&bytes)));
        #[cfg(not(windows))]
        {
            Some(format!("data:image/{kind};base64,{}", b64(&bytes)))
        }
    });
    (icon, sites)
}

fn copy_dir(from: &std::path::Path, to: &std::path::Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        let kind = entry.file_type()?;
        // Chrome adds _metadata to installed extensions; it can't be loaded unpacked.
        if kind.is_dir() && entry.file_name().to_str() != Some("_metadata") {
            copy_dir(&entry.path(), &target)?;
        } else if kind.is_file() {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

/// Copies a picked folder into our own, so it still works if the original moves.
fn import_extension(picked: &std::path::Path) -> Result<(std::path::PathBuf, bool), String> {
    if !picked.join("manifest.json").is_file() {
        return Err("That folder has no manifest.json. Pick the extension's own folder.".into());
    }
    let dir = extensions_dir().ok_or("No data folder found.")?;
    if picked.parent() == Some(dir.as_path()) {
        return Ok((picked.to_path_buf(), false));
    }
    if dir.starts_with(picked) {
        return Err("Pick the extension's own folder.".into());
    }
    let name = picked.file_name().and_then(|n| n.to_str()).unwrap_or("extension");
    let mut to = dir.join(name);
    let mut n = 2;
    while to.exists() {
        to = dir.join(format!("{name}-{n}"));
        n += 1;
    }
    copy_dir(picked, &to).map_err(|e| format!("Could not copy the extension: {e}"))?;
    Ok((to, true))
}

/// Linux has no built-in extension engine, so Butterfly runs each extension's content scripts itself.
/// Extensions are unpacked folders with a manifest.json, the same layout Chrome uses.
#[cfg(target_os = "linux")]
mod linux_ext {
    use super::*;

    fn manifest(folder: &str) -> Option<Value> {
        let text = std::fs::read_to_string(std::path::Path::new(folder).join("manifest.json")).ok()?;
        let m: Value = serde_json::from_str(&text).ok()?;
        m.is_object().then_some(m)
    }

    fn name_of(id: &str, folder: &str) -> String {
        let name = manifest(folder).and_then(|m| m["name"].as_str().map(str::to_string)).unwrap_or_default();
        if name.is_empty() || name.starts_with("__MSG_") {
            id.to_string()
        } else {
            name
        }
    }

    /// Every extension in the extensions folder, plus older ones still in the settings.
    /// New folders are added to the settings, and entries whose folder is gone are dropped.
    pub fn list() -> Vec<(String, String, bool)> {
        let mut cfg = load_cfg();
        let mut map = cfg["extfolders"].as_object().cloned().unwrap_or_default();
        let mut changed = false;
        if let Some(dir) = extensions_dir() {
            if let Ok(entries) = std::fs::read_dir(&dir) {
                for e in entries.flatten() {
                    let path = e.path();
                    if path.is_dir() && path.join("manifest.json").is_file() {
                        let id = e.file_name().to_string_lossy().to_string();
                        if !map.contains_key(&id) {
                            map.insert(id, serde_json::json!(path.display().to_string()));
                            changed = true;
                        }
                    }
                }
            }
        }
        let before = map.len();
        map.retain(|_, v| v.as_str().is_some_and(|p| std::path::Path::new(p).join("manifest.json").is_file()));
        changed |= map.len() != before;
        if changed {
            cfg["extfolders"] = Value::Object(map.clone());
            store(&cfg);
        }
        let off = cfg["extoff"].as_array().cloned().unwrap_or_default();
        map.iter()
            .filter_map(|(id, folder)| {
                let folder = folder.as_str()?;
                let on = !off.iter().any(|x| x == id.as_str());
                Some((id.clone(), name_of(id, folder), on))
            })
            .collect()
    }

    /// Does a Chrome match pattern like *://*.example.com/* cover this address?
    const MATCH_JS: &str = r#"function __bfMatch(p,href){if(p==='<all_urls>')return /^(https?|file|ftp):/.test(href);const m=/^(\*|https?|file|ftp):\/\/([^/]*)(\/.*)?$/.exec(p);if(!m)return false;if(m[1]!=='*'&&href.indexOf(m[1]+':')!==0)return false;let h='';try{h=new URL(href).hostname}catch(e){return false}const host=(m[2]||'').replace(/:\d+$/,'');if(host&&host!=='*'){if(host.slice(0,2)==='*.'){const t=host.slice(2);if(!(h===t||h.endsWith('.'+t)))return false}else if(h!==host)return false}const path=m[3]||'/*';let hp='/';try{hp=new URL(href).pathname+new URL(href).search}catch(e){}const rx=new RegExp('^'+path.split('*').map(s=>s.replace(/[.*+?^${}()|[\]\\]/g,'\\$&')).join('.*')+'$');return rx.test(hp)}"#;

    /// The wrapper around one content script. It checks the address, then runs the script
    /// with a small chrome.* stand-in so common extensions do not throw at once.
    const START_JS: &str = r#"(function(){if(!top)return;const P=__PATTERNS__;let ok=false;for(let i=0;i<P.length;i++){if(__bfMatch(P[i],location.href)){ok=true;break}}if(!ok)return;const id=__ID__,base=__BASE__,man=__MANIFEST__;const key='butterfly-ext:'+id+':';const rd=k=>{try{return JSON.parse(localStorage.getItem(key+k)||'null')}catch(e){return null}};const wr=(k,v)=>{try{localStorage.setItem(key+k,JSON.stringify(v))}catch(e){}};const area=()=>({get:(k,cb)=>{const out={};if(k==null){for(let i=0;i<localStorage.length;i++){const n=localStorage.key(i);if(n&&n.startsWith(key))out[n.slice(key.length)]=rd(n.slice(key.length))}}else if(typeof k==='string'){out[k]=rd(k)}else if(Array.isArray(k)){for(const x of k)out[x]=rd(x)}else{for(const x in k)out[x]=rd(x)}if(cb)setTimeout(()=>cb(out),0);return Promise.resolve(out)},set:(o,cb)=>{for(const k in o)wr(k,o[k]);if(cb)setTimeout(cb,0);return Promise.resolve()},remove:(k,cb)=>{for(const x of(Array.isArray(k)?k:[k])){try{localStorage.removeItem(key+x)}catch(e){}}if(cb)setTimeout(cb,0);return Promise.resolve()},clear:(cb)=>{if(cb)setTimeout(cb,0);return Promise.resolve()}});const chrome={runtime:{id:id,getURL:p=>base+String(p).replace(/^\\/+/,''),getManifest:()=>man,sendMessage:()=>Promise.resolve(),onMessage:{addListener(){}},lastError:undefined},storage:{local:area(),sync:area(),onChanged:{addListener(){}}}};try{__JS__}catch(e){console.error('[Butterfly extension '+id+']',e)}__CSS__})();"#;

    /// Scripts to run in every page: the content scripts of every turned-on extension.
    pub fn injection() -> String {
        let cfg = load_cfg();
        let off = cfg["extoff"].as_array().cloned().unwrap_or_default();
        let mut out = MATCH_JS.to_string();
        out.push('\n');
        if let Some(map) = cfg["extfolders"].as_object() {
            for (id, folder) in map {
                if off.iter().any(|x| x == id.as_str()) {
                    continue;
                }
                let Some(folder) = folder.as_str() else { continue };
                let dir = std::path::Path::new(folder);
                let Some(m) = manifest(folder) else { continue };
                let Some(scripts) = m["content_scripts"].as_array() else { continue };
                let base = format!("chrome-extension://{id}/");
                for s in scripts {
                    let patterns: Vec<&str> = s["matches"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
                    if patterns.is_empty() {
                        continue;
                    }
                    let mut js = String::new();
                    for file in s["js"].as_array().into_iter().flatten().filter_map(Value::as_str) {
                        if let Ok(src) = std::fs::read_to_string(dir.join(file.trim_start_matches('/'))) {
                            js.push_str(&src);
                            js.push_str(";\n");
                        }
                    }
                    let mut css = String::new();
                    for file in s["css"].as_array().into_iter().flatten().filter_map(Value::as_str) {
                        if let Ok(src) = std::fs::read_to_string(dir.join(file.trim_start_matches('/'))) {
                            css.push_str(&src);
                            css.push('\n');
                        }
                    }
                    if js.is_empty() && css.is_empty() {
                        continue;
                    }
                    let css_js = if css.is_empty() {
                        String::new()
                    } else {
                        format!(
                            "(function(){{const c={};const add=()=>{{const s=document.createElement('style');s.textContent=c;(document.head||document.documentElement).appendChild(s)}};if(document.documentElement)add();else document.addEventListener('DOMContentLoaded',add)}})();",
                            serde_json::json!(css)
                        )
                    };
                    let code = START_JS
                        .replace("__PATTERNS__", &serde_json::json!(patterns).to_string())
                        .replace("__ID__", &serde_json::json!(id).to_string())
                        .replace("__BASE__", &serde_json::json!(base).to_string())
                        .replace("__MANIFEST__", &m.to_string())
                        .replace("__JS__", &js)
                        .replace("__CSS__", &css_js);
                    out.push_str(&code);
                    out.push('\n');
                }
            }
        }
        out
    }

    /// extlist, exttoggle and extremove on Linux, answered from the folders themselves.
    pub fn command(name: &str, arg: &str, proxy: &Tx) {
        match name {
            "extlist" => {
                let _ = proxy.send_event(Msg::Extensions(list()));
            }
            "exttoggle" => {
                if let Some((_, _, on)) = list().into_iter().find(|x| x.0 == arg) {
                    let _ = proxy.send_event(Msg::ExtState(arg.to_string(), !on));
                }
            }
            "extremove" => {
                let _ = proxy.send_event(Msg::ExtRemoved(arg.to_string()));
            }
            _ => {}
        }
    }
}

fn is_web(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://")
}

/// Safe to put on a shortcut's command line.
fn app_url(url: &str) -> bool {
    is_web(url) && !url.contains(|c: char| c == '"' || c.is_whitespace() || c.is_control())
}

/// A file name for the shortcut, made from the page title.
fn app_name(title: &str) -> String {
    let clean: String = title.chars().map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { ' ' } else { c }).take(60).collect();
    let clean = clean.trim().trim_end_matches('.').trim();
    if clean.is_empty() { "Web app".to_string() } else { clean.to_string() }
}

#[cfg(windows)]
const NO_WINDOW: u32 = 0x0800_0000;

/// A stable id for an installed site.
fn app_id(url: &str) -> String {
    let hash = url.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100000001b3));
    format!("{hash:016x}")
}

fn apps_dir() -> Option<std::path::PathBuf> {
    session_path().map(|p| p.with_file_name("rusty-apps"))
}

/// Windows icons may hold a PNG, so wrapping one is enough.
fn to_ico(image: &[u8]) -> Option<Vec<u8>> {
    if image.starts_with(&[0, 0, 1, 0]) {
        return Some(image.to_vec());
    }
    if !image.starts_with(b"\x89PNG") || image.len() < 24 {
        return None;
    }
    let size = |at: usize| u32::from_be_bytes([image[at], image[at + 1], image[at + 2], image[at + 3]]);
    let (w, h) = (size(16), size(20));
    if w == 0 || h == 0 || w > 256 || h > 256 {
        return None;
    }
    // 256 is written as 0.
    let mut ico = vec![0, 0, 1, 0, 1, 0, w as u8, h as u8, 0, 0, 1, 0, 32, 0];
    ico.extend((image.len() as u32).to_le_bytes());
    ico.extend(22u32.to_le_bytes());
    ico.extend(image);
    Some(ico)
}

#[cfg(windows)]
fn fetch_icon(source: &str, ico: &std::path::Path) -> bool {
    use std::os::windows::process::CommandExt;
    let raw = ico.with_extension("img");
    let ran = std::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", "$ProgressPreference='SilentlyContinue'; Invoke-WebRequest -UseBasicParsing -TimeoutSec 15 -Uri $env:RUSTY_ICON -OutFile $env:RUSTY_OUT"])
        .env("RUSTY_ICON", source)
        .env("RUSTY_OUT", &raw)
        .creation_flags(NO_WINDOW)
        .status();
    let image = ran.ok().and_then(|_| std::fs::read(&raw).ok()).and_then(|b| to_ico(&b));
    let _ = std::fs::remove_file(raw);
    image.is_some_and(|i| std::fs::write(ico, i).is_ok())
}

/// Makes a site its own app: icon, taskbar identity and shortcuts.
#[cfg(windows)]
fn install_app(url: &str, title: &str, icons: &str) -> Result<(), Box<dyn std::error::Error>> {
    let dir = apps_dir().ok_or("No data folder.")?;
    std::fs::create_dir_all(&dir)?;
    let id = app_id(url);
    let name = app_name(title);
    let ico = dir.join(format!("{id}.ico"));
    let mut sources: Vec<String> = serde_json::from_str(icons).unwrap_or_default();
    sources.extend(passwords::origin(url).map(|o| format!("{o}/favicon.ico")));
    let _ = sources.iter().filter(|s| app_url(s)).any(|s| fetch_icon(s, &ico));
    let record = dir.join(format!("{id}.txt"));
    let reinstall = record.exists();
    let exe = std::env::current_exe()?;
    let args = format!("--app={url}");
    win::shortcuts(&name, reinstall, &exe, &args, ico.is_file().then_some(ico.as_path()), &format!("Butterfly.App.{id}"))?;
    std::fs::write(record, &name)?;
    std::process::Command::new(exe).arg(args).spawn()?;
    Ok(())
}

/// Lists Butterfly in Windows' default apps. Windows only lets the user pick the default.
#[cfg(windows)]
fn make_default() -> std::io::Result<()> {
    use std::os::windows::process::CommandExt;
    const APP: &str = r"HKCU\Software\Clients\StartMenuInternet\Butterfly";
    const CLASS: &str = r"HKCU\Software\Classes\ButterflyHTML";
    let exe = std::env::current_exe()?.display().to_string();
    let add = |key: &str, name: Option<&str>, value: &str| -> std::io::Result<()> {
        let mut reg = std::process::Command::new("reg");
        reg.args(["add", key]);
        match name {
            Some(name) => reg.args(["/v", name]),
            None => reg.arg("/ve"),
        };
        reg.args(["/d", value, "/f"]).creation_flags(NO_WINDOW).status().map(|_| ())
    };
    add(CLASS, None, "Butterfly HTML Document")?;
    add(&format!(r"{CLASS}\shell\open\command"), None, &format!("\"{exe}\" \"%1\""))?;
    add(APP, None, "Butterfly")?;
    add(&format!(r"{APP}\shell\open\command"), None, &format!("\"{exe}\""))?;
    add(&format!(r"{APP}\Capabilities"), Some("ApplicationName"), "Butterfly")?;
    add(&format!(r"{APP}\Capabilities"), Some("ApplicationDescription"), "A small web browser")?;
    for scheme in ["http", "https"] {
        add(&format!(r"{APP}\Capabilities\URLAssociations"), Some(scheme), "ButterflyHTML")?;
    }
    add(r"HKCU\Software\RegisteredApplications", Some("Butterfly"), r"Software\Clients\StartMenuInternet\Butterfly\Capabilities")?;
    std::process::Command::new("explorer").arg("ms-settings:defaultapps").spawn().map(|_| ())
}

/// An installed site: one page in an ordinary window, without tabs or address bar.
fn run_app(url: String) -> Result<(), Box<dyn std::error::Error>> {
    let id = app_id(&url);
    #[cfg(windows)]
    win::set_app_id(&format!("Butterfly.App.{id}"));
    let event_loop = EventLoopBuilder::<Msg>::with_user_event().build();
    let window = WindowBuilder::new()
        .with_title("Butterfly app")
        .with_inner_size(LogicalSize::new(1100.0, 750.0))
        .build(&event_loop)?;
    #[cfg(windows)]
    if let Some(ico) = apps_dir().map(|d| d.join(format!("{id}.ico"))) {
        use tao::platform::windows::{IconExtWindows, WindowExtWindows};
        window.set_window_icon(tao::window::Icon::from_path(&ico, None).ok());
        window.set_taskbar_icon(tao::window::Icon::from_path(&ico, Some(tao::dpi::PhysicalSize::new(64, 64))).ok());
    }
    let proxy = Tx { proxy: event_loop.create_proxy(), from: 0 };
    let title = proxy.proxy.clone();
    let view = WebViewBuilder::new()
        .with_url(url.as_str())
        .extensions()
        .with_document_title_changed_handler(move |t| {
            let _ = title.send_event(Msg::Title(0, t));
        })
        .build(&window)?;
    #[cfg(windows)]
    if let Err(e) = native(&view, &proxy, &load_cfg()).and_then(|_| set_muted(&view, text(&load_cfg(), "mute", "off") == "on" || site_muted(&url, &load_cfg()))) {
        eprintln!("some browser features are unavailable: {e}");
    }
    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        let _keep = &view;
        match event {
            Event::UserEvent(Msg::Title(_, t)) => window.set_title(&t),
            Event::UserEvent(Msg::From(_, msg)) => {
                if let Msg::VideoFull(on) = *msg {
                    set_full(&window, on);
                }
            }
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => *control_flow = ControlFlow::Exit,
            _ => {}
        }
    })
}

/// Save the session, and forget history if the user asked for that.
fn finish<'a>(tabs: impl IntoIterator<Item = &'a Tab>, active: usize) {
    save(tabs, active);
    let mut cfg = load_cfg();
    if !private() && text(&cfg, "clearexit", "off") == "on" {
        cfg["history"] = serde_json::json!([]);
        store(&cfg);
    }
}

#[cfg(windows)]
fn autostart(on: bool) -> std::io::Result<()> {
    use std::os::windows::process::CommandExt;
    const RUN: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
    let mut reg = std::process::Command::new("reg");
    if on {
        let exe = format!("\"{}\"", std::env::current_exe()?.display());
        reg.args(["add", RUN, "/v", "Butterfly", "/d", &exe, "/f"]);
    } else {
        reg.args(["delete", RUN, "/v", "Butterfly", "/f"]);
    }
    reg.creation_flags(NO_WINDOW).status().map(|_| ())
}

/// Linux starts desktop programs listed in ~/.config/autostart.
#[cfg(target_os = "linux")]
fn autostart(on: bool) -> std::io::Result<()> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".config")))
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "no config folder"))?;
    let dir = base.join("autostart");
    let file = dir.join("butterfly.desktop");
    if on {
        let exe = std::env::current_exe()?;
        std::fs::create_dir_all(&dir)?;
        let entry = format!(
            "[Desktop Entry]\nType=Application\nName=Butterfly\nComment=Butterfly Browser\nExec=\"{}\"\nTerminal=false\nX-GNOME-Autostart-enabled=true\n",
            exe.display()
        );
        std::fs::write(file, entry)
    } else {
        match std::fs::remove_file(file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }
}

/// Linux: make Butterfly the default browser with xdg-settings.
#[cfg(target_os = "linux")]
fn make_default() -> std::io::Result<()> {
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".local/share")))
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "no data folder"))?;
    let dir = base.join("applications");
    std::fs::create_dir_all(&dir)?;
    let exe = std::env::current_exe()?;
    let entry = format!(
        "[Desktop Entry]\nType=Application\nName=Butterfly\nComment=A fast, private web browser\nExec=\"{}\" %u\nIcon=butterfly\nTerminal=false\nCategories=Network;WebBrowser;\nMimeType=text/html;text/xml;application/xhtml+xml;x-scheme-handler/http;x-scheme-handler/https;\n",
        exe.display()
    );
    std::fs::write(dir.join("butterfly.desktop"), entry)?;
    let run = |args: &[&str]| std::process::Command::new("xdg-settings").args(args).status();
    // A desktop file with a path needs the absolute path on some desktops; the name works on most.
    let _ = run(&["set", "default-web-browser", "butterfly.desktop"]);
    let _ = std::process::Command::new("update-desktop-database").arg(&dir).status();
    Ok(())
}

fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Where the open Butterfly says how to reach it.
fn link_file() -> Option<std::path::PathBuf> {
    session_path().map(|p| p.with_file_name("rusty-links.txt"))
}

/// Gives a clicked link to the Butterfly that is already open. False if none answers.
fn hand_over(url: &str) -> bool {
    use std::io::{Read, Write};
    let Some(told) = link_file().and_then(|f| std::fs::read_to_string(f).ok()) else { return false };
    let Some((port, word)) = told.split_once(' ') else { return false };
    let Ok(port) = port.parse::<u16>() else { return false };
    let wait = std::time::Duration::from_secs(1);
    let Ok(mut stream) = std::net::TcpStream::connect_timeout(&([127, 0, 0, 1], port).into(), wait) else { return false };
    // Windows only lets the program just started bring a window forward, so pass that on.
    #[cfg(windows)]
    {
        #[link(name = "user32")]
        extern "system" {
            fn AllowSetForegroundWindow(process: u32) -> i32;
        }
        unsafe { AllowSetForegroundWindow(u32::MAX) };
    }
    let mut reply = [0u8; 2];
    stream.set_read_timeout(Some(wait)).is_ok()
        && stream.write_all(format!("{word}\n{url}\n").as_bytes()).is_ok()
        && stream.read_exact(&mut reply).is_ok()
        && &reply == b"ok"
}

/// Listens for links from later launches. A sender must know the secret word from the data
/// folder, so a web page poking at the port gets nowhere.
fn listen(proxy: EventLoopProxy<Msg>) -> std::io::Result<String> {
    use std::hash::{BuildHasher, Hasher};
    use std::io::{BufRead, BufReader, Read, Write};
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0))?;
    let random = || std::collections::hash_map::RandomState::new().build_hasher().finish();
    let word = format!("{:016x}{:016x}", random(), random());
    let told = format!("{} {word}", listener.local_addr()?.port());
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            if stream.set_read_timeout(Some(std::time::Duration::from_secs(1))).is_err() {
                continue;
            }
            let mut lines = BufReader::new((&stream).take(8192)).lines().map_while(Result::ok);
            if lines.next().as_deref() != Some(word.as_str()) {
                continue;
            }
            if let Some(url) = lines.next().filter(|u| is_web(u) && !u.contains(char::is_control)) {
                if proxy.send_event(Msg::Link(url)).is_ok() {
                    if let Err(e) = (&stream).write_all(b"ok") {
                        eprintln!("could not answer a link: {e}");
                    }
                }
            }
        }
    });
    Ok(told)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Lets scripts and packages ask which version this is without opening a window.
    if std::env::args().any(|a| a == "--version") {
        println!("Butterfly {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    // After "Restart", give the old engine a moment to close.
    if std::env::var_os("RUSTY_RESTART").is_some() {
        std::env::remove_var("RUSTY_RESTART");
        std::thread::sleep(std::time::Duration::from_secs(2));
    }
    // A link clicked elsewhere goes to the Butterfly that is already open.
    if let [_, url] = &std::env::args().collect::<Vec<_>>()[..] {
        if is_web(url) && hand_over(url) {
            return Ok(());
        }
    }
    // Must be set before the first web view; WebView2 adds these to its own settings.
    std::env::set_var("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS", engine_state(&load_cfg()));
    BOOKBAR.store(text(&load_cfg(), "bookbar", "off") == "on", Ordering::Relaxed);
    VTABS.store(text(&load_cfg(), "vtabs", "off") == "on", Ordering::Relaxed);
    VTABSW.store(text(&load_cfg(), "vtabsw", "220").parse::<u32>().unwrap_or(220).clamp(140, 420), Ordering::Relaxed);

    if let Some(url) = std::env::args().find_map(|a| a.strip_prefix("--app=").filter(|u| app_url(u)).map(str::to_string)) {
        return run_app(url);
    }

    let event_loop = EventLoopBuilder::<Msg>::with_user_event().build();
    let proxy = event_loop.create_proxy();

    let mut cfg = load_cfg();
    let on_start = text(&cfg, "onstart", "restore");
    let saved = session_path().and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
    let (mut tabs, mut active) = decode(if extra() || on_start != "restore" { "" } else { &saved });
    if !extra() && on_start == "page" {
        let pages: Vec<Tab> = text(&cfg, "startpages", "")
            .lines()
            .filter_map(|l| to_url(l, engine(&cfg)))
            .enumerate()
            .map(|(i, url)| Tab::new(i as u32, &url))
            .collect();
        if !pages.is_empty() {
            (tabs, active) = (pages, 0);
        }
    }
    // A link clicked elsewhere (when Butterfly is the default browser).
    if let Some(url) = std::env::args().skip(1).find(|a| is_web(a)) {
        tabs[active].url = url;
    }
    // A one-time welcome screen. It is marked as seen at once, so it never nags.
    if !extra() && !private() && cfg["welcomed"].is_null() {
        if tabs.len() == 1 && tabs[0].url.is_empty() {
            tabs.clear();
        }
        let mut welcome = Tab::new(tabs.len() as u32, "rusty:welcome");
        welcome.title = "Welcome".to_string();
        tabs.push(welcome);
        active = tabs.len() - 1;
        cfg["welcomed"] = "yes".into();
        store(&cfg);
    }
    let mut next_id = tabs.len() as u32;
    let mut first = drag::Win::new(&event_loop, &proxy, next_id, &cfg)?;
    next_id += 1;
    let tx = Tx { proxy: proxy.clone(), from: first.key };
    first.views.push((tabs[active].id, open_page(&first.window, &tx, &tabs[active], &cfg)?));
    (first.tabs, first.active) = (tabs, active);
    // Offer newer releases from GitHub.
    if !extra() {
        update::watch(proxy.clone());
    }
    // Private windows never take links from outside.
    let reach = if private() {
        None
    } else {
        match listen(proxy.clone()) {
            Ok(told) => link_file().map(|file| (file, told)),
            Err(e) => {
                eprintln!("links will open in a new window: {e}");
                None
            }
        }
    };
    // The last Butterfly used is the one that gets the next link.
    let announce = move || {
        if let Some((file, told)) = &reach {
            if let Err(e) = std::fs::write(file, told) {
                eprintln!("could not save where to send links: {e}");
            }
        }
    };
    announce();
    let mut wins = vec![first];
    // On Linux the extensions come from Butterfly itself, so the toolbar asks for them once.
    #[cfg(target_os = "linux")]
    if !private() {
        let _ = proxy.send_event(Msg::From(wins[0].key, Box::new(Msg::Command("extlist".into()))));
    }
    // Kept alive for as long as the program runs.
    #[cfg(target_os = "macos")]
    let _menu = mac::menu()?;
    #[cfg(target_os = "macos")]
    {
        let menus = proxy.clone();
        let last = std::sync::Mutex::new(None::<std::time::Instant>);
        muda::MenuEvent::set_event_handler(Some(move |event: muda::MenuEvent| {
            let key = event.id.0;
            // A held Cmd+N repeats every few milliseconds, and would open window after window.
            // Only swallow those repeats: fast taps by hand must all count.
            if key == "n" {
                if let Ok(mut last) = last.lock() {
                    let now = std::time::Instant::now();
                    if last.is_some_and(|t| now.duration_since(t).as_millis() < 120) {
                        return;
                    }
                    *last = Some(now);
                }
            }
            let _ = menus.send_event(Msg::Menu(key));
        }));
    }
    let mut dragging: Option<drag::Drag> = None;
    let mut last = String::new();
    // The extension waiting for "Add extension" or "Cancel".
    let mut offer: Option<Value> = None;
    // What the engine last said is installed; every window's toolbar shows it.
    let mut extensions: Vec<Value> = Vec::new();
    let mut downloads: Vec<Download> = Vec::new();
    let mut told = std::time::Instant::now();
    // macOS doesn't say when a page starts or stops making sound, so look once a second.
    // The same timer watches the full-screen title bar, which can slide over the toolbar.
    #[cfg(target_os = "macos")]
    let mut sounding: Vec<u32> = Vec::new();
    #[cfg(target_os = "macos")]
    let mut beat: u32 = 0;
    #[cfg(target_os = "macos")]
    let mut insets: Vec<(u32, f64)> = Vec::new();
    #[cfg(target_os = "macos")]
    {
        let clock = proxy.clone();
        std::thread::spawn(move || {
            while clock.send_event(Msg::Tick).is_ok() {
                std::thread::sleep(std::time::Duration::from_millis(60));
            }
        });
    }
    event_loop.run(move |event, target, control_flow| {
        TAB_COUNT.store(wins.iter().map(|w| w.tabs.len()).sum(), std::sync::atomic::Ordering::Relaxed);
        *control_flow = ControlFlow::Wait;
        #[cfg(windows)]
        if signin::handle(&event, target, &proxy) {
            return;
        }
        if let Event::WindowEvent { event: WindowEvent::Focused(true), .. } = &event {
            announce();
        }
        // A link from another program gets a tab in the front window.
        if let Event::UserEvent(Msg::Link(url)) = &event {
            if let Some(w) = wins.iter().min_by_key(|w| drag::depth(&w.window)) {
                w.window.set_minimized(false);
                w.window.set_focus();
                let _ = proxy.send_event(Msg::From(w.key, Box::new(Msg::Command(format!("beside:{url}")))));
            }
            return;
        }
        match &event {
            // Asked in the front window.
            Event::UserEvent(Msg::Update(release)) => {
                if let Some(w) = wins.iter().min_by_key(|w| drag::depth(&w.window)) {
                    update::offer(&Tx { proxy: proxy.clone(), from: w.key }, release.clone());
                }
                return;
            }
            // The answer to a manual check from the About page.
            Event::UserEvent(Msg::UpdateCheck(checked)) => {
                let info = match &checked {
                    Ok(None) => serde_json::json!({ "state": "latest", "version": env!("CARGO_PKG_VERSION") }),
                    Ok(Some(r)) => serde_json::json!({ "state": "available", "version": r.version }),
                    Err(e) => serde_json::json!({ "state": "error", "message": e }),
                };
                for w in wins.iter() {
                    let open_settings = w.tabs.get(w.active).is_some_and(|t| t.url == "rusty:settings");
                    if open_settings {
                        if let Some((_, p)) = w.views.last() {
                            let _ = p.evaluate_script(&format!("window.updateInfo&&updateInfo({info})"));
                        }
                    }
                }
                if let Ok(Some(release)) = checked {
                    if let Some(w) = wins.iter().min_by_key(|w| drag::depth(&w.window)) {
                        update::offer(&Tx { proxy: proxy.clone(), from: w.key }, release.clone());
                    }
                }
                return;
            }
            Event::UserEvent(Msg::Quit) => {
                finish(wins.iter().flat_map(|w| &w.tabs), wins[0].active);
                *control_flow = ControlFlow::Exit;
                return;
            }
            _ => {}
        }
        #[cfg(windows)]
        drag::tick(&mut dragging, &mut wins, target, &proxy, &mut next_id, &cfg);
        #[cfg(windows)]
        if dragging.is_some() {
            *control_flow = ControlFlow::WaitUntil(std::time::Instant::now() + std::time::Duration::from_millis(16));
        }

        // Only redraw when the answer changes.
        #[cfg(target_os = "macos")]
        if let Event::UserEvent(Msg::Tick) = event {
            beat = beat.wrapping_add(1);
            if beat % 16 == 0 {
                let mut now: Vec<u32> = wins.iter().flat_map(|w| &w.views).filter(|v| playing(&v.1)).map(|v| v.0).collect();
                now.sort_unstable();
                if now != sounding {
                    sounding = now;
                    for w in &wins {
                        let _ = proxy.send_event(Msg::From(w.key, Box::new(Msg::Audio)));
                    }
                }
            }
            // In full screen the menu bar and title bar slide down over the toolbar.
            // Move the toolbar and the page down while they are there.
            for w in &wins {
                let inset = mac::top_inset(&w.window);
                let moved = match insets.iter_mut().find(|(key, _)| *key == w.key) {
                    Some((_, old)) if (*old - inset).abs() < 0.5 => false,
                    Some((_, old)) => {
                        *old = inset;
                        true
                    }
                    None => {
                        insets.push((w.key, inset));
                        inset > 0.0
                    }
                };
                if moved {
                    let _ = proxy.send_event(Msg::From(w.key, Box::new(Msg::Refresh(true))));
                }
            }
            return;
        }

        // Find the window this is about. `src` is who sent a message.
        let (at, src, event) = match event {
            Event::UserEvent(Msg::From(src, msg)) => {
                let found = wins.iter().position(|w| w.key == src || w.tabs.iter().any(|t| t.id == src));
                // Downloads outlive the tab that started them.
                let found = found.or_else(|| matches!(*msg, Msg::Progress(..) | Msg::Done(_) | Msg::Notice(_)).then_some(0));
                let Some(at) = found else { return };
                // If the sender has closed, its window answers instead.
                let alive = wins.iter().any(|w| w.key == src || w.tabs.iter().any(|t| t.id == src));
                let src = if alive { src } else { wins.get(at).map_or(src, |w| w.key) };
                (at, src, Event::UserEvent(*msg))
            }
            Event::WindowEvent { window_id, .. } => {
                let found = wins.iter().position(|w| w.window.id() == window_id || w.popup.as_ref().is_some_and(|p| p.1.id() == window_id));
                let Some(at) = found else { return };
                (at, wins[at].key, event)
            }
            // Meant for the window in front. Its menu popup can be the one with the keyboard.
            #[cfg(target_os = "macos")]
            Event::UserEvent(Msg::Menu(key)) => {
                let focused = wins.iter().position(|w| w.window.is_focused() || w.popup.as_ref().is_some_and(|p| p.1.is_focused()));
                // If no window says it has the keyboard, use the front one, so a shortcut never vanishes.
                let Some(at) = focused.or_else(|| wins.iter().enumerate().min_by_key(|(_, w)| drag::depth(&w.window)).map(|(i, _)| i)) else { return };
                (at, wins[at].key, Event::UserEvent(Msg::Key(key)))
            }
            _ => return,
        };
        if at >= wins.len() {
            return;
        }

        // Ctrl+N or Cmd+N is the menu's "New window", which is handled with the other window commands.
        let event = match event {
            Event::UserEvent(Msg::Key(ref k)) if k == "n" => Event::UserEvent(Msg::Command("newwin".into())),
            other => other,
        };

        // Things that involve more than one window.
        let command = match &event {
            Event::UserEvent(Msg::Command(c)) => c.as_str(),
            Event::WindowEvent { window_id, event: WindowEvent::CloseRequested, .. } if *window_id == wins[at].window.id() => "closewin",
            _ => "",
        };
        if command == "exit" || (command == "closewin" && wins.len() == 1) {
            finish(wins.iter().flat_map(|w| &w.tabs), wins[0].active);
            *control_flow = ControlFlow::Exit;
            return;
        }
        if command == "restart" {
            // Every window's tabs, not just the one that asked.
            finish(wins.iter().flat_map(|w| &w.tabs), wins[0].active);
            match std::env::current_exe().and_then(|exe| std::process::Command::new(exe).env("RUSTY_RESTART", "1").spawn()) {
                Ok(_) => *control_flow = ControlFlow::Exit,
                Err(e) => eprintln!("could not restart: {e}"),
            }
            return;
        }
        if command == "closewin" {
            wins.remove(at);
            save(wins.iter().flat_map(|w| &w.tabs), wins[0].active);
            focus_front(&wins);
            return;
        }
        if command == "newwin" && !private() {
            match drag::Win::new(target, &proxy, next_id, &cfg) {
                Ok(mut new) => {
                    new.tabs.push(Tab::new(next_id + 1, ""));
                    // Bring the new window forward, so the next Cmd+N reaches it at once.
                    new.window.set_focus();
                    let _ = proxy.send_event(Msg::From(new.key, Box::new(Msg::Command("sel:0".into()))));
                    next_id += 2;
                    wins.push(new);
                }
                Err(e) => eprintln!("could not open window: {e}"),
            }
            let _ = proxy.send_event(Msg::From(wins[at].key, Box::new(Msg::Command("closemenu".into()))));
            return;
        }
        if let Some(rest) = command.strip_prefix("detach:") {
            let mut parts = rest.split(',');
            let tab = parts.next().and_then(|i| i.parse::<u32>().ok());
            let xy = match (parts.next().and_then(|v| v.parse::<i32>().ok()), parts.next().and_then(|v| v.parse::<i32>().ok())) {
                (Some(x), Some(y)) => Some((x, y)),
                _ => None,
            };
            let _ = xy;
            if let Some(tab) = tab.filter(|tab| dragging.is_none() && wins[at].tabs.iter().any(|t| t.id == *tab)) {
                #[cfg(windows)]
                {
                    let key = wins[at].key;
                    dragging = drag::start(tab, key, &mut wins, target, &proxy, &mut next_id, &cfg);
                    *control_flow = ControlFlow::Poll;
                }
                // Mac and Linux follow the mouse from the toolbar's pointer events.
                #[cfg(not(windows))]
                {
                    let key = wins[at].key;
                    dragging = drag::begin(tab, key, xy.unwrap_or((120, 60)), &mut wins, target, &proxy, &mut next_id, &cfg);
                }
            }
            return;
        }
        // The mouse moved or was let go during a live drag on Mac and Linux.
        #[cfg(not(windows))]
        if dragging.is_some() && (command.starts_with("dragmove:") || command.starts_with("dragend:") || command == "dragcancel") {
            let xy = |s: &str| -> Option<(i32, i32)> {
                let (a, b) = s.split_once(',')?;
                Some((a.parse().ok()?, b.parse().ok()?))
            };
            let going = command.starts_with("dragend:") || command == "dragcancel";
            let coords = command.strip_prefix("dragmove:").or_else(|| command.strip_prefix("dragend:")).and_then(xy);
            if going {
                if let Some(d) = dragging.take() {
                    drag::end(d, coords, &mut wins, &proxy);
                }
            } else if let (Some((x, y)), Some(d)) = (coords, dragging.as_mut()) {
                drag::moved(d, (x, y), &mut wins, target, &proxy, &mut next_id, &cfg);
            }
            return;
        }

        // Take that window out while handling the event, and put it back afterwards.
        let drag::Win { key, window, toolbar, mut popup, mut views, mut tabs, mut active, mut menu, mut section, mut full, mut dropped, mut pending, mut next_fill, mut asked, mut held } = wins.remove(at);
        let proxy = Tx { proxy: proxy.clone(), from: src };
        let (mut switch, mut redraw, mut arrange) = (false, false, false);
        let mut resave = false;
        let mut result = Ok(());

        // Shortcuts become the same commands the toolbar sends.
        let event = match event {
            Event::UserEvent(Msg::Key(k)) => {
                let n = tabs.len();
                let cmd = match k.as_str() {
                    "t" => "new".to_string(),
                    "p" => "print".to_string(),
                    "f" => {
                        menu = false;
                        arrange = true;
                        result = toolbar.focus().and_then(|_| toolbar.evaluate_script("openFind()"));
                        String::new()
                    }
                    "reopen" => {
                        if let Some(url) = CLOSED.with(|c| c.borrow_mut().pop()) {
                            let _ = proxy.send_event(Msg::Open(url));
                        }
                        String::new()
                    }
                    d @ ("1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9") => {
                        let i = if d == "9" { n - 1 } else { d.parse::<usize>().unwrap_or(1) - 1 };
                        if i < n { format!("sel:{i}") } else { String::new() }
                    }
                    "away" => "closemenu".to_string(),
                    "h" => "show:history".to_string(),
                    "," => "show:settings".to_string(),
                    "j" => "show:downloads".to_string(),
                    "delete" => "show:clear".to_string(),
                    "d" => "mark".to_string(),
                    "full" => "full".to_string(),
                    "pageup" => format!("move:{active},{}", active.saturating_sub(1)),
                    "pagedown" => format!("move:{active},{}", active + 1),
                    "w" => format!("close:{active}"),
                    "tab" => format!("sel:{}", (active + 1) % n),
                    "prev" => format!("sel:{}", (active + n - 1) % n),
                    "l" => {
                        menu = false;
                        arrange = true;
                        result = toolbar.focus().and_then(|_| toolbar.evaluate_script("document.getElementById('url').focus()"));
                        String::new()
                    }
                    "closeothers" | "closeabove" | "closebelow" | "dupe" | "copyaddr" | "markall" | "vtabs" | "findnext" | "findprev" => k.clone(),
                    "hback" => "back".to_string(),
                    "hforward" => "forward".to_string(),
                    "tileleft" => "winleft".to_string(),
                    "tileright" => "winright".to_string(),
                    "rsfill" | "winfill" => "winfill".to_string(),
                    "rscenter" | "wincenter" => "wincenter".to_string(),
                    "winleft" | "winright" | "wintop" | "winbottom" | "ontop" | "vpinpage" => k.clone(),
                    "moveleft" => if active > 0 { format!("move:{active},{}", active - 1) } else { String::new() },
                    "moveright" => if active + 1 < n { format!("move:{active},{}", active + 1) } else { String::new() },
                    "releasenotes" => "open:https://github.com/lavaisepic/Butterfly-Browser/releases".to_string(),
                    "inspect" | "jsconsole" | "inspectel" => "devtools".to_string(),
                    "clearhistory" => "clear:h:0".to_string(),
                    "welcome" => "show:welcome".to_string(),
                    "updates" | "shortcuts" => "show:about".to_string(),
                    "whatsnew" => "open:https://github.com/lavaisepic/Butterfly-Browser/releases".to_string(),
                    "github" => "open:https://github.com/lavaisepic/Butterfly-Browser".to_string(),
                    "feedback" => "open:https://github.com/lavaisepic/Butterfly-Browser/issues".to_string(),
                    "bookbar" => format!("set:bookbar={}", if text(&cfg, "bookbar", "off") == "on" { "off" } else { "on" }),
                    "r" | "reload" => "reload".to_string(),
                    "back" | "forward" | "home" => k.clone(),
                    "private" => "private".to_string(),
                    "closewin" => "closewin".to_string(),
                    "about" => "show:about".to_string(),
                    "zoomin" | "zoomout" | "zoomreset" => {
                        let now = text(&cfg, "zoom", "1").parse::<f64>().unwrap_or(1.0);
                        let next = match k.as_str() {
                            "zoomin" => (now + 0.1).min(3.0),
                            "zoomout" => (now - 0.1).max(0.5),
                            _ => 1.0,
                        };
                        format!("set:zoom={next:.1}")
                    }
                    _ => String::new(),
                };
                Event::UserEvent(Msg::Command(cmd))
            }
            other => other,
        };

        let event = match event {
            Event::UserEvent(Msg::AddStore(id)) if id == tabs[active].id => Event::UserEvent(Msg::Command(format!("addstore:{}", tabs[active].url))),
            other => other,
        };

        // Settings, bookmarks and downloads show in every window.
        let shared = match &event {
            Event::UserEvent(Msg::Command(c)) if c.starts_with("set:") || c.starts_with("mark") || c.starts_with("unmark") || c.starts_with("vpin") => Some(true),
            Event::UserEvent(Msg::Progress(..) | Msg::Extensions(_)) => Some(false),
            Event::UserEvent(Msg::Command(c)) if c.starts_with("extpin:") => Some(false),
            Event::UserEvent(Msg::Command(c)) if c == "sitemute" || c.starts_with("sound:") => Some(false),
            _ => None,
        };

        match event {
            Event::UserEvent(Msg::Command(cmd)) => {
                let (name, arg) = cmd.split_once(':').unwrap_or((cmd.as_str(), ""));
                let index = arg.parse::<usize>().ok().filter(|i| *i < tabs.len());
                let id = tabs[active].id;
                let page = views.last().filter(|v| v.0 == id).map(|v| &v.1);
                match name {
                    "ready" => (redraw, arrange) = (true, true),
                    "new" => {
                        tabs.push(Tab::new(next_id, ""));
                        next_id += 1;
                        active = tabs.len() - 1;
                        switch = true;
                    }
                    // A new tab just after the one on screen.
                    "beside" => {
                        active += 1;
                        tabs.insert(active, Tab::new(next_id, arg));
                        next_id += 1;
                        switch = true;
                    }
                    "sel" => {
                        if let Some(i) = index {
                            active = i;
                            switch = true;
                        }
                    }
                    "move" => {
                        let ends = arg.split_once(',').and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?)));
                        if let Some((from, to)) = ends {
                            if move_tab(&mut tabs, from, to) {
                                active = to;
                                switch = true;
                            }
                        }
                    }
                    "close" => {
                        if let Some(i) = index {
                            let tab = tabs.remove(i);
                            if !private() && !tab.url.is_empty() {
                                CLOSED.with(|c| c.borrow_mut().push(tab.url.clone()));
                            }
                            let gone = tab.id;
                            // Its page stays until the next one is up (see `held`), but goes quiet now.
                            #[cfg(windows)]
                            if let Some((_, view)) = views.iter().find(|v| v.0 == gone) {
                                if let Err(e) = set_muted(view, true) {
                                    eprintln!("could not mute: {e}");
                                }
                            }
                            #[cfg(target_os = "macos")]
                            if let Some((_, view)) = views.iter().find(|v| v.0 == gone) {
                                mac::set_muted(view, true);
                            }
                            if tabs.is_empty() {
                                // Returning drops this window.
                                if wins.is_empty() {
                                    finish(&[], 0);
                                    *control_flow = ControlFlow::Exit;
                                } else {
                                    save(wins.iter().flat_map(|w| &w.tabs), wins[0].active);
                                    focus_front(&wins);
                                }
                                return;
                            }
                            if i < active || active == tabs.len() {
                                active -= 1;
                            }
                            switch = true;
                        }
                    }
                    "home" => {
                        tabs[active].url.clear();
                        tabs[active].at = None;
                        tabs[active].title = "New tab".to_string();
                        views.retain(|v| v.0 != id);
                        switch = true;
                    }
                    "back" | "forward" | "reload" => {
                        // The home page has nothing to reload, and reloading it turns it white.
                        if name == "reload" && tabs[active].url.is_empty() {
                            result = Ok(());
                        } else {
                            let js = if name == "reload" { "location.reload()".to_string() } else { format!("history.{name}()") };
                            if let Some(p) = page {
                                result = p.evaluate_script(&js);
                            }
                        }
                    }
                    "go" if internal(&tabs[active].url).is_some() => {
                        // Swap the trusted view for an ordinary page before loading anything.
                        if let Some(url) = to_url(arg, engine(&cfg)) {
                            tabs[active].url = url;
                            views.retain(|v| v.0 != id);
                            switch = true;
                        }
                    }
                    "show" => {
                        let name = if matches!(arg, "clear" | "extensions" | "about" | "passwords") { "settings" } else { arg };
                        if let Some(name) = internal(&format!("rusty:{name}")) {
                            let url = format!("rusty:{name}");
                            active = tabs.iter().position(|t| t.url == url).unwrap_or_else(|| {
                                let mut tab = Tab::new(next_id, &url);
                                tab.title = format!("{}{}", name[..1].to_uppercase(), &name[1..]);
                                tabs.push(tab);
                                next_id += 1;
                                tabs.len() - 1
                            });
                            section = arg.to_string();
                            switch = true;
                        }
                    }
                    "group" => {
                        tabs[active].group = arg.parse().unwrap_or(0);
                        redraw = true;
                    }
                    "go" => {
                        if let (Some(p), Some(url)) = (page, to_url(arg, engine(&cfg))) {
                            result = p.load_url(&url);
                            menu = false;
                            arrange = true;
                        }
                    }
                    "newwin" | "private" => {
                        let flag = if name == "private" { "--private" } else { "--window" };
                        if let Err(e) = open_window(flag, "") {
                            eprintln!("could not open window: {e}");
                        }
                        (menu, arrange, redraw) = (false, true, true);
                    }
                    "downloads" => {
                        if let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
                            let opener = OPENER;
                            let dir = std::path::Path::new(&home).join("Downloads");
                            if let Err(e) = std::process::Command::new(opener).arg(dir).spawn() {
                                eprintln!("could not open downloads: {e}");
                            }
                        }
                    }
                    "print" => {
                        if let Some(p) = page {
                            result = p.set_visible(true);
                            // Windows' own print window, not the engine's preview.
                            #[cfg(windows)]
                            if let Err(e) = print_page(p) {
                                eprintln!("could not print: {e}");
                            }
                            #[cfg(not(windows))]
                            {
                                result = result.and_then(|_| p.print());
                            }
                        }
                        (menu, arrange, redraw) = (false, true, true);
                    }
                    #[cfg(windows)]
                    "savepdf" => {
                        if page.is_some() {
                            let (chosen, name) = (proxy.clone(), format!("{}.pdf", app_name(&tabs[active].title)));
                            std::thread::spawn(move || {
                                if let Some(file) = rfd::FileDialog::new().set_file_name(&name).add_filter("PDF", &["pdf"]).save_file() {
                                    let _ = chosen.send_event(Msg::SavePdf(id, file));
                                }
                            });
                        }
                        (menu, arrange, redraw) = (false, true, true);
                    }
                    "full" => {
                        full = !full;
                        set_full(&window, full);
                        (menu, arrange, redraw) = (false, true, true);
                    }
                    "winfill" | "wincenter" | "winleft" | "winright" | "wintop" | "winbottom" => {
                        place_window(&window, name);
                        arrange = true;
                    }
                    "ontop" => window.set_always_on_top(!window.is_always_on_top()),
                    "vpinpage" | "vpin" => {
                        cfg = load_cfg();
                        let url = if name == "vpinpage" { tabs[active].url.clone() } else { arg.to_string() };
                        if is_web(&url) && internal(&url).is_none() {
                            let mut marks = cfg["marks"].as_array().cloned().unwrap_or_default();
                            if !marks.iter().any(|m| m[1] == url.as_str()) && url == tabs[active].url && !tabs[active].title.is_empty() {
                                marks.push(serde_json::json!([tabs[active].title, url]));
                                cfg["marks"] = marks.into();
                            }
                            if cfg["marks"].as_array().is_some_and(|m| m.iter().any(|x| x[1] == url.as_str())) {
                                let mut pins = cfg["vpins"].as_array().cloned().unwrap_or_default();
                                let before = pins.len();
                                pins.retain(|p| *p != url.as_str());
                                if pins.len() == before {
                                    pins.push(url.as_str().into());
                                }
                                cfg["vpins"] = pins.into();
                            }
                        }
                        store(&cfg);
                        redraw = true;
                    }
                    "find" => {
                        menu = false;
                        arrange = true;
                        result = toolbar.focus().and_then(|_| toolbar.evaluate_script(&format!("openFind({})", serde_json::json!(arg))));
                    }
                    "findin" | "findstep" => {
                        // "findin:text" starts a search; "findstep:1,text" or "findstep:-1,text" moves.
                        let (step, term) = if name == "findin" { (0, arg) } else { arg.split_once(',').map_or((1, ""), |(a, b)| (a.parse().unwrap_or(1), b)) };
                        if let Some(p) = page {
                            let back = Tx { proxy: proxy.proxy.clone(), from: key };
                            let js = format!("{}({},{step})", FIND.trim_end(), serde_json::json!(term));
                            result = p.evaluate_script_with_callback(&js, move |n| {
                                let _ = back.send_event(Msg::Command(format!("findn:{n}")));
                            });
                        }
                    }
                    "findn" => result = toolbar.evaluate_script(&format!("found({arg})")),
                    "findend" => {
                        if let Some(p) = page {
                            result = p.evaluate_script(&format!("{}('',0)", FIND.trim_end())).and_then(|_| p.focus());
                        }
                    }
                    "reveal" => {
                        if let Some(file) = arg.parse::<usize>().ok().and_then(|i| saved_path(&cfg["downloads"][i])) {
                            reveal(file);
                        }
                    }
                    "undl" => {
                        cfg = load_cfg();
                        if let (Some(list), Ok(i)) = (cfg["downloads"].as_array_mut(), arg.parse::<usize>()) {
                            if i < list.len() {
                                list.remove(i);
                            }
                        }
                        store(&cfg);
                        redraw = true;
                    }
                    "extensions" => {
                        if let Some(dir) = extensions_dir() {
                            let opener = OPENER;
                            if let Err(e) = std::fs::create_dir_all(&dir).and_then(|_| std::process::Command::new(opener).arg(&dir).spawn()) {
                                eprintln!("could not open extensions folder: {e}");
                            }
                        }
                    }
                    #[cfg(windows)]
                    "addstore" => {
                        // One install at a time.
                        static BUSY: AtomicBool = AtomicBool::new(false);
                        let problem = match (store::id(arg), extensions_dir()) {
                            _ if private() => Some("Add extensions from a normal window."),
                            (None, _) => Some("That is not a Chrome Web Store extension link."),
                            (_, None) => Some("No data folder found."),
                            _ if BUSY.swap(true, Ordering::Relaxed) => Some("An extension is already being added."),
                            (Some(id), Some(dir)) => {
                                let done = Tx { proxy: proxy.proxy.clone(), from: key };
                                // The prompt opens at once; the details follow the download.
                                let name = if arg == tabs[active].url { tabs[active].title.replace(" - Chrome Web Store", "") } else { "the extension".into() };
                                offer = Some(serde_json::json!({ "name": name }));
                                section = "add".to_string();
                                (menu, arrange, redraw) = (true, true, true);
                                std::thread::spawn(move || {
                                    let details = match store::fetch(&id, &dir) {
                                        Ok((folder, name, manifest)) => {
                                            let (icon, sites) = extension_looks(&folder.display().to_string());
                                            serde_json::json!({ "id": id, "name": name, "folder": folder, "icon": icon, "sites": sites, "perms": manifest["permissions"] })
                                        }
                                        Err(e) => serde_json::json!({ "error": e }),
                                    };
                                    let _ = done.send_event(Msg::Offer(details));
                                    BUSY.store(false, Ordering::Relaxed);
                                });
                                None
                            }
                        };
                        if let Some(problem) = problem {
                            std::thread::spawn(move || {
                                rfd::MessageDialog::new().set_title("Butterfly").set_description(problem).show();
                            });
                        }
                    }
                    #[cfg(windows)]
                    "taskman" => {
                        if let Some(p) = page {
                            if let Err(e) = task_manager(p) {
                                eprintln!("could not open the task manager: {e}");
                            }
                        }
                    }
                    "open" => {
                        let _ = proxy.send_event(Msg::Open(arg.to_string()));
                    }
                    "checkupdate" => {
                        // Asking GitHub takes a moment, so it gets its own thread.
                        // Send the answer to the event loop directly: UpdateCheck is not a tab message.
                        let back = proxy.proxy.clone();
                        std::thread::spawn(move || {
                            let _ = back.send_event(Msg::UpdateCheck(update::check()));
                        });
                    }
                    #[cfg(windows)]
                    "extlist" | "exttoggle" | "extremove" => {
                        if private() {
                            let _ = proxy.send_event(Msg::Notice("Manage extensions from a normal window.".into()));
                        } else if let Some(p) = page {
                            if let Err(e) = extension_command(p, &proxy, name, arg) {
                                eprintln!("extensions are unavailable: {e}");
                            }
                        }
                    }
                    #[cfg(target_os = "linux")]
                    "extlist" | "exttoggle" | "extremove" => {
                        if private() {
                            let _ = proxy.send_event(Msg::Notice("Manage extensions from a normal window.".into()));
                        } else {
                            linux_ext::command(name, arg, &proxy);
                        }
                    }
                    #[cfg(any(windows, target_os = "linux"))]
                    "extadd" if !private() => {
                        // The picker waits for the user, so it gets its own thread.
                        let picked = proxy.clone();
                        std::thread::spawn(move || {
                            if let Some(dir) = rfd::FileDialog::new().set_title("Choose an extension folder").pick_folder() {
                                let _ = picked.send_event(Msg::ExtPicked(dir));
                            }
                        });
                    }
                    "install" => {
                        if let Some(p) = page.filter(|_| app_url(&tabs[active].url)) {
                            let (url, title, found) = (tabs[active].url.clone(), tabs[active].title.clone(), proxy.clone());
                            // Ask the page where its best icon is.
                            let script = r#"[...document.querySelectorAll('link[rel~="apple-touch-icon"],link[rel~="icon"]')].map(l=>l.href).filter(h=>/^https?:/.test(h)&&!/\.svg/i.test(h)).slice(0,4)"#;
                            result = p.evaluate_script_with_callback(script, move |icons| {
                                let _ = found.send_event(Msg::Install(url.clone(), title.clone(), icons));
                            });
                        }
                        (menu, arrange, redraw) = (false, true, true);
                    }
                    "usecurrent" => {
                        cfg = load_cfg();
                        let open: Vec<&str> = tabs.iter().map(|t| t.url.as_str()).filter(|u| is_web(u)).collect();
                        cfg["startpages"] = open.join("\n").into();
                        cfg["onstart"] = "page".into();
                        store(&cfg);
                        redraw = true;
                    }
                    #[cfg(windows)]
                    "dlfolder" | "pwimport" => {
                        let (picked, import) = (proxy.clone(), name == "pwimport");
                        std::thread::spawn(move || {
                            let dialog = rfd::FileDialog::new();
                            let chosen = if import { dialog.add_filter("CSV", &["csv"]).pick_file() } else { dialog.pick_folder() };
                            if let Some(path) = chosen {
                                let _ = picked.send_event(if import { Msg::Import(path) } else { Msg::Folder(path) });
                            }
                        });
                    }
                    "pwsave" => {
                        if let Some(mut login) = pending.take() {
                            // The name can be corrected in the popup.
                            if !arg.is_empty() {
                                login.1 = arg.to_string();
                            }
                            if let Err(e) = passwords::add(vec![login]) {
                                eprintln!("could not save password: {e}");
                            }
                        }
                        (menu, arrange, redraw) = (false, true, true);
                    }
                    "pwnever" => {
                        cfg = load_cfg();
                        let mut never = cfg["pwnever"].as_array().cloned().unwrap_or_default();
                        if let Some(login) = pending.take() {
                            never.push(login.0.into());
                        }
                        cfg["pwnever"] = never.into();
                        store(&cfg);
                        (menu, arrange, redraw) = (false, true, true);
                    }
                    "pwdrop" => {
                        pending = None;
                        (menu, arrange, redraw) = (false, true, true);
                    }
                    "pwfill" => {
                        let site = passwords::origin(&tabs[active].url);
                        let found: Vec<passwords::Login> = passwords::load().unwrap_or_default().into_iter().filter(|l| Some(&l.0) == site.as_ref()).collect();
                        // Clicking again moves to the next account.
                        if let (Some(p), false) = (page, found.is_empty()) {
                            result = p.evaluate_script(&passwords::fill(&found[arg.parse().unwrap_or(next_fill) % found.len()]));
                            next_fill += 1;
                        }
                        if menu {
                            (menu, arrange, redraw) = (false, true, true);
                        }
                    }
                    // Only the settings page is ever sent saved passwords.
                    "pwlist" | "pwshow" | "pwdel" | "pwadd" if tabs[active].url == "rusty:settings" => {
                        let done = match name {
                            "pwdel" => arg.parse::<usize>().map_or(Ok(()), passwords::remove),
                            "pwadd" => match serde_json::from_str::<passwords::Login>(arg) {
                                Ok((site, user, pass)) => {
                                    let full = if site.contains("://") { site } else { format!("https://{site}") };
                                    match passwords::origin(&full) {
                                        Some(site) => passwords::add(vec![(site, user, pass)]),
                                        None => Err("That website address isn't valid.".into()),
                                    }
                                }
                                Err(e) => Err(e.to_string()),
                            },
                            _ => Ok(()),
                        };
                        let script = match done.and_then(|_| passwords::load()) {
                            Ok(list) if name == "pwshow" => arg
                                .parse::<usize>()
                                .ok()
                                .and_then(|i| list.get(i).map(|l| format!("showPassword({i},{})", serde_json::json!(l.2)))),
                            Ok(list) => {
                                let shown: Vec<(&str, &str)> = list.iter().map(|l| (l.0.as_str(), l.1.as_str())).collect();
                                Some(format!("showPasswords({})", serde_json::json!(shown)))
                            }
                            Err(e) => Some(format!("notice({})", serde_json::json!(e))),
                        };
                        if let (Some(p), Some(script)) = (page, script) {
                            result = p.evaluate_script(&script);
                        }
                    }
                    #[cfg(any(windows, target_os = "linux"))]
                    "default" => {
                        if let Err(e) = make_default() {
                            eprintln!("could not register Butterfly: {e}");
                        }
                    }
                    #[cfg(windows)]
                    "proxy" => {
                        if let Err(e) = std::process::Command::new("explorer").arg("ms-settings:network-proxy").spawn() {
                            eprintln!("could not open proxy settings: {e}");
                        }
                    }
                    "datafolder" => {
                        if let Some(dir) = session_path().and_then(|p| p.parent().map(|d| d.to_path_buf())) {
                            let opener = OPENER;
                            if let Err(e) = std::process::Command::new(opener).arg(dir).spawn() {
                                eprintln!("could not open data folder: {e}");
                            }
                        }
                    }
                    "reset" => {
                        cfg = load_cfg();
                        if let Some(all) = cfg.as_object_mut() {
                            all.retain(|k, _| ["marks", "vpins", "history", "downloads", "extfolders", "extoff", "extpins"].contains(&k.as_str()));
                        }
                        store(&cfg);
                        BOOKBAR.store(false, Ordering::Relaxed);
                        #[cfg(any(windows, target_os = "linux"))]
                        if let Err(e) = autostart(false) {
                            eprintln!("could not change startup: {e}");
                        }
                        #[cfg(not(any(windows, target_os = "linux")))]
                        let _ = false;
                        (arrange, redraw) = (true, true);
                    }
                    #[cfg(windows)]
                    "extyes" => {
                        let ready = offer.take().and_then(|o| Some((o["folder"].as_str()?.to_string(), o["id"].as_str()?.to_string())));
                        if let (Some((folder, id)), Some(dir)) = (ready, extensions_dir()) {
                            let _ = match store::keep(std::path::Path::new(&folder), &dir, &id) {
                                Ok(target) => proxy.send_event(Msg::ExtPicked(target)),
                                Err(e) => proxy.send_event(Msg::Notice(e)),
                            };
                        }
                        (menu, arrange, redraw) = (false, true, true);
                    }
                    "extno" => {
                        offer = None;
                        (menu, arrange, redraw) = (false, true, true);
                    }
                    "extpin" => {
                        cfg = load_cfg();
                        let mut pins = cfg["extpins"].as_array().cloned().unwrap_or_default();
                        let before = pins.len();
                        pins.retain(|p| *p != arg);
                        if pins.len() == before {
                            pins.push(arg.into());
                        }
                        cfg["extpins"] = pins.into();
                        store(&cfg);
                        redraw = true;
                    }
                    "unhist" => {
                        cfg = load_cfg();
                        if let (Some(list), Ok(i)) = (cfg["history"].as_array_mut(), arg.parse::<usize>()) {
                            if i < list.len() {
                                list.remove(i);
                            }
                        }
                        store(&cfg);
                        redraw = true;
                    }
                    "clear" => {
                        cfg = load_cfg();
                        if arg.split(':').next().unwrap_or("").contains('c') {
                            if let Some(p) = page {
                                result = p.clear_all_browsing_data();
                            }
                        }
                        let (what, range) = arg.split_once(':').unwrap_or((arg, "0"));
                        let since = range.parse().ok().filter(|r| *r > 0).map_or(0, |r| now_secs().saturating_sub(r));
                        if what.contains('h') {
                            if let Some(list) = cfg["history"].as_array_mut() {
                                list.retain(|h| h[2].as_u64().unwrap_or(0) < since);
                            }
                        }
                        if what.contains('d') {
                            downloads.retain(|d| d.5 == 0);
                        }
                        for (letter, key) in [('d', "downloads")] {
                            if what.contains(letter) {
                                cfg[key] = serde_json::json!([]);
                            }
                        }
                        store(&cfg);
                        redraw = true;
                    }
                    // Closes every tab except the one on screen.
                    "closeothers" => {
                        let keep = tabs[active].id;
                        if !private() {
                            for t in tabs.iter().filter(|t| t.id != keep && !t.url.is_empty()) {
                                CLOSED.with(|c| c.borrow_mut().push(t.url.clone()));
                            }
                        }
                        tabs.retain(|t| t.id == keep);
                        views.retain(|v| v.0 == keep);
                        active = 0;
                        switch = true;
                    }
                    "closeabove" | "closebelow" => {
                        let (from, to) = if name == "closeabove" { (0, active) } else { (active + 1, tabs.len()) };
                        let removed: Vec<u32> = tabs[from..to].iter().map(|t| t.id).collect();
                        if !private() {
                            for t in &tabs[from..to] {
                                if !t.url.is_empty() {
                                    CLOSED.with(|c| c.borrow_mut().push(t.url.clone()));
                                }
                            }
                        }
                        tabs.drain(from..to);
                        views.retain(|v| !removed.contains(&v.0));
                        active = if name == "closeabove" { 0 } else { active };
                        switch = true;
                    }
                    "dupe" => {
                        let mut copy = Tab::new(next_id, &tabs[active].url);
                        copy.title = tabs[active].title.clone();
                        copy.group = tabs[active].group;
                        next_id += 1;
                        tabs.insert(active + 1, copy);
                        active += 1;
                        switch = true;
                    }
                    "copyaddr" => {
                        let url = tabs[active].url.clone();
                        if !url.is_empty() {
                            result = toolbar.evaluate_script(&format!("window.copyText&&copyText({})", serde_json::json!(url)));
                        }
                    }
                    "markall" => {
                        cfg = load_cfg();
                        let mut marks = cfg["marks"].as_array().cloned().unwrap_or_default();
                        for t in tabs.iter().filter(|t| is_web(&t.url) && internal(&t.url).is_none()) {
                            if !marks.iter().any(|m| m[1] == t.url.as_str()) {
                                marks.push(serde_json::json!([t.title, t.url]));
                            }
                        }
                        cfg["marks"] = marks.into();
                        store(&cfg);
                        redraw = true;
                    }
                    "vtabs" => {
                        cfg = load_cfg();
                        let on = text(&cfg, "vtabs", "off") != "on";
                        cfg["vtabs"] = if on { "on" } else { "off" }.into();
                        VTABS.store(on, Ordering::Relaxed);
                        store(&cfg);
                        (arrange, redraw) = (true, true);
                    }
                    "findnext" | "findprev" => {
                        let step = if name == "findnext" { 1 } else { -1 };
                        menu = false;
                        arrange = true;
                        result = toolbar.focus().and_then(|_| toolbar.evaluate_script(&format!("window.findStep&&findStep({step})")));
                    }
                    "suggest" => {
                        let now = load_cfg();
                        if !private() && text(&now, "suggest", "on") == "on" {
                            if let Some(url) = suggest_url(&now, arg) {
                                fetch_suggestions(proxy.clone(), arg.to_string(), url);
                            }
                        }
                    }
                    "drop" => {
                        // "x,y,width,height" of the suggestion box, or 0 when it closes.
                        let numbers: Vec<f64> = arg.split(',').filter_map(|v| v.parse().ok()).collect();
                        let panel: Option<[f64; 4]> = numbers.try_into().ok();
                        dropped = panel.map_or(0.0, |p| p[1] + p[3] + 1.0);
                        // Trimmed before it grows, so the website is never covered, even for a moment.
                        #[cfg(windows)]
                        if let Err(e) = shape(&toolbar, window.scale_factor(), panel) {
                            eprintln!("could not shape the suggestions: {e}");
                        }
                        result = toolbar.set_bounds(toolbar_area(&window, dropped));
                        // Suggestions need the toolbar in front of the page while they are open.
                        #[cfg(target_os = "macos")]
                        if let Some((_, p)) = views.iter().find(|(id, _)| *id == tabs[active].id) {
                            mac::stack(p, &toolbar, side() > 0.0 && dropped == 0.0);
                        }
                        // Linux stacks the page above the toolbar, so hide the page while suggestions show.
                        #[cfg(target_os = "linux")]
                        {
                            arrange = true;
                        }
                        #[cfg(windows)]
                        if dropped > 0.0 {
                            if let Err(e) = raise(&toolbar) {
                                eprintln!("could not show suggestions: {e}");
                            }
                        }
                    }
                    "closemenu" => {
                        if menu {
                            (menu, arrange, redraw) = (false, true, true);
                        }
                    }
                    "drag" => {
                        if let Err(e) = window.drag_window() {
                            eprintln!("could not move window: {e}");
                        }
                    }
                    "min" => window.set_minimized(true),
                    "max" => window.set_maximized(!window.is_maximized()),
                    "devtools" => {
                        if let Some(p) = page {
                            p.open_devtools();
                        }
                        (menu, arrange, redraw) = (false, true, true);
                    }
                    "menu" => {
                        menu = !(menu && section.is_empty());
                        section.clear();
                        arrange = true;
                        redraw = true;
                    }
                    #[cfg(windows)]
                    "dlcancel" => {
                        if let Ok(id) = arg.parse::<usize>() {
                            cancel_download(id);
                            if let Some(d) = downloads.iter_mut().find(|d| d.0 == id && d.5 == 0) {
                                d.5 = 2;
                            }
                            (arrange, redraw) = (true, true);
                        }
                    }
                    "sound" => {
                        cfg = load_cfg();
                        let wanted = arg.parse::<u32>().ok();
                        if let Some(tab) = tabs.iter_mut().find(|t| Some(t.id) == wanted) {
                            tab.muted = !muted(tab, &cfg);
                            if !tab.muted {
                                mute_site(&mut cfg, &tab.url, false);
                                store(&cfg);
                            }
                            redraw = true;
                        }
                    }
                    "sitemute" => {
                        cfg = load_cfg();
                        let on = !muted(&tabs[active], &cfg);
                        tabs[active].muted = false;
                        mute_site(&mut cfg, &tabs[active].url, on);
                        store(&cfg);
                        redraw = true;
                    }
                    #[cfg(windows)]
                    "sitedata" => {
                        if let Some(p) = page.filter(|_| is_web(&tabs[active].url)) {
                            if let Err(e) = clear_site(p, &tabs[active].url) {
                                eprintln!("could not delete site data: {e}");
                            }
                            (menu, arrange, redraw) = (false, true, true);
                        }
                    }
                    "ctx" => {
                        let pick = arg.split_once(':').and_then(|(a, b)| Some((a.parse::<u32>().ok()?, b)));
                        if let Some((seq, command)) = pick {
                            // The page needs the keyboard back before it can copy or paste.
                            let back = if ctxmenu::from_toolbar() { Some(&toolbar) } else { page };
                            if let Some(view) = back {
                                result = view.focus();
                            }
                            match ctxmenu::choose(seq, command) {
                                Some(CtxAct::Print) => {
                                    let _ = proxy.send_event(Msg::Command("print".into()));
                                }
                                Some(CtxAct::Command(name)) => {
                                    let _ = proxy.send_event(Msg::Command(name));
                                }
                                Some(CtxAct::Open(url)) if is_web(&url) || url.starts_with("mailto:") => {
                                    let _ = proxy.send_event(Msg::Open(url));
                                }
                                Some(CtxAct::CopyLink(url)) => {
                                    if let Some(p) = page {
                                        let js = format!("(function(){{var t=document.createElement('textarea');t.value={};t.style.position='fixed';t.style.opacity='0';document.body.append(t);t.select();try{{document.execCommand('copy')}}catch(e){{}}t.remove()}})()", serde_json::json!(url));
                                        result = p.evaluate_script(&js);
                                    }
                                }
                                Some(CtxAct::SelectAll) => {
                                    if let Some(p) = page {
                                        result = p.evaluate_script("document.execCommand('selectAll')");
                                    }
                                }
                                Some(CtxAct::Devtools) => {
                                    if let Some(p) = page {
                                        p.open_devtools();
                                    }
                                }
                                _ => {}
                            }
                            (menu, arrange, redraw) = (false, true, true);
                        }
                    }
                    "answer" => {
                        if let Some((seq, json)) = arg.split_once(':') {
                            // "null" means no.
                            ask::answer(seq.parse().unwrap_or(0), serde_json::from_str(json).ok());
                            (menu, arrange, redraw) = (false, true, true);
                        }
                    }
                    "panel" => {
                        menu = !(menu && section == arg);
                        section = arg.to_string();
                        (arrange, redraw) = (true, true);
                    }
                    "set" | "mark" | "unmark" => {
                        cfg = load_cfg();
                        if name == "set" {
                            if let Some((k, v)) = arg.split_once('=') {
                                cfg[k] = v.into();
                                if k == "bookbar" {
                                    BOOKBAR.store(v == "on", Ordering::Relaxed);
                                }
                                if k == "vtabs" {
                                    VTABS.store(v == "on", Ordering::Relaxed);
                                }
                                if k == "vtabsw" {
                                    VTABSW.store(v.parse::<u32>().unwrap_or(220).clamp(140, 420), Ordering::Relaxed);
                                }
                                #[cfg(any(windows, target_os = "linux"))]
                                if k == "autostart" {
                                    if let Err(e) = autostart(v == "on") {
                                        eprintln!("could not change startup: {e}");
                                    }
                                }
                                #[cfg(windows)]
                                for (_, view) in &views {
                                    if let Err(e) = apply(view, &cfg) {
                                        eprintln!("could not apply setting: {e}");
                                    }
                                }
                            }
                        } else {
                            let mut marks = cfg["marks"].as_array().cloned().unwrap_or_default();
                            if name == "unmark" {
                                if let Some(i) = arg.parse().ok().filter(|i| *i < marks.len()) {
                                    let gone = marks.remove(i);
                                    if let Some(url) = gone[1].as_str() {
                                        let mut pins = cfg["vpins"].as_array().cloned().unwrap_or_default();
                                        pins.retain(|p| *p != url);
                                        cfg["vpins"] = pins.into();
                                    }
                                }
                            } else if !tabs[active].url.is_empty() && internal(&tabs[active].url).is_none() && !marks.iter().any(|m| m[1] == tabs[active].url.as_str()) {
                                marks.push(serde_json::json!([tabs[active].title, tabs[active].url]));
                            }
                            cfg["marks"] = marks.into();
                        }
                        store(&cfg);
                        arrange = true;
                        redraw = true;
                    }
                    _ => {}
                }
            }
            Event::UserEvent(Msg::Suggest(typed, list)) => {
                result = toolbar.evaluate_script(&format!("suggest({},{})", serde_json::json!(typed), serde_json::json!(list)));
            }
            Event::UserEvent(Msg::Refresh(layout_too)) => {
                cfg = load_cfg();
                (redraw, arrange) = (true, layout_too);
                #[cfg(windows)]
                if layout_too {
                    for (_, view) in &views {
                        if let Err(e) = apply(view, &cfg) {
                            eprintln!("could not apply setting: {e}");
                        }
                    }
                }
            }
            Event::UserEvent(Msg::Url(id, url)) => {
                let url = if url.starts_with("data:") || url.starts_with("about:") { String::new() } else { url };
                if let Some(tab) = tabs.iter_mut().find(|t| t.id == id) {
                    redraw = tab.url != url;
                    if video_id(&tab.url) != video_id(&url) {
                        tab.at = None;
                    }
                    tab.url = url;
                }
            }
            Event::UserEvent(Msg::Video(id, url, secs)) => {
                if let Some(tab) = tabs.iter_mut().find(|t| t.id == id) {
                    let same = video_id(&tab.url) == video_id(&url);
                    // "Arrived" with nothing new must not strip a start time the link came with.
                    if secs.is_some() || !same || video_id(&url).is_none() {
                        if !same {
                            tab.at = None;
                        }
                        let url = resume_url(&url, secs.map(|_| 0));
                        redraw = tab.url != url;
                        tab.url = url;
                        if let Some(s) = secs {
                            // Save every few seconds of video, in case the app is quit or crashes.
                            resave = tab.at.map(|old| old / 5) != Some(s / 5);
                            tab.at = secs;
                        }
                    }
                }
            }
            Event::UserEvent(Msg::Title(id, title)) => {
                if let Some(tab) = tabs.iter_mut().find(|t| t.id == id) {
                    redraw = tab.title != title;
                    tab.title = title;
                    if !private() && tab.url.starts_with("http") && text(&load_cfg(), "remember", "on") == "on" {
                        cfg = load_cfg();
                        let mut seen = cfg["history"].as_array().cloned().unwrap_or_default();
                        let page = resume_url(&tab.url, tab.at.map(|_| 0));
                        seen.retain(|h| h[1] != page.as_str());
                        seen.insert(0, serde_json::json!([tab.title, page, now_secs()]));
                        seen.truncate(500);
                        cfg["history"] = seen.into();
                        store(&cfg);
                    }
                }
            }
            Event::UserEvent(Msg::Favicon(id, icon)) => {
                if let Some(tab) = tabs.iter_mut().find(|t| t.id == id) {
                    redraw = tab.icon != icon;
                    tab.icon = icon;
                }
            }
            Event::UserEvent(Msg::Audio | Msg::History) => redraw = true,
            #[cfg(windows)]
            Event::UserEvent(Msg::SavePdf(tab, file)) => {
                let saved = views.iter().find(|v| v.0 == tab).map(|v| save_pdf(&v.1, &file, &proxy));
                if !matches!(saved, Some(Ok(()))) {
                    let _ = proxy.send_event(Msg::Notice("Could not save the PDF. Open the page and try again.".into()));
                }
            }
            Event::UserEvent(Msg::Offer(details)) => {
                offer = Some(details);
                section = "add".to_string();
                (menu, arrange, redraw) = (true, true, true);
            }
            Event::UserEvent(Msg::Settle) => arrange = true,
            // The menu closes when its window has really lost the keyboard to another window.
            Event::UserEvent(Msg::Away) => {
                if menu && !window.is_focused() && !popup.as_ref().is_some_and(|p| p.1.is_focused()) {
                    (menu, arrange, redraw) = (false, true, true);
                }
            }
            #[cfg(windows)]
            Event::UserEvent(Msg::Context(seq)) => {
                if context::claim(seq, key, src == key) {
                    (menu, section) = (true, "ctx".to_string());
                    (arrange, redraw) = (true, true);
                }
            }
            #[cfg(not(windows))]
            Event::UserEvent(Msg::ContextReq(data)) => {
                let v: Value = serde_json::from_str(&data).unwrap_or_default();
                let (x, y) = (v["x"].as_f64().unwrap_or(0.0), v["y"].as_f64().unwrap_or(0.0));
                let link = v["link"].as_str().filter(|l| is_web(l) || l.starts_with("mailto:")).unwrap_or("").to_string();
                let web = !tabs[active].url.is_empty() && internal(&tabs[active].url).is_none();
                let (back, forward) = views.iter().find(|v| v.0 == tabs[active].id).map_or((false, false), |v| history(&v.1));
                let mut items: Vec<Value> = Vec::new();
                items.push(serde_json::json!(["Back", "", "back", back, false, []]));
                items.push(serde_json::json!(["Forward", "", "forward", forward, false, []]));
                items.push(serde_json::json!(["Reload", "", "reload", !tabs[active].url.is_empty(), false, []]));
                items.push(Value::Null);
                if !link.is_empty() {
                    items.push(serde_json::json!(["Open link in new tab", "", "openlink", true, false, []]));
                    items.push(serde_json::json!(["Copy link address", "", "copylink", true, false, []]));
                    items.push(Value::Null);
                }
                items.push(serde_json::json!(["Bookmark page...", "", "mark", web, false, []]));
                items.push(serde_json::json!(["Select all", "", "selectall", true, false, []]));
                items.push(Value::Null);
                items.push(serde_json::json!(["Inspect element", "", "inspect", web || internal(&tabs[active].url).is_some(), false, []]));
                // The click is relative to the page, which sits below the toolbar and beside side tabs.
                let scale = window.scale_factor();
                let origin = window.inner_position().unwrap_or(dpi::PhysicalPosition::new(0, 0));
                let zoom = text(&cfg, "zoom", "1").parse::<f64>().unwrap_or(1.0);
                let at = (origin.x + ((side() + x * zoom) * scale).round() as i32, origin.y + ((bar() + top_pad(&window) + y * zoom) * scale).round() as i32);
                let _ = ctxmenu::open(key, at, items, link);
                (menu, section, arrange, redraw) = (true, "ctx".to_string(), true, true);
            }
            Event::UserEvent(Msg::Prompt(seq)) => {
                if ask::claim(seq, key) {
                    (menu, section) = (true, "ask".to_string());
                    (arrange, redraw) = (true, true);
                }
            }
            Event::UserEvent(Msg::VideoFull(on)) => {
                full = on;
                set_full(&window, full);
                (menu, arrange, redraw) = (false, true, true);
            }
            Event::UserEvent(Msg::Progress(key, name, got, total, state)) => {
                match downloads.iter_mut().find(|d| d.0 == key) {
                    Some(d) => (d.2, d.3, d.5) = (got, total, state),
                    None => downloads.insert(0, (key, name, got, total, std::time::Instant::now(), state)),
                }
                // Forget the oldest finished ones, never one still running.
                while downloads.len() > 8 {
                    match downloads.iter().rposition(|d| d.5 != 0) {
                        Some(i) => downloads.remove(i),
                        None => break,
                    };
                }
                if state != 0 || told.elapsed().as_millis() > 300 {
                    told = std::time::Instant::now();
                    let script = dl_script(&downloads);
                    result = toolbar.evaluate_script(&script);
                    if let Some((p, _)) = &popup {
                        result = result.and(p.evaluate_script(&script));
                    }
                    if tabs[active].url == "rusty:downloads" {
                        if let Some((_, p)) = views.last() {
                            result = result.and(p.evaluate_script(&script));
                        }
                    }
                }
            }
            Event::UserEvent(Msg::Ask(site)) => {
                let here = passwords::origin(&tabs[active].url);
                if cfg!(windows) && !menu && asked != tabs[active].url && here.as_ref() == Some(&site) && passwords::load().unwrap_or_default().iter().any(|l| l.0 == site) {
                    asked = tabs[active].url.clone();
                    section = "pw".to_string();
                    (menu, arrange, redraw) = (true, true, true);
                }
            }
            Event::UserEvent(Msg::Done(file)) => {
                if !private() {
                    cfg = load_cfg();
                    let mut list = cfg["downloads"].as_array().cloned().unwrap_or_default();
                    list.insert(0, file.into());
                    list.truncate(50);
                    cfg["downloads"] = list.into();
                    store(&cfg);
                    redraw = true;
                    if text(&cfg, "showdl", "off") == "on" {
                        let _ = proxy.send_event(Msg::Command("show:downloads".into()));
                    }
                }
            }
            Event::UserEvent(Msg::Login(site, user, pass)) => {
                cfg = load_cfg();
                let login = (site, user, pass);
                let known = passwords::load().map_or(true, |list| list.contains(&login));
                if !private() && text(&cfg, "savepw", "on") == "on" && !known && pending.as_ref() != Some(&login)
                    && !cfg["pwnever"].as_array().is_some_and(|n| n.iter().any(|s| *s == login.0.as_str())) {
                    pending = Some(login);
                    section = "pw".to_string();
                    (menu, arrange, redraw) = (true, true, true);
                }
            }
            Event::UserEvent(Msg::Import(file)) => {
                let done = std::fs::read_to_string(file)
                    .map_err(|e| e.to_string())
                    .and_then(|t| passwords::parse_csv(&t))
                    .and_then(|list| {
                        let count = list.len();
                        passwords::add(list).map(|_| format!("Imported {count} passwords. Delete the CSV file now."))
                    });
                let message = done.unwrap_or_else(|e| e);
                let _ = proxy.send_event(Msg::Notice(message));
                let _ = proxy.send_event(Msg::Command("pwlist".into()));
            }
            Event::UserEvent(Msg::Folder(dir)) => {
                cfg = load_cfg();
                cfg["dlfolder"] = dir.display().to_string().into();
                store(&cfg);
                #[cfg(windows)]
                for (_, view) in &views {
                    if let Err(e) = apply(view, &cfg) {
                        eprintln!("could not apply setting: {e}");
                    }
                }
                redraw = true;
            }
            #[cfg(windows)]
            Event::UserEvent(Msg::Install(url, title, icons)) => {
                // Downloading the icon takes a moment, so it gets its own thread.
                std::thread::spawn(move || {
                    if let Err(e) = install_app(&url, &title, &icons) {
                        rfd::MessageDialog::new().set_title("Butterfly").set_description(format!("Could not install the app: {e}")).show();
                    }
                });
            }
            #[cfg(windows)]
            Event::UserEvent(Msg::ExtPicked(dir)) => match import_extension(&dir) {
                Ok((folder, fresh)) => {
                    if let Some((_, p)) = views.last() {
                        if let Err(e) = profile(p).and_then(|pr| add_extension(&pr, folder, fresh, &proxy)) {
                            let _ = proxy.send_event(Msg::Notice(format!("Could not load the extension: {e}")));
                        }
                    }
                }
                Err(e) => {
                    let _ = proxy.send_event(Msg::Notice(e));
                }
            },
            // Linux reads the folder itself; its id is the folder name.
            #[cfg(target_os = "linux")]
            Event::UserEvent(Msg::ExtPicked(dir)) => match import_extension(&dir) {
                Ok((folder, _fresh)) => {
                    let id = folder.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                    let _ = proxy.send_event(Msg::ExtLoaded(id, folder));
                }
                Err(e) => {
                    let _ = proxy.send_event(Msg::Notice(e));
                }
            },
            Event::UserEvent(Msg::ExtLoaded(id, folder)) => {
                cfg = load_cfg();
                cfg["extfolders"][id.as_str()] = folder.display().to_string().into();
                store(&cfg);
                let _ = proxy.send_event(Msg::Command("extlist".into()));
            }
            Event::UserEvent(Msg::ExtState(id, on)) => {
                cfg = load_cfg();
                let mut off = cfg["extoff"].as_array().cloned().unwrap_or_default();
                off.retain(|x| *x != id.as_str());
                if !on {
                    off.push(id.into());
                }
                cfg["extoff"] = off.into();
                store(&cfg);
                let _ = proxy.send_event(Msg::Command("extlist".into()));
            }
            Event::UserEvent(Msg::ExtRemoved(id)) => {
                cfg = load_cfg();
                if let Some(folder) = cfg["extfolders"][id.as_str()].as_str().map(std::path::PathBuf::from) {
                    // Only ever delete a folder that sits directly inside our own.
                    if folder.parent() == extensions_dir().as_deref() {
                        if let Err(e) = std::fs::remove_dir_all(&folder) {
                            eprintln!("could not delete extension: {e}");
                        }
                    }
                }
                if let Some(map) = cfg["extfolders"].as_object_mut() {
                    map.remove(&id);
                }
                store(&cfg);
                let _ = proxy.send_event(Msg::Command("extlist".into()));
            }
            Event::UserEvent(Msg::Extensions(list)) => {
                extensions = list
                    .into_iter()
                    .filter_map(|(id, name, on)| {
                        let folder = cfg["extfolders"][id.as_str()].as_str().map(str::to_string);
                        #[cfg(windows)]
                        let folder = folder.or_else(|| views.last().and_then(|v| installed_folder(&v.1, &id)));
                        let folder = folder?;
                        let page = extension_page(&folder);
                        // Linux cannot open chrome-extension:// pages; extensions run inside sites.
                        #[cfg(target_os = "linux")]
                        let page: Option<String> = {
                            let _ = page;
                            None
                        };
                        let (icon, sites) = extension_looks(&folder);
                        Some(serde_json::json!({ "id": id, "name": name, "on": on, "page": page, "icon": icon, "sites": sites }))
                    })
                    .collect();
                redraw = true;
                if tabs[active].url == "rusty:settings" {
                    if let Some((_, p)) = views.last() {
                        result = p.evaluate_script(&format!("showExtensions({})", serde_json::json!(extensions)));
                    }
                }
            }
            Event::UserEvent(Msg::Notice(message)) if tabs[active].url == "rusty:settings" => {
                if let Some((_, p)) = views.last() {
                    result = p.evaluate_script(&format!("notice({})", serde_json::json!(message)));
                }
            }
            Event::UserEvent(Msg::Notice(message)) => {
                std::thread::spawn(move || {
                    rfd::MessageDialog::new().set_title("Butterfly").set_description(message).show();
                });
            }
            Event::UserEvent(Msg::Open(url)) => {
                tabs.push(Tab::new(next_id, &url));
                next_id += 1;
                active = tabs.len() - 1;
                switch = true;
            }
            // Windows gives the keyboard to the window itself, where no shortcut or typing is heard.
            #[cfg(windows)]
            Event::WindowEvent { window_id, event: WindowEvent::Focused(true), .. } if window_id == window.id() => {
                use tao::platform::windows::WindowExtWindows;
                let here = unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetFocus() };
                if let Some((_, page)) = views.last().filter(|_| here.0 as isize == window.hwnd() as isize) {
                    result = page.focus();
                }
            }
            // A click on the menu's own window can take the keyboard for a moment, so check again shortly.
            Event::WindowEvent { window_id, event: WindowEvent::Focused(false), .. } if window_id == window.id() && menu => {
                let later = Tx { proxy: proxy.proxy.clone(), from: key };
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(150));
                    let _ = later.send_event(Msg::Away);
                });
            }
            Event::WindowEvent { window_id, event: WindowEvent::Resized(_), .. } if window_id == window.id() => arrange = true,
            Event::WindowEvent { window_id, event: WindowEvent::Moved(_), .. } if window_id == window.id() && menu => (menu, arrange) = (false, true),
            Event::WindowEvent { window_id, event: WindowEvent::CloseRequested, .. } if window_id != window.id() => (menu, arrange) = (false, true),
            _ => {}
        }

        let from_menu = menu;
        if switch {
            menu = false;
            dropped = 0.0;
            result = result.and(toolbar.evaluate_script("window.closeSuggest&&closeSuggest();window.closeFind&&closeFind()"));
            for (_, p) in &views {
                result = result.and(p.evaluate_script("window.CSS&&CSS.highlights&&(CSS.highlights.delete('rf'),CSS.highlights.delete('rc'))"));
            }
            let id = tabs[active].id;
            if let Some(i) = views.iter().position(|v| v.0 == id) {
                let view = views.remove(i);
                views.push(view);
            } else {
                match open_page(&window, &proxy, &tabs[active], &cfg) {
                    Ok(p) => views.push((id, p)),
                    Err(e) => result = Err(e),
                }
            }
            arrange = true;
            redraw = true;
            held = Some(std::time::Instant::now() + HOLD);
            // Addressed to the window: the tab that asked may be the one just closed.
            let later = Tx { proxy: proxy.proxy.clone(), from: key };
            std::thread::spawn(move || {
                std::thread::sleep(HOLD);
                let _ = later.send_event(Msg::Settle);
            });
        }
        if arrange {
            let holding = held.is_some_and(|until| std::time::Instant::now() < until);
            // Closed tabs' pages.
            if !holding {
                views.retain(|v| tabs.iter().any(|t| t.id == v.0));
            }
            // Unload the oldest tabs, but never the one on screen or one playing sound.
            let mut keep = text(&cfg, "keep", "2").parse().unwrap_or(2).max(1);
            if views.iter().any(|v| playing(&v.1)) {
                keep = 1;
            }
            // Closing a page could cancel its download.
            if downloads.iter().any(|d| d.5 == 0) {
                keep = usize::MAX;
            }
            let mut spare = if holding { 0 } else { views.len().saturating_sub(keep) };
            views.retain(|(id, view)| {
                if spare == 0 || *id == tabs[active].id || playing(view) {
                    return true;
                }
                spare -= 1;
                false
            });
            let saver = text(&cfg, "saver", "on") == "on";
            let size = window.inner_size();
            let shown = size.width > 0 && size.height > 0;
            let (_, mut rest) = layout(&window);
            let top = toolbar_area(&window, dropped);
            if full {
                rest.position = dpi::LogicalPosition::new(0.0, 0.0).into();
                rest.size = size.to_logical::<f64>(window.scale_factor()).into();
            }
            #[cfg(windows)]
            if dropped == 0.0 {
                if let Err(e) = shape(&toolbar, window.scale_factor(), None) {
                    eprintln!("could not reset the toolbar shape: {e}");
                }
            }
            result = result.and(toolbar.set_visible(shown && !full)).and(toolbar.set_bounds(top));
            let zoom = text(&cfg, "zoom", "1").parse().unwrap_or(1.0);
            for (id, p) in views.iter().rev() {
                // Linux stacks the page above the toolbar, so step the page aside for the suggestion box.
                let front = shown && *id == tabs[active].id && !(cfg!(target_os = "linux") && dropped > 0.0);
                // Hiding the old page now would show bare window until the new one paints.
                if holding && !front {
                    continue;
                }
                // A background tab making sound is hidden, so the engine stops drawing its video, but never put to sleep.
                let parked = !front && *id != tabs[active].id && playing(p);
                let _ = p.set_visible(front);
                if front {
                    result = result.and(p.set_bounds(rest)).and(p.zoom(zoom));
                    // With side tabs the toolbar fills the window, so the page must be above it to get clicks.
                    #[cfg(target_os = "macos")]
                    mac::stack(p, &toolbar, side() > 0.0 && dropped == 0.0);
                    #[cfg(target_os = "macos")]
                    mac::round_corner(p, if side() > 0.0 && !full { 12.0 } else { 0.0 });
                    #[cfg(windows)]
                    {
                        let size = (side() > 0.0 && !full).then(|| (rest.size.to_logical::<f64>(window.scale_factor()).width, rest.size.to_logical::<f64>(window.scale_factor()).height));
                        if let Err(e) = round_corner(p, window.scale_factor(), size) {
                            eprintln!("could not round the corner: {e}");
                        }
                    }
                    #[cfg(windows)]
                    if switch {
                        if let Err(e) = raise(p) {
                            eprintln!("could not bring the page forward: {e}");
                        }
                    }
                }
                if parked {
                    let mut away = rest;
                    away.position = dpi::LogicalPosition::new(-20000.0, 0.0).into();
                    result = result.and(p.set_bounds(away));
                    continue;
                }
                // Background tabs go to sleep. Showing one wakes it up again.
                // The current tab is only asked to trim, so it keeps running when minimised.
                #[cfg(windows)]
                if saver && *id != tabs[active].id && !playing(p) {
                    if let Err(e) = suspend(p) {
                        eprintln!("could not put a tab to sleep: {e}");
                    }
                } else {
                    let _ = p.set_memory_usage_level(if front { MemoryUsageLevel::Normal } else { MemoryUsageLevel::Low });
                }
            }
            if popup.is_none() && shown {
                match menu_window(&window, target, &Tx { proxy: proxy.proxy.clone(), from: key }) {
                    Ok(p) => popup = Some(p),
                    Err(e) => eprintln!("could not open menu: {e}"),
                }
            }
            menu &= shown;
            if section == "ctx" {
                menu &= ctxmenu::is_open(key);
            }
            if !(menu && section == "ctx") {
                ctxmenu::cancel(key);
            }
            if section == "ask" {
                menu &= ask::is_open(key);
            }
            if !(menu && section == "ask") {
                ask::cancel(key);
            }
            if let Some((view, pop)) = &popup {
                if menu {
                    if section == "ctx" {
                        if let Some(script) = ctxmenu::place(&window, pop) {
                            result = result.and(view.evaluate_script(&script));
                        }
                    } else {
                        let left = if text(&cfg, "homebtn", "on") == "off" { 106.0 } else { 142.0 };
                        place(&window, pop, matches!(section.as_str(), "site" | "add" | "ask").then_some(left));
                    }
                    if cfg!(any(windows, target_os = "macos")) {
                        show_popup(pop);
                        // The menu only needs the mouse. The keyboard stays with the window it belongs to.
                        if section == "pw" {
                            // Leave the cursor in the login field.
                            window.set_focus();
                            if let Some((_, p)) = views.last() {
                                result = result.and(p.focus());
                            }
                        } else if !window.is_focused() {
                            window.set_focus();
                        }
                    } else {
                        pop.set_visible(true);
                        if section != "pw" {
                            result = result.and(view.focus());
                        } else if let Some((_, p)) = views.last() {
                            // Leave the cursor in the login field.
                            window.set_focus();
                            result = result.and(p.focus());
                        }
                    }
                } else {
                    #[cfg(target_os = "macos")]
                    let had_key = pop.is_focused();
                    hide_popup(pop);
                    // If the menu was clicked, the main window gets the keyboard back.
                    #[cfg(target_os = "macos")]
                    if had_key && !window.is_focused() {
                        window.set_focus();
                    }
                }
            }
        }
        // The keyboard follows the tab on screen. Without this the old, hidden page keeps losing it and
        // nothing hears the next Ctrl+T or Ctrl+W. A tab being dragged is left alone.
        if switch && dragging.is_none() {
            if let Some((_, page)) = views.last() {
                if from_menu {
                    window.set_focus();
                }
                result = result.and(page.focus());
            }
        }
        #[cfg(windows)]
        if redraw || arrange {
            for (id, view) in &views {
                if let Some(tab) = tabs.iter().find(|t| t.id == *id) {
                    if let Err(e) = set_muted(view, muted(tab, &cfg)) {
                        eprintln!("could not mute: {e}");
                    }
                }
            }
        }
        #[cfg(target_os = "macos")]
        if redraw || arrange {
            for (id, view) in &views {
                if let Some(tab) = tabs.iter().find(|t| t.id == *id) {
                    mac::set_muted(view, muted(tab, &cfg));
                }
            }
        }
        if redraw {
            let key_of_window = key;
            // Any bare patch of window is then the theme's colour, not white.
            window.set_background_color(Some(backdrop(&window, &cfg)));
            // The last number is the speaker on the tab: 0 none, 1 playing, 2 muted.
            let titles: Vec<(u32, &str, &str, u8, u8, &str)> = tabs
                .iter()
                .map(|t| {
                    let on = views.iter().any(|v| v.0 == t.id && playing(&v.1));
                    let sound = if muted(t, &cfg) && (on || t.muted) { 2 } else { u8::from(on) };
                    (t.id, t.title.as_str(), t.url.as_str(), t.group, sound, t.icon.as_str())
                })
                .collect();
            let script = format!(
                "render({}, {active}, {}, {cfg}, {menu}, {})",
                serde_json::json!(titles),
                serde_json::json!(tabs[active].url),
                serde_json::json!(section)
            );
            let site = passwords::origin(&tabs[active].url);
            // Saved passwords need Windows. Other systems show nothing about them.
            let names: Vec<String> = if cfg!(windows) {
                passwords::load().unwrap_or_default().into_iter().filter(|l| Some(&l.0) == site.as_ref()).map(|l| l.1).collect()
            } else {
                Vec::new()
            };
            let key = format!(";setExtensions({});setOffer({});setKey({},{},{},{});{}", serde_json::json!((!private()).then_some(&extensions)), serde_json::json!(offer), serde_json::json!(pending.as_ref().map(|l| &l.0)), serde_json::json!(names), serde_json::json!(pending.as_ref().map(|l| &l.1)), serde_json::json!(pending.as_ref().map(|l| &l.2)), dl_script(&downloads));
            let (back, forward) = views.iter().find(|v| v.0 == tabs[active].id).map_or((false, false), |v| history(&v.1));
            let reload = !tabs[active].url.is_empty() && internal(&tabs[active].url).is_none();
            result = result.and(toolbar.evaluate_script(&format!("{script}{key};setNav({back},{forward},{reload})")));
            if internal(&tabs[active].url).is_some() {
                if let Some((_, p)) = views.last() {
                    result = result.and(p.evaluate_script(&script));
                    if tabs[active].url == "rusty:downloads" {
                        result = result.and(p.evaluate_script(&format!("{};{}", files_script(&cfg), dl_script(&downloads))));
                    }
                }
            }
            if let Some((p, _)) = &popup {
                result = result.and(p.evaluate_script(&format!("{script}{key}")));
                {
                    result = result.and(p.evaluate_script(&format!("setAsk({})", ask::view(key_of_window))));
                }
            }
            window.set_title(&format!("{} - Butterfly", tabs[active].title));
        }
        if let Err(e) = result {
            eprintln!("webview error: {e}");
        }
        wins.insert(at, drag::Win { key, window, toolbar, popup, views, tabs, active, menu, section, full, dropped, pending, next_fill, asked, held });
        if let Some(layout_too) = shared {
            for other in wins.iter().filter(|w| w.key != key) {
                let _ = proxy.proxy.send_event(Msg::From(other.key, Box::new(Msg::Refresh(layout_too))));
            }
        }
        if resave {
            save(wins.iter().flat_map(|w| &w.tabs), wins[0].active);
        }
        if redraw {
            let urls: Vec<&str> = wins.iter().flat_map(|w| &w.tabs).map(|t| t.url.as_str()).collect();
            let now = format!("{} {urls:?}", wins[0].active);
            if now != last {
                save(wins.iter().flat_map(|w| &w.tabs), wins[0].active);
                last = now;
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses() {
        assert_eq!(to_url("HTTPS://a.com", "s=").unwrap(), "HTTPS://a.com");
        assert_eq!(to_url("192.168.1.1", "s=").unwrap(), "http://192.168.1.1");
        assert_eq!(to_url("localhost:3000/x", "s=").unwrap(), "http://localhost:3000/x");
        assert_eq!(to_url("localhost.run", "s=").unwrap(), "https://localhost.run");
        assert!(to_url("two words", "s=").unwrap().ends_with("two%20words"));
    }

    #[test]
    fn app_shortcuts() {
        assert!(app_url("https://a.com/x?y=1&z=%20"));
        assert!(!app_url("https://a.com/\" --private"));
        assert!(!app_url("file:///c:/x"));
        assert_eq!(app_name("A/B: c?."), "A B  c");
        assert_eq!(app_name("..."), "Web app");
    }

    #[test]
    fn suggestions() {
        let cfg = serde_json::json!({});
        assert_eq!(suggest_url(&cfg, "rust lang").unwrap(), "https://duckduckgo.com/ac/?type=list&q=rust%20lang");
        for private in ["example.com/a?token=1", "http://x", "localhost:3000", ""] {
            assert_eq!(suggest_url(&cfg, private), None);
        }
        assert_eq!(parse_suggestions(br#"["r",["rust","ruby"]]"#), ["rust", "ruby"]);
        assert!(parse_suggestions(b"<html>").is_empty());
    }

    #[test]
    fn moving_tabs() {
        let mut tabs = vec![Tab::new(0, ""), Tab::new(1, ""), Tab::new(2, "")];
        assert!(move_tab(&mut tabs, 0, 2));
        assert_eq!(tabs.iter().map(|t| t.id).collect::<Vec<_>>(), [1, 2, 0]);
        assert!(!move_tab(&mut tabs, 2, 3));
    }

    #[test]
    fn strip_places() {
        assert_eq!(drag::slot(-50.0, 1100.0, 3), 0);
        assert_eq!(drag::slot(300.0, 1100.0, 3), 1);
        assert_eq!(drag::slot(5000.0, 1100.0, 3), 2);
    }

    #[test]
    fn video_positions() {
        let url = "https://www.youtube.com/watch?v=abc&t=5s&list=x";
        assert_eq!(resume_url(url, Some(90)), "https://www.youtube.com/watch?v=abc&list=x&t=90s");
        assert_eq!(resume_url(url, Some(0)), "https://www.youtube.com/watch?v=abc&list=x");
        assert_eq!(resume_url(url, None), url);
        assert_eq!(video_id("https://youtube.com.evil.com/watch?v=abc"), None);
        assert_eq!(resume_url("https://example.com/watch?v=abc", Some(9)), "https://example.com/watch?v=abc");
    }

    #[test]
    fn session_round_trip() {
        let tabs = vec![Tab::new(0, ""), Tab::new(1, "https://a.com")];
        let text = encode(&tabs, 1);
        let (back, active) = decode(&text);
        assert_eq!((encode(&back, active), active), (text, 1));
        assert_eq!(decode("junk").0.len(), 1);
    }
}
