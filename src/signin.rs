//! Butterfly's own window for sign-in popups, in place of the engine's. The page is handed
//! the new view as its popup, so the sign-in can still report back to it.
use super::*;
use std::cell::RefCell;
use tao::{event::WindowEvent, event_loop::{EventLoopProxy, EventLoopWindowTarget}, platform::windows::WindowExtWindows, window::Window};
use webview2_com::{take_pwstr, Microsoft::Web::WebView2::Win32::*};
use windows::Win32::Foundation::{HWND, RECT};
use windows_core::{Interface, HSTRING, PWSTR};

#[derive(Debug, Clone)]
pub enum Step { Open, Close, Drag, Url(String), Fill(usize), List(usize), Login(passwords::Login) }

const BAR: f64 = 84.0;
const HTML: &str = r#"<!doctype html><meta charset="utf-8"><style>/*FONT*//*THEME*/
body{margin:0;overflow:hidden;background:var(--frame);user-select:none}
header{display:flex;align-items:center;height:40px;padding-left:12px;font-weight:600}
header span{flex:1}
#x{width:44px;height:40px;border:0;border-radius:0;font-size:18px}
#x:hover{background:#c42b1c;color:#fff}
#fill{height:28px;margin-right:4px}
#list{margin:4px 8px;padding:4px;max-height:180px;overflow-y:auto}
#list button{display:flex;justify-content:flex-start;width:100%;height:34px;padding:0 10px}
#url{margin:4px 8px;height:32px;line-height:32px;padding:0 14px;border-radius:16px;background:var(--field);overflow:hidden;white-space:nowrap;text-overflow:ellipsis;user-select:text}</style>
<header><span>Butterfly sign in</span><button id="fill" class="btn" hidden onclick="show(list.hidden)">Fill password</button><button id="x" onclick="ipc.postMessage('close')">×</button></header><div id="url">Loading…</div><div id="list" class="card" hidden></div>
<script>document.querySelector('header').onmousedown=e=>{if(!e.target.closest('button'))ipc.postMessage('drag')}
const list=document.getElementById('list');
function show(on){list.hidden=!on;ipc.postMessage('list:'+(on?list.children.length:0))}
function accounts(names){show(false);list.replaceChildren(...names.map((n,i)=>{const b=document.createElement('button');b.textContent=n||'(no username)';b.onclick=()=>{show(false);ipc.postMessage('fill:'+i)};return b}));document.getElementById('fill').hidden=!names.length}</script>"#;

/// What the engine is waiting on until the new view exists.
struct Request { args: ICoreWebView2NewWindowRequestedEventArgs, deferral: ICoreWebView2Deferral, env: ICoreWebView2Environment, tab: Tx }
impl Drop for Request {
    fn drop(&mut self) {
        let _ = unsafe { self.deferral.Complete() };
    }
}
struct Popup { window: Window, bar: WebView, view: Option<ICoreWebView2Controller>, tab: Tx, login: Option<passwords::Login>, rows: usize }
impl Drop for Popup {
    fn drop(&mut self) {
        if let Some(view) = self.view.take() {
            let _ = unsafe { view.Close() };
        }
        // Offered only now, so the prompt doesn't get in the way of a sign-in still going.
        if let Some((site, user, pass)) = self.login.take() {
            let _ = self.tab.send_event(Msg::Login(site, user, pass));
        }
    }
}
thread_local! {
    static REQUEST: RefCell<Option<Request>> = Default::default();
    static POPUP: RefCell<Option<Popup>> = Default::default();
}

pub fn attach(view: &WebView, proxy: &Tx) -> windows_core::Result<()> {
    let core = unsafe { view.controller().CoreWebView2()? };
    let env = unsafe { core.cast::<ICoreWebView2_2>()?.Environment()? };
    let tab = proxy.clone();
    let proxy = proxy.proxy.clone();
    let handler = webview2_com::NewWindowRequestedEventHandler::create(Box::new(move |_, args| {
        let Some(args) = args else { return Ok(()) };
        let mut uri = PWSTR::null();
        unsafe { args.Uri(&mut uri)? };
        if !is_sign_in(&take_pwstr(uri)) || text(&load_cfg(), "popups", "tabs") == "block" {
            return Ok(());
        }
        let deferral = unsafe { args.GetDeferral()? };
        unsafe { args.SetHandled(true)? };
        REQUEST.with(|r| *r.borrow_mut() = Some(Request { args, deferral, env: env.clone(), tab: tab.clone() }));
        let _ = proxy.send_event(Msg::SignIn(Step::Open));
        Ok(())
    }));
    unsafe { core.add_NewWindowRequested(&handler, &mut Default::default()) }
}

/// The bar's height: taller only while the list of accounts is open.
fn height(rows: usize) -> f64 {
    if rows == 0 { BAR } else { BAR + rows as f64 * 34.0 + 20.0 }
}

/// The bar only gets the strip at the top. Any taller and it covers the sign-in page.
fn bar_area(window: &Window, rows: usize) -> Rect {
    let width = window.inner_size().to_logical::<f64>(window.scale_factor()).width;
    Rect { position: dpi::LogicalPosition::new(0.0, 0.0).into(), size: dpi::LogicalSize::new(width, height(rows)).into() }
}

fn fill(window: &Window, view: &ICoreWebView2Controller, rows: usize) {
    let size = window.inner_size();
    let top = (height(rows) * window.scale_factor()).round() as i32;
    let _ = unsafe { view.SetBounds(RECT { left: 0, top, right: size.width as i32, bottom: size.height as i32 }) };
}

/// Puts the bar and the page where they belong.
fn arrange(popup: &Popup) {
    // A child view doesn't resize by itself.
    if let Err(e) = popup.bar.set_bounds(bar_area(&popup.window, popup.rows)) {
        eprintln!("could not resize the sign-in bar: {e}");
    }
    if let Some(view) = &popup.view {
        fill(&popup.window, view, popup.rows);
    }
}

fn saved(url: &str) -> Vec<passwords::Login> {
    let site = passwords::origin(url);
    passwords::load().unwrap_or_default().into_iter().filter(|l| Some(&l.0) == site.as_ref()).collect()
}

fn fill_password(popup: &Popup, which: usize) -> windows_core::Result<()> {
    let Some(view) = &popup.view else { return Ok(()) };
    let core = unsafe { view.CoreWebView2()? };
    let mut url = PWSTR::null();
    unsafe { core.Source(&mut url)? };
    let found = saved(&take_pwstr(url));
    let Some(login) = found.get(which) else { return Ok(()) };
    let script = HSTRING::from(passwords::fill(login));
    let done = webview2_com::ExecuteScriptCompletedHandler::create(Box::new(|_, _| Ok(())));
    unsafe { core.ExecuteScript(&script, &done) }
}

fn open(target: &EventLoopWindowTarget<Msg>, proxy: &EventLoopProxy<Msg>) -> Result<(), Box<dyn std::error::Error>> {
    let Some(request) = REQUEST.with(|r| r.borrow_mut().take()) else { return Ok(()) };
    POPUP.with(|p| p.borrow_mut().take());
    let window = tao::window::WindowBuilder::new()
        .with_title("Butterfly sign in")
        .with_decorations(false)
        .with_inner_size(tao::dpi::LogicalSize::new(480.0, 700.0))
        .build(target)?;
    let cfg = load_cfg();
    let scheme = format!(":root{{color-scheme:{}!important}}</style>", text(&cfg, "theme", "light dark"));
    let send = proxy.clone();
    let bar = WebViewBuilder::new()
        .with_html(HTML.replace("/*THEME*/", THEME).replace("/*FONT*/", FONT).replace("</style>", &scheme))
        .with_bounds(bar_area(&window, 0))
        .with_incognito(private())
        .extensions()
        .with_ipc_handler(move |req| {
            let body = req.body().as_str();
            let step = match body.split_once(':') {
                Some(("fill", i)) => i.parse().ok().map(Step::Fill),
                Some(("list", n)) => n.parse().ok().map(Step::List),
                _ if body == "close" => Some(Step::Close),
                _ => Some(Step::Drag),
            };
            if let Some(step) = step {
                let _ = send.send_event(Msg::SignIn(step));
            }
        })
        .build_as_child(&window)?;
    if let Err(e) = quiet(&bar, false) {
        eprintln!("the sign-in bar is not fully set up: {e}");
    }
    let hwnd = HWND(window.hwnd() as *mut _);
    POPUP.with(|p| *p.borrow_mut() = Some(Popup { window, bar, view: None, tab: request.tab.clone(), login: None, rows: 0 }));

    let env = request.env.clone();
    let send = proxy.clone();
    let ready = webview2_com::CreateCoreWebView2ControllerCompletedHandler::create(Box::new(move |result, view| {
        result?;
        let Some(view) = view else { return Ok(()) };
        let core = unsafe { view.CoreWebView2()? };
        let s = send.clone();
        let closed = webview2_com::WindowCloseRequestedEventHandler::create(Box::new(move |_, _| {
            let _ = s.send_event(Msg::SignIn(Step::Close));
            Ok(())
        }));
        let s = send.clone();
        let moved = webview2_com::SourceChangedEventHandler::create(Box::new(move |core, _| {
            let Some(core) = core else { return Ok(()) };
            let mut url = PWSTR::null();
            unsafe { core.Source(&mut url)? };
            let _ = s.send_event(Msg::SignIn(Step::Url(take_pwstr(url))));
            Ok(())
        }));
        let s = send.clone();
        let said = webview2_com::WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()) };
            let (mut from, mut body) = (PWSTR::null(), PWSTR::null());
            unsafe {
                args.Source(&mut from)?;
                args.TryGetWebMessageAsString(&mut body)?;
            }
            let (from, body) = (take_pwstr(from), take_pwstr(body));
            let Some(data) = body.strip_prefix("pw:").filter(|d| d.len() < 4000) else { return Ok(()) };
            // The site is taken from the sender's address, never from what the page says.
            if let (Some(site), Ok((user, pass))) = (passwords::origin(&from), serde_json::from_str::<(String, String)>(data)) {
                let _ = s.send_event(Msg::SignIn(Step::Login((site, user, pass))));
            }
            Ok(())
        }));
        // Help and privacy links become Butterfly tabs, not engine windows.
        let tab = request.tab.clone();
        let another = webview2_com::NewWindowRequestedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()) };
            let mut uri = PWSTR::null();
            unsafe { args.Uri(&mut uri)? };
            let url = take_pwstr(uri);
            if !is_sign_in(&url) && is_web(&url) {
                unsafe { args.SetHandled(true)? };
                let _ = tab.send_event(Msg::Open(url));
            }
            Ok(())
        }));
        unsafe {
            // No engine right-click menu, status bar or shortcut boxes in here.
            let settings = core.Settings()?;
            settings.SetAreDefaultContextMenusEnabled(false)?;
            settings.SetIsStatusBarEnabled(false)?;
            let forms = settings.cast::<ICoreWebView2Settings4>()?;
            forms.SetIsGeneralAutofillEnabled(false)?;
            forms.SetIsPasswordAutosaveEnabled(false)?;
            settings.cast::<ICoreWebView2Settings3>()?.SetAreBrowserAcceleratorKeysEnabled(false)?;
            core.add_NewWindowRequested(&another, &mut Default::default())?;
            core.add_WindowCloseRequested(&closed, &mut Default::default())?;
            core.add_SourceChanged(&moved, &mut Default::default())?;
            core.add_WebMessageReceived(&said, &mut Default::default())?;
        }
        let alive = POPUP.with(|p| {
            let mut p = p.borrow_mut();
            let Some(popup) = p.as_mut() else { return false };
            fill(&popup.window, &view, popup.rows);
            popup.view = Some(view.clone());
            true
        });
        if !alive {
            // Already closed by the person: drop the new view again.
            return unsafe { view.Close() };
        }
        // Butterfly's other views get window.ipc from wry; this one has to be given it.
        let mut script = "window.ipc={postMessage:s=>window.chrome.webview.postMessage(s)};".to_string();
        script.push_str(&autofill_script(&load_cfg()));
        // Google's sign-in page is colored to match Butterfly instead of its own dark card.
        let cfg = load_cfg();
        let theme = text(&cfg, "theme", "");
        let dark = theme == "dark" || (theme != "light" && POPUP.with(|p| p.borrow().as_ref().is_some_and(|x| x.window.theme() == tao::window::Theme::Dark)));
        script.push_str(&google_skin(&cfg, dark));
        if !private() && text(&load_cfg(), "savepw", "on") == "on" {
            script.push_str(passwords::CAPTURE);
        }
        let page = core.clone();
        let added = webview2_com::AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(move |result, _| {
            result?;
            unsafe {
                // The script and this must both come before the view loads anything.
                request.args.SetNewWindow(&page)?;
                view.SetIsVisible(true)?;
                view.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC)
            }
            // Dropping the request here lets the page carry on.
        }));
        unsafe { core.AddScriptToExecuteOnDocumentCreated(&HSTRING::from(script), &added) }
    }));
    unsafe {
        if private() {
            let env = env.cast::<ICoreWebView2Environment10>()?;
            let options = env.CreateCoreWebView2ControllerOptions()?;
            options.SetIsInPrivateModeEnabled(true)?;
            env.CreateCoreWebView2ControllerWithOptions(hwnd, &options, &ready)?;
        } else {
            env.CreateCoreWebView2Controller(hwnd, &ready)?;
        }
    }
    Ok(())
}

/// Takes the events that belong to the sign-in window. True if this one did.
pub fn handle(event: &tao::event::Event<Msg>, target: &EventLoopWindowTarget<Msg>, proxy: &EventLoopProxy<Msg>) -> bool {
    use tao::event::Event;
    match event {
        Event::UserEvent(Msg::SignIn(Step::Open)) => {
            if let Err(e) = open(target, proxy) {
                eprintln!("could not open the sign-in window: {e}");
                POPUP.with(|p| p.borrow_mut().take());
            }
        }
        Event::UserEvent(Msg::SignIn(step)) => {
            if matches!(step, Step::Close) {
                let old = POPUP.with(|p| p.borrow_mut().take());
                drop(old);
            }
            POPUP.with(|p| {
                let mut p = p.borrow_mut();
                let Some(popup) = p.as_mut() else { return };
                match step {
                    Step::Drag => drop(popup.window.drag_window()),
                    Step::Url(url) => drop(popup.bar.evaluate_script(&format!(
                        "document.getElementById('url').textContent={};accounts({})",
                        serde_json::json!(url),
                        serde_json::json!(saved(url).iter().map(|l| &l.1).collect::<Vec<_>>())
                    ))),
                    Step::Login(login) => popup.login = Some(login.clone()),
                    Step::Fill(which) => {
                        if let Err(e) = fill_password(popup, *which) {
                            eprintln!("could not fill the password: {e}");
                        }
                    }
                    Step::List(rows) => {
                        popup.rows = (*rows).min(5);
                        arrange(popup);
                    }
                    _ => {}
                }
            });
        }
        Event::WindowEvent { window_id, event, .. } => {
            if !POPUP.with(|p| p.borrow().as_ref().is_some_and(|x| x.window.id() == *window_id)) {
                return false;
            }
            match event {
                WindowEvent::CloseRequested => {
                    let old = POPUP.with(|p| p.borrow_mut().take());
                    drop(old);
                }
                WindowEvent::Resized(_) => POPUP.with(|p| {
                    if let Some(popup) = p.borrow().as_ref() {
                        arrange(popup);
                    }
                }),
                _ => {}
            }
        }
        _ => return false,
    }
    true
}
