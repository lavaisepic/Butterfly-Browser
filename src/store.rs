//! Adds extensions from the Chrome Web Store: download the package, unpack it, ask, load.

/// The 32-letter id, from a store address or typed on its own.
pub fn id(input: &str) -> Option<String> {
    let input = input.trim();
    let valid = |s: &&str| s.len() == 32 && s.bytes().all(|b| (b'a'..=b'p').contains(&b));
    if valid(&input) {
        return Some(input.to_string());
    }
    let rest = input
        .strip_prefix("https://chromewebstore.google.com/detail/")
        .or_else(|| input.strip_prefix("https://chrome.google.com/webstore/detail/"))?;
    rest.split(['/', '?', '#']).find(valid).map(str::to_string)
}

/// A .crx file is a signature header followed by an ordinary zip.
fn zip_part(crx: &[u8]) -> Option<&[u8]> {
    let number = |at: usize| crx.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize);
    if !crx.starts_with(b"Cr24") {
        return None;
    }
    let start = match number(4)? {
        2 => 16usize.checked_add(number(8)?)?.checked_add(number(12)?)?,
        3 => 12usize.checked_add(number(8)?)?,
        _ => return None,
    };
    crx.get(start..).filter(|z| z.starts_with(b"PK"))
}

#[cfg(windows)]
pub use windows_only::fetch;

#[cfg(windows)]
mod windows_only {
    use std::path::{Path, PathBuf};
    use std::process::Command;

    /// Values travel as environment variables, so none of them is run as script.
    fn powershell(script: &str, vars: &[(&str, &std::ffi::OsStr)]) -> Result<(), String> {
        use std::os::windows::process::CommandExt;
        let status = Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command"])
            .arg(format!("$ErrorActionPreference='Stop'; $ProgressPreference='SilentlyContinue'; {script}"))
            .envs(vars.iter().copied())
            .creation_flags(crate::NO_WINDOW)
            .status()
            .map_err(|e| e.to_string())?;
        status.success().then_some(()).ok_or_else(|| "Windows could not finish the step.".to_string())
    }

    /// Names like "__MSG_appName__" are looked up in the extension's own translations.
    fn display_name(dir: &Path, manifest: &serde_json::Value) -> String {
        let name = manifest["name"].as_str().unwrap_or("this extension");
        let found = name.strip_prefix("__MSG_").and_then(|n| n.strip_suffix("__")).and_then(|key| {
            let locale = manifest["default_locale"].as_str()?;
            let text = std::fs::read_to_string(dir.join("_locales").join(locale).join("messages.json")).ok()?;
            let messages: serde_json::Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
            let entry = messages.as_object()?.iter().find(|(k, _)| k.eq_ignore_ascii_case(key))?;
            entry.1["message"].as_str().map(str::to_string)
        });
        found.unwrap_or_else(|| name.to_string())
    }

    /// Returns the folder to load, or None if the user said no.
    pub fn fetch(id: &str, extensions: &Path) -> Result<Option<PathBuf>, String> {
        let work = extensions.with_file_name("rusty-download").join(id);
        let _ = std::fs::remove_dir_all(&work);
        std::fs::create_dir_all(&work).map_err(|e| e.to_string())?;
        let (crx, zip, unpacked) = (work.join("package.crx"), work.join("package.zip"), work.join("files"));

        // The store wants to know the engine version, to pick a package it can run.
        let version = wry::webview_version().unwrap_or_else(|_| "140.0.0.0".into());
        let url = format!("https://clients2.google.com/service/update2/crx?response=redirect&prodversion={version}&acceptformat=crx2,crx3&x=id%3D{id}%26uc");
        powershell(
            "Invoke-WebRequest -UseBasicParsing -TimeoutSec 120 -Uri $env:RUSTY_URL -OutFile $env:RUSTY_OUT",
            &[("RUSTY_URL", url.as_ref()), ("RUSTY_OUT", crx.as_os_str())],
        )
        .map_err(|_| "Could not download it. Check your internet connection.".to_string())?;

        let data = std::fs::read(&crx).map_err(|e| e.to_string())?;
        let body = super::zip_part(&data).ok_or("The store did not send an extension. It may be unavailable for this browser.")?;
        std::fs::write(&zip, body).map_err(|e| e.to_string())?;
        // .NET refuses entries that would land outside the folder.
        powershell(
            "Add-Type -AssemblyName System.IO.Compression.FileSystem; [IO.Compression.ZipFile]::ExtractToDirectory($env:RUSTY_ZIP,$env:RUSTY_DIR)",
            &[("RUSTY_ZIP", zip.as_os_str()), ("RUSTY_DIR", unpacked.as_os_str())],
        )?;
        // Unpacked extensions may not contain the store's _metadata folder.
        let _ = std::fs::remove_dir_all(unpacked.join("_metadata"));

        let manifest = std::fs::read_to_string(unpacked.join("manifest.json")).map_err(|_| "The package has no manifest.json.")?;
        let manifest: serde_json::Value = serde_json::from_str(manifest.trim_start_matches('\u{feff}')).map_err(|e| e.to_string())?;
        let wants: Vec<&str> = ["permissions", "host_permissions"]
            .iter()
            .filter_map(|k| manifest[*k].as_array())
            .flatten()
            .filter_map(|v| v.as_str())
            .chain(manifest["content_scripts"].as_array().into_iter().flatten().filter_map(|s| s["matches"][0].as_str()))
            .take(12)
            .collect();
        let question = format!(
            "Add \"{}\" to Rusty?\n\nIt asks for: {}\n\nOnly add extensions you trust.",
            display_name(&unpacked, &manifest),
            if wants.is_empty() { "no special permissions".to_string() } else { wants.join(", ") }
        );
        let answer = rfd::MessageDialog::new()
            .set_title("Rusty")
            .set_description(question)
            .set_buttons(rfd::MessageButtons::OkCancel)
            .show();
        if !matches!(answer, rfd::MessageDialogResult::Ok) {
            let _ = std::fs::remove_dir_all(&work);
            return Ok(None);
        }

        std::fs::create_dir_all(extensions).map_err(|e| e.to_string())?;
        let target = extensions.join(id);
        if target.exists() {
            std::fs::remove_dir_all(&target).map_err(|e| format!("Close Rusty and try again: {e}"))?;
        }
        std::fs::rename(&unpacked, &target).map_err(|e| e.to_string())?;
        let _ = std::fs::remove_dir_all(&work);
        Ok(Some(target))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_and_packages() {
        let real = "eimadpbcbfnmbkopoojfekhnkhdbieeh";
        assert_eq!(id(&format!("https://chromewebstore.google.com/detail/dark-reader/{real}?hl=en")).unwrap(), real);
        assert_eq!(id(real).unwrap(), real);
        assert_eq!(id(&format!("https://evil.example/detail/{real}")), None);
        assert_eq!(zip_part(b"Cr24\x03\0\0\0\x02\0\0\0hhPK"), Some(&b"PK"[..]));
        assert_eq!(zip_part(b"Cr24\x03\0\0\0\xff\xff\0\0PK"), None);
    }
}
