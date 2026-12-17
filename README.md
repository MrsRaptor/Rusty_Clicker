# Rusty Clicker

A small, fast and simple auto clicker for Windows, written in Rust.

![Main window](docs/images/main.png)

## What it does

Rusty Clicker clicks your mouse for you at a speed you choose (CPS = clicks per second). Press a
keyboard key (the *macro*, default `1`) to start clicking, press it again to stop. It is light on
the PC: it sleeps between clicks instead of busy-waiting, so it does not freeze your computer.

## Quick start

1. Get the app (see [Download / Releases](#download--releases)) and start `rusty_clicker.exe`.
2. Put the mouse pointer where you want to click (clicks go wherever the pointer is).
3. Press the macro key (default `1`). The badge shows **CLICKING** and **CPS DONE** shows the real rate.
4. Press the macro key again to stop – or wait for the fail-safe (10 s by default).

## How to use it

### Main tab

- **Click statistics** – CPS actually achieved, the target CPS, total clicks and the macro key.
- **Speed settings** – set the CPS with the slider, the preset buttons
  (0, 50, 100, 250, 500, 750, 1000) or by typing an exact value (1–1000).
  The **0** button picks the minimum, 1 CPS.
- **Click Priority** – boosts the program's own clicking (see below).
- **START / STOP** – you can also start and stop with the buttons, but the macro key is easier
  because the pointer stays where you want to click.

### Settings tab

![Settings](docs/images/settings.png)

- **Macro** – click *Reconfigure*, then press the new key (0-9, A-Z, F1-F12, Space).
- **Mouse button** – left, right or middle.
- **Fail-safe** – clicking stops automatically after N seconds (default 10, 0 = off, max 3600).
- **Theme** – drop-down with Dark, Light, Ocean, Sunset, Forest, Purple and **Custom**. Editing either
  of the two colours switches to Custom.
- **Overlay** – show/hide the in-game overlay and reset its position.

![Light theme](docs/images/light.png)

### Click Priority

Boosts the program's own clicking. **Only while clicking**, it asks Windows for a 1 ms timer, raises the
clicker's own priority slightly (above normal) and refreshes its UI less often. Everything is undone when you stop.
It makes the clicker's clicks steadier; it does **not** raise a game's FPS or change the game.

### Fail-safe

Clicking stops by itself after the configured time (10 s by default) and the badge says
**FAIL-SAFE**. Press the macro key to start a new run.

### Overlay (optional)

![Overlay](docs/images/overlay.png)

Turn it on in *Settings → Overlay*. A small always-on-top box shows whether it is running, the macro
key and the CPS. It is click-through and never takes keyboard focus, so it will not disturb your game.

- **Hover to edit** – while stopped, hover the overlay and it expands into a small editor
  (slider, presets, ±1 / ±10, drag value) so you can change the CPS without leaving the game.
- **Move it** – while expanded, drag the *top bar* (the STOPPED / Macro row) anywhere, also to another monitor. The
  position is saved. *Settings → Reset overlay position* puts it back at the top right.

![Overlay editor](docs/images/overlay_editor.png)

### Help tab

Shows the app name, authors, the repository link and this guide.

### Roblox FFlags tab

![Roblox FFlags](docs/images/roblox_fflags.png)

Helps low-end PCs by writing a few graphics settings ("Fast Flags") into Roblox's
`ClientSettings\ClientAppSettings.json`. It only edits that JSON file; it never injects into, hooks or
closes Roblox.

- **Enable Roblox FFlags** master toggle. Turning it off restores your original file.
- **Roblox folder**: the newest `%LOCALAPPDATA%\Roblox\Versions\version-...` folder that contains
  `RobloxPlayerBeta.exe` is detected automatically and shown with its version and a found/not-found
  status. *Browse...* lets you correct it (pick the `Versions` folder or a `version-...` folder; picking
  `Versions` keeps following Roblox updates). Bloxstrap/Fishstrap-style locations are not scanned.
- **Presets**: Low-end PC, Balanced, Quality, Custom, plus a searchable editor with descriptions, safe
  ranges and per-flag reset. Only allowlisted flags can be set.
- **Auto re-apply**: while enabled, the app checks on start and every ~45 s (cheap, no busy loop). When Roblox
  updates (new version folder) or the file no longer matches, your saved flags are applied again.
- **Backup/restore**: the first time a version folder is touched the original file is copied to
  `ClientAppSettings.json.rusty-backup` beside it (never overwritten). Your other flags are kept (merged);
  managed flags are recorded in `ClientAppSettings.json.rusty-state`. *Restore original* / turning the
  toggle off puts the original back (or removes the file if none existed) in every managed folder. Edits
  you make to the file by hand after applying are replaced by the backup on restore.
- **Restart notice**: Roblox reads flags only at startup, so a banner says *Restart Roblox for changes to
  take effect* (worded by whether Roblox is currently running, via a read-only process list check).
- **Allowlist**: since Sept 2025 Roblox ignores flags that are not on its
  [official allowlist](https://devforum.roblox.com/t/allowlist-for-local-client-configuration-via-fast-flags/3966569).
  The app fetches the list from Roblox's client settings service
  (`clientsettingscdn.roblox.com`, setting `DFStringAllowedPublicFlags`, HTTPS only, size/format checked,
  never executed) about once a day while enabled, or on *Check allowlist for updates*, and caches it in
  `config.json`. If offline it uses the bundled list (verified 2026-12-17, 18 flags). *Import allowlist...*
  loads a JSON file manually. The list is signed by Roblox but the signature cannot be verified here (no
  public key is published), so it is treated as a convenience; the DevForum post is the reference.

Preset notes: Low-end also sets grass movement reduction 0 and texture quality 1; Balanced adds grass movement reduction 50 and CSG detail distances 2000/1000/1500/2500; Quality sets texture quality 3 and all CSG distances to 10000.

Honest limits: no FPS gain is guaranteed (presets are conservative starting points, not measured results);
some value ranges are not documented by Roblox; Roblox updates or the allowlist may change at any time;
changes only take effect after Roblox is restarted.

## Where is my configuration?

Saved automatically on every change to `config.json` **in the same folder as `rusty_clicker.exe`**, so
deleting that folder removes everything (apart from the Roblox FFlags backup/state files written next to
Roblox's `ClientAppSettings.json` while that feature is on; turn it off to restore and remove them). If the exe sits in a read-only folder
(e.g. Program Files), settings fall back to `%APPDATA%\RustyClicker` and Settings shows a note.
Delete `config.json` to reset everything.

## Honest limits

- The overlay shows over windowed and borderless-fullscreen games, but **not over true
  exclusive-fullscreen** apps. Rusty Clicker does not inject into or hook any game.
- Keep the main window open (not minimized) so the overlay keeps updating.
- Games or services may forbid auto clickers and anti-cheat may act on them. Use it only where it is
  allowed and at your own risk.
- High CPS values (above a few hundred) are usually not registered by games in full; the app sends
  what you ask, the game decides what it counts.
- Windows does not deliver synthetic input to elevated (administrator) windows unless Rusty Clicker
  runs as administrator too.

## Download / Releases

New versions are published on the repository's **Releases** page:

[https://github.com/MrsRaptor/Rusty_Clicker/releases](https://github.com/MrsRaptor/Rusty_Clicker/releases)

1. Open the Releases page.
2. Pick the newest release and download `rusty_clicker.exe` (or the zip) from **Assets**.
3. Put it in any folder and run it. No installer is needed. To update, download the newer file and
   replace the old one – your settings stay in `config.json` beside it (copy that file next to the new exe to keep them).
4. Windows SmartScreen may warn about an unsigned app; only run files downloaded from the official
   Releases page.

   ---

   ## Report issues / Contact

   Found a bug or have a suggestion? Report it here: <https://github.com/MrsRaptor/Rusty_Clicker/issues>
   or contact me on Discord: <https://discord.com/users/mrs.raptor>

   [![Report an issue](https://img.shields.io/badge/Report%20an%20issue-GitHub-181717?style=for-the-badge&logo=github)](https://github.com/MrsRaptor/Rusty_Clicker/issues)
   [![Contact on Discord](https://img.shields.io/badge/Contact%20on-Discord-5865F2?style=for-the-badge&logo=discord&logoColor=white)](https://discord.com/users/mrs.raptor)

   ---

## For developers

Design notes, research summary and implementation details are in [src/README.md](src/README.md).
