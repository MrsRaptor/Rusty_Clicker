//! UI and background plumbing for the "Roblox FFlags" tab.

use crate::fflags::{self, Detection, FlagValue, Kind, Preset, RestoreKind};
use crate::{App, Palette};
use eframe::egui::{self, Color32, CornerRadius, Margin, RichText};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};

/// Re-check Roblox's version folder / the file on disk this often while enabled (cheap: a few stats).
const TICK: Duration = Duration::from_secs(45);
/// Wait for edits to settle before writing the file (slider drags).
const DEBOUNCE: Duration = Duration::from_millis(500);
const RUNNING_CHECK: Duration = Duration::from_secs(5);
const ALLOWLIST_MAX_AGE_SECS: u64 = 24 * 3600;
const IMPORTED: &str = "Imported file";
const ONLINE: &str = "Roblox client settings (online)";

type Sig = (bool, BTreeMap<String, FlagValue>, Option<String>, u64);

pub struct Runtime {
    detection: Detection,
    version: String,
    dir_managed: bool,
    running: bool,
    last_running_check: Instant,
    /// Some(true) = Roblox was running when flags changed, Some(false) = it was not.
    pending_restart: Option<bool>,
    msg: Option<(bool, String)>,
    skipped: Vec<String>,
    search: String,
    applied_sig: Sig,
    prev_sig: Sig,
    last_edit: Instant,
    last_tick: Option<Instant>,
    allow_rx: Option<Receiver<Result<Vec<String>, String>>>,
    allow_next_auto: Instant,
    browse_rx: Option<Receiver<Option<PathBuf>>>,
    import_rx: Option<Receiver<Option<PathBuf>>>,
}

impl Runtime {
    pub fn new(cfg: &crate::config::Config) -> Self {
        let sig = sig_of(&cfg.fflags);
        let mut rt = Self {
            detection: Detection::default(),
            version: String::new(),
            dir_managed: false,
            running: false,
            last_running_check: Instant::now(),
            pending_restart: None,
            msg: None,
            skipped: Vec::new(),
            search: String::new(),
            applied_sig: sig.clone(),
            prev_sig: sig,
            last_edit: Instant::now(),
            last_tick: None,
            allow_rx: None,
            allow_next_auto: Instant::now(),
            browse_rx: None,
            import_rx: None,
        };
        rt.refresh_detection(&cfg.fflags);
        rt
    }

    fn refresh_detection(&mut self, s: &fflags::Settings) {
        let det = fflags::resolve(s.roblox_dir.as_deref(), &fflags::default_roots());
        self.version = det.dir.as_deref().map(fflags::roblox_version).unwrap_or_default();
        self.dir_managed = det.dir.as_deref().is_some_and(fflags::is_managed);
        self.detection = det;
    }

    fn info(&mut self, t: impl Into<String>) {
        self.msg = Some((false, t.into()));
    }

    fn error(&mut self, t: impl Into<String>) {
        self.msg = Some((true, t.into()));
    }
}

fn sig_of(s: &fflags::Settings) -> Sig {
    (s.enabled, s.values.clone(), s.roblox_dir.clone(), s.allowlist_checked)
}

fn default_value(name: &str) -> FlagValue {
    let preset = fflags::def_for(name).and_then(|d| d.presets.iter().flatten().next().copied());
    match fflags::kind_for(name) {
        Kind::Bool => FlagValue::Bool(preset.map(|v| v != 0).unwrap_or(true)),
        Kind::Int { min, .. } => FlagValue::Int(preset.unwrap_or(min)),
        Kind::Choice(c) => FlagValue::Int(preset.unwrap_or(c[0])),
    }
}

fn pick_folder(start: Option<&Path>) -> Receiver<Option<PathBuf>> {
    let (tx, rx) = channel();
    let start = start.map(Path::to_path_buf);
    std::thread::spawn(move || {
        let mut d = rfd::FileDialog::new().set_title("Select the Roblox folder (Versions or version-...)");
        if let Some(s) = start.filter(|s| s.exists()) {
            d = d.set_directory(s);
        }
        let _ = tx.send(d.pick_folder());
    });
    rx
}

fn pick_json() -> Receiver<Option<PathBuf>> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let _ = tx.send(
            rfd::FileDialog::new()
                .set_title("Import allowlist (JSON)")
                .add_filter("JSON / text", &["json", "txt"])
                .pick_file(),
        );
    });
    rx
}

impl App {
    /// Called every frame: cheap unless a poll interval has elapsed or the settings changed.
    pub(crate) fn ff_tick(&mut self, ctx: &egui::Context) {
        let now = Instant::now();
        self.ff_poll_channels();

        if (self.cfg.fflags.enabled || self.ff.pending_restart.is_some() || self.tab == crate::Tab::Roblox)
            && now.duration_since(self.ff.last_running_check) >= RUNNING_CHECK
        {
            self.ff.last_running_check = now;
            self.ff.running = fflags::roblox_running();
            self.ff.pending_restart = match (self.ff.pending_restart, self.ff.running) {
                (Some(true), false) => Some(false),
                (Some(false), true) => None,
                (other, _) => other,
            };
        }

        let sig = sig_of(&self.cfg.fflags);
        if sig != self.ff.prev_sig {
            self.ff.prev_sig = sig.clone();
            self.ff.last_edit = now;
        }
        let due = self.cfg.fflags.enabled && self.ff.last_tick.is_none_or(|t| now.duration_since(t) >= TICK);
        if (sig != self.ff.applied_sig && now.duration_since(self.ff.last_edit) >= DEBOUNCE) || due {
            self.ff.last_tick = Some(now);
            self.ff_reconcile();
        }

        let f = &self.cfg.fflags;
        let stale = f.allowlist_checked == 0 || fflags::now_secs().saturating_sub(f.allowlist_checked) > ALLOWLIST_MAX_AGE_SECS;
        if f.enabled && f.allowlist_source != IMPORTED && stale && self.ff.allow_rx.is_none() && now >= self.ff.allow_next_auto {
            self.ff_check_allowlist(ctx);
        }
        if self.ff.allow_rx.is_some() || self.ff.browse_rx.is_some() || self.ff.import_rx.is_some() {
            ctx.request_repaint_after(Duration::from_millis(150));
        }
    }

    fn ff_poll_channels(&mut self) {
        if let Some(rx) = self.ff.allow_rx.take() {
            match rx.try_recv() {
                Err(TryRecvError::Empty) => self.ff.allow_rx = Some(rx),
                Err(TryRecvError::Disconnected) => {}
                Ok(Ok(list)) => {
                    let n = list.len();
                    self.cfg.fflags.set_allowlist(list, ONLINE);
                    self.ff.info(format!("Allowlist updated from Roblox: {n} flags."));
                }
                Ok(Err(e)) => {
                    self.ff.allow_next_auto = Instant::now() + Duration::from_secs(3600);
                    self.ff.error(format!("Allowlist check failed ({e}). Using the saved list."));
                }
            }
        }
        if let Some(rx) = self.ff.browse_rx.take() {
            match rx.try_recv() {
                Err(TryRecvError::Empty) => self.ff.browse_rx = Some(rx),
                Err(TryRecvError::Disconnected) | Ok(None) => {}
                Ok(Some(p)) => match fflags::normalise_choice(&p) {
                    Some(dir) => {
                        self.cfg.fflags.roblox_dir = Some(dir.to_string_lossy().into_owned());
                        self.ff.info("Roblox folder set.");
                    }
                    None => self.ff.error(
                        "No Roblox player was found in that folder. Pick the Roblox\\Versions folder or a version-... folder inside it.",
                    ),
                },
            }
        }
        if let Some(rx) = self.ff.import_rx.take() {
            match rx.try_recv() {
                Err(TryRecvError::Empty) => self.ff.import_rx = Some(rx),
                Err(TryRecvError::Disconnected) | Ok(None) => {}
                Ok(Some(p)) => {
                    let big = std::fs::metadata(&p).map(|m| m.len() > 8 * 1024 * 1024).unwrap_or(true);
                    let parsed = if big {
                        Err("file is too large or unreadable".to_string())
                    } else {
                        std::fs::read_to_string(&p)
                            .map_err(|e| e.to_string())
                            .and_then(|t| fflags::parse_allowlist_text(&t))
                    };
                    match parsed {
                        Ok(list) => {
                            let n = list.len();
                            self.cfg.fflags.set_allowlist(list, IMPORTED);
                            self.ff.info(format!("Imported allowlist with {n} flags."));
                        }
                        Err(e) => self.ff.error(format!("Import failed: {e}")),
                    }
                }
            }
        }
    }

    fn ff_check_allowlist(&mut self, ctx: &egui::Context) {
        if self.ff.allow_rx.is_some() {
            return;
        }
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(fflags::fetch_allowlist());
            ctx.request_repaint();
        });
        self.ff.allow_rx = Some(rx);
    }

    /// Brings the Roblox install in line with the settings (apply, or restore when turned off).
    fn ff_reconcile(&mut self) {
        self.ff.applied_sig = sig_of(&self.cfg.fflags);
        self.ff.refresh_detection(&self.cfg.fflags);
        if !self.cfg.fflags.enabled {
            self.ff_restore_all();
            return;
        }
        let Some(dir) = self.ff.detection.dir.clone() else {
            return;
        };
        let allow = self.cfg.fflags.effective_allowlist();
        match fflags::apply(&dir, &self.cfg.fflags.values, &allow) {
            Ok(rep) => {
                let dir_s = dir.to_string_lossy().into_owned();
                let new_version = !self.cfg.fflags.last_applied_dir.is_empty() && self.cfg.fflags.last_applied_dir != dir_s;
                let f = &mut self.cfg.fflags;
                if !f.managed_dirs.contains(&dir_s) {
                    f.managed_dirs.push(dir_s.clone());
                }
                f.managed_dirs.retain(|d| Path::new(d).exists());
                if rep.changed || f.last_applied_dir != dir_s {
                    f.last_applied_dir = dir_s;
                    f.last_applied_version = self.ff.version.clone();
                    f.last_applied_at = fflags::now_secs();
                }
                self.ff.dir_managed = true;
                self.ff.skipped = rep.skipped;
                if rep.changed {
                    self.ff.pending_restart = Some(fflags::roblox_running());
                    let lead = if new_version { "New Roblox version found. " } else { "" };
                    let bk = if rep.backed_up { " Original settings backed up." } else { "" };
                    self.ff.info(format!("{lead}Flags applied.{bk}"));
                }
            }
            Err(e) => self.ff.error(e),
        }
    }

    fn ff_restore_all(&mut self) {
        let mut dirs: Vec<PathBuf> = self.cfg.fflags.managed_dirs.iter().map(PathBuf::from).collect();
        if let Some(d) = self.ff.detection.dir.clone() {
            if !dirs.contains(&d) && fflags::is_managed(&d) {
                dirs.push(d);
            }
        }
        let (mut changed, mut errors, mut keep) = (0, Vec::new(), Vec::new());
        for d in dirs.into_iter().filter(|d| d.exists()) {
            match fflags::restore(&d) {
                Ok(RestoreKind::NothingToRestore) => {}
                Ok(_) => changed += 1,
                Err(e) => {
                    errors.push(e);
                    keep.push(d.to_string_lossy().into_owned());
                }
            }
        }
        self.cfg.fflags.managed_dirs = keep;
        self.ff.dir_managed = self.ff.detection.dir.as_deref().is_some_and(fflags::is_managed);
        self.ff.skipped.clear();
        if changed > 0 {
            self.ff.pending_restart = Some(fflags::roblox_running());
        }
        if !errors.is_empty() {
            self.ff.error(errors.join("  "));
        } else if changed > 0 {
            self.ff.info("Original Roblox settings restored.");
        }
    }

    fn ff_select_preset(&mut self, p: Preset) {
        let f = &mut self.cfg.fflags;
        if f.preset == Preset::Custom {
            f.custom_values = f.values.clone();
        }
        f.preset = p;
        f.values = match p {
            Preset::Custom if !f.custom_values.is_empty() => f.custom_values.clone(),
            Preset::Custom => f.values.clone(),
            other => fflags::preset_values(other),
        };
    }

    pub(crate) fn roblox_tab(&mut self, ui: &mut egui::Ui, p: &Palette) {
        let ctx = ui.ctx().clone();
        let values_before = self.cfg.fflags.values.clone();
        let warn = Color32::from_rgb(230, 160, 50);

        Self::section(ui, p, "Roblox FFlags", |ui| {
            ui.checkbox(&mut self.cfg.fflags.enabled, "Enable Roblox FFlags");
            ui.label(
                RichText::new("Writes your chosen settings into Roblox's ClientAppSettings.json so a low-end PC may run Roblox better. Only a JSON file is edited; Roblox itself is never touched. Turning this off restores your original file. No FPS gain is guaranteed.")
                    .small()
                    .color(p.muted),
            );
        });

        if let Some(was_running) = self.ff.pending_restart {
            let text = if was_running {
                "Restart Roblox for changes to take effect. Roblox is running now: close it fully and start it again."
            } else {
                "Restart Roblox for changes to take effect. Roblox is not running; they apply the next time it starts."
            };
            egui::Frame::new()
                .fill(super::lerp(p.bg, warn, 0.25))
                .stroke(egui::Stroke::new(1.0, warn))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::same(10))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new(text).strong().color(warn));
                    if ui.small_button("Dismiss").clicked() {
                        self.ff.pending_restart = None;
                    }
                });
        }
        if let Some((is_err, text)) = self.ff.msg.clone() {
            let col = if is_err { Color32::from_rgb(235, 90, 100) } else { p.muted };
            ui.label(RichText::new(text).small().color(col));
        }
        if !self.ff.skipped.is_empty() {
            ui.label(
                RichText::new(format!("Not applied: {}", self.ff.skipped.join("; ")))
                    .small()
                    .color(warn),
            );
        }

        Self::section(ui, p, "Roblox folder", |ui| {
            let det = self.ff.detection.clone();
            ui.horizontal(|ui| {
                ui.label("Status");
                let (t, c) = if det.dir.is_some() {
                    ("FOUND", Color32::from_rgb(80, 200, 120))
                } else {
                    ("NOT FOUND", Color32::from_rgb(235, 90, 100))
                };
                ui.label(RichText::new(t).strong().color(c));
            });
            match &det.dir {
                Some(d) => {
                    ui.label(RichText::new(d.display().to_string()).monospace().small());
                    let how = if det.from_override { "chosen folder" } else { "auto-detected newest" };
                    ui.label(
                        RichText::new(format!("Roblox version {} ({how})", self.ff.version))
                            .small()
                            .color(p.muted),
                    );
                }
                None => {
                    ui.label(
                        RichText::new("No Roblox install found. Use Browse to pick the folder (for example %LOCALAPPDATA%\\Roblox\\Versions).")
                            .small()
                            .color(p.muted),
                    );
                }
            }
            if let Some(n) = &det.note {
                ui.label(RichText::new(n).small().color(warn));
            }
            ui.horizontal_wrapped(|ui| {
                if ui.button("Browse...").clicked() && self.ff.browse_rx.is_none() {
                    let start = det.dir.as_ref().and_then(|d| d.parent()).map(Path::to_path_buf);
                    self.ff.browse_rx = Some(pick_folder(start.as_deref()));
                }
                if self.cfg.fflags.roblox_dir.is_some() && ui.button("Use auto-detect").clicked() {
                    self.cfg.fflags.roblox_dir = None;
                }
                if ui.button("Rescan").clicked() {
                    let s = self.cfg.fflags.clone();
                    self.ff.refresh_detection(&s);
                }
            });
            let f = &self.cfg.fflags;
            if f.last_applied_at > 0 {
                ui.label(
                    RichText::new(format!(
                        "Last applied: {} (Roblox {})",
                        fflags::ago(f.last_applied_at),
                        f.last_applied_version
                    ))
                    .small()
                    .color(p.muted),
                );
            }
            if !f.managed_dirs.is_empty() || self.ff.dir_managed {
                if ui
                    .button("Restore original (turns off)")
                    .on_hover_text("Puts back the Roblox settings file as it was before this app changed it")
                    .clicked()
                {
                    self.cfg.fflags.enabled = false;
                    self.ff_restore_all();
                    self.ff.applied_sig = sig_of(&self.cfg.fflags);
                }
            }
        });

        Self::section(ui, p, "Preset", |ui| {
            ui.horizontal_wrapped(|ui| {
                for pr in Preset::ALL {
                    let sel = self.cfg.fflags.preset == pr;
                    let txt = RichText::new(pr.name()).color(if sel { Color32::WHITE } else { p.text });
                    let b = egui::Button::new(txt).fill(if sel { p.a } else { p.card_hi });
                    if ui.add_sized([96.0, 28.0], b).clicked() && !sel {
                        self.ff_select_preset(pr);
                    }
                }
            });
            ui.label(
                RichText::new("Presets are conservative starting points, not measured results. Editing any flag below switches to Custom.")
                    .small()
                    .color(p.muted),
            );
        });

        self.flags_editor(ui, p);

        if self.cfg.fflags.values != values_before && self.cfg.fflags.preset != Preset::Custom {
            self.cfg.fflags.preset = Preset::Custom;
        }
        if self.cfg.fflags.preset == Preset::Custom && self.cfg.fflags.values != values_before {
            self.cfg.fflags.custom_values = self.cfg.fflags.values.clone();
        }

        Self::section(ui, p, "Allowlist", |ui| {
            let f = &self.cfg.fflags;
            let (source, when) = if f.allowlist.is_empty() {
                (
                    "bundled list".to_string(),
                    format!("verified {}", fflags::BUNDLED_ALLOWLIST_DATE),
                )
            } else {
                (f.allowlist_source.clone(), format!("updated {}", fflags::ago(f.allowlist_checked)))
            };
            ui.label(format!("{} allowed flags - {source}, {when}", f.effective_allowlist().len()));
            ui.label(
                RichText::new("Since Sept 2025 Roblox ignores any flag not on its official allowlist, so only those can be set. The list can change at any time; this app updates it from Roblox's client settings service (HTTPS, size/format checked, never executed) about once a day while enabled.")
                    .small()
                    .color(p.muted),
            );
            ui.horizontal_wrapped(|ui| {
                let checking = self.ff.allow_rx.is_some();
                if ui
                    .add_enabled(!checking, egui::Button::new(if checking { "Checking..." } else { "Check allowlist for updates" }))
                    .clicked()
                {
                    self.ff_check_allowlist(&ctx);
                }
                if ui.button("Import allowlist...").clicked() && self.ff.import_rx.is_none() {
                    self.ff.import_rx = Some(pick_json());
                }
                if !self.cfg.fflags.allowlist.is_empty() && ui.button("Reset to bundled").clicked() {
                    self.cfg.fflags.allowlist.clear();
                    self.cfg.fflags.allowlist_source.clear();
                    self.cfg.fflags.allowlist_checked = 0;
                }
            });
            if ui.link("Roblox DevForum announcement").clicked() {
                let _ = std::process::Command::new("cmd")
                    .args(["/C", "start", "", fflags::DEVFORUM_URL])
                    .spawn();
            }
        });
    }

    fn flags_editor(&mut self, ui: &mut egui::Ui, p: &Palette) {
        Self::section(ui, p, "Flags", |ui| {
            ui.horizontal(|ui| {
                ui.label("Search");
                ui.add(egui::TextEdit::singleline(&mut self.ff.search).desired_width(220.0));
                if !self.ff.search.is_empty() && ui.small_button("x").clicked() {
                    self.ff.search.clear();
                }
            });
            let q = self.ff.search.trim().to_lowercase();
            let allow = self.cfg.fflags.effective_allowlist();
            let matches = |name: &str, title: &str, desc: &str| {
                q.is_empty()
                    || [name, title, desc].iter().any(|s| s.to_lowercase().contains(&q))
            };
            ui.spacing_mut().slider_width = (ui.available_width() - 90.0).max(100.0);

            for group in fflags::GROUPS {
                let items: Vec<(String, String, String)> = if group == fflags::OTHER_GROUP {
                    allow
                        .iter()
                        .filter(|n| fflags::def_for(n).is_none())
                        .map(|n| {
                            (
                                n.clone(),
                                n.clone(),
                                "Newly allowlisted by Roblox; no description is bundled with this app.".to_string(),
                            )
                        })
                        .collect()
                } else {
                    fflags::FLAGS
                        .iter()
                        .filter(|d| d.group == group && allow.iter().any(|a| a == d.name))
                        .map(|d| (d.name.to_string(), d.title.to_string(), d.desc.to_string()))
                        .collect()
                };
                let items: Vec<_> = items
                    .into_iter()
                    .filter(|(n, t, d)| matches(n, t, d) || group.to_lowercase().contains(&q))
                    .collect();
                if items.is_empty() {
                    continue;
                }
                egui::CollapsingHeader::new(RichText::new(group).strong())
                    .id_salt(group)
                    .default_open(true)
                    .open(if q.is_empty() { None } else { Some(true) })
                    .show(ui, |ui| {
                        if group == "Graphics API" {
                            self.graphics_api_row(ui, p, &items);
                        } else {
                            for (name, title, desc) in &items {
                                self.flag_row(ui, p, name, title, desc);
                            }
                        }
                    });
            }

            let stale: Vec<String> = self
                .cfg
                .fflags
                .values
                .keys()
                .filter(|k| !allow.contains(k))
                .cloned()
                .collect();
            if !stale.is_empty() {
                ui.separator();
                ui.label(
                    RichText::new("Not on the allowlist (ignored by Roblox, so not applied):")
                        .small()
                        .color(Color32::from_rgb(230, 160, 50)),
                );
                for k in stale {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&k).monospace().small());
                        if ui.small_button("Remove").clicked() {
                            self.cfg.fflags.values.remove(&k);
                        }
                    });
                }
            }
        });
    }

    fn graphics_api_row(&mut self, ui: &mut egui::Ui, p: &Palette, items: &[(String, String, String)]) {
        let current = items
            .iter()
            .find(|(n, ..)| self.cfg.fflags.values.get(n) == Some(&FlagValue::Bool(true)))
            .map(|(n, ..)| n.clone());
        let label = |n: &Option<String>| match n {
            Some(n) => items.iter().find(|(x, ..)| x == n).map(|i| i.1.clone()).unwrap_or_default(),
            None => "Roblox default".to_string(),
        };
        let mut chosen = current.clone();
        ui.horizontal(|ui| {
            ui.label("Graphics API");
            egui::ComboBox::from_id_salt("gfx_api")
                .selected_text(label(&chosen))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut chosen, None, "Roblox default");
                    for (n, t, _) in items {
                        ui.selectable_value(&mut chosen, Some(n.clone()), t);
                    }
                });
        });
        if chosen != current {
            for n in fflags::EXCLUSIVE_GRAPHICS {
                self.cfg.fflags.values.remove(n);
            }
            if let Some(n) = chosen.clone() {
                self.cfg.fflags.values.insert(n, FlagValue::Bool(true));
            }
        }
        if let Some((_, _, d)) = items.iter().find(|(n, ..)| Some(n) == chosen.as_ref()) {
            ui.label(RichText::new(d).small().color(p.muted));
        }
    }

    fn flag_row(&mut self, ui: &mut egui::Ui, p: &Palette, name: &str, title: &str, desc: &str) {
        let kind = fflags::kind_for(name);
        let set = self.cfg.fflags.values.contains_key(name);
        let mut on = set;
        ui.horizontal(|ui| {
            if ui.checkbox(&mut on, RichText::new(title).strong()).changed() {
                if on {
                    self.cfg.fflags.values.insert(name.to_string(), default_value(name));
                } else {
                    self.cfg.fflags.values.remove(name);
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if set
                    && ui
                        .small_button("Reset")
                        .on_hover_text("Remove this override (Roblox default)")
                        .clicked()
                {
                    self.cfg.fflags.values.remove(name);
                }
            });
        });
        ui.label(RichText::new(name).monospace().small().color(p.muted));
        ui.label(RichText::new(desc).small().color(p.muted));
        if let Some(v) = self.cfg.fflags.values.get_mut(name) {
            match (kind, &mut *v) {
                (Kind::Bool, FlagValue::Bool(b)) => {
                    ui.checkbox(b, "Value: on");
                }
                (Kind::Int { min, max }, FlagValue::Int(i)) if max <= 10_000 => {
                    ui.add(egui::Slider::new(i, min..=max));
                }
                (Kind::Int { min, max }, FlagValue::Int(i)) => {
                    ui.add(egui::DragValue::new(i).range(min..=max));
                }
                (Kind::Choice(c), FlagValue::Int(i)) => {
                    egui::ComboBox::from_id_salt(name)
                        .selected_text(i.to_string())
                        .show_ui(ui, |ui| {
                            for x in c {
                                ui.selectable_value(i, *x, x.to_string());
                            }
                        });
                }
                _ => *v = default_value(name),
            }
        }
        ui.add_space(6.0);
    }
}
