## Butterfly 1.0.7

Right-click menu fixed on every website, Inspect element added on all platforms, and the macOS full-screen toolbar fix.

### Downloads

- **Windows:** [ButterflySetup.exe](https://github.com/lavaisepic/Butterfly-Browser/releases/download/v1.0.7/ButterflySetup.exe) — run it to install. No admin rights needed.
- **macOS (Intel and Apple silicon):** [Butterfly-Mac.zip](https://github.com/lavaisepic/Butterfly-Browser/releases/download/v1.0.7/Butterfly-Mac.zip) — one universal app.
- **Linux:** [Butterfly-Linux.tar.gz](https://github.com/lavaisepic/Butterfly-Browser/releases/download/v1.0.7/Butterfly-Linux.tar.gz) — unpack it and run `butterfly`.

### What's new

**Right-click menu now works on every website (macOS and Linux)**
- Butterfly's right-click menu now opens on all web pages, not just on Butterfly's own pages like Settings. Before, websites still showed the system menu.
- It also works inside embedded frames and pages built from web components.
- Right-clicking a typing field still shows the system menu, so Cut, Copy and Paste work.

**Inspect element on all platforms**
- The right-click menu now has **Inspect element** on every website and on every platform: Windows, macOS and Linux.
- On Windows, the engine's own Inspect item now uses the same name. If it is missing, Butterfly adds its own.
- **Inspect element** opens the page's developer tools.

**macOS full-screen toolbar fixed**
- In full screen, the toolbar and page now move down when the menu bar and title bar slide over the top. The old fix measured the wrong view and did not move the toolbar.
- Butterfly now measures the real full-screen title bar window, so the address row and tabs stay visible below the menu bar.

**Still included from 1.0.6**
- Side tabs on macOS use the full sidebar width for tab labels.
- Butterfly's right-click menu follows your theme, accent colour and corners.
- Fixed **Check for updates**, fingerprinting protection, custom search address and macOS update install.

### Updating

If you have 1.0.6 or older, Butterfly checks GitHub when it opens and will offer this update. You can also press Check for updates in Settings → About Butterfly, or install the file above.

**Full list of changes:** https://github.com/lavaisepic/Butterfly-Browser/commits/main
