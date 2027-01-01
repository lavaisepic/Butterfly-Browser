//! Saved logins, encrypted for the current Windows user.
use std::path::PathBuf;

/// (origin, username, password)
pub type Login = (String, String, String);

/// "https://host[:port]", the same text a page reports as location.origin.
pub fn origin(url: &str) -> Option<String> {
    let (scheme, rest) = url.trim().split_once("://")?;
    let scheme = scheme.to_ascii_lowercase();
    let port = match scheme.as_str() {
        "https" => ":443",
        "http" => ":80",
        _ => return None,
    };
    let host = rest.split(['/', '?', '#', '\\']).next()?.rsplit('@').next()?.to_ascii_lowercase();
    let host = host.strip_suffix(port).unwrap_or(&host);
    (!host.is_empty()).then(|| format!("{scheme}://{host}"))
}

fn path() -> Option<PathBuf> {
    super::session_path().map(|p| p.with_file_name("rusty-browser-passwords.dat"))
}

/// No plain-text fallback: without Windows encryption nothing is read or written.
fn crypt(data: &[u8], encrypt: bool) -> Result<Vec<u8>, String> {
    #[cfg(windows)]
    return super::win::crypt(data, encrypt).map_err(|e| e.to_string());
    #[cfg(not(windows))]
    {
        let _ = (data, encrypt);
        Err("Passwords need Windows.".into())
    }
}

/// An error means the file exists but can't be read, so it must not be replaced.
pub fn load() -> Result<Vec<Login>, String> {
    let path = path().ok_or("No data folder.")?;
    if !path.exists() {
        return Ok(Vec::new());
    }
    let data = std::fs::read(path).map_err(|e| e.to_string())?;
    serde_json::from_slice(&crypt(&data, false)?).map_err(|e| e.to_string())
}

fn save(list: &[Login]) -> Result<(), String> {
    let path = path().ok_or("No data folder.")?;
    let plain = serde_json::json!(list).to_string();
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, crypt(plain.as_bytes(), true)?)
        .and_then(|_| std::fs::rename(&tmp, &path))
        .map_err(|e| e.to_string())
}

pub fn add(new: Vec<Login>) -> Result<(), String> {
    let mut list = load()?;
    for login in new {
        match list.iter_mut().find(|l| l.0 == login.0 && l.1 == login.1) {
            Some(old) => old.2 = login.2,
            None => list.push(login),
        }
    }
    save(&list)
}

pub fn remove(index: usize) -> Result<(), String> {
    let mut list = load()?;
    if index < list.len() {
        list.remove(index);
    }
    save(&list)
}

fn csv(text: &str) -> Vec<Vec<String>> {
    let (mut rows, mut row, mut cell, mut quoted) = (Vec::new(), Vec::new(), String::new(), false);
    let mut chars = text.trim_start_matches('\u{feff}').chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                cell.push('"');
                chars.next();
            }
            '"' => quoted = !quoted,
            ',' if !quoted => row.push(std::mem::take(&mut cell)),
            '\n' if !quoted => {
                row.push(std::mem::take(&mut cell));
                rows.push(std::mem::take(&mut row));
            }
            '\r' if !quoted => {}
            _ => cell.push(c),
        }
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        rows.push(row);
    }
    rows
}

/// Reads the CSV that Chrome, Edge and Firefox export.
pub fn parse_csv(text: &str) -> Result<Vec<Login>, String> {
    let rows = csv(text);
    let head = rows.first().ok_or("The file is empty.")?;
    let column = |name: &str| head.iter().position(|h| h.eq_ignore_ascii_case(name)).ok_or(format!("The file has no '{name}' column."));
    let (url, user, pass) = (column("url")?, column("username")?, column("password")?);
    Ok(rows
        .iter()
        .skip(1)
        .filter_map(|r| Some((origin(r.get(url)?)?, r.get(user)?.clone(), r.get(pass).filter(|p| !p.is_empty())?.clone())))
        .collect())
}

/// Tells Rust what was typed into a login form, so it can offer to save it.
pub const CAPTURE: &str = r#"(()=>{const grab=e=>{if(!e.isTrusted||(e.type==='keydown'&&e.key!=='Enter')||(e.type==='click'&&!e.target.closest?.('button,[type=submit],[role=button]')))return;
const all=[...document.querySelectorAll('input')],i=all.findIndex(f=>f.type==='password'&&f.value);
if(i<0){const u=all.find(f=>(f.type==='email'||f.autocomplete.includes('username'))&&f.value);if(u)try{sessionStorage.rustyUser=u.value}catch{}return}
let user=all.slice(0,i).reverse().find(f=>['text','email','tel'].includes(f.type)&&f.value)?.value||'';if(!user)try{user=sessionStorage.rustyUser||''}catch{}
const m='pw:'+JSON.stringify([user,all[i].value]),send=()=>window.ipc.postMessage(m);
e.type==='change'?setTimeout(send,600):send()};
addEventListener('focusin',e=>{const f=e.target;if(f.tagName==='INPUT'&&(f.type==='password'||f.type==='email'||f.autocomplete.includes('username')))window.ipc.postMessage('pwask')},true);
for(const t of ['submit','click','keydown','change'])addEventListener(t,grab,true)})()"#;

/// Fills a login, only if the page is still on the login's own origin.
pub fn fill(login: &Login) -> String {
    format!(
        r#"((o,u,p)=>{{if(location.origin!==o)return;
const set=(e,v)=>{{Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set.call(e,v);for(const t of ['input','change'])e.dispatchEvent(new Event(t,{{bubbles:true}}))}};
const all=[...document.querySelectorAll('input')].filter(e=>e.getClientRects().length),i=all.findIndex(e=>e.type==='password');
const name=i<0?all.find(e=>e.type==='email'||e.autocomplete.includes('username')):all.slice(0,i).reverse().find(e=>['text','email','tel'].includes(e.type));
if(i>=0)set(all[i],p);if(name&&u)set(name,u)}})(...{})"#,
        serde_json::json!(login)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn origins_and_csv() {
        assert_eq!(origin("HTTPS://me@A.com:443/x?y").unwrap(), "https://a.com");
        assert_eq!(origin("file:///x"), None);
        let list = parse_csv("name,url,username,password\nA,https://a.com/login,me,\"p,\"\"q\"\n").unwrap();
        assert_eq!(list, vec![("https://a.com".to_string(), "me".to_string(), "p,\"q".to_string())]);
    }
}
