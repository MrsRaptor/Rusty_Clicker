use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub const MIN_CPS: u32 = 1;
pub const MAX_CPS: u32 = 1000;

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Button {
    Left,
    Right,
    Middle,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Theme {
    Dark,
    Light,
    Ocean,
    Sunset,
    Forest,
    Purple,
    Custom,
}

impl Theme {
    pub const ALL: [Theme; 7] = [
        Theme::Dark,
        Theme::Light,
        Theme::Ocean,
        Theme::Sunset,
        Theme::Forest,
        Theme::Purple,
        Theme::Custom,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Theme::Dark => "Dark",
            Theme::Light => "Light",
            Theme::Ocean => "Ocean",
            Theme::Sunset => "Sunset",
            Theme::Forest => "Forest",
            Theme::Purple => "Purple",
            Theme::Custom => "Custom",
        }
    }

    /// (dark base?, colour 1, colour 2); None for Custom.
    pub fn preset(self) -> Option<(bool, [u8; 3], [u8; 3])> {
        const RUST: [u8; 3] = [0xCE, 0x42, 0x2B];
        const BLUE: [u8; 3] = [0x3A, 0x86, 0xC8];
        Some(match self {
            Theme::Dark => (true, RUST, BLUE),
            Theme::Light => (false, RUST, BLUE),
            Theme::Ocean => (true, [14, 165, 233], [37, 99, 235]),
            Theme::Sunset => (true, [249, 115, 22], [236, 72, 153]),
            Theme::Forest => (true, [34, 197, 94], [132, 204, 22]),
            Theme::Purple => (true, [168, 85, 247], [99, 102, 241]),
            Theme::Custom => return None,
        })
    }
}

/// Old config files have no theme: their saved colours are, by definition, custom.
fn custom_theme() -> Theme {
    Theme::Custom
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Config {
    #[serde(default = "custom_theme")]
    pub theme: Theme,
    pub cps: u32,
    #[serde(alias = "fast_flag")]
    pub click_priority: bool,
    /// Windows virtual-key code of the macro (hotkey) that toggles clicking.
    pub macro_vk: u32,
    pub dark: bool,
    pub color_a: [u8; 3],
    pub color_b: [u8; 3],
    pub button: Button,
    /// Auto-stop after this many seconds of clicking (0 = disabled).
    pub failsafe_secs: u32,
    /// Show the always-on-top overlay (status, macro, CPS).
    pub overlay: bool,
    /// Overlay top-left in virtual-screen pixels (None = default top-right of the primary screen).
    pub overlay_pos: Option<[i32; 2]>,
    /// Roblox FFlags tab settings (desired flags, chosen folder, cached allowlist, applied state).
    pub fflags: crate::fflags::Settings,
}

/// CPS preset buttons. 0 is a "minimum" button and selects MIN_CPS (1 CPS).
pub const CPS_PRESETS: [u32; 7] = [0, 50, 100, 250, 500, 750, 1000];

pub const MAX_FAILSAFE_SECS: u32 = 3600;

impl Default for Config {
    fn default() -> Self {
        Self {
            theme: Theme::Dark,
            cps: 20,
            click_priority: true,
            macro_vk: 0x31, // "1"
            dark: true,
            color_a: [0xCE, 0x42, 0x2B], // rust orange
            color_b: [0x3A, 0x86, 0xC8], // steel blue
            button: Button::Left,
            failsafe_secs: 10,
            overlay: false,
            overlay_pos: None,
            fflags: crate::fflags::Settings::default(),
        }
    }
}

impl Config {
    fn legacy_path() -> Option<PathBuf> {
        dirs::config_dir().map(|d| d.join("RustyClicker").join("config.json"))
    }

    fn exe_path() -> Option<PathBuf> {
        std::env::current_exe()
            .ok()
            .and_then(|e| e.parent().map(|d| d.join("config.json")))
    }

    /// Chosen once: beside the exe if that folder is writable, else %APPDATA% (flag = fell back).
    fn location() -> &'static (Option<PathBuf>, bool) {
        static LOC: std::sync::OnceLock<(Option<PathBuf>, bool)> = std::sync::OnceLock::new();
        LOC.get_or_init(|| match Self::exe_path() {
            Some(p) if writable(&p) => (Some(p), false),
            _ => (Self::legacy_path(), true),
        })
    }

    pub fn path() -> Option<PathBuf> {
        Self::location().0.clone()
    }

    /// True when the exe folder is not writable and the AppData fallback is used.
    pub fn using_fallback() -> bool {
        Self::location().1
    }

    pub fn load() -> Self {
        let read = |p: Option<PathBuf>| -> Option<Config> {
            std::fs::read_to_string(p?)
                .ok()
                .and_then(|s| serde_json::from_str(&s).ok())
        };
        let here = Self::path();
        let existed = here.as_ref().is_some_and(|p| p.exists());
        let mut migrated = false;
        let mut c = read(here).unwrap_or_else(|| {
            // One-time import of the old %APPDATA% config (left in place).
            match read(Self::legacy_path()) {
                Some(old) if !existed => {
                    migrated = true;
                    old
                }
                _ => Config::default(),
            }
        });
        c.cps = c.cps.clamp(MIN_CPS, MAX_CPS);
        c.failsafe_secs = c.failsafe_secs.min(MAX_FAILSAFE_SECS);
        if migrated {
            c.save();
        }
        c
    }

    pub fn save(&self) {
        if let Some(p) = Self::path() {
            if let Some(dir) = p.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            if let Ok(s) = serde_json::to_string_pretty(self) {
                let _ = std::fs::write(p, s);
            }
        }
    }
}

/// True if a file can be created/written at `p` (probes without clobbering existing content).
fn writable(p: &std::path::Path) -> bool {
    if p.exists() {
        return std::fs::OpenOptions::new().append(true).open(p).is_ok();
    }
    let probe = p.with_extension("tmp");
    let ok = std::fs::write(&probe, b"").is_ok();
    let _ = std::fs::remove_file(probe);
    ok
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_partial_config() {
        let c = Config {
            cps: 77,
            dark: false,
            ..Config::default()
        };
        let s = serde_json::to_string(&c).unwrap();
        assert_eq!(serde_json::from_str::<Config>(&s).unwrap(), c);
        // Missing fields fall back to defaults.
        let p: Config = serde_json::from_str(r#"{"cps": 5}"#).unwrap();
        assert_eq!(p.cps, 5);
        assert_eq!(p.macro_vk, 0x31);
        // Pre-theme config files keep their colours as a Custom theme.
        assert_eq!(p.theme, Theme::Custom);
        assert!(Theme::Ocean.preset().is_some() && Theme::Custom.preset().is_none());
    }
}
