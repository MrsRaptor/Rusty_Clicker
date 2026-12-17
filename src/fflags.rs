//! Roblox FFlags: edits `ClientSettings\ClientAppSettings.json` inside a Roblox version folder.
//!
//! This only reads/writes a JSON file (and lists processes read-only to word the restart notice).
//! It never touches, hooks or injects into the Roblox process. Roblox only accepts flags from its
//! official allowlist, so only allowlisted flags can be configured here.

use base64::Engine as _;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const PLAYER_EXE: &str = "RobloxPlayerBeta.exe";
pub const SETTINGS_DIR: &str = "ClientSettings";
pub const SETTINGS_FILE: &str = "ClientAppSettings.json";
const BACKUP_SUFFIX: &str = ".rusty-backup";
const STATE_SUFFIX: &str = ".rusty-state";

/// Roblox's own client-settings service; the Roblox client reads the same value to learn the allowlist.
pub const ALLOWLIST_URL: &str = "https://clientsettingscdn.roblox.com/v2/settings/application/PCDesktopClient";
pub const ALLOWLIST_KEY: &str = "DFStringAllowedPublicFlags";
pub const DEVFORUM_URL: &str =
    "https://devforum.roblox.com/t/allowlist-for-local-client-configuration-via-fast-flags/3966569";
/// Date the bundled list below was last verified against Roblox's CDN and the DevForum post.
pub const BUNDLED_ALLOWLIST_DATE: &str = "2026-12-17";
pub const BUNDLED_ALLOWLIST: [&str; 18] = [
    "DFFlagDebugPauseVoxelizer",
    "DFFlagDisableDPIScale",
    "DFFlagTextureQualityOverrideEnabled",
    "DFIntCSGLevelOfDetailSwitchingDistance",
    "DFIntCSGLevelOfDetailSwitchingDistanceL12",
    "DFIntCSGLevelOfDetailSwitchingDistanceL23",
    "DFIntCSGLevelOfDetailSwitchingDistanceL34",
    "DFIntDebugFRMQualityLevelOverride",
    "DFIntTextureQualityOverride",
    "FFlagDebugGraphicsPreferD3D11",
    "FFlagDebugGraphicsPreferOpenGL",
    "FFlagDebugGraphicsPreferVulkan",
    "FFlagDebugSkyGray",
    "FFlagHandleAltEnterFullscreenManually",
    "FIntDebugForceMSAASamples",
    "FIntFRMMaxGrassDistance",
    "FIntFRMMinGrassDistance",
    "FIntGrassMovementReducedMotionFactor",
];

/// Only one graphics API may be preferred at a time.
pub const EXCLUSIVE_GRAPHICS: [&str; 3] = [
    "FFlagDebugGraphicsPreferD3D11",
    "FFlagDebugGraphicsPreferVulkan",
    "FFlagDebugGraphicsPreferOpenGL",
];

pub const OTHER_GROUP: &str = "Other allowlisted flags";
pub const GROUPS: [&str; 9] = [
    "Graphics API",
    "Quality level",
    "Textures",
    "Anti-aliasing",
    "Lighting and sky",
    "Grass",
    "Mesh detail (CSG)",
    "Display",
    OTHER_GROUP,
];

// ---------------------------------------------------------------- values and definitions

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(untagged)]
pub enum FlagValue {
    Bool(bool),
    Int(i64),
}

impl FlagValue {
    fn to_json(self) -> Value {
        match self {
            FlagValue::Bool(b) => Value::Bool(b),
            FlagValue::Int(i) => Value::from(i),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Kind {
    Bool,
    Int { min: i64, max: i64 },
    Choice(&'static [i64]),
}

pub struct FlagDef {
    pub name: &'static str,
    pub group: &'static str,
    pub title: &'static str,
    pub desc: &'static str,
    pub kind: Kind,
    /// Values for [Low-end PC, Balanced, Quality]; bools are 0/1, None = not managed by that preset.
    pub presets: [Option<i64>; 3],
}

const MSAA: &[i64] = &[0, 1, 2, 4, 8];

pub const FLAGS: &[FlagDef] = &[
    FlagDef {
        name: "FFlagDebugGraphicsPreferD3D11",
        group: "Graphics API",
        title: "Prefer Direct3D 11",
        desc: "Ask Roblox to use Direct3D 11, the most widely supported API on Windows.",
        kind: Kind::Bool,
        presets: [Some(1), None, None],
    },
    FlagDef {
        name: "FFlagDebugGraphicsPreferVulkan",
        group: "Graphics API",
        title: "Prefer Vulkan",
        desc: "Ask Roblox to use Vulkan. Can help or hurt depending on the GPU and driver.",
        kind: Kind::Bool,
        presets: [None; 3],
    },
    FlagDef {
        name: "FFlagDebugGraphicsPreferOpenGL",
        group: "Graphics API",
        title: "Prefer OpenGL",
        desc: "Ask Roblox to use OpenGL. Mostly useful on very old GPUs.",
        kind: Kind::Bool,
        presets: [None; 3],
    },
    FlagDef {
        name: "DFIntDebugFRMQualityLevelOverride",
        group: "Quality level",
        title: "Graphics quality level",
        desc: "Forces the graphics quality level (1 = lowest, 21 = highest) regardless of the in-game slider.",
        kind: Kind::Int { min: 1, max: 21 },
        presets: [Some(1), Some(8), Some(15)],
    },
    FlagDef {
        name: "DFFlagTextureQualityOverrideEnabled",
        group: "Textures",
        title: "Override texture quality",
        desc: "Must be on for the texture quality value below to be used.",
        kind: Kind::Bool,
        presets: [Some(1), Some(1), Some(1)],
    },
    FlagDef {
        name: "DFIntTextureQualityOverride",
        group: "Textures",
        title: "Texture quality",
        desc: "0 = lowest, 3 = highest. Lower uses less video memory.",
        kind: Kind::Int { min: 0, max: 3 },
        presets: [Some(1), Some(2), Some(3)],
    },
    FlagDef {
        name: "FIntDebugForceMSAASamples",
        group: "Anti-aliasing",
        title: "MSAA samples",
        desc: "Forces anti-aliasing samples. 0/1 = off (fastest), 2, 4 or 8 = smoother edges but slower.",
        kind: Kind::Choice(MSAA),
        presets: [Some(1), Some(2), Some(4)],
    },
    FlagDef {
        name: "FFlagDebugSkyGray",
        group: "Lighting and sky",
        title: "Plain gray sky",
        desc: "Draws a flat gray sky instead of the game's sky. Cosmetic; slightly less work for the GPU.",
        kind: Kind::Bool,
        presets: [Some(1), None, None],
    },
    FlagDef {
        name: "DFFlagDebugPauseVoxelizer",
        group: "Lighting and sky",
        title: "Pause lighting voxelizer",
        desc: "Stops updating the lighting voxel grid. Can reduce load but lighting may look stale or wrong.",
        kind: Kind::Bool,
        presets: [None; 3],
    },
    FlagDef {
        name: "FIntFRMMaxGrassDistance",
        group: "Grass",
        title: "Max grass distance",
        desc: "Farthest distance (studs) at which terrain grass is drawn. 0 = no grass.",
        kind: Kind::Int { min: 0, max: 1000 },
        presets: [Some(0), Some(150), None],
    },
    FlagDef {
        name: "FIntFRMMinGrassDistance",
        group: "Grass",
        title: "Min grass distance",
        desc: "Nearest distance (studs) of the grass range. Keep it at or below the max distance.",
        kind: Kind::Int { min: 0, max: 1000 },
        presets: [Some(0), Some(50), None],
    },
    FlagDef {
        name: "FIntGrassMovementReducedMotionFactor",
        group: "Grass",
        title: "Grass movement reduction",
        desc: "Reduces how much grass sways. Roblox does not document the scale; 0-100 is allowed here.",
        kind: Kind::Int { min: 0, max: 100 },
        presets: [Some(0), Some(50), None],
    },
    FlagDef {
        name: "DFIntCSGLevelOfDetailSwitchingDistance",
        group: "Mesh detail (CSG)",
        title: "CSG detail distance (base)",
        desc: "Distance at which union/CSG parts switch to simpler geometry. Roblox does not document these values.",
        kind: Kind::Int { min: 0, max: 10000 },
        presets: [Some(0), Some(2000), Some(10000)],
    },
    FlagDef {
        name: "DFIntCSGLevelOfDetailSwitchingDistanceL12",
        group: "Mesh detail (CSG)",
        title: "CSG detail distance (level 1-2)",
        desc: "Switching distance between detail level 1 and 2.",
        kind: Kind::Int { min: 0, max: 10000 },
        presets: [Some(0), Some(1000), Some(10000)],
    },
    FlagDef {
        name: "DFIntCSGLevelOfDetailSwitchingDistanceL23",
        group: "Mesh detail (CSG)",
        title: "CSG detail distance (level 2-3)",
        desc: "Switching distance between detail level 2 and 3.",
        kind: Kind::Int { min: 0, max: 10000 },
        presets: [Some(0), Some(1500), Some(10000)],
    },
    FlagDef {
        name: "DFIntCSGLevelOfDetailSwitchingDistanceL34",
        group: "Mesh detail (CSG)",
        title: "CSG detail distance (level 3-4)",
        desc: "Switching distance between detail level 3 and 4.",
        kind: Kind::Int { min: 0, max: 10000 },
        presets: [Some(0), Some(2500), Some(10000)],
    },
    FlagDef {
        name: "DFFlagDisableDPIScale",
        group: "Display",
        title: "Disable DPI scaling",
        desc: "Renders at the real pixel size on scaled displays (can be sharper or smaller UI).",
        kind: Kind::Bool,
        presets: [None; 3],
    },
    FlagDef {
        name: "FFlagHandleAltEnterFullscreenManually",
        group: "Display",
        title: "Handle Alt+Enter manually",
        desc: "Changes how Alt+Enter toggles fullscreen.",
        kind: Kind::Bool,
        presets: [None; 3],
    },
];

pub fn def_for(name: &str) -> Option<&'static FlagDef> {
    FLAGS.iter().find(|d| d.name == name)
}

/// Kind of any flag name: the bundled definition, else inferred from its Roblox prefix.
pub fn kind_for(name: &str) -> Kind {
    match def_for(name) {
        Some(d) => d.kind,
        None if name.starts_with("FInt") || name.starts_with("DFInt") => Kind::Int {
            min: 0,
            max: i32::MAX as i64,
        },
        None => Kind::Bool,
    }
}

/// Bool and int flags are supported; string flags (FString...) are not offered.
pub fn valid_flag_name(s: &str) -> bool {
    const PREFIXES: [&str; 5] = ["FFlag", "DFFlag", "SFFlag", "FInt", "DFInt"];
    s.len() <= 120
        && PREFIXES
            .iter()
            .any(|p| s.starts_with(p) && s.len() > p.len())
        && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

pub fn validate(name: &str, v: &FlagValue) -> Result<(), String> {
    match (kind_for(name), v) {
        (Kind::Bool, FlagValue::Bool(_)) => Ok(()),
        (Kind::Int { min, max }, FlagValue::Int(i)) if (min..=max).contains(i) => Ok(()),
        (Kind::Int { min, max }, FlagValue::Int(_)) => {
            Err(format!("{name}: value must be {min}-{max}"))
        }
        (Kind::Choice(c), FlagValue::Int(i)) if c.contains(i) => Ok(()),
        (Kind::Choice(c), FlagValue::Int(_)) => Err(format!("{name}: value must be one of {c:?}")),
        _ => Err(format!("{name}: wrong value type")),
    }
}

// ---------------------------------------------------------------- presets and settings

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Preset {
    LowEnd,
    Balanced,
    Quality,
    Custom,
}

impl Preset {
    pub const ALL: [Preset; 4] = [
        Preset::LowEnd,
        Preset::Balanced,
        Preset::Quality,
        Preset::Custom,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Preset::LowEnd => "Low-end PC",
            Preset::Balanced => "Balanced",
            Preset::Quality => "Quality",
            Preset::Custom => "Custom",
        }
    }

    fn index(self) -> Option<usize> {
        match self {
            Preset::LowEnd => Some(0),
            Preset::Balanced => Some(1),
            Preset::Quality => Some(2),
            Preset::Custom => None,
        }
    }
}

pub fn preset_values(p: Preset) -> BTreeMap<String, FlagValue> {
    let mut m = BTreeMap::new();
    if let Some(i) = p.index() {
        for d in FLAGS {
            if let Some(v) = d.presets[i] {
                let fv = match d.kind {
                    Kind::Bool => FlagValue::Bool(v != 0),
                    _ => FlagValue::Int(v),
                };
                m.insert(d.name.to_string(), fv);
            }
        }
    }
    m
}

/// Everything persisted in config.json for this feature (all fields default for old configs).
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Settings {
    pub enabled: bool,
    pub preset: Preset,
    /// The desired flag set: what gets written into Roblox's ClientAppSettings.json.
    pub values: BTreeMap<String, FlagValue>,
    /// The user's own set, kept while a preset is selected.
    pub custom_values: BTreeMap<String, FlagValue>,
    /// Folder chosen with Browse (a Versions folder or a version folder); None = auto-detect.
    pub roblox_dir: Option<String>,
    /// Cached allowlist; empty = use the bundled one.
    pub allowlist: Vec<String>,
    pub allowlist_source: String,
    /// Unix seconds of the last successful update/import (0 = never).
    pub allowlist_checked: u64,
    pub last_applied_version: String,
    pub last_applied_dir: String,
    pub last_applied_at: u64,
    /// Version folders we have written to (restored when turned off).
    pub managed_dirs: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            enabled: false,
            preset: Preset::LowEnd,
            values: preset_values(Preset::LowEnd),
            custom_values: BTreeMap::new(),
            roblox_dir: None,
            allowlist: Vec::new(),
            allowlist_source: String::new(),
            allowlist_checked: 0,
            last_applied_version: String::new(),
            last_applied_dir: String::new(),
            last_applied_at: 0,
            managed_dirs: Vec::new(),
        }
    }
}

impl Settings {
    pub fn effective_allowlist(&self) -> Vec<String> {
        if self.allowlist.is_empty() {
            BUNDLED_ALLOWLIST.iter().map(|s| s.to_string()).collect()
        } else {
            self.allowlist.clone()
        }
    }

    pub fn set_allowlist(&mut self, list: Vec<String>, source: &str) {
        self.allowlist = list;
        self.allowlist_source = source.to_string();
        self.allowlist_checked = now_secs();
    }
}

pub fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// "5 min ago" style text for a unix timestamp.
pub fn ago(ts: u64) -> String {
    let s = now_secs().saturating_sub(ts);
    match s {
        0..=59 => "just now".into(),
        60..=3599 => format!("{} min ago", s / 60),
        3600..=86399 => format!("{} h ago", s / 3600),
        _ => format!("{} d ago", s / 86400),
    }
}

// ---------------------------------------------------------------- allowlist

fn b64_decode(s: &str) -> Result<Vec<u8>, String> {
    use base64::alphabet::STANDARD;
    use base64::engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig};
    let e = GeneralPurpose::new(
        &STANDARD,
        GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::Indifferent),
    );
    e.decode(s.trim().trim_matches('"'))
        .map_err(|_| "not valid JSON or base64".to_string())
}

fn names_from_value(v: &Value, depth: u8) -> Result<Vec<String>, String> {
    let strings = |a: &Vec<Value>| {
        a.iter()
            .filter_map(|x| x.as_str().map(str::to_string))
            .collect::<Vec<_>>()
    };
    match v {
        Value::Array(a) => Ok(strings(a)),
        Value::Object(o) => {
            if let Some(Value::Array(a)) = o.get("Allowed") {
                Ok(strings(a))
            } else if let Some(Value::Object(s)) = o.get("applicationSettings") {
                match s.get(ALLOWLIST_KEY) {
                    Some(Value::String(b)) if depth < 2 => names_from_value(&Value::String(b.clone()), depth + 1),
                    _ => Err(format!("{ALLOWLIST_KEY} not found")),
                }
            } else if let Some(Value::String(b)) = o.get(ALLOWLIST_KEY) {
                if depth < 2 {
                    names_from_value(&Value::String(b.clone()), depth + 1)
                } else {
                    Err("nested too deeply".into())
                }
            } else {
                Err("no \"Allowed\" list found".into())
            }
        }
        Value::String(s) if depth < 3 => {
            let bytes = b64_decode(s)?;
            let inner: Value = serde_json::from_slice(&bytes).map_err(|_| "decoded data is not JSON".to_string())?;
            names_from_value(&inner, depth + 1)
        }
        _ => Err("unexpected format".into()),
    }
}

/// Accepts: a JSON array of names, `{"Allowed": [...]}`, Roblox's client-settings JSON, or the raw
/// base64 `DFStringAllowedPublicFlags` value. Only validated flag names are kept; nothing is executed.
pub fn parse_allowlist_text(text: &str) -> Result<Vec<String>, String> {
    let t = text.trim();
    let names = match serde_json::from_str::<Value>(t) {
        Ok(v) => names_from_value(&v, 0)?,
        Err(_) => names_from_value(&Value::String(t.to_string()), 0)?,
    };
    let mut ok: Vec<String> = names.into_iter().filter(|n| valid_flag_name(n)).collect();
    ok.sort();
    ok.dedup();
    if ok.is_empty() {
        return Err("the list contains no usable flag names".into());
    }
    if ok.len() > 2000 {
        return Err("the list is implausibly large".into());
    }
    Ok(ok)
}

/// Downloads Roblox's allowlist over HTTPS (timeout, size cap). Blocking: call from a worker thread.
pub fn fetch_allowlist() -> Result<Vec<String>, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(25)))
        .https_only(true)
        .build()
        .into();
    let mut resp = agent
        .get(ALLOWLIST_URL)
        .header("User-Agent", concat!("RustyClicker/", env!("CARGO_PKG_VERSION")))
        .call()
        .map_err(|e| format!("could not reach Roblox: {e}"))?;
    let body = resp
        .body_mut()
        .with_config()
        .limit(8 * 1024 * 1024)
        .read_to_string()
        .map_err(|e| format!("download failed: {e}"))?;
    let v: Value = serde_json::from_str(&body).map_err(|_| "unexpected reply from Roblox".to_string())?;
    parse_allowlist_text(&v.to_string()).or_else(|_| Err("Roblox's reply had no usable allowlist".to_string()))
}

// ---------------------------------------------------------------- finding Roblox

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Detection {
    /// The Roblox version folder (the one containing the player exe).
    pub dir: Option<PathBuf>,
    pub from_override: bool,
    pub note: Option<String>,
}

pub fn default_roots() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Some(l) = std::env::var_os("LOCALAPPDATA") {
        v.push(PathBuf::from(l).join("Roblox").join("Versions"));
    }
    for k in ["ProgramFiles(x86)", "ProgramFiles"] {
        if let Some(p) = std::env::var_os(k) {
            v.push(PathBuf::from(p).join("Roblox").join("Versions"));
        }
    }
    v
}

fn has_player(dir: &Path) -> bool {
    dir.join(PLAYER_EXE).is_file()
}

/// Version folders directly under `root` that contain the player exe, newest first.
pub fn version_dirs(root: &Path) -> Vec<PathBuf> {
    let mut found: Vec<(SystemTime, PathBuf)> = std::fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| has_player(p))
        .map(|p| {
            let t = std::fs::metadata(p.join(PLAYER_EXE))
                .and_then(|m| m.modified())
                .unwrap_or(UNIX_EPOCH);
            (t, p)
        })
        .collect();
    found.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
    found.into_iter().map(|(_, p)| p).collect()
}

/// Turns whatever folder the user picked into what we store: a Versions folder (so new versions are
/// followed automatically) or a single portable version folder. None = no Roblox player in there.
pub fn normalise_choice(picked: &Path) -> Option<PathBuf> {
    if has_player(picked) {
        return match picked.parent() {
            Some(p) if p.file_name().is_some_and(|n| n.eq_ignore_ascii_case("Versions")) => {
                Some(p.to_path_buf())
            }
            _ => Some(picked.to_path_buf()),
        };
    }
    if !version_dirs(picked).is_empty() {
        return Some(picked.to_path_buf());
    }
    let v = picked.join("Versions");
    (!version_dirs(&v).is_empty()).then_some(v)
}

fn newest_in(dir: &Path) -> Option<PathBuf> {
    if has_player(dir) {
        Some(dir.to_path_buf())
    } else {
        version_dirs(dir).into_iter().next()
    }
}

pub fn resolve(override_dir: Option<&str>, roots: &[PathBuf]) -> Detection {
    let mut note = None;
    if let Some(o) = override_dir.filter(|s| !s.trim().is_empty()) {
        match newest_in(Path::new(o)) {
            Some(d) => {
                return Detection {
                    dir: Some(d),
                    from_override: true,
                    note: None,
                };
            }
            None => note = Some("The chosen folder has no Roblox player; using auto-detect.".to_string()),
        }
    }
    let newest = roots
        .iter()
        .filter_map(|r| newest_in(r))
        .max_by_key(|d| {
            std::fs::metadata(d.join(PLAYER_EXE))
                .and_then(|m| m.modified())
                .unwrap_or(UNIX_EPOCH)
        });
    Detection {
        dir: newest,
        from_override: false,
        note,
    }
}

/// Roblox version for display: the exe's file version, else the folder name (version-<hash>).
pub fn roblox_version(dir: &Path) -> String {
    file_version(&dir.join(PLAYER_EXE)).unwrap_or_else(|| {
        dir.file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    })
}

fn file_version(exe: &Path) -> Option<String> {
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::Storage::FileSystem::{
        GetFileVersionInfoSizeW, GetFileVersionInfoW, VS_FIXEDFILEINFO, VerQueryValueW,
    };
    use windows::core::{PCWSTR, w};
    let wide: Vec<u16> = exe.as_os_str().encode_wide().chain(Some(0)).collect();
    unsafe {
        let size = GetFileVersionInfoSizeW(PCWSTR(wide.as_ptr()), None);
        if size == 0 {
            return None;
        }
        let mut buf = vec![0u8; size as usize];
        GetFileVersionInfoW(PCWSTR(wide.as_ptr()), None, size, buf.as_mut_ptr().cast()).ok()?;
        let mut p: *mut core::ffi::c_void = std::ptr::null_mut();
        let mut len = 0u32;
        if !VerQueryValueW(buf.as_ptr().cast(), w!("\\"), &mut p, &mut len).as_bool()
            || p.is_null()
            || (len as usize) < std::mem::size_of::<VS_FIXEDFILEINFO>()
        {
            return None;
        }
        let fi = &*(p as *const VS_FIXEDFILEINFO);
        Some(format!(
            "{}.{}.{}.{}",
            fi.dwFileVersionMS >> 16,
            fi.dwFileVersionMS & 0xFFFF,
            fi.dwFileVersionLS >> 16,
            fi.dwFileVersionLS & 0xFFFF
        ))
    }
}

/// Read-only process list check; never touches the Roblox process.
pub fn roblox_running() -> bool {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
    };
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return false;
        };
        let mut e = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut found = false;
        let mut ok = Process32FirstW(snap, &mut e).is_ok();
        while ok {
            let n = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(e.szExeFile.len());
            if String::from_utf16_lossy(&e.szExeFile[..n]).eq_ignore_ascii_case(PLAYER_EXE) {
                found = true;
                break;
            }
            ok = Process32NextW(snap, &mut e).is_ok();
        }
        let _ = CloseHandle(snap);
        found
    }
}

// ---------------------------------------------------------------- apply / restore

#[derive(Serialize, Deserialize, Default, Debug)]
struct State {
    managed: Vec<String>,
    created_file: bool,
    created_dir: bool,
}

#[derive(Debug, Default, PartialEq)]
pub struct ApplyReport {
    /// The file on disk was changed (a Roblox restart is needed to pick it up).
    pub changed: bool,
    /// The untouched original was copied to the backup file during this call.
    pub backed_up: bool,
    /// Flags that were not written (not allowlisted, out of range or conflicting).
    pub skipped: Vec<String>,
}

#[derive(Debug, PartialEq)]
pub enum RestoreKind {
    NothingToRestore,
    OriginalRestored,
    FlagsRemoved,
    FileDeleted,
}

struct Paths {
    dir: PathBuf,
    file: PathBuf,
    backup: PathBuf,
    state: PathBuf,
}

fn paths(version_dir: &Path) -> Paths {
    let dir = version_dir.join(SETTINGS_DIR);
    Paths {
        file: dir.join(SETTINGS_FILE),
        backup: dir.join(format!("{SETTINGS_FILE}{BACKUP_SUFFIX}")),
        state: dir.join(format!("{SETTINGS_FILE}{STATE_SUFFIX}")),
        dir,
    }
}

fn io_err(what: &str, p: &Path, e: std::io::Error) -> String {
    let hint = match e.kind() {
        std::io::ErrorKind::PermissionDenied => " (permission denied: read-only folder or run as administrator)",
        _ => "",
    };
    format!("Could not {what} {}: {e}{hint}", p.display())
}

fn read_text(p: &Path) -> Result<Option<String>, String> {
    match std::fs::read_to_string(p) {
        Ok(s) => Ok(Some(s)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(io_err("read", p, e)),
    }
}

fn parse_object(text: Option<&str>) -> Map<String, Value> {
    match text.map(|t| serde_json::from_str::<Value>(t.trim_start_matches('\u{feff}'))) {
        Some(Ok(Value::Object(o))) => o,
        _ => Map::new(),
    }
}

fn read_state(p: &Path) -> Option<State> {
    serde_json::from_str(&std::fs::read_to_string(p).ok()?).ok()
}

fn write_atomic(p: &Path, text: &str) -> Result<(), String> {
    let tmp = p.with_extension("rusty-tmp");
    std::fs::write(&tmp, text).map_err(|e| io_err("write", &tmp, e))?;
    std::fs::rename(&tmp, p).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        io_err("replace", p, e)
    })
}

/// Splits the desired set into what may be written and what is skipped (with the reason).
pub fn filter_desired(
    desired: &BTreeMap<String, FlagValue>,
    allow: &[String],
) -> (BTreeMap<String, FlagValue>, Vec<String>) {
    let mut ok = BTreeMap::new();
    let mut skipped = Vec::new();
    for (k, v) in desired {
        if !allow.iter().any(|a| a == k) {
            skipped.push(format!("{k}: not on Roblox's allowlist"));
        } else if let Err(e) = validate(k, v) {
            skipped.push(e);
        } else {
            ok.insert(k.clone(), *v);
        }
    }
    let mut chosen = false;
    for n in EXCLUSIVE_GRAPHICS {
        if ok.get(n) == Some(&FlagValue::Bool(true)) {
            if chosen {
                ok.remove(n);
                skipped.push(format!("{n}: only one graphics API can be preferred"));
            }
            chosen = true;
        }
    }
    if let (Some(FlagValue::Int(lo)), Some(FlagValue::Int(hi))) = (
        ok.get("FIntFRMMinGrassDistance").copied(),
        ok.get("FIntFRMMaxGrassDistance").copied(),
    ) {
        if lo > hi {
            ok.remove("FIntFRMMinGrassDistance");
            skipped.push("FIntFRMMinGrassDistance: min grass distance is above the max".into());
        }
    }
    (ok, skipped)
}

/// Merges the desired flags into the version folder's ClientAppSettings.json.
/// The first time, the untouched original is copied to `ClientAppSettings.json.rusty-backup`.
/// Flags we don't manage are never changed.
pub fn apply(
    version_dir: &Path,
    desired: &BTreeMap<String, FlagValue>,
    allow: &[String],
) -> Result<ApplyReport, String> {
    let p = paths(version_dir);
    let (accepted, skipped) = filter_desired(desired, allow);
    let existing = read_text(&p.file)?;
    let prior = read_state(&p.state);
    let first = prior.is_none();
    let mut report = ApplyReport {
        skipped,
        ..Default::default()
    };

    let mut state = prior.unwrap_or_else(|| State {
        managed: Vec::new(),
        created_file: existing.is_none(),
        created_dir: !p.dir.exists(),
    });
    if first {
        std::fs::create_dir_all(&p.dir).map_err(|e| io_err("create", &p.dir, e))?;
        if existing.is_some() && !p.backup.exists() {
            std::fs::copy(&p.file, &p.backup).map_err(|e| io_err("back up to", &p.backup, e))?;
            report.backed_up = true;
        }
    }

    let original = parse_object(read_text(&p.backup)?.as_deref());
    let mut map = parse_object(existing.as_deref());
    for old in state.managed.iter().filter(|k| !accepted.contains_key(*k)) {
        match original.get(old) {
            Some(v) => map.insert(old.clone(), v.clone()),
            None => map.remove(old),
        };
    }
    for (k, v) in &accepted {
        map.insert(k.clone(), v.to_json());
    }
    let managed: Vec<String> = accepted.keys().cloned().collect();

    let same_content = existing.is_some() && parse_object(existing.as_deref()) == map;
    if same_content && !first && state.managed == managed {
        return Ok(report);
    }
    if !same_content {
        let text = serde_json::to_string_pretty(&Value::Object(map)).map_err(|e| e.to_string())?;
        write_atomic(&p.file, &text)?;
        report.changed = true;
    }
    state.managed = managed;
    let s = serde_json::to_string_pretty(&state).map_err(|e| e.to_string())?;
    write_atomic(&p.state, &s)?;
    Ok(report)
}

/// Puts the original file back: the backup if there is one, otherwise our flags are removed
/// (and the file deleted if we created it and nothing else is in it).
pub fn restore(version_dir: &Path) -> Result<RestoreKind, String> {
    let p = paths(version_dir);
    let state = read_state(&p.state);
    let has_backup = p.backup.is_file();
    if state.is_none() && !has_backup {
        return Ok(RestoreKind::NothingToRestore);
    }
    let state = state.unwrap_or_default();
    let kind;
    if has_backup {
        std::fs::copy(&p.backup, &p.file).map_err(|e| io_err("restore", &p.file, e))?;
        let _ = std::fs::remove_file(&p.backup);
        kind = RestoreKind::OriginalRestored;
    } else {
        let text = read_text(&p.file)?;
        let mut map = parse_object(text.as_deref());
        for k in &state.managed {
            map.remove(k);
        }
        if map.is_empty() && (state.created_file || text.is_none()) {
            if text.is_some() {
                std::fs::remove_file(&p.file).map_err(|e| io_err("delete", &p.file, e))?;
            }
            kind = RestoreKind::FileDeleted;
        } else {
            let t = serde_json::to_string_pretty(&Value::Object(map)).map_err(|e| e.to_string())?;
            write_atomic(&p.file, &t)?;
            kind = RestoreKind::FlagsRemoved;
        }
    }
    let _ = std::fs::remove_file(&p.state);
    if state.created_dir {
        let _ = std::fs::remove_dir(&p.dir); // only succeeds when empty
    }
    Ok(kind)
}

/// True if this version folder holds our state or backup (i.e. there is something to restore).
pub fn is_managed(version_dir: &Path) -> bool {
    let p = paths(version_dir);
    p.state.is_file() || p.backup.is_file()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn allow() -> Vec<String> {
        BUNDLED_ALLOWLIST.iter().map(|s| s.to_string()).collect()
    }

    fn fake_version(root: &Path, name: &str) -> PathBuf {
        let d = root.join(name);
        fs::create_dir_all(&d).unwrap();
        fs::write(d.join(PLAYER_EXE), b"x").unwrap();
        d
    }

    fn want(items: &[(&str, FlagValue)]) -> BTreeMap<String, FlagValue> {
        items.iter().map(|(k, v)| (k.to_string(), *v)).collect()
    }

    #[test]
    fn first_apply_backs_up_merges_and_restores_exactly() {
        let t = tempfile::tempdir().unwrap();
        let v = fake_version(t.path(), "version-a");
        let cs = v.join(SETTINGS_DIR);
        fs::create_dir_all(&cs).unwrap();
        let original = "{ \"FFlagUserThing\": true,\n  \"FIntDebugForceMSAASamples\": 8 }";
        fs::write(cs.join(SETTINGS_FILE), original).unwrap();

        let d = want(&[
            ("FIntDebugForceMSAASamples", FlagValue::Int(1)),
            ("FFlagDebugSkyGray", FlagValue::Bool(true)),
            ("FFlagNotAllowlisted", FlagValue::Bool(true)),
        ]);
        let r = apply(&v, &d, &allow()).unwrap();
        assert!(r.changed && r.backed_up);
        assert_eq!(r.skipped.len(), 1);
        let backup = cs.join("ClientAppSettings.json.rusty-backup");
        assert_eq!(fs::read_to_string(&backup).unwrap(), original);

        let now: Value = serde_json::from_str(&fs::read_to_string(cs.join(SETTINGS_FILE)).unwrap()).unwrap();
        assert_eq!(now["FFlagUserThing"], true); // unmanaged flag kept
        assert_eq!(now["FIntDebugForceMSAASamples"], 1);
        assert_eq!(now["FFlagDebugSkyGray"], true);
        assert!(now.get("FFlagNotAllowlisted").is_none());

        // Re-applying is a no-op and never overwrites the pristine backup.
        let r2 = apply(&v, &d, &allow()).unwrap();
        assert!(!r2.changed && !r2.backed_up);
        assert_eq!(fs::read_to_string(&backup).unwrap(), original);

        assert_eq!(restore(&v).unwrap(), RestoreKind::OriginalRestored);
        assert_eq!(fs::read_to_string(cs.join(SETTINGS_FILE)).unwrap(), original);
        assert!(!backup.exists() && !is_managed(&v));
        assert_eq!(restore(&v).unwrap(), RestoreKind::NothingToRestore);
    }

    #[test]
    fn no_original_means_restore_deletes_what_we_created() {
        let t = tempfile::tempdir().unwrap();
        let v = fake_version(t.path(), "version-a");
        let d = want(&[("FFlagDebugSkyGray", FlagValue::Bool(true))]);
        let r = apply(&v, &d, &allow()).unwrap();
        assert!(r.changed && !r.backed_up);
        assert!(v.join(SETTINGS_DIR).join(SETTINGS_FILE).is_file());
        assert_eq!(restore(&v).unwrap(), RestoreKind::FileDeleted);
        assert!(!v.join(SETTINGS_DIR).exists());
    }

    #[test]
    fn dropping_a_managed_flag_restores_the_original_value_and_changes_are_applied() {
        let t = tempfile::tempdir().unwrap();
        let v = fake_version(t.path(), "version-a");
        let cs = v.join(SETTINGS_DIR);
        fs::create_dir_all(&cs).unwrap();
        fs::write(cs.join(SETTINGS_FILE), r#"{"FIntDebugForceMSAASamples": 8}"#).unwrap();
        apply(&v, &want(&[("FIntDebugForceMSAASamples", FlagValue::Int(1)), ("FFlagDebugSkyGray", FlagValue::Bool(true))]), &allow()).unwrap();
        let r = apply(&v, &want(&[("FFlagDebugSkyGray", FlagValue::Bool(false))]), &allow()).unwrap();
        assert!(r.changed);
        let now: Value = serde_json::from_str(&fs::read_to_string(cs.join(SETTINGS_FILE)).unwrap()).unwrap();
        assert_eq!(now["FIntDebugForceMSAASamples"], 8);
        assert_eq!(now["FFlagDebugSkyGray"], false);
    }

    #[test]
    fn invalid_and_conflicting_values_are_skipped() {
        let d = want(&[
            ("DFIntTextureQualityOverride", FlagValue::Int(9)),
            ("FIntDebugForceMSAASamples", FlagValue::Int(3)),
            ("FFlagDebugSkyGray", FlagValue::Int(1)),
            ("FFlagDebugGraphicsPreferD3D11", FlagValue::Bool(true)),
            ("FFlagDebugGraphicsPreferVulkan", FlagValue::Bool(true)),
            ("FIntFRMMinGrassDistance", FlagValue::Int(300)),
            ("FIntFRMMaxGrassDistance", FlagValue::Int(100)),
        ]);
        let (ok, skipped) = filter_desired(&d, &allow());
        assert_eq!(skipped.len(), 5);
        assert!(ok.contains_key("FFlagDebugGraphicsPreferD3D11"));
        assert!(!ok.contains_key("FFlagDebugGraphicsPreferVulkan"));
        assert!(ok.contains_key("FIntFRMMaxGrassDistance"));
    }

    #[test]
    fn read_only_file_is_a_readable_error_and_nothing_is_lost() {
        let t = tempfile::tempdir().unwrap();
        let v = fake_version(t.path(), "version-a");
        // A directory where the file should be makes every read/write fail the same way a lock would.
        fs::create_dir_all(v.join(SETTINGS_DIR).join(SETTINGS_FILE)).unwrap();
        let e = apply(&v, &want(&[("FFlagDebugSkyGray", FlagValue::Bool(true))]), &allow()).unwrap_err();
        assert!(e.contains("Could not"));
    }

    #[test]
    fn allowlist_parsing_accepts_known_shapes_and_rejects_junk() {
        let names = r#"["FFlagDebugSkyGray","DFIntTextureQualityOverride","FStringNope","bad name","FFlagDebugSkyGray"]"#;
        assert_eq!(
            parse_allowlist_text(names).unwrap(),
            vec!["DFIntTextureQualityOverride", "FFlagDebugSkyGray"]
        );
        let inner = r#"{"Signature":"abc","Allowed":["FFlagDebugSkyGray"]}"#;
        let b64 = base64::engine::general_purpose::STANDARD.encode(inner);
        assert_eq!(parse_allowlist_text(&b64).unwrap(), vec!["FFlagDebugSkyGray"]);
        let wrapped = format!(r#"{{"applicationSettings":{{"{ALLOWLIST_KEY}":"{b64}"}}}}"#);
        assert_eq!(parse_allowlist_text(&wrapped).unwrap(), vec!["FFlagDebugSkyGray"]);
        assert!(parse_allowlist_text("[]").is_err());
        assert!(parse_allowlist_text("hello there").is_err());
        assert!(parse_allowlist_text(r#"["FStringOnly"]"#).is_err());
    }

    #[test]
    fn bundled_data_is_consistent() {
        for n in BUNDLED_ALLOWLIST {
            assert!(valid_flag_name(n), "{n}");
        }
        for d in FLAGS {
            assert!(BUNDLED_ALLOWLIST.contains(&d.name), "{} missing from allowlist", d.name);
        }
        for p in [Preset::LowEnd, Preset::Balanced, Preset::Quality] {
            let (ok, skipped) = filter_desired(&preset_values(p), &allow());
            assert!(skipped.is_empty(), "{p:?}: {skipped:?}");
            assert!(!ok.is_empty());
        }
        // Old config files without these fields load with the feature off.
        let c: crate::config::Config = serde_json::from_str(r#"{"cps": 5}"#).unwrap();
        assert!(!c.fflags.enabled);
    }

    #[test]
    fn detection_prefers_newest_version_and_normalises_choices() {
        let t = tempfile::tempdir().unwrap();
        let versions = t.path().join("Roblox").join("Versions");
        let old = fake_version(&versions, "version-old");
        std::thread::sleep(Duration::from_millis(30));
        let new = fake_version(&versions, "version-new");
        fs::create_dir_all(versions.join("version-empty")).unwrap();
        assert_eq!(version_dirs(&versions), vec![new.clone(), old.clone()]);
        let det = resolve(None, std::slice::from_ref(&versions));
        assert_eq!(det.dir, Some(new.clone()));
        assert!(resolve(None, &[t.path().join("nope")]).dir.is_none());
        // Picking a version folder stores its Versions parent so updates are followed.
        assert_eq!(normalise_choice(&old), Some(versions.clone()));
        assert_eq!(normalise_choice(&t.path().join("Roblox")), Some(versions.clone()));
        assert_eq!(normalise_choice(t.path()), None);
        let o = resolve(Some(versions.to_str().unwrap()), &[]);
        assert!(o.from_override && o.dir == Some(new));
        let bad = resolve(Some("C:\\definitely\\missing"), &[]);
        assert!(bad.dir.is_none() && bad.note.is_some());
    }
}
