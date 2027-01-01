//! Small wrappers around Windows APIs.
use std::ffi::c_void;
use std::path::Path;
use windows::core::{w, Interface, Result, GUID, HSTRING, PCWSTR};
use windows::Win32::Graphics::Gdi::{DeleteObject, GetDC, GetDIBits, ReleaseDC, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS};
use windows::Win32::Foundation::{GetLastError, SIZE, ERROR_ALREADY_EXISTS, PROPERTYKEY};
use windows::Win32::Security::Cryptography::{CryptProtectData, CryptUnprotectData, CRYPT_INTEGER_BLOB};
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, IPersistFile, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
use windows::Win32::UI::Shell::{IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_ICONONLY, FOLDERID_Desktop, FOLDERID_Programs, IShellLinkW, SHGetKnownFolderPath, SetCurrentProcessExplicitAppUserModelID, ShellLink, KF_FLAG_DEFAULT};

#[link(name = "kernel32")]
extern "system" {
    fn LocalFree(memory: *mut c_void) -> *mut c_void;
}

/// The icon Explorer shows for a file, as a data: address. Reads the file, never runs it.
pub fn file_icon(path: &Path) -> Option<String> {
    thread_local! { static SEEN: std::cell::RefCell<std::collections::HashMap<std::path::PathBuf, String>> = Default::default(); }
    if let Some(found) = SEEN.with(|s| s.borrow().get(path).cloned()) {
        return Some(found);
    }
    const N: i32 = 48;
    let mut pixels = vec![0u8; (N * N * 4) as usize];
    unsafe {
        let item: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(path), None).ok()?;
        let bitmap = item.GetImage(SIZE { cx: N, cy: N }, SIIGBF_ICONONLY).ok()?;
        let screen = GetDC(None);
        let header = BITMAPINFOHEADER { biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: N, biHeight: N, biPlanes: 1, biBitCount: 32, ..Default::default() };
        let mut info = BITMAPINFO { bmiHeader: header, ..Default::default() };
        let lines = GetDIBits(screen, bitmap, 0, N as u32, Some(pixels.as_mut_ptr().cast()), &mut info, DIB_RGB_COLORS);
        ReleaseDC(None, screen);
        let _ = DeleteObject(bitmap.into());
        if lines != N {
            return None;
        }
    }
    // Windows multiplies colours by transparency; an .ico wants them apart.
    let opaque = pixels.chunks(4).all(|p| p[3] == 0);
    for p in pixels.chunks_mut(4) {
        let a = p[3] as u32;
        if opaque {
            p[3] = 255;
        } else if a > 0 {
            p[..3].iter_mut().for_each(|c| *c = (*c as u32 * 255 / a).min(255) as u8);
        }
    }
    // A one-picture .ico: header, bitmap header (height doubled for the mask), pixels, mask.
    let mask = 8 * N as usize;
    let mut ico = vec![0, 0, 1, 0, 1, 0, N as u8, N as u8, 0, 0, 1, 0, 32, 0];
    for n in [(40 + pixels.len() + mask) as u32, 22, 40, N as u32, 2 * N as u32, 1 | 32 << 16, 0, 0, 0, 0, 0, 0] {
        ico.extend(n.to_le_bytes());
    }
    ico.extend(&pixels);
    ico.resize(ico.len() + mask, 0);
    let url = format!("data:image/x-icon;base64,{}", base64(&ico));
    SEEN.with(|s| s.borrow_mut().insert(path.to_path_buf(), url.clone()));
    Some(url)
}

pub fn base64(data: &[u8]) -> String {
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

/// Encrypts (or decrypts) with a key tied to this Windows account.
pub fn crypt(data: &[u8], encrypt: bool) -> Result<Vec<u8>> {
    let input = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as *mut u8 };
    let mut output = CRYPT_INTEGER_BLOB::default();
    unsafe {
        if encrypt {
            CryptProtectData(&input, PCWSTR::null(), None, None, None, 0, &mut output)?;
        } else {
            CryptUnprotectData(&input, None, None, None, None, 0, &mut output)?;
        }
        let result = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        LocalFree(output.pbData.cast());
        Ok(result)
    }
}

/// True when another Butterfly process is open. Call once: it also marks this one.
pub fn already_running() -> bool {
    unsafe {
        // The handle is deliberately never closed; Windows frees it when we exit.
        let _mutex = CreateMutexW(None, false, w!("ButterflyRunning"));
        GetLastError() == ERROR_ALREADY_EXISTS
    }
}

/// Gives this process its own taskbar identity.
pub fn set_app_id(id: &str) {
    if let Err(e) = unsafe { SetCurrentProcessExplicitAppUserModelID(&HSTRING::from(id)) } {
        eprintln!("could not set app id: {e}");
    }
}

fn folder(id: &GUID) -> Result<std::path::PathBuf> {
    unsafe {
        let raw = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None)?;
        let path = raw.to_string().unwrap_or_default();
        CoTaskMemFree(Some(raw.0 as *const c_void));
        Ok(path.into())
    }
}

/// Desktop and Start menu shortcuts carrying the app's own identity.
pub fn shortcuts(name: &str, reinstall: bool, exe: &Path, args: &str, icon: Option<&Path>, app_id: &str) -> Result<()> {
    // PKEY_AppUserModel_ID
    let key = PROPERTYKEY { fmtid: GUID::from_u128(0x9F4C2855_9F79_4B39_A8D0_E1D42DE1D5F3), pid: 5 };
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        for id in [&FOLDERID_Desktop, &FOLDERID_Programs] {
            let dir = folder(id)?;
            let mut file = dir.join(format!("{name}.lnk"));
            // Never overwrite somebody else's shortcut.
            if file.exists() && !reinstall {
                file = dir.join(format!("{name} (Butterfly).lnk"));
            }
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            link.SetPath(&HSTRING::from(exe.as_os_str()))?;
            link.SetArguments(&HSTRING::from(args))?;
            link.SetIconLocation(&HSTRING::from(icon.unwrap_or(exe).as_os_str()), 0)?;
            let store: IPropertyStore = link.cast()?;
            store.SetValue(&key, &PROPVARIANT::from(app_id))?;
            store.Commit()?;
            link.cast::<IPersistFile>()?.Save(&HSTRING::from(file.as_os_str()), true)?;
        }
    }
    Ok(())
}
