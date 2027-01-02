## Butterfly 1.0.3

The "every desktop" update: Linux is here, and the Mac app now runs on Intel Macs too.

### Downloads

- **Windows:** [ButterflySetup.exe](https://github.com/lavaisepic/Butterfly-Browser/releases/download/v1.0.3/ButterflySetup.exe) — run it to install. No admin rights needed.
- **macOS (Intel and Apple silicon):** [Butterfly-Mac.zip](https://github.com/lavaisepic/Butterfly-Browser/releases/download/v1.0.3/Butterfly-Mac.zip) — one universal app. Unzip it and move Butterfly.app to Applications.
- **Linux:** [Butterfly-Linux.tar.gz](https://github.com/lavaisepic/Butterfly-Browser/releases/download/v1.0.3/Butterfly-Linux.tar.gz) — unpack it and run `butterfly`. See the README for the two runtime packages to install first.

### What's new

**Linux**
- New Linux build using WebKitGTK, the engine behind GNOME Web
- Tabs, address bar with search suggestions, bookmarks, history, downloads, zoom, find on page, print, private window, settings and dark mode
- Ad and tracker hiding, and Butterfly's own update check
- Keeps its data in `~/.local/share/butterfly`
- "Start when you sign in" and "Make default" now work on Linux
- Uses the system title bar and window buttons

**macOS**
- One universal app: runs natively on Intel Macs and on Apple silicon
- Built automatically for both chips in one release file
- Same updater as before

**Windows**
- Version 1.0.3, same installer
- Settings labels are now the same on every system

### Not in the Linux build yet

Saved passwords, Chrome extensions, and "Install page as app" still need Windows. They are hidden on Linux.

### Updating

Butterfly checks for a new version when it opens and every 4 hours after that. Open Butterfly to get this update, or install the file above.

**Full list of changes:** https://github.com/lavaisepic/Butterfly-Browser/commits/main
