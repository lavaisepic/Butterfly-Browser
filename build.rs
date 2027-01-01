// The GNU toolchain loads WebView2Loader.dll at run time, so put it next to the exe.
// (MSVC links the loader into the exe and needs nothing.)
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/butterfly.ico");
    let var = |k: &str| std::env::var(k).unwrap_or_default();
    if var("CARGO_CFG_TARGET_OS") != "windows" {
        return;
    }
    let out = PathBuf::from(var("OUT_DIR"));
    let gnu = var("CARGO_CFG_TARGET_ENV") == "gnu";
    // The picture Windows shows for butterfly.exe.
    let icon = if gnu {
        gnu_icon(&out)
    } else {
        winresource::WindowsResource::new().set_icon("assets/butterfly.ico").compile()
    };
    if let Err(e) = icon {
        panic!("could not add the icon: {e}");
    }
    if !gnu {
        return;
    }
    let arch = match var("CARGO_CFG_TARGET_ARCH").as_str() {
        "x86" => "x86",
        "aarch64" => "arm64",
        _ => "x64",
    };
    // OUT_DIR is target/<profile>/build/<package>-<hash>/out, or with newer Cargo
    // target/<profile>/build/<package>/<hash>/out
    let Some(build) = out.ancestors().find(|p| p.file_name().is_some_and(|n| n == "build")) else { return };
    let Some(profile) = build.parent() else { return };
    let found = folders(build)
        .filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("webview2-com-sys")))
        .flat_map(|p| std::iter::once(p.clone()).chain(folders(&p)))
        .map(|p| p.join("out").join(arch).join("WebView2Loader.dll"))
        .find(|p| p.is_file());
    match found {
        Some(dll) => {
            if let Err(e) = std::fs::copy(dll, profile.join("WebView2Loader.dll")) {
                println!("cargo:warning=could not copy WebView2Loader.dll: {e}");
            }
        }
        None => println!("cargo:warning=WebView2Loader.dll was not found"),
    }
}

fn folders(dir: &Path) -> impl Iterator<Item = PathBuf> {
    std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir())
}

/// windres breaks on folder names with spaces, so it runs inside OUT_DIR
/// and is only given plain file names.
fn gnu_icon(out: &Path) -> std::io::Result<()> {
    std::fs::copy("assets/butterfly.ico", out.join("butterfly.ico"))?;
    // 1 is the id the program loads the window icon by.
    std::fs::write(out.join("icon.rc"), "1 ICON \"butterfly.ico\"\n")?;
    let status = Command::new("windres").args(["icon.rc", "-O", "coff", "-o", "icon.o"]).current_dir(out).status()?;
    if !status.success() {
        return Err(std::io::Error::other("windres failed"));
    }
    println!("cargo:rustc-link-arg-bins={}", out.join("icon.o").display());
    Ok(())
}
