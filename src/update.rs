//! Looks for a newer release on GitHub, asks the person, and installs it.
use super::*;
use std::process::Command;
use std::time::Duration;

const REPO: &str = "lavaisepic/Butterfly-Browser";
const ASSET: &str = if cfg!(target_os = "macos") {
    // One zip with both Apple silicon and Intel builds inside.
    "Butterfly-Mac.zip"
} else if cfg!(target_os = "linux") {
    "Butterfly-Linux.tar.gz"
} else {
    "ButterflySetup.exe"
};
const EVERY: Duration = Duration::from_secs(4 * 60 * 60);

#[derive(Clone)]
pub struct Release {
    pub version: String,
    url: String,
    sha256: String,
}

/// "v1.2.0" or "Version 1.2.0" gives [1, 2, 0]; a tag like "build" gives nothing.
fn number(text: &str) -> Option<Vec<u32>> {
    text.split_whitespace().find_map(|word| {
        word.trim_start_matches(['v', 'V']).split('.').map(|n| n.parse().ok()).collect()
    })
}

/// The latest release, if it is newer than this build and has a download for this system.
fn newer(release: &Value) -> Option<Release> {
    let field = |key: &str| release[key].as_str().unwrap_or("");
    // The tag if it holds a version, otherwise the release's title.
    let found = number(field("tag_name")).or_else(|| number(field("name")))?;
    if found <= number(env!("CARGO_PKG_VERSION"))? {
        return None;
    }
    let asset = release["assets"].as_array()?.iter().find(|a| a["name"] == ASSET)?;
    let url = asset["browser_download_url"].as_str()?;
    if !url.starts_with(&format!("https://github.com/{REPO}/releases/download/")) {
        return None;
    }
    Some(Release {
        version: found.iter().map(u32::to_string).collect::<Vec<_>>().join("."),
        url: url.to_string(),
        sha256: asset["digest"].as_str()?.strip_prefix("sha256:")?.to_string(),
    })
}

/// A program run without a console window flashing up.
fn quiet(program: &str) -> Command {
    let mut command = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(NO_WINDOW);
    }
    command
}

const CURL: &str = if cfg!(windows) { "curl.exe" } else { "curl" };

/// Asks GitHub for the latest release. Ok(None) means this version is the newest.
pub fn check() -> Result<Option<Release>, String> {
    let api = format!("https://api.github.com/repos/{REPO}/releases/latest");
    let out = quiet(CURL)
        .args(["-sf", "--max-time", "10", "-A", "Butterfly", &api])
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err("Could not reach GitHub. Check your internet connection.".into());
    }
    let json: Value = serde_json::from_slice(&out.stdout).map_err(|_| "GitHub sent an unexpected answer.".to_string())?;
    Ok(newer(&json))
}

/// Checks at start-up and every few hours after. Each version is offered once per run.
/// The "Update automatically" setting turns the automatic check off; a manual check still works.
pub fn watch(proxy: EventLoopProxy<Msg>) {
    std::thread::spawn(move || {
        let mut offered = String::new();
        loop {
            if text(&load_cfg(), "autoupdate", "on") == "on" {
                if let Ok(Some(release)) = check() {
                    if release.version != offered {
                        offered = release.version.clone();
                        if proxy.send_event(Msg::Update(release)).is_err() {
                            return;
                        }
                    }
                }
            }
            std::thread::sleep(EVERY);
        }
    });
}

/// The "update now or later?" prompt.
pub fn offer(proxy: &Tx, release: Release) {
    let title = format!("Butterfly {} is ready", release.version);
    let after = proxy.clone();
    ask::confirm(proxy, &title, "Update now? Butterfly will close, install it and open again.", "Update now", "Later", move || {
        std::thread::spawn(move || {
            let _ = after.send_event(Msg::Notice("Downloading the update. Butterfly will restart when it's ready.".into()));
            match install(&release) {
                Ok(()) => {
                    let _ = after.proxy.send_event(Msg::Quit);
                }
                Err(e) => {
                    let _ = after.send_event(Msg::Notice(format!("The update did not work: {e}")));
                }
            }
        });
    });
}

/// Downloads the new version and fails unless it is the exact file GitHub lists.
fn download(release: &Release) -> Result<std::path::PathBuf, String> {
    let file = std::env::temp_dir().join(format!("Butterfly-{}-{ASSET}", release.version));
    let downloaded = quiet(CURL)
        .args(["-sfL", "--max-time", "600", "-A", "Butterfly", "-o"])
        .arg(&file)
        .arg(&release.url)
        .status()
        .map_err(|e| e.to_string())?;
    if !downloaded.success() {
        return Err("the download failed. Check your internet connection.".into());
    }
    #[cfg(windows)]
    let hash = quiet("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", "(Get-FileHash -LiteralPath $env:BF_SETUP -Algorithm SHA256).Hash"])
        .env("BF_SETUP", &file)
        .output();
    #[cfg(target_os = "macos")]
    let hash = quiet("shasum").args(["-a", "256"]).arg(&file).output();
    #[cfg(target_os = "linux")]
    let hash = quiet("sha256sum").arg(&file).output();
    let hash = hash.map_err(|e| e.to_string())?;
    // Windows prints only the hash; shasum adds the file name after it.
    let matches = String::from_utf8_lossy(&hash.stdout).split_whitespace().next().is_some_and(|h| h.eq_ignore_ascii_case(&release.sha256));
    if !matches {
        let _ = std::fs::remove_file(&file);
        return Err("the downloaded file was damaged or changed, so it was not used.".into());
    }
    Ok(file)
}

/// Leaves a helper that runs the installer once Butterfly has closed.
#[cfg(windows)]
fn install(release: &Release) -> Result<(), String> {
    let setup = download(release)?;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    // An installed copy updates silently and reopens. A copy run from a build folder gets the normal setup window.
    let installed = exe.with_file_name("unins000.exe").is_file();
    let script = if installed {
        "Wait-Process -Id $env:BF_PID -ErrorAction SilentlyContinue; Start-Process -Wait -FilePath $env:BF_SETUP -ArgumentList '/SILENT','/SUPPRESSMSGBOXES','/NORESTART'; Start-Process -FilePath $env:BF_EXE"
    } else {
        "Wait-Process -Id $env:BF_PID -ErrorAction SilentlyContinue; Start-Process -FilePath $env:BF_SETUP"
    };
    quiet("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .env("BF_PID", std::process::id().to_string())
        .env("BF_SETUP", &setup)
        .env("BF_EXE", &exe)
        .spawn()
        .map(drop)
        .map_err(|e| e.to_string())
}

/// Unpacks the new butterfly program and leaves a helper that swaps it in once Butterfly has closed.
#[cfg(target_os = "linux")]
fn install(release: &Release) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let tar = download(release)?;
    let unpacked = tar.with_extension("unpacked");
    let _ = std::fs::remove_dir_all(&unpacked);
    std::fs::create_dir_all(&unpacked).map_err(|e| e.to_string())?;
    let done = Command::new("tar").arg("-xzf").arg(&tar).arg("-C").arg(&unpacked).status().map_err(|e| e.to_string())?;
    let fresh = unpacked.join("butterfly");
    if !done.success() || !fresh.is_file() {
        return Err("the download has no butterfly program in it.".into());
    }
    // The old program stays until the new one is next to it, then replaces it in one step.
    let script = r#"while kill -0 "$BF_PID" 2>/dev/null; do sleep 0.5; done
cp "$BF_NEW" "$BF_EXE.new" && chmod +x "$BF_EXE.new" && mv -f "$BF_EXE.new" "$BF_EXE" || exit 1
nohup "$BF_EXE" >/dev/null 2>&1 &"#;
    Command::new("sh")
        .args(["-c", script])
        .env("BF_PID", std::process::id().to_string())
        .env("BF_EXE", &exe)
        .env("BF_NEW", &fresh)
        .spawn()
        .map(drop)
        .map_err(|e| e.to_string())
}

/// Unpacks the new Butterfly.app and leaves a helper that swaps it in once Butterfly has closed.
#[cfg(target_os = "macos")]
fn install(release: &Release) -> Result<(), String> {
    // The program is at Butterfly.app/Contents/MacOS/butterfly.
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let app = exe.ancestors().nth(3).filter(|p| p.extension().is_some_and(|x| x == "app")).ok_or("this copy isn't inside Butterfly.app. Open Butterfly.app to update.")?.to_path_buf();
    // A quarantined app opened from Downloads runs from a read-only copy, so it can't be replaced there.
    if app.to_string_lossy().contains("/AppTranslocation/") {
        return Err("Butterfly is running from a read-only copy in Downloads. Move Butterfly.app to Applications, open it from there and press Check for updates again.".into());
    }
    let zip = download(release)?;
    let unpacked = std::env::temp_dir().join(format!("Butterfly-update-{}", release.version));
    let _ = std::fs::remove_dir_all(&unpacked);
    std::fs::create_dir_all(&unpacked).map_err(|e| e.to_string())?;
    let done = Command::new("ditto").args(["-x", "-k"]).arg(&zip).arg(&unpacked).status().map_err(|e| e.to_string())?;
    let fresh = unpacked.join("Butterfly.app");
    if !done.success() || !fresh.join("Contents/MacOS/butterfly").is_file() {
        let _ = std::fs::remove_dir_all(&unpacked);
        return Err("the download has no Butterfly.app in it.".into());
    }
    // No quarantine, and signed by this Mac, so the new copy opens without a block.
    let _ = Command::new("xattr").args(["-dr", "com.apple.quarantine"]).arg(&fresh).status();
    let _ = Command::new("codesign").args(["--force", "--deep", "-s", "-"]).arg(&fresh).status();
    // Put the new app next to the old one now. If that fails, say so before closing Butterfly.
    let stage = app.with_file_name(".Butterfly-update.app");
    let old = app.with_file_name(".Butterfly-old.app");
    let _ = std::fs::remove_dir_all(&stage);
    let _ = std::fs::remove_dir_all(&old);
    let copied = Command::new("ditto").arg(&fresh).arg(&stage).status().map_err(|e| e.to_string())?;
    let _ = std::fs::remove_dir_all(&unpacked);
    let _ = std::fs::remove_file(&zip);
    if !copied.success() || !stage.join("Contents/MacOS/butterfly").is_file() {
        let _ = std::fs::remove_dir_all(&stage);
        return Err(format!("Butterfly cannot write a new copy into {}. Move Butterfly.app to Applications and try again.", app.parent().unwrap_or(std::path::Path::new("/")).display()));
    }
    // Wait for Butterfly to close, swap the apps, and open Butterfly again. The old app is put back if the swap fails.
    let script = r#"while kill -0 "$BF_PID" 2>/dev/null; do sleep 0.5; done
sleep 1
if mv "$BF_APP" "$BF_OLD"; then
  if mv "$BF_STAGE" "$BF_APP"; then
    rm -rf "$BF_OLD"
  else
    mv "$BF_OLD" "$BF_APP"
  fi
fi
open -n "$BF_APP""#;
    Command::new("sh")
        .args(["-c", script])
        .env("BF_PID", std::process::id().to_string())
        .env("BF_APP", &app)
        .env("BF_OLD", &old)
        .env("BF_STAGE", &stage)
        .spawn()
        .map(drop)
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        assert_eq!(number("v1.2.0"), Some(vec![1, 2, 0]));
        assert_eq!(number("Version 1.0.1"), Some(vec![1, 0, 1]));
        assert_eq!(number("build"), None);
        assert!(number("1.10.0") > number("1.9.0"));
    }
}
