//! Butterfly's own prompts, in place of the engine's: opening an app, permissions,
//! page dialogs and HTTP sign-in.
use super::*;
use std::cell::RefCell;
#[cfg(windows)]
use webview2_com::{take_pwstr, Microsoft::Web::WebView2::Win32::*};
#[cfg(windows)]
use windows_core::{Interface, HSTRING, PCWSTR, PWSTR};

#[cfg(windows)]
type Done = windows_core::Result<()>;
#[cfg(not(windows))]
type Done = Result<(), String>;

/// What was typed, or None if the person said no or dismissed it.
type Reply = Box<dyn FnOnce(Option<Vec<String>>) -> Done>;
struct Ask { seq: u32, window: u32, view: Value, reply: Reply, proxy: Tx }

// A queue, because a site can ask for camera and microphone at once.
thread_local!(static QUEUE: RefCell<Vec<Ask>> = Default::default());

fn push(proxy: &Tx, mut view: Value, reply: Reply) {
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);
    let seq = NEXT.fetch_add(1, Ordering::Relaxed);
    view["seq"] = seq.into();
    let first = QUEUE.with(|q| {
        q.borrow_mut().push(Ask { seq, window: 0, view, reply, proxy: proxy.clone() });
        q.borrow().len() == 1
    });
    if first {
        let _ = proxy.send_event(Msg::Prompt(seq));
    }
}

/// One of Butterfly's own yes/no questions; `yes` runs only if the person agrees.
pub fn confirm(proxy: &Tx, title: &str, text: &str, ok: &str, no: &str, yes: impl FnOnce() + 'static) {
    let view = serde_json::json!({ "title": title, "text": text, "ok": ok, "no": no });
    push(proxy, view, Box::new(move |reply| {
        if reply.is_some() {
            yes();
        }
        Ok(())
    }));
}

pub fn claim(seq: u32, window: u32) -> bool {
    QUEUE.with(|q| q.borrow_mut().first_mut().filter(|a| a.seq == seq).map(|a| a.window = window).is_some())
}
pub fn is_open(window: u32) -> bool {
    QUEUE.with(|q| q.borrow().first().is_some_and(|a| a.window == window))
}
pub fn view(window: u32) -> Value {
    QUEUE.with(|q| q.borrow().first().filter(|a| a.window == window).map_or(Value::Null, |a| a.view.clone()))
}
pub fn answer(seq: u32, values: Option<Vec<String>>) {
    let ask = QUEUE.with(|q| {
        let mut q = q.borrow_mut();
        q.first().is_some_and(|a| a.seq == seq).then(|| q.remove(0))
    });
    let Some(ask) = ask else { return };
    if let Err(e) = (ask.reply)(values) {
        eprintln!("could not answer a prompt: {e}");
    }
    if let Some((seq, proxy)) = QUEUE.with(|q| q.borrow().first().map(|a| (a.seq, a.proxy.clone()))) {
        let _ = proxy.send_event(Msg::Prompt(seq));
    }
}
pub fn cancel(window: u32) {
    if let Some(seq) = QUEUE.with(|q| q.borrow().first().filter(|a| a.window == window).map(|a| a.seq)) {
        answer(seq, None);
    }
}

#[cfg(windows)]
fn string(get: impl FnOnce(*mut PWSTR) -> windows_core::Result<()>) -> windows_core::Result<String> {
    let mut s = PWSTR::null();
    get(&mut s)?;
    Ok(take_pwstr(s))
}
#[cfg(windows)]
fn site(url: &str) -> String {
    passwords::origin(url).unwrap_or_else(|| "This page".into())
}

#[cfg(windows)]
pub fn attach(view: &WebView, proxy: &Tx, cfg: &Value) -> windows_core::Result<()> {
    let core = unsafe { view.controller().CoreWebView2()? };

    // "This site is trying to open ..."
    let p = proxy.clone();
    let external = webview2_com::LaunchingExternalUriSchemeEventHandler::create(Box::new(move |_, args| {
        let Some(args) = args else { return Ok(()) };
        let uri = string(|s| unsafe { args.Uri(s) })?;
        let from = string(|s| unsafe { args.InitiatingOrigin(s) })?;
        // Always stop the engine's launch and dialog; Butterfly opens it if allowed.
        unsafe { args.SetCancel(true)? };
        let scheme = uri.split(':').next().unwrap_or("").to_string();
        let view = serde_json::json!({
            "title": format!("Open this {scheme} link?"),
            "text": format!("{} wants to open an app on your computer.", site(&from)),
            "ok": "Open", "no": "Cancel",
        });
        push(&p, view, Box::new(move |yes| {
            if yes.is_some() {
                use windows::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
                unsafe { ShellExecuteW(None, &HSTRING::from("open"), &HSTRING::from(uri), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL) };
            }
            Ok(())
        }));
        Ok(())
    }));
    unsafe { core.cast::<ICoreWebView2_18>()?.add_LaunchingExternalUriScheme(&external, &mut Default::default())? };

    // Camera, microphone, location and so on.
    let p = proxy.clone();
    let permission = webview2_com::PermissionRequestedEventHandler::create(Box::new(move |_, args| {
        let Some(args) = args else { return Ok(()) };
        let mut state = COREWEBVIEW2_PERMISSION_STATE::default();
        unsafe { args.State(&mut state)? };
        // Already blocked in Settings.
        if state != COREWEBVIEW2_PERMISSION_STATE_DEFAULT {
            return Ok(());
        }
        let mut kind = COREWEBVIEW2_PERMISSION_KIND::default();
        unsafe { args.PermissionKind(&mut kind)? };
        let what = match kind {
            COREWEBVIEW2_PERMISSION_KIND_CAMERA => "use your camera",
            COREWEBVIEW2_PERMISSION_KIND_MICROPHONE => "use your microphone",
            COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION => "know your location",
            COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS => "send you notifications",
            COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ => "read your clipboard",
            _ => "use an extra permission",
        };
        let from = string(|s| unsafe { args.Uri(s) })?;
        let view = serde_json::json!({ "title": format!("Let this site {what}?"), "text": site(&from), "ok": "Allow", "no": "Block" });
        let deferral = unsafe { args.GetDeferral()? };
        push(&p, view, Box::new(move |yes| unsafe {
            args.SetState(if yes.is_some() { COREWEBVIEW2_PERMISSION_STATE_ALLOW } else { COREWEBVIEW2_PERMISSION_STATE_DENY })?;
            // Dismissing isn't remembered.
            if yes.is_none() {
                args.cast::<ICoreWebView2PermissionRequestedEventArgs3>()?.SetSavesInProfile(false)?;
            }
            deferral.Complete()
        }));
        Ok(())
    }));
    unsafe { core.add_PermissionRequested(&permission, &mut Default::default())? };

    // alert, confirm, prompt and "Leave site?". With shared processes a paused page
    // could freeze our panel too, so the engine's dialogs stay in that case.
    if text(cfg, "fewer", "off") != "on" {
        let p = proxy.clone();
        let dialog = webview2_com::ScriptDialogOpeningEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()) };
            let mut kind = COREWEBVIEW2_SCRIPT_DIALOG_KIND::default();
            unsafe { args.Kind(&mut kind)? };
            let from = site(&string(|s| unsafe { args.Uri(s) })?);
            let message = string(|s| unsafe { args.Message(s) })?;
            let mut view = serde_json::json!({ "title": format!("{from} says"), "text": message, "ok": "OK", "no": "Cancel" });
            if kind == COREWEBVIEW2_SCRIPT_DIALOG_KIND_ALERT {
                view["no"] = Value::Null;
            } else if kind == COREWEBVIEW2_SCRIPT_DIALOG_KIND_PROMPT {
                view["fields"] = serde_json::json!([["Answer", string(|s| unsafe { args.DefaultText(s) })?, false]]);
            } else if kind == COREWEBVIEW2_SCRIPT_DIALOG_KIND_BEFOREUNLOAD {
                view = serde_json::json!({ "title": "Leave this page?", "text": "Changes you made may not be saved.", "ok": "Leave", "no": "Stay" });
            }
            let deferral = unsafe { args.GetDeferral()? };
            push(&p, view, Box::new(move |values| unsafe {
                if let Some(values) = values {
                    if let Some(typed) = values.first() {
                        args.SetResultText(&HSTRING::from(typed.as_str()))?;
                    }
                    args.Accept()?;
                }
                deferral.Complete()
            }));
            Ok(())
        }));
        unsafe {
            core.add_ScriptDialogOpening(&dialog, &mut Default::default())?;
            core.Settings()?.SetAreDefaultScriptDialogsEnabled(false)?;
        }
    }

    // The username and password box some sites and routers use.
    let p = proxy.clone();
    let auth = webview2_com::BasicAuthenticationRequestedEventHandler::create(Box::new(move |_, args| {
        let Some(args) = args else { return Ok(()) };
        let from = site(&string(|s| unsafe { args.Uri(s) })?);
        let view = serde_json::json!({
            "title": "Sign in", "text": from, "ok": "Sign in", "no": "Cancel",
            "fields": [["Username", "", false], ["Password", "", true]],
        });
        let deferral = unsafe { args.GetDeferral()? };
        push(&p, view, Box::new(move |values| unsafe {
            match values.as_deref() {
                Some([user, pass]) => {
                    let response = args.Response()?;
                    response.SetUserName(&HSTRING::from(user.as_str()))?;
                    response.SetPassword(&HSTRING::from(pass.as_str()))?;
                }
                _ => args.SetCancel(true)?,
            }
            deferral.Complete()
        }));
        Ok(())
    }));
    unsafe { core.cast::<ICoreWebView2_10>()?.add_BasicAuthenticationRequested(&auth, &mut Default::default()) }
}
