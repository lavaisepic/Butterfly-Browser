## Butterfly 1.0.5

The update fix and fingerprinting protection release.

### Downloads

- **Windows:** [ButterflySetup.exe](https://github.com/lavaisepic/Butterfly-Browser/releases/download/v1.0.5/ButterflySetup.exe) — run it to install. No admin rights needed.
- **macOS (Intel and Apple silicon):** [Butterfly-Mac.zip](https://github.com/lavaisepic/Butterfly-Browser/releases/download/v1.0.5/Butterfly-Mac.zip) — one universal app.
- **Linux:** [Butterfly-Linux.tar.gz](https://github.com/lavaisepic/Butterfly-Browser/releases/download/v1.0.5/Butterfly-Linux.tar.gz) — unpack it and run `butterfly`.

### What's new

**Updates fixed (Windows, macOS and Linux)**
- **Check for updates** in Settings → About Butterfly now answers. Before, the answer was dropped, so it stayed on "Checking for updates…" forever.
- The button stays clickable, so you can check again at any time.
- If GitHub does not answer in 15 seconds, Butterfly shows a message and lets you retry.

**Fingerprinting protection (new, all platforms)**
- New **Fingerprinting protection** switch in Settings → Privacy and security, on by default.
- Makes it harder for sites to tell who you are from your device details.
- Fake values for CPU cores, memory, language, screen depth and WebGL details.
- Canvas reads, downloads and images get tiny noise, the same for one tab so sites keep working.
- Battery status is hidden.

**Custom search engine**
- Picking **Custom** in Search engine, on the Recommended page or the Search engine page, now opens a popup that asks for the search address.
- The address must start with `https://` and have `%s` where the words go.

**macOS updates fixed**
- The macOS updater now puts the new Butterfly.app beside the old one before closing, swaps them, and opens Butterfly again.
- It clears the download quarantine and signs the new app, so macOS does not block it.
- If Butterfly runs from a read-only copy in Downloads, it now says to move Butterfly.app to Applications instead of doing nothing.

**Sign-in popup uses Butterfly design (Windows)**
- Microsoft Edge's own FedCM account picker is turned off, so Google sign-in opens Butterfly's own **Butterfly sign in** window instead of the Edge-style picker.
- Google's sign-in page is recolored to Butterfly's look: Butterfly background, cards, corners, font, accent colour and scrollbar.
- Follows your Butterfly theme (light, dark or same as system) and accent colour.

**Labels fixed on macOS and Linux**
- The theme choice in the welcome page and the language choice in Settings now say **Same as system** instead of "Same as Windows".

### Updating

If you have 1.0.4, Butterfly checks GitHub when it opens and will offer this update. You can also press Check for updates in Settings → About Butterfly, or install the file above.

**Full list of changes:** https://github.com/lavaisepic/Butterfly-Browser/commits/main
