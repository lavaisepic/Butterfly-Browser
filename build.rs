// The GNU toolchain loads WebView2Loader.dll at run time, so put it next to the exe.
// (MSVC links the loader into the exe and needs nothing.)
use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let var = |k: &str| std::env::var(k).unwrap_or_default();
    if var("CARGO_CFG_TARGET_OS") != "windows" || var("CARGO_CFG_TARGET_ENV") != "gnu" {
        return;
    }
    let arch = match var("CARGO_CFG_TARGET_ARCH").as_str() {
        "x86" => "x86",
        "aarch64" => "arm64",
        _ => "x64",
    };
    // OUT_DIR is target/<profile>/build/<package>/out
    let out = PathBuf::from(var("OUT_DIR"));
    let Some(profile) = out.ancestors().nth(3) else { return };
    let found = std::fs::read_dir(profile.join("build"))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("webview2-com-sys-"))
        .map(|e| e.path().join("out").join(arch).join("WebView2Loader.dll"))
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
