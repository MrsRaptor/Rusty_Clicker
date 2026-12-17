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

## Where is my configuration?

Saved automatically on every change to `config.json` **in the same folder as `rusty_clicker.exe`**, so
deleting that folder removes everything (the app writes nothing else). If the exe sits in a read-only folder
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
