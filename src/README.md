# Rusty Clicker

A small, fast Windows auto clicker written in Rust. Written by **MrsRaptor with help of Copilot**.

Repository: <https://github.com/MrsRaptor/Rusty_Clicker>

This is the **developer documentation** (requirements, architecture, build and release). The
end-user guide is the [root README](../README.md).

## Contents

1. [What the project is](#what-the-project-is)
2. [Goal](#goal)
3. [Requirements](#requirements)
4. [Architecture](#architecture)
5. [Build, run and test](#build-run-and-test)
6. [How to release](#how-to-release)
7. [Research summary and design](#research-summary-and-design)
8. [Click Priority](#click-priority--what-it-does-and-doesnt-do)
9. [Notes and safety](#notes-and-safety)

## What the project is

Rusty Clicker is a small, fast, single-exe Windows **auto clicker** written in Rust (UI: `egui`/`eframe`).
An auto clicker synthesises mouse clicks at a fixed rate (measured in **CPS**, clicks per second) so the
user doesn't have to press a button repeatedly. It is toggled by a global keyboard shortcut (the "macro").
Written by **MrsRaptor with help of Copilot**.

## Goal

A reliable, lightweight, easy-to-use auto clicker that:

- Clicks at an accurate, user-chosen rate without freezing or loading the PC (near-zero CPU while idle, sleeping instead of busy-waiting while clicking),
- Is controlled by a global hotkey and can never get "stuck" (fail-safe auto-stop),
- Ships as one portable `.exe` that keeps its settings beside itself,
- Does not hook into or inject into other processes (anti-cheat friendly design; see [Notes and safety](#notes-and-safety)).

## Requirements

Derived from the current code (`src\config.rs`, `src\engine.rs`, `src\main.rs`, `src\keys.rs`, `Cargo.toml`).

### Functional

| ID | Requirement |
|---|---|
| F1 | **Macro hotkey**: a global hotkey (default `1`) toggles clicking even when the window is unfocused. Selectable via *Settings → Reconfigure*: `0-9`, `A-Z`, `F1-F12`, `Space`. Registered with `RegisterHotKey` (`MOD_NOREPEAT`), so it does not type into other apps. If registration fails the UI reports it (`hotkey_ok`). |
| F2 | **CPS range**: 1–1000 (`MIN_CPS`/`MAX_CPS` in `config.rs`); values are clamped on load, in the UI and in the engine. Default 20. |
| F3 | **CPS input**: slider, exact-value box, and preset buttons `0, 50, 100, 250, 500, 750, 1000` (`CPS_PRESETS`). The **0** button selects the minimum (1 CPS), since 0 CPS would mean "no clicking"; stop with the macro or STOP. |
| F4 | **Mouse button**: left (default), right or middle. |
| F5 | **Live display**: measured CPS, CPS target, active macro and run state (running / stopped / stopped by fail-safe); the total clicks sent is shown too. |
| F6 | **Click Priority** (default on): boosts the program's own clicking while clicking, see [below](#click-priority--what-it-does-and-doesnt-do). |
| F7 | **Fail-safe**: auto-stop after `failsafe_secs` of continuous clicking (default 10 s, 0–3600, 0 = off; `MAX_FAILSAFE_SECS`). Status shows "STOPPED BY FAIL-SAFE"; boosts are released as on a normal stop; the macro starts a new run. |
| F8 | **Themes / colours**: Dark (default), Light, Ocean, Sunset, Forest, Purple, Custom. Presets set the base (light/dark) and two accent colours; editing the base or either colour switches to Custom. The two colours drive all accents and the START gradient. Config files without a theme load as Custom (keeping their colours). |
| F9 | **Overlay** (optional, default off): always-on-top, borderless, click-through pill (default top-right of primary screen) showing run state, macro key and CPS target. While stopped, hovering expands it into a small CPS editor (slider, presets, ±1/±10, drag value); dragging its top bar moves it. Position is saved, clamped onto the visible desktop (all monitors) at load; *Settings → Overlay → Reset overlay position* restores the default. It never takes focus (`WS_EX_NOACTIVATE`) and is click-through while clicking so auto-clicks cannot hit it. Hover is detected by polling the cursor (~12 Hz). Limitation: not shown over true exclusive-fullscreen DirectX/Vulkan apps; the main window must stay open (not minimized). The popup has no typed-number box (no keyboard focus). |
| F10 | **Persistent config**: saved on every change as `config.json` beside the exe; falls back to `%APPDATA%\RustyClicker\config.json` if that folder is not writable (an old AppData config is imported once). Missing fields fall back to defaults. Stored: theme, cps, click_priority (old name `fast_flag` still read), macro_vk, dark, color_a/b, button, failsafe_secs, overlay, overlay_pos. |
| F11 | **Help tab**: app name, authors, *Open Repository* and *Open README* buttons (`REPO_URL` in `main.rs`; the README opens at `<REPO_URL>/README`). |
| F12 | **Window**: fixed-size (not resizable), sized to the content and clamped to the monitor height; content scrolls on small screens. Tabs: Main, Settings, Help, Roblox FFlags. |
| F13 | **Roblox FFlags**: opt-in (default off) editor for Roblox's `ClientSettings\ClientAppSettings.json`, allowlisted flags only (never touches the Roblox process). Auto-detects the newest `%LOCALAPPDATA%\Roblox\Versions\*` folder containing `RobloxPlayerBeta.exe` (+ version) with a Browse override (`fflags.roblox_dir`); presets Low-end/Balanced/Quality/Custom (Low-end: texture 1, grass motion 0, CSG distances 0; Balanced: grass motion 50, CSG 2000/1000/1500/2500; Quality: texture 3, CSG all 10000; see FLAGS in flags.rs), searchable flag editor with ranges and per-flag reset; values validated (allowlist, range, one graphics API, min ≤ max grass). Re-applies on start, every ~45 s and on edit (debounced) so new Roblox versions get the saved flags. First apply backs up the original to `ClientAppSettings.json.rusty-backup` (never overwritten) and records managed flags in `.rusty-state`; unmanaged flags are merged, not overwritten. Toggle off / *Restore original* restores every managed folder. Shows a *Restart Roblox* banner (read-only process check). Allowlist: fetched from `https://clientsettingscdn.roblox.com/v2/settings/application/PCDesktopClient` key `DFStringAllowedPublicFlags` (base64 JSON, signature unverifiable), cached in config, bundled fallback verified 2026-12-17, manual import. Config fields (all under `fflags`, defaulted): enabled, preset, values, custom_values, roblox_dir, allowlist, allowlist_source, allowlist_checked, last_applied_version/dir/at, managed_dirs. Limits: no FPS guarantee, Roblox may change behaviour/allowlist, restart needed. Logic and tests (temp dirs only) in `fflags.rs`, UI in `fflags_ui.rs`. |

### Non-functional

- **Performance / no freeze**: dedicated click thread with absolute-deadline scheduling on a high-resolution waitable timer; only the last ~0.3 ms (`SPIN_TAIL`) of each interval is spun. Idle CPU ≈ 0 (hotkey thread blocks in `GetMessage`). After a system stall the schedule resyncs instead of bursting clicks.
- **UI isolation**: the UI thread only flips atomics; it never clicks or waits, so a slow frame cannot affect click timing.
- **Accuracy**: tests require the measured rate to be within about -10 % / +5 % of the target at `MAX_CPS`.
- **Safety**: no hooks or injection into other processes; Click Priority never uses real-time priority; all boosts are released when clicking stops.
- **Portability / robustness**: single exe, no installer; config problems never prevent startup (defaults are used).
- **Honest limits**: the *requested* rate is what is sent. The rate a game registers is usually lower (frame rate, input polling, OS input queues).

### Toolchain and platform

- **OS**: Windows (Win32 APIs: `SendInput`, `RegisterHotKey`, waitable timers, `timeBeginPeriod`). Not portable to other OSes.
- **Rust**: stable toolchain supporting **edition 2024** (Rust 1.85 or newer), with `%USERPROFILE%\.cargo\bin` on `PATH`; MSVC build tools (default `x86_64-pc-windows-msvc` target).
- **Crates** (`Cargo.toml`, package `rusty_clicker` 0.1.0): `eframe` 0.38.1, `egui` via eframe, `serde` 1.0.230 (derive), `serde_json` 1.0.157, `dirs` 7.0.0, `windows` 0.101.0 (features `Win32_Foundation`, `Win32_UI_Input_KeyboardAndMouse`, `Win32_UI_WindowsAndMessaging`, `Win32_System_Threading`, `Win32_Media`, `Win32_Security`). `Cargo.lock` is committed.
- **Elevation**: Windows does not deliver synthetic input to elevated windows unless Rusty Clicker is also run as administrator.

## Architecture

| File | Responsibility |
|---|---|
| `src\main.rs` | `eframe` app: window setup, tabs (Main/Settings/Help), theming/palette, gradient widgets, overlay window (hover polling, drag, hover-edit), help links, persistence on change. |
| `src\engine.rs` | `Shared` state (atomics: active, cps, click priority, button, fail-safe, click counter, hotkey status); hotkey thread (`RegisterHotKey` + `GetMessage`, rebind via `WM_APP`); click thread (deadline scheduler, `SendInput`, fail-safe, Click Priority boosts); engine tests. |
| `src\config.rs` | `Config` (serde JSON), `Theme` presets, `Button`, CPS/fail-safe limits and presets, config location (beside exe / `%APPDATA%` fallback), load/save/migration. |
| `src\keys.rs` | egui key ↔ Windows virtual-key mapping and display names. |
| `src\fflags.rs` | Roblox FFlags core: allowlist (bundled/fetch/import), flag table + presets + validation, folder detection, merge/backup/restore, process check, tests. Extra crates: `ureq` (HTTPS), `base64`, `rfd` (folder dialog), dev `tempfile`. |
| `src\fflags_ui.rs` | Roblox FFlags tab and background reconcile/allowlist/dialog plumbing. |
| `src\winutil.rs` | Small Win32 helpers used by the UI (window/overlay styles etc.). |

The UI and engine communicate only through the `Shared` atomics.

## Build, run and test

```powershell
cargo build --release              # exe: target\release\rusty_clicker.exe
.\target\release\rusty_clicker.exe # run
cargo test                         # unit tests (config, keys, engine timing, fail-safe)
```

`cargo run` also works for debug builds. Engine timing tests run in dry-run mode and take a few seconds.

## How to release

1. **Prepare**: make sure `main` is up to date, `cargo test` passes and `cargo build --release` has no warnings.
2. **Version bump**: edit `version` in `Cargo.toml` (semantic versioning, e.g. `0.2.0`), run `cargo build --release` so `Cargo.lock` updates, and update the changelog / release notes (what is new, fixed, changed). Commit (`Release v0.2.0`).
3. **Build**: `cargo build --release`; the binary is `target\release\rusty_clicker.exe`.
4. **Package**: put the exe and the README in a zip, and compute a checksum:

   ```powershell
   $v = "0.2.0"
   New-Item -ItemType Directory dist -Force | Out-Null
   Compress-Archive -Path target\release\rusty_clicker.exe, README.md -DestinationPath "dist\rusty_clicker-v$v-windows-x64.zip" -Force
   Get-FileHash "dist\rusty_clicker-v$v-windows-x64.zip" -Algorithm SHA256 | Format-List
   ```
5. **Tag and push**: `git tag v0.2.0` then `git push origin main --tags`.
6. **Create the GitHub Release** on the repository's Releases page (<https://github.com/MrsRaptor/Rusty_Clicker/releases>), either in the web UI or with the CLI:

   ```powershell
   gh release create v0.2.0 "dist\rusty_clicker-v0.2.0-windows-x64.zip" target\release\rusty_clicker.exe --title "Rusty Clicker v0.2.0" --notes-file RELEASE_NOTES.md
   ```
   Include the changelog and the SHA-256 checksum in the notes.
7. **Verify**: download the asset from the release page, check the hash, and run the exe on a clean Windows machine.

**Note on SmartScreen:** the exe is not code-signed, so Windows SmartScreen / antivirus may warn ("Windows protected your PC"). Mention in the release notes that users can choose *More info → Run anyway*, and that the checksum and source are public. Code signing would remove the warning.

Do not commit `dist\` or `target\`.
## Research summary and design

| Concern | Choice | Why |
|---|---|---|
| UI | `egui`/`eframe` | Pure Rust, single small exe, immediate-mode UI that is trivial to theme with two colours. |
| Click injection | Win32 `SendInput` (via the `windows` crate) | The supported way to synthesise input; press+release sent in one call. |
| Macro | `RegisterHotKey` on its own thread blocked in `GetMessage` | Zero CPU while idle, no hooks into other processes (safer than a low-level keyboard hook, less likely to trip anti-cheat heuristics). |
| Timing | Dedicated click thread, deadline-based schedule on a **high-resolution waitable timer**; only the last ~0.3 ms of each interval is spun | Sleeping instead of busy-waiting keeps CPU use near zero, so the PC does not freeze. Deadlines are absolute, so errors do not accumulate; if the system stalls, the schedule resyncs instead of bursting clicks. |
| UI isolation | UI thread only flips atomics | The UI never clicks or waits, so a slow frame cannot affect click timing and vice versa. |
| CPS limit | 1-1000 | Most games cannot register anywhere near the upper rate. The engine still contains per-millisecond batching for rates above 1000 CPS, which is inactive while `MAX_CPS` is 1000. |
| Config | `serde` + JSON in the user config dir | Human-readable; missing fields fall back to defaults. |

## Click Priority – what it does and doesn't do

"Click Priority" boosts Rusty Clicker's own clicking. When enabled it, **only while clicking**:

- requests a 1 ms system timer resolution (`timeBeginPeriod(1)`),
- raises the clicker's process priority to *Above normal* and its click thread likewise (never *real-time*, so it cannot starve the PC),
- refreshes the UI only twice per second instead of ten times.

All boosts are released when clicking stops.

**It does not** raise a game's FPS, change game files/engine flags, or make the game itself faster. It only makes the clicker's own clicking steadier and lighter, which can reduce its impact on a game. Any real FPS effect is small and not guaranteed.

## Notes and safety

- Clicks go wherever the mouse pointer is. Don't leave it clicking over this window's Start/Stop button; use the macro key to stop.
- Some games/anti-cheat systems prohibit auto clickers. Use at your own risk and within the rules of the software you use it with.
- Windows may not deliver synthetic input to elevated (administrator) windows unless Rusty Clicker is also run as administrator.
