<div align="center">

<img width="1280" height="420" alt="Butterfly Banner" src="https://github.com/user-attachments/assets/03dc20b8-308b-475b-8f2d-3e7ff60764a4" />

---

<img width="1100" height="750" alt="Butterfly" src="https://github.com/user-attachments/assets/6eb4d661-ca9d-4087-ab17-c1ef751ccf74" />

### A fast, private, lightweight browser for Windows, macOS and Linux.

Built in Rust. Small download. Low memory. No bloat. No tracking.

[![Version](https://img.shields.io/github/v/release/lavaisepic/Butterfly-Browser?style=for-the-badge&label=version&color=3a76e0)](https://github.com/lavaisepic/Butterfly-Browser/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/lavaisepic/Butterfly-Browser/total?style=for-the-badge&color=9b5de5)](https://github.com/lavaisepic/Butterfly-Browser/releases)
[![Platform](https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux-22a565?style=for-the-badge)](#-download)
[![Made with Rust](https://img.shields.io/badge/made%20with-Rust-e8710a?style=for-the-badge&logo=rust&logoColor=white)](https://www.rust-lang.org/)

<br>

[**⬇ Download for Windows**](https://github.com/lavaisepic/Butterfly-Browser/releases/latest/download/ButterflySetup.exe) &nbsp;•&nbsp;
[**⬇ Download for macOS**](https://github.com/lavaisepic/Butterfly-Browser/releases/latest/download/Butterfly-Mac.zip) &nbsp;•&nbsp;
[**⬇ Download for Linux**](https://github.com/lavaisepic/Butterfly-Browser/releases/latest/download/Butterfly-Linux.tar.gz) &nbsp;•&nbsp;
[**📦 All releases**](https://github.com/lavaisepic/Butterfly-Browser/releases)

</div>

---

## ✨ Why Butterfly?

Butterfly is a real, everyday browser that stays out of your way. It does not collect your data, does not show ads, and does not need a gigabyte of disk space. It uses the web engine that is already on your computer, so it starts fast and stays light.

| | |
|---|---|
| 🪶 **Lightweight** | The Windows installer is about 3 MB. No bundled toolbars, no background services, no telemetry. |
| 💻 **Every desktop** | One code base for Windows and Linux (WebView2 / WebKitGTK), plus a universal Mac app for Intel and Apple silicon. |
| 🛡️ **Private by default** | Block ads and trackers, tracking prevention, a private window, and easy delete-data tools. |
| ⚡ **Fast** | Native Rust core. Hardware acceleration, memory saver and smart tab sleeping. |
| 🧩 **Your extensions** | Add extensions straight from the Chrome Web Store, or load them from a folder. |
| 🔄 **Updates itself** | Butterfly checks for a new version and offers a one-click update. |
| 🎨 **Make it yours** | Light or dark theme, your accent colour, vertical tabs, tab groups, bookmarks bar, zoom. |

---

## 📥 Download

Get the latest version from the [**Releases page**](https://github.com/lavaisepic/Butterfly-Browser/releases/latest).

### Windows
[**Download ButterflySetup.exe**](https://github.com/lavaisepic/Butterfly-Browser/releases/latest/download/ButterflySetup.exe)

1. Run `ButterflySetup.exe`.
2. Follow the short setup. No admin rights are needed.
3. Open Butterfly and enjoy.

> Needs Windows 10 or 11 with Microsoft Edge WebView2. WebView2 is already installed on Windows 11 and on most Windows 10 PCs. If it is missing, Windows will offer to install it.

### macOS
[**Download Butterfly-Mac.zip**](https://github.com/lavaisepic/Butterfly-Browser/releases/latest/download/Butterfly-Mac.zip)

1. Unzip `Butterfly-Mac.zip` and move `Butterfly.app` to Applications.
2. Open Butterfly. If macOS warns about an app from the internet, right-click `Butterfly.app` and choose **Open**.

> The macOS build is one universal app. It runs on **Intel Macs** and on **Apple silicon** Macs. It updates itself from the same release zip.

### Linux
[**Download Butterfly-Linux.tar.gz**](https://github.com/lavaisepic/Butterfly-Browser/releases/latest/download/Butterfly-Linux.tar.gz)

1. Install the WebKitGTK runtime:
   - Ubuntu / Debian: `sudo apt install libwebkit2gtk-4.1-0 libgtk-3-0`
   - Fedora: `sudo dnf install webkit2gtk4.1 gtk3`
   - Arch: `sudo pacman -S webkit2gtk-4.1 gtk3`
2. Unpack and install:
   ```sh
   tar -xzf Butterfly-Linux.tar.gz
   mkdir -p ~/.local/bin
   mv butterfly ~/.local/bin/
   ```
3. Run `butterfly`.

> The Linux build uses WebKitGTK, the engine behind GNOME Web. It works on X11 and Wayland. The tarball is built on Ubuntu 22.04 and needs glibc 2.35 or newer.

---

## 🚀 Features

### Browsing
- Tabs, tab groups (Orange, Blue, Green, Purple) and a **vertical tabs** mode
- Private window with no saved history
- Address bar with search suggestions and history suggestions
- Bookmarks and quick bookmarks bar
- Find on page with match counter
- Page zoom, full screen, print, **Save page as PDF**
- **Install a page as an app** — open a web app in its own window
- Downloads page with progress, speed and time left
- History page with search
- Translate a page into your language
- Developer tools on any page
- Themed error page when a site does not load

### Privacy and security
- **Ad and tracker blocking** — hides ad boxes, blocks ad servers and skips many video ads
- **Tracking prevention** with Off, Basic, Balanced and Strict levels
- **Fingerprinting protection** — fake device details and small canvas noise make it harder for sites to tell who you are
- Passwords and autofill with a built-in password manager (Windows)
- Per-site camera, microphone, location and notification permissions
- Site information panel — connection status, sound, cookies and site data
- Pop-up setting — open pop-ups in a tab or block them
- Delete browsing data for the last hour, day, week or all time
- Delete history on exit (optional)
- JavaScript switch, per-site mute, mute all sites

### Performance
- Memory saver that sleeps background tabs
- Choose how many tabs stay in memory
- Hardware (GPU) acceleration switch
- Smooth scrolling, loading spinner
- Memory use page — see what each tab and extension uses

### Personalisation
- Light and dark themes, or match the system
- Custom accent colour
- Optional home button, bookmarks bar, clock and shortcuts on the new tab page
- Reduce animations
- Multiple search engines — DuckDuckGo, Google, Bing, Brave, Startpage, Ecosia, Yahoo or a custom one
- Autostart with Windows, and a button to make Butterfly your default browser
- Spell check and page language

### Extensions
- Add extensions from the **Chrome Web Store** (Windows)
- Add an unpacked extension from a folder on **Windows and Linux**
- Import extensions from Edge or Chrome
- Pin favourites to the toolbar
- The add-extension prompt shows what each extension can read and change
- On Linux, extensions run their content scripts (JavaScript and CSS) on matching pages

---

## ⌨️ Keyboard shortcuts

| Action | Windows | macOS |
|---|---|---|
| New window | `Ctrl+N` | `Cmd+N` |
| New tab | `Ctrl+T` | `Cmd+T` |
| Close tab | `Ctrl+W` | `Cmd+W` |
| Focus address bar | `Ctrl+L` | `Cmd+L` |
| Reload page | `Ctrl+R` | `Cmd+R` or `F5` |
| Next tab | `Ctrl+Tab` | `Ctrl+Tab` |
| Find on page | `Ctrl+F` | `Cmd+F` |
| Print | `Ctrl+P` | `Cmd+P` |
| History | `Ctrl+H` | `Cmd+H` |
| Downloads | `Ctrl+J` | `Cmd+J` |
| Bookmark this page | `Ctrl+D` | `Cmd+D` |
| Delete browsing data | `Ctrl+Shift+Delete` | `Cmd+Shift+Delete` |
| Full screen | `F11` | `F11` |
| Next / previous tab | `Ctrl+PageDown` / `Ctrl+PageUp` | `Ctrl+PageDown` / `Ctrl+PageUp` |
| Reopen closed tab | `Ctrl+Shift+T` | `Cmd+Shift+T` |

---

## 🛠 Build from source

You need [Rust](https://rustup.rs/) and, on Windows, the Microsoft C++ build tools.

### Windows
```bat
git clone https://github.com/lavaisepic/Butterfly-Browser.git
cd Butterfly-Browser
build.bat
```
`build.bat` builds the app and copies `WebView2Loader.dll` next to it. To make the installer, install [Inno Setup](https://jrsoftware.org/isdl.php) and compile `installer.iss`.

### macOS
```sh
git clone https://github.com/lavaisepic/Butterfly-Browser.git
cd Butterfly-Browser
chmod +x build-mac.sh
./build-mac.sh
```
This builds both Apple silicon and Intel versions, joins them into one universal app, and makes `target/Butterfly.app` and `Butterfly-Mac.zip`.

### Linux
Install the build packages first (Ubuntu / Debian):
```sh
sudo apt install build-essential pkg-config libwebkit2gtk-4.1-dev libgtk-3-dev libsoup-3.0-dev libssl-dev
```
Then build:
```sh
git clone https://github.com/lavaisepic/Butterfly-Browser.git
cd Butterfly-Browser
chmod +x build-linux.sh
./build-linux.sh
```
This makes `target/release/butterfly` and `dist/Butterfly-Linux.tar.gz`.

### All platforms at once
Every push to `main` builds Windows, Linux, Intel Mac and Apple silicon Mac in GitHub Actions. Pushing a tag like `v1.0.3` also uploads the files to that GitHub release.

---

## 📁 Project layout

```
src/
  main.rs        app window, tabs, toolbar logic, settings
  update.rs      update check and self-update
  adblock.js     ad and tracker hiding
  adhosts.txt    blocked ad host names
  toolbar.html   tabs, address bar, menu, extensions panel
  settings.html  settings page
  welcome.html   new tab / welcome page
  passwords.rs   password manager
  signin.rs      sign-in pop-up
  ask.rs         prompts (open app, permissions, messages)
  context.rs     right-click menu
  drag.rs        tab drag, window drag
  store.rs       Chrome Web Store extension download
  win.rs         Windows helpers
  mac.rs         macOS helpers
build-linux.sh   Linux build script
assets/          app icon (png, ico, icns)
installer.iss    Windows installer script
build.bat        Windows build script
build-mac.sh     macOS build script
```

---

## 🔒 Privacy

Butterfly has no analytics, no telemetry and no accounts. Your history, bookmarks, passwords and settings stay on your computer. The only network requests Butterfly makes by itself are:

- the update check, which reads the latest release from GitHub, and
- the pages you choose to open.

Search suggestions are optional and can be turned off in Settings. They are always off in private windows.

---

## ❓ Questions

**Is Butterfly free?** Yes. Download it, use it, share it.

**Does it work on Linux?** Yes. Download the Linux tarball. You can add unpacked extensions from a folder in Settings → Extensions. A few Windows-only extras (the password manager, Chrome Web Store installs and page-as-app install) are not in the Linux build yet.

**Does it run on Intel Macs?** Yes. The Mac download contains both Intel and Apple silicon code in one app.

**Something is broken.** Open an [issue](https://github.com/lavaisepic/Butterfly-Browser/issues) with what you did, what you expected and what happened.

**How do updates work?** Butterfly checks for a new release on GitHub when it starts and every few hours after that. When a new version is ready, it shows a prompt, checks the download, and installs it for you. In **Settings → About Butterfly → Updates** you can press **Check for updates** or turn automatic checks off.

---

<div align="center">

**Made with ❤️ and Rust**

[Report a bug](https://github.com/lavaisepic/Butterfly-Browser/issues) &nbsp;•&nbsp;
[Releases](https://github.com/lavaisepic/Butterfly-Browser/releases) &nbsp;•&nbsp;
[Star the repo ⭐](#butterfly-browser)

</div>
