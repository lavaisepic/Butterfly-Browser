## Butterfly 1.0.4

The updates and Linux extensions release.

### Downloads

- **Windows:** [ButterflySetup.exe](https://github.com/lavaisepic/Butterfly-Browser/releases/download/v1.0.4/ButterflySetup.exe) — run it to install. No admin rights needed.
- **macOS (Intel and Apple silicon):** [Butterfly-Mac.zip](https://github.com/lavaisepic/Butterfly-Browser/releases/download/v1.0.4/Butterfly-Mac.zip) — one universal app.
- **Linux:** [Butterfly-Linux.tar.gz](https://github.com/lavaisepic/Butterfly-Browser/releases/download/v1.0.4/Butterfly-Linux.tar.gz) — unpack it and run `butterfly`.

### What's new

**Updates in About Butterfly (all platforms)**
- New **Updates** section in Settings → About Butterfly
- Shows "Butterfly 1.0.4 is up to date" or "Butterfly X is available"
- **Check for updates** button checks GitHub right away
- **Update automatically** switch: checks GitHub when Butterfly starts and every few hours
- **What is installed** list shows the app version and the browser engine
- Works on Windows, macOS and Linux

**Linux extensions (new)**
- Add unpacked extensions from a folder in Settings → Extensions, the same way as on Windows
- Extensions are listed with name, icon, sites they can read, and an on/off switch
- Their content scripts (JavaScript and CSS) run on matching pages
- Includes a small `chrome.*` stand-in for common calls: `chrome.runtime`, `chrome.storage`
- Installing from the Chrome Web Store still needs Windows
- Extensions load when a page opens, so reload a page after adding or toggling one

**Testing**
- The Linux app now starts under a virtual screen in the build checks
- The Mac app is checked for both Intel and Apple silicon code
- New `--version` flag prints the version without opening a window

### Updating

Butterfly checks for a new version when it opens and every 4 hours after that. Open Butterfly to get this update, or install the file above.

**Full list of changes:** https://github.com/lavaisepic/Butterfly-Browser/commits/main
