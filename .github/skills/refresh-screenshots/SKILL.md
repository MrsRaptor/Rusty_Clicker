---
name: refresh-screenshots
description: Regenerate the README screenshots (docs/images/*.png) from the current Rusty Clicker build. Use when the UI changed, a release is being prepared, or the user asks to redo/refresh/update the screenshots or images.
---

# Refresh screenshots

Rebuilds the release exe and re-captures every image in `docs\images` with the **same file names and sizes**.
The root `README.md` references these images (`docs/images/main.png`, `settings.png`, `light.png`, `overlay.png`,
`overlay_editor.png`), so keep names unchanged. `help.png` is not referenced by the README but is regenerated too.

## Run

From the repo root (Windows only):

```powershell
powershell -ExecutionPolicy Bypass -File .github\skills\refresh-screenshots\capture.ps1
# options: -SkipBuild (reuse target\release exe), -OutDir <folder>
# subset:  powershell -ExecutionPolicy Bypass -Command "& .\.github\skills\refresh-screenshots\capture.ps1 -Only main,settings"
```

## Preconditions

- Windows at **100% display scaling** (the reference images are 477x707 etc.; the script warns otherwise).
- No Rusty Clicker instance running (the script refuses to start; it only ever stops the PID it launched).
- Don't use the mouse/keyboard while it runs (~1 min). The Settings/Help shots do one real left click on the app's own tab,
  sent only after `WindowFromPoint` confirms the pixel belongs to the app window; the overlay editor shot moves the cursor over the overlay
  (hover-activated). The cursor is restored afterwards. Nothing is ever clicked in other apps.
- Keep the primary screen's top-right free: the overlay appears there and the capture is a screen copy (CopyFromScreen),
  so anything covering the window or overlay ends up in the image.

## What it does

1. `cargo build --release` (cargo from `%USERPROFILE%\.cargo\bin`).
2. Backs up `target\release\config.json` (and `%APPDATA%\RustyClicker\config.json`); **always restores/removes them in a `finally`**.
3. Per shot: writes a temporary config, launches the exe, parks the window at (100,100) topmost, optionally clicks a tab, crops the window
   (DWM frame bounds) or overlay window to PNG, then closes the app.
4. Prints per-shot status and whether each image is new/updated plus its size.

Base config for all shots: custom purple theme (`168,85,247` / `99,102,241`), 700 CPS, macro key `1`, left button, 5 s fail-safe.

| File | Size | Shows |
|---|---|---|
| `main.png` | 477x707 | Dark theme, Main tab, overlay off |
| `settings.png` | 477x707 | Dark, Settings tab (overlay checkbox ticked) |
| `help.png` | 477x707 | Dark, Help tab |
| `light.png` | 477x707 | Light base, Main tab |
| `overlay.png` | 230x68 | Collapsed always-on-top overlay ("hover to edit") |
| `overlay_editor.png` | 260x285 | Overlay expanded by hover: CPS slider, presets, -10/-1/+1/+10 |
| `roblox_fflags.png` | main window | Roblox FFlags tab, using a fake Roblox folder in %TEMP% (the real install is never touched; deleted afterwards) |

## Verify

- Output sizes match the table; `git status docs\images` / `git diff --stat` shows the changed PNGs.
- Open each image: correct tab, theme, not black/blank, nothing else on screen.
- Confirm `target\release\config.json` is the user's original (or absent if there was none) and no `rusty_clicker` process remains.
- If the UI layout changed (tab positions), update `$tabPoint` in `capture.ps1` (window-relative pixel centres of the tab labels).
- Do not commit unless the user asks.
