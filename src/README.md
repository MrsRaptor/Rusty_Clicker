# Rusty Clicker

A small, fast Windows auto clicker written in Rust. Written by **MrsRaptor and Copilot**.

Repository: `<PLACEHOLDER – add the repo URL here once it exists>`

## What is an auto clicker?

An auto clicker is a program that synthesises mouse clicks at a fixed rate so you don't have to
press the button repeatedly. It is typically toggled by a keyboard shortcut ("macro"). The rate is
measured in **CPS** (clicks per second).

## Features

- **Macro trigger** – a global hotkey (default `1`) starts/stops clicking, even when the window is not focused. Change it in *Settings → Reconfigure* (keys 0-9, A-Z, F1-F12, Space). The key is registered system-wide, so it will not type into other apps while Rusty Clicker is running.
- **Configurable CPS (1-3000)** – slider, preset buttons 0, 50, 100, 250, 500, 1000, 1500, 2000, 2500, 3000, and an exact-value input field. The **0** button selects the minimum (1 CPS), because 0 CPS would mean "no clicking"; use the macro/STOP to stop. Above 1000 CPS the clicker sends batches of clicks once per millisecond (one `SendInput` call per tick) so the thread sleeps instead of spinning and the PC stays responsive. Honest note: the *requested* rate is what is sent; the rate a game or app actually registers is usually far lower (frame rate, input polling and OS input queues cap it), and very high rates can make some apps sluggish. Check the "CPS DONE" figure, which counts clicks sent.
- **Live display** – the CPS actually achieved (measured), the CPS target, the active macro and run state.
- **Fast Flag** – a performance-mode toggle (see below).
- **Fail-safe** – clicking automatically stops after 10 seconds (configurable in *Settings*, 0–3600 s, 0 = off; persisted). The status then reads "STOPPED BY FAIL-SAFE" and Fast Flag boosts are released like a normal stop. Press the macro again to start a new run.
- **Settings** – reconfigure the macro, mouse button (left/right/middle), the fail-safe timeout, and the theme.
- **Themes** – a *Theme* drop-down in Settings offers Dark, Light (fully light: white/near-white surfaces, dark text, light title bar), Ocean, Sunset, Forest, Purple, and **Custom**. Presets set the base and both accent colours; editing the base or either colour yourself switches to Custom. The two colours drive all accents and the START gradient. Older config files without a theme load as Custom, keeping their colours.
- **Help** – app name, authors, repository URL placeholder, and this README.
- **Fixed-size window** – the window cannot be resized and is sized to fit all content (clamped to the monitor's height); on small screens the content scrolls vertically.
- **In-game overlay (optional)** – *Settings → Overlay* (persisted) shows a small always-on-top, borderless, click-through pill at the top-right of the primary screen with only the run state, the macro key and the CPS target. While stopped, hover over it and it expands into a small editor (slider, preset/±1/±10 buttons, drag value) so you can change the CPS without leaving the game. The overlay never takes keyboard focus (`WS_EX_NOACTIVATE`) and stays click-through while clicking, so auto-clicks can never hit it. Hover is detected by cheap cursor polling (~12 Hz). Keep the main window open (not minimized) so the overlay keeps updating.
  **Limits, honestly:** a topmost overlay shows over windowed and *borderless-fullscreen* games but **not** over true *exclusive-fullscreen* DirectX/Vulkan apps. Rusty Clicker deliberately does not inject into or hook any game's rendering (that risks anti-cheat bans). The overlay can be moved anywhere: while stopped, hover it and drag the top bar (the STOPPED / Macro row) (no focus is taken); the position is saved, clamped onto the visible desktop (all monitors) at load, and *Settings → Overlay → Reset overlay position* returns it to the top-right of the primary screen. It cannot be moved while clicking (it is click-through then). The popup has no typed-number box (a no-focus window cannot receive keyboard input) – use the slider, buttons or drag value; type exact values in the main window.
- **Persistent configuration** – saved automatically on every change to `config.json` beside the exe (falls back to `%APPDATA%\RustyClicker\config.json` if that folder is not writable; an old AppData config is imported once).

## Build and run

Requires Rust (`%USERPROFILE%\.cargo\bin` on `PATH`) on Windows.

```powershell
cargo build --release
.\target\release\rusty_clicker.exe
cargo test
```

## Research summary and design

| Concern | Choice | Why |
|---|---|---|
| UI | `egui`/`eframe` | Pure Rust, single small exe, immediate-mode UI that is trivial to theme with two colours. |
| Click injection | Win32 `SendInput` (via the `windows` crate) | The supported way to synthesise input; press+release sent in one call. |
| Macro | `RegisterHotKey` on its own thread blocked in `GetMessage` | Zero CPU while idle, no hooks into other processes (safer than a low-level keyboard hook, less likely to trip anti-cheat heuristics). |
| Timing | Dedicated click thread, deadline-based schedule on a **high-resolution waitable timer**; only the last ~0.3 ms of each interval is spun | Sleeping instead of busy-waiting keeps CPU use near zero, so the PC does not freeze. Deadlines are absolute, so errors do not accumulate; if the system stalls, the schedule resyncs instead of bursting clicks. |
| UI isolation | UI thread only flips atomics | The UI never clicks or waits, so a slow frame cannot affect click timing and vice versa. |
| CPS limit | 1-3000 | Above 1000 CPS clicks are batched per millisecond tick. Most games cannot register anywhere near this rate and the system may get sluggish. |
| Config | `serde` + JSON in the user config dir | Human-readable; missing fields fall back to defaults. |

## The Fast Flag – what it does and doesn't do

"Fast Flag" is Rusty Clicker's performance mode. When enabled it, **only while clicking**:

- requests a 1 ms system timer resolution (`timeBeginPeriod(1)`),
- raises the clicker's process priority to *Above normal* and its click thread likewise (never *real-time*, so it cannot starve the PC),
- refreshes the UI only twice per second instead of ten times.

All boosts are released when clicking stops.

**It does not** raise a game's FPS, change game files/engine flags, or make the game itself faster. It only makes the clicker use fewer resources and keep steadier timing, which can reduce the clicker's own impact on a game. Any real FPS effect is small and not guaranteed.

## Notes and safety

- Clicks go wherever the mouse pointer is. Don't leave it clicking over this window's Start/Stop button; use the macro key to stop.
- Some games/anti-cheat systems prohibit auto clickers. Use at your own risk and within the rules of the software you use it with.
- Windows may not deliver synthetic input to elevated (administrator) windows unless Rusty Clicker is also run as administrator.
