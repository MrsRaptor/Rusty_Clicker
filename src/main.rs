#![cfg_attr(not(test), windows_subsystem = "windows")]

mod config;
mod engine;
mod fflags;
mod fflags_ui;
mod keys;
mod winutil;

use config::{Button, CPS_PRESETS, Config, MAX_CPS, MAX_FAILSAFE_SECS, MIN_CPS, Theme};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Margin, RichText, Sense, Shape, Vec2,
};
use engine::Shared;
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::time::Instant;

const APP_NAME: &str = "Rusty Clicker";
const AUTHORS: &str = "MrsRaptor";
const REPO_URL: &str = "https://github.com/MrsRaptor/Rusty_Clicker";
const README_FULL: &str = "/blob/main/README.md";
const RELEASE: &str = "/releases";
const REPORT_ISSUE: &str = "/issues";
const CONTACT_DISCORD: &str = "https://discord.com/users/mrs.raptor";
const GITHUB_ACCOUNT: &str = "https://github.com/MrsRaptor";

const WINDOW_W: f32 = 475.0;
const WINDOW_H: f32 = 675.0;

#[derive(PartialEq, Clone, Copy)]
enum Tab {
    Main,
    Settings,
    Help,
    Roblox,
}

/// Palette derived from the theme; the two user colours drive all accents/gradients.
#[derive(Clone, Copy)]
struct Palette {
    bg: Color32,
    card: Color32,
    card_hi: Color32,
    text: Color32,
    muted: Color32,
    a: Color32,
    b: Color32,
}

fn rgb(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

fn lerp(a: Color32, b: Color32, t: f32) -> Color32 {
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
}

/// Filled rounded rectangle with a horizontal gradient (triangle fan with vertex colours).
fn gradient_shape(rect: egui::Rect, r: f32, c1: Color32, c2: Color32) -> Shape {
    let mut pts = Vec::new();
    let corners = [
        (egui::pos2(rect.left() + r, rect.top() + r), 180.0f32),
        (egui::pos2(rect.right() - r, rect.top() + r), 270.0),
        (egui::pos2(rect.right() - r, rect.bottom() - r), 0.0),
        (egui::pos2(rect.left() + r, rect.bottom() - r), 90.0),
    ];
    for (c, start) in corners {
        for i in 0..=6 {
            let ang = (start + 15.0 * i as f32).to_radians();
            pts.push(c + Vec2::new(ang.cos(), ang.sin()) * r);
        }
    }
    let color_at =
        |p: egui::Pos2| lerp(c1, c2, ((p.x - rect.left()) / rect.width()).clamp(0.0, 1.0));
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(rect.center(), color_at(rect.center()));
    for p in &pts {
        mesh.colored_vertex(*p, color_at(*p));
    }
    let n = pts.len() as u32;
    for i in 0..n {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    Shape::mesh(mesh)
}

fn gradient_button(
    ui: &mut egui::Ui,
    size: Vec2,
    label: &str,
    fill: Option<(Color32, Color32)>,
    p: &Palette,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let hover = resp.hovered();
    match fill {
        Some((c1, c2)) => {
            let boost = if hover { 0.18 } else { 0.0 };
            ui.painter().add(gradient_shape(
                rect,
                8.0,
                lerp(c1, Color32::WHITE, boost),
                lerp(c2, Color32::WHITE, boost),
            ));
        }
        None => {
            ui.painter().rect_filled(
                rect,
                CornerRadius::same(8),
                if hover { p.card_hi } else { p.card },
            );
        }
    }
    let tc = if fill.is_some() {
        Color32::WHITE
    } else {
        p.text
    };
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(16.0),
        tc,
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

struct App {
    cfg: Config,
    saved: Config,
    shared: Arc<Shared>,
    tab: Tab,
    cps_text: String,
    capturing: bool,
    startup_frames: u8,
    overlay_styled: bool,
    overlay_hover_until: Option<Instant>,
    overlay_pos_applied: bool,
    overlay_drag: Option<[i32; 2]>,
    // actual-CPS measurement
    last_sample: Instant,
    last_clicks: u64,
    actual_cps: f32,
    ff: fflags_ui::Runtime,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let cfg = Config::load();
        let shared = Shared::new(cfg.cps, cfg.click_priority, cfg.button);
        shared.failsafe_secs.store(cfg.failsafe_secs, Relaxed);
        engine::start(shared.clone(), cfg.macro_vk);
        let ff = fflags_ui::Runtime::new(&cfg);
        let app = Self {
            ff,
            cps_text: cfg.cps.to_string(),
            saved: cfg.clone(),
            cfg,
            shared,
            tab: Tab::Main,
            capturing: false,
            startup_frames: 0,
            overlay_styled: false,
            overlay_hover_until: None,
            overlay_pos_applied: false,
            overlay_drag: None,
            last_sample: Instant::now(),
            last_clicks: 0,
            actual_cps: 0.0,
        };
        app.apply_style(&cc.egui_ctx);
        app
    }

    fn pal(&self) -> Palette {
        let (bg, card, card_hi, text, muted) = if self.cfg.dark {
            (
                Color32::from_rgb(14, 16, 22),
                Color32::from_rgb(28, 32, 42),
                Color32::from_rgb(42, 48, 62),
                Color32::from_rgb(232, 235, 241),
                Color32::from_rgb(140, 148, 165),
            )
        } else {
            (
                Color32::from_rgb(244, 246, 250),
                Color32::WHITE,
                Color32::from_rgb(226, 231, 240),
                Color32::from_rgb(24, 28, 38),
                Color32::from_rgb(100, 108, 125),
            )
        };
        Palette {
            bg,
            card,
            card_hi,
            text,
            muted,
            a: rgb(self.cfg.color_a),
            b: rgb(self.cfg.color_b),
        }
    }

    /// Theme: near-black/near-white background, card panels, accents from the two user colours.
    fn apply_style(&self, ctx: &egui::Context) {
        let p = self.pal();
        let mut v = if self.cfg.dark {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        };
        // Transparent so the overlay viewport can have rounded, translucent corners;
        // the main window paints its own background in `ui`.
        v.panel_fill = Color32::TRANSPARENT;
        v.window_fill = p.card;
        v.faint_bg_color = p.card_hi;
        v.widgets.noninteractive.bg_fill = p.card;
        v.widgets.noninteractive.fg_stroke.color = p.text;
        v.widgets.inactive.fg_stroke.color = p.text;
        v.widgets.hovered.fg_stroke.color = p.text;
        v.widgets.noninteractive.bg_stroke.color = lerp(p.bg, p.text, 0.12);
        ctx.send_viewport_cmd(egui::ViewportCommand::SetTheme(if self.cfg.dark {
            egui::SystemTheme::Dark
        } else {
            egui::SystemTheme::Light
        }));
        v.extreme_bg_color = p.card_hi;
        v.override_text_color = Some(p.text);
        v.selection.bg_fill = p.a;
        v.selection.stroke.color = Color32::WHITE;
        v.hyperlink_color = p.b;
        let r = CornerRadius::same(6);
        for w in [
            &mut v.widgets.noninteractive,
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.active,
        ] {
            w.corner_radius = r;
        }
        v.widgets.inactive.bg_fill = p.card_hi;
        v.widgets.inactive.weak_bg_fill = p.card_hi;
        v.widgets.hovered.weak_bg_fill = lerp(p.card_hi, p.b, 0.25);
        v.widgets.hovered.bg_stroke.color = p.b;
        v.widgets.active.bg_fill = p.b;
        v.widgets.active.weak_bg_fill = p.b;
        ctx.set_visuals(v);
        ctx.global_style_mut(|s| {
            s.spacing.item_spacing = Vec2::new(8.0, 8.0);
            s.spacing.button_padding = Vec2::new(10.0, 5.0);
            s.spacing.slider_width = 280.0;
        });
    }

    fn set_cps(&mut self, v: u32) {
        self.cfg.cps = v.clamp(MIN_CPS, MAX_CPS);
        self.cps_text = self.cfg.cps.to_string();
    }

    fn sample_cps(&mut self, active: bool) {
        let dt = self.last_sample.elapsed().as_secs_f32();
        if dt >= 0.5 {
            let n = self.shared.clicks.load(Relaxed);
            self.actual_cps = if active {
                (n - self.last_clicks) as f32 / dt
            } else {
                0.0
            };
            self.last_clicks = n;
            self.last_sample = Instant::now();
        }
    }

    fn section(ui: &mut egui::Ui, p: &Palette, title: &str, add: impl FnOnce(&mut egui::Ui)) {
        ui.add_space(6.0);
        ui.label(
            RichText::new(title.to_uppercase())
                .small()
                .strong()
                .color(p.muted),
        );
        egui::Frame::new()
            .fill(p.card)
            .stroke(egui::Stroke::new(1.0, lerp(p.bg, p.text, 0.10)))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::same(14))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                add(ui);
            });
    }

    fn badge(&self, ui: &mut egui::Ui, p: &Palette, active: bool) {
        let (txt, col) = if active {
            ("CLICKING".to_string(), p.a)
        } else if self.shared.tripped.load(Relaxed) {
            (
                format!("FAIL-SAFE ({} s)", self.cfg.failsafe_secs),
                Color32::from_rgb(230, 160, 50),
            )
        } else {
            ("STOPPED".to_string(), Color32::from_rgb(235, 90, 100))
        };
        egui::Frame::new()
            .fill(lerp(p.bg, col, 0.22))
            .corner_radius(CornerRadius::same(5))
            .inner_margin(Margin::symmetric(12, 6))
            .show(ui, |ui| {
                ui.label(RichText::new(txt).strong().small().color(col));
            });
    }

    fn header(&mut self, ui: &mut egui::Ui, p: &Palette, active: bool) {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(APP_NAME.to_uppercase())
                    .size(22.0)
                    .strong()
                    .color(p.a),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                self.badge(ui, p, active);
            });
        });
        ui.horizontal(|ui| {
            for (t, n) in [
                (Tab::Main, "Main"),
                (Tab::Settings, "Settings"),
                (Tab::Help, "Help"),
                (Tab::Roblox, "Roblox FFlags"),
            ] {
                let sel = self.tab == t;
                let txt =
                    RichText::new(n)
                        .strong()
                        .color(if sel { Color32::WHITE } else { p.muted });
                let b = egui::Button::new(txt)
                    .fill(if sel { p.a } else { Color32::TRANSPARENT })
                    .corner_radius(CornerRadius::same(14));
                if ui.add(b).clicked() {
                    self.tab = t;
                }
            }
        });
    }

    fn main_tab(&mut self, ui: &mut egui::Ui, p: &Palette, active: bool) {
        let macro_name = keys::vk_name(self.cfg.macro_vk);
        Self::section(ui, p, "Click statistics", |ui| {
            ui.vertical_centered(|ui| {
                ui.label(
                    RichText::new(format!("{:.1}", self.actual_cps))
                        .size(46.0)
                        .strong()
                        .color(p.a),
                );
                ui.label(RichText::new("CPS DONE").small().strong().color(p.muted));
                ui.label(format!(
                    "Target: {} CPS   •   Total: {}   •   Macro: [{}]",
                    self.cfg.cps,
                    self.shared.clicks.load(Relaxed),
                    macro_name
                ));
            });
        });

        Self::section(ui, p, "Speed settings", |ui| {
            ui.horizontal(|ui| {
                ui.label("Click speed");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!("{} CPS", self.cfg.cps))
                            .size(18.0)
                            .strong()
                            .color(p.a),
                    );
                });
            });
            let mut v = self.cfg.cps;
            ui.spacing_mut().slider_width = ui.available_width() - 20.0;
            if ui
                .add(egui::Slider::new(&mut v, MIN_CPS..=MAX_CPS).show_value(false))
                .changed()
            {
                self.set_cps(v);
            }
            ui.horizontal_wrapped(|ui| {
                for n in CPS_PRESETS {
                    let sel = self.cfg.cps == n.max(MIN_CPS);
                    let txt = RichText::new(n.to_string()).color(if sel {
                        Color32::WHITE
                    } else {
                        p.text
                    });
                    let b = egui::Button::new(txt).fill(if sel { p.a } else { p.card_hi });
                    if ui.add_sized([50.0, 28.0], b).clicked() {
                        self.set_cps(n);
                    }
                }
            });
            ui.horizontal(|ui| {
                ui.label("Exact value");
                let r = ui.add(egui::TextEdit::singleline(&mut self.cps_text).desired_width(60.0));
                if r.changed() || r.lost_focus() {
                    if let Ok(n) = self.cps_text.trim().parse::<u32>() {
                        self.cfg.cps = n.clamp(MIN_CPS, MAX_CPS);
                    }
                }
                if r.lost_focus() {
                    self.cps_text = self.cfg.cps.to_string();
                }
                ui.label(RichText::new(format!("({MIN_CPS}-{MAX_CPS})")).color(p.muted));
            });
        });

        Self::section(ui, p, "Performance", |ui| {
            ui.checkbox(
                &mut self.cfg.click_priority,
                "Click Priority (boost clicking)",
            );
            ui.label(
                            RichText::new("Boosts the clicker's own clicking: 1 ms timer, Above-Normal priority and a slower UI refresh while clicking; all released on stop. Does not raise game FPS.")
                    .small()
                    .color(p.muted),
            );
        });

        if !self.shared.hotkey_ok.load(Relaxed) {
            ui.colored_label(
                Color32::LIGHT_RED,
                "Macro key is unavailable (used by another app?). Pick another in Settings.",
            );
        }
        let _ = active;
    }

    fn settings_tab(&mut self, ui: &mut egui::Ui, p: &Palette) {
        Self::section(ui, p, "Macro", |ui| {
            ui.horizontal(|ui| {
                ui.label(format!(
                    "Current macro: {}",
                    keys::vk_name(self.cfg.macro_vk)
                ));
                let label = if self.capturing {
                    "Press a key… (Esc cancels)"
                } else {
                    "Reconfigure"
                };
                if ui.button(label).clicked() {
                    self.capturing = !self.capturing;
                }
            });
            if self.capturing {
                let pressed = ui.input(|i| {
                    i.events.iter().find_map(|e| match e {
                        egui::Event::Key {
                            key,
                            pressed: true,
                            repeat: false,
                            ..
                        } => Some(*key),
                        _ => None,
                    })
                });
                if let Some(k) = pressed {
                    self.capturing = false;
                    if k != egui::Key::Escape {
                        if let Some(vk) = keys::egui_key_to_vk(k) {
                            self.cfg.macro_vk = vk;
                            self.shared.rebind(vk);
                        }
                    }
                }
            }
            ui.horizontal(|ui| {
                ui.label("Mouse button");
                for (b, n) in [
                    (Button::Left, "Left"),
                    (Button::Right, "Right"),
                    (Button::Middle, "Middle"),
                ] {
                    ui.selectable_value(&mut self.cfg.button, b, n);
                }
            });
        });

        Self::section(ui, p, "Fail-safe", |ui| {
            ui.horizontal(|ui| {
                ui.label("Auto-stop clicking after");
                ui.add(
                    egui::DragValue::new(&mut self.cfg.failsafe_secs)
                        .range(0..=MAX_FAILSAFE_SECS)
                        .suffix(" seconds"),
                );
            });
            ui.horizontal_wrapped(|ui| {
                for s in [1u32, 5u32, 10, 30, 60] {
                    if ui
                        .selectable_label(self.cfg.failsafe_secs == s, format!("{s} s"))
                        .clicked()
                    {
                        self.cfg.failsafe_secs = s;
                    }
                }
                if ui
                    .selectable_label(self.cfg.failsafe_secs == 0, "Off")
                    .clicked()
                {
                    self.cfg.failsafe_secs = 0;
                }
            });
            ui.label(
                RichText::new(
                    "Default 10 s. 0 disables the fail-safe. Takes effect on the next start.",
                )
                .small()
                .color(p.muted),
            );
        });

        Self::section(ui, p, "Overlay", |ui| {
            ui.checkbox(
                &mut self.cfg.overlay,
                "Show always-on-top overlay (status, macro, CPS)",
            );
            ui.label(
                RichText::new("Click-through and never takes focus. While stopped, hover it to edit the CPS, or drag its top bar to move it anywhere (position is saved). Works over windowed / borderless games, not exclusive fullscreen. Keep this window open (not minimized).")
                    .small()
                    .color(p.muted),
            );
            if ui.button("Reset overlay position").clicked() {
                self.cfg.overlay_pos = None;
                self.overlay_pos_applied = false;
            }
        });

        Self::section(ui, p, "Appearance", |ui| {
            ui.horizontal(|ui| {
                ui.label("Theme");
                let mut chosen = self.cfg.theme;
                egui::ComboBox::from_id_salt("theme")
                    .selected_text(chosen.name())
                    .show_ui(ui, |ui| {
                        for t in Theme::ALL {
                            ui.selectable_value(&mut chosen, t, t.name());
                        }
                    });
                if chosen != self.cfg.theme {
                    self.cfg.theme = chosen;
                    if let Some((dark, a, b)) = chosen.preset() {
                        self.cfg.dark = dark;
                        self.cfg.color_a = a;
                        self.cfg.color_b = b;
                    }
                }
            });
            let manual_before = (self.cfg.dark, self.cfg.color_a, self.cfg.color_b);
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.cfg.dark, false, "Light base");
                ui.selectable_value(&mut self.cfg.dark, true, "Dark base");
            });
            ui.horizontal(|ui| {
                ui.label("Colour 1 (accent)");
                ui.color_edit_button_srgb(&mut self.cfg.color_a);
                ui.label("Colour 2 (secondary)");
                ui.color_edit_button_srgb(&mut self.cfg.color_b);
            });
            if (self.cfg.dark, self.cfg.color_a, self.cfg.color_b) != manual_before {
                self.cfg.theme = Theme::Custom;
            }
            if ui.button("Reset to default theme").clicked() {
                let d = Config::default();
                self.cfg.theme = d.theme;
                self.cfg.dark = d.dark;
                self.cfg.color_a = d.color_a;
                self.cfg.color_b = d.color_b;
            }
            if let Some(path) = Config::path() {
                ui.label(
                    RichText::new(format!("Config file: {}", path.display()))
                        .small()
                        .color(p.muted),
                );
            }
            if Config::using_fallback() {
                ui.label(
                    RichText::new("The program folder is not writable, so settings are stored in %APPDATA%\\RustyClicker instead. Move the exe to a writable folder to keep settings beside it.")
                        .small()
                        .color(Color32::from_rgb(230, 160, 50)),
                );
            }
        });
    }

    fn help_tab(&mut self, ui: &mut egui::Ui, p: &Palette) {
        // Information
        Self::section(ui, p, "About", |ui| {
            ui.label(RichText::new(APP_NAME).size(20.0).strong().color(p.a));
            ui.horizontal(|ui| {
                ui.label(format!("Written by {AUTHORS}"));
                if ui.button("Github").clicked() {
                    let _ = std::process::Command::new("cmd")
                        .args(["/C", "start", "", GITHUB_ACCOUNT])
                        .spawn();
                }
            });
            ui.label(format!("Version {}", env!("CARGO_PKG_VERSION")));
        });

        // Configuration
        Self::section(ui, p, "Configuration", |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Theme - (change in Settings; presets or Custom colours: ")
                        .strong(),
                );
                ui.label(self.cfg.theme.name());
            });
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(
                        "Fail-safe - clicking auto-stops after x s (change in Settings; 0 = off): ",
                    )
                    .strong(),
                );
                ui.label(self.cfg.failsafe_secs.to_string());
            });
            ui.label(
                RichText::new(
                    "Roblox FFlags - separate tab: edits only Roblox's ClientAppSettings.json (allowlisted flags). Roblox must be restarted for changes to apply; turning it off restores your original file.",
                )
                .small(),
            );
        });

        // Contact
        Self::section(ui, p, "Contact", |ui| {
            ui.label(RichText::new("Found a bug or have a suggestion?").strong());
            ui.horizontal(|ui| {
                let report_issue_url = format!("{}{}", REPO_URL, REPORT_ISSUE);
                ui.label(RichText::new("Report it here:"));
                if ui.button("Report Issues").clicked() {
                    let _ = std::process::Command::new("cmd")
                        .args(["/C", "start", "", report_issue_url.as_str()])
                        .spawn();
                }
            });
            ui.horizontal(|ui| {
                ui.label(RichText::new("or contact me on Discord:"));
                if ui.button("Discord").clicked() {
                    let _ = std::process::Command::new("cmd")
                        .args(["/C", "start", "", CONTACT_DISCORD])
                        .spawn();
                }
            });
        });

        // Tutorial
        Self::section(ui, p, "Tutorial", |ui| {
            ui.horizontal(|ui| {
                ui.add_space(85.0);
                let release_url = format!("{}{}", REPO_URL, RELEASE);
                if ui.button("Latest Release").clicked() {
                    let _ = std::process::Command::new("cmd")
                        .args(["/C", "start", "", release_url.as_str()])
                        .spawn();
                }

                ui.add_space(10.0);
                let full_url = format!("{}{}", REPO_URL, README_FULL);
                if ui.button("Open README").clicked() {
                    let _ = std::process::Command::new("cmd")
                        .args(["/C", "start", "", full_url.as_str()])
                        .spawn();
                }
            });
        });
    }
}

impl App {
    /// Always-on-top, borderless, no-focus overlay (a normal window, not injected into any game).
    /// Click-through by default; while stopped and hovered it expands into a small CPS editor.
    fn overlay(&mut self, ctx: &egui::Context, active: bool) -> bool {
        if !self.cfg.overlay {
            self.overlay_styled = false;
            self.overlay_hover_until = None;
            return false;
        }
        let hwnd = winutil::find_overlay();
        if let Some(h) = hwnd {
            winutil::make_no_activate(h);
        }
        // Hover is detected by polling the cursor, because a click-through window gets no mouse events.
        let now = Instant::now();
        if !active && hwnd.is_some_and(winutil::cursor_over) {
            self.overlay_hover_until = Some(now + std::time::Duration::from_millis(500));
        }
        let expanded = !active && self.overlay_hover_until.is_some_and(|t| now < t);

        // Size is changed natively (the builder keeps the collapsed size) so it never steals focus.
        let ppp = ctx.pixels_per_point();
        let size = if expanded {
            Vec2::new(260.0, 285.0)
        } else {
            Vec2::new(230.0, 68.0)
        };
        let (pw, ph) = ((size.x * ppp) as i32, (size.y * ppp) as i32);
        if let Some(h) = hwnd {
            if expanded != self.overlay_styled {
                winutil::resize(h, pw, ph);
                self.overlay_styled = expanded;
                if let Some(r) = winutil::rect(h) {
                    let [x, y] = winutil::clamp_pos(r.left, r.top, pw, ph);
                    winutil::move_to(h, x, y);
                }
            }
            if !self.overlay_pos_applied {
                let [x, y] = match self.cfg.overlay_pos {
                    Some([x, y]) => winutil::clamp_pos(x, y, pw, ph),
                    None => winutil::default_pos((260.0 * ppp) as i32),
                };
                winutil::move_to(h, x, y);
                self.overlay_pos_applied = true;
            } else if expanded {
                // The top bar is the drag handle. Polling the cursor keeps this independent of
                // window events, so it never takes focus from the game.
                let down = winutil::left_down();
                if !down {
                    self.overlay_drag = None;
                } else if let (Some(r), Some(c)) = (winutil::rect(h), winutil::cursor_pos()) {
                    match self.overlay_drag {
                        None => {
                            let in_bar = c[0] >= r.left
                                && c[0] < r.right
                                && c[1] >= r.top
                                && c[1] < r.top + (34.0 * ppp) as i32;
                            if in_bar {
                                self.overlay_drag = Some([c[0] - r.left, c[1] - r.top]);
                            }
                        }
                        Some(o) => {
                            let [x, y] = winutil::clamp_pos(c[0] - o[0], c[1] - o[1], pw, ph);
                            winutil::move_to(h, x, y);
                        }
                    }
                }
                if !down {
                    // Persist a position the user dragged to (only when the button is released).
                    if let Some(r) = winutil::rect(h) {
                        let np = Some([r.left, r.top]);
                        if np != self.cfg.overlay_pos {
                            self.cfg.overlay_pos = np;
                        }
                    }
                }
            }
        }
        let screen = ctx
            .input(|i| i.viewport().monitor_size)
            .unwrap_or(Vec2::new(1920.0, 1080.0));
        let pos = egui::pos2((screen.x - 260.0 - 24.0).max(0.0), 24.0);
        let builder = egui::ViewportBuilder::default()
            .with_title(winutil::OVERLAY_TITLE)
            .with_inner_size(Vec2::new(230.0, 68.0))
            .with_position(pos)
            .with_decorations(false)
            .with_transparent(true)
            .with_always_on_top()
            .with_taskbar(false)
            .with_resizable(false)
            .with_active(false)
            .with_mouse_passthrough(!expanded);

        let p = self.pal();
        let macro_name = keys::vk_name(self.cfg.macro_vk);
        ctx.show_viewport_immediate(
            egui::ViewportId::from_hash_of("rusty_overlay"),
            builder,
            |ui, _class| {
                let bg = Color32::from_rgba_unmultiplied(12, 14, 20, 225);
                let muted = Color32::from_rgb(150, 158, 175);
                let rect = ui.max_rect();
                ui.painter().rect(
                    rect,
                    CornerRadius::same(12),
                    bg,
                    egui::Stroke::new(1.5, p.a),
                    egui::StrokeKind::Inside,
                );
                ui.scope_builder(egui::UiBuilder::new().max_rect(rect.shrink(10.0)), |ui| {
                    ui.style_mut().visuals.override_text_color =
                        Some(Color32::from_rgb(232, 235, 241));
                    let _row = ui.horizontal(|ui| {
                        let (txt, col) = if active {
                            ("● RUNNING", p.a)
                        } else {
                            ("○ STOPPED", Color32::from_rgb(235, 90, 100))
                        };
                        ui.label(RichText::new(txt).strong().color(col));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(RichText::new(format!("Macro [{macro_name}]")).color(muted));
                        });
                    });
                    if expanded {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
                    }
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("{} CPS", self.cfg.cps))
                                .size(22.0)
                                .strong()
                                .color(p.a),
                        );
                        if !expanded && !active {
                            ui.label(RichText::new("hover to edit").small().color(muted));
                        }
                    });
                    if expanded {
                        ui.label(
                            RichText::new("drag the top bar to move")
                                .small()
                                .color(muted),
                        );
                        let mut v = self.cfg.cps;
                        ui.spacing_mut().slider_width = ui.available_width() - 14.0;
                        if ui
                            .add(egui::Slider::new(&mut v, MIN_CPS..=MAX_CPS).show_value(false))
                            .changed()
                        {
                            self.set_cps(v);
                        }
                        ui.horizontal_wrapped(|ui| {
                            for n in CPS_PRESETS {
                                let sel = self.cfg.cps == n.max(MIN_CPS);
                                let b = egui::Button::new(n.to_string()).fill(if sel {
                                    p.a
                                } else {
                                    Color32::from_rgb(42, 48, 62)
                                });
                                if ui.add_sized([38.0, 24.0], b).clicked() {
                                    self.set_cps(n);
                                }
                            }
                        });
                        ui.horizontal(|ui| {
                            for (label, d) in [("-10", -10i32), ("-1", -1), ("+1", 1), ("+10", 10)]
                            {
                                if ui
                                    .add_sized([34.0, 24.0], egui::Button::new(label))
                                    .clicked()
                                {
                                    self.set_cps(
                                        (self.cfg.cps as i32 + d).max(MIN_CPS as i32) as u32
                                    );
                                }
                            }
                            let mut v = self.cfg.cps;
                            if ui
                                .add(egui::DragValue::new(&mut v).range(MIN_CPS..=MAX_CPS))
                                .changed()
                            {
                                self.set_cps(v);
                            }
                        });
                    }
                });
            },
        );
        expanded
    }
}

impl eframe::App for App {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0; 4]
    }
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let active = self.shared.active.load(Relaxed);
        self.sample_cps(active);
        self.ff_tick(&ctx);
        let p = self.pal();
        let before = (self.cfg.dark, self.cfg.color_a, self.cfg.color_b);
        ui.painter().rect_filled(ui.max_rect(), 0.0, p.bg);

        if self.startup_frames < 2 {
            // Fixed-size window: fit the content, but never taller than the screen.
            if let Some(m) = ctx.input(|i| i.viewport().monitor_size) {
                let h = (m.y - 110.0).clamp(420.0, WINDOW_H);
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(Vec2::new(WINDOW_W, h)));
            }
        }

        egui::Frame::new()
            .inner_margin(Margin::same(14))
            .show(ui, |ui| {
                self.header(ui, &p, active);
                let h = (ui.available_height() - 96.0).max(100.0);
                egui::ScrollArea::vertical()
                    .max_height(h)
                    .auto_shrink([false, false])
                    .show(ui, |ui| match self.tab {
                        Tab::Main => self.main_tab(ui, &p, active),
                        Tab::Settings => self.settings_tab(ui, &p),
                        Tab::Help => self.help_tab(ui, &p),
                        Tab::Roblox => self.roblox_tab(ui, &p),
                    });

                ui.add_space(6.0);
                let w = (ui.available_width() - ui.spacing().item_spacing.x) / 2.0;
                let macro_name = keys::vk_name(self.cfg.macro_vk);
                ui.horizontal(|ui| {
                    let start = gradient_button(
                        ui,
                        Vec2::new(w, 46.0),
                        &format!("START  ({macro_name})"),
                        Some((p.a, p.b)),
                        &p,
                    );
                    let stop = gradient_button(
                        ui,
                        Vec2::new(w, 46.0),
                        &format!("STOP  ({macro_name})"),
                        None,
                        &p,
                    );
                    if start.clicked() {
                        self.shared.set_active(true);
                    }
                    if stop.clicked() {
                        self.shared.set_active(false);
                    }
                });
                ui.vertical_centered(|ui| {
                    ui.label(
                        RichText::new(format!(
                            "Key {macro_name} starts / stops  •  auto-stop after {} s",
                            self.cfg.failsafe_secs
                        ))
                        .small()
                        .color(p.muted),
                    );
                });
            });

        if before != (self.cfg.dark, self.cfg.color_a, self.cfg.color_b) || self.startup_frames < 5
        {
            // Early frames re-send the window theme once the native window exists.
            self.startup_frames = self.startup_frames.saturating_add(1);
            self.apply_style(&ctx);
        }
        self.shared.cps.store(self.cfg.cps, Relaxed);
        let overlay_open = self.overlay(&ctx, active);
        self.shared.cps.store(self.cfg.cps, Relaxed);
        self.shared
            .click_priority
            .store(self.cfg.click_priority, Relaxed);
        self.shared.button.store(self.cfg.button as u32, Relaxed);
        self.shared
            .failsafe_secs
            .store(self.cfg.failsafe_secs, Relaxed);
        if self.cfg != self.saved {
            self.cfg.save();
            self.saved = self.cfg.clone();
        }

        // Click Priority: refresh the UI far less often while clicking.
        let mut ms = match (active, self.cfg.click_priority) {
            (true, true) => 500,
            (true, false) => 100,
            _ => 250,
        };
        // While the overlay is stopped it polls the cursor for hover (cheap, ~12 Hz); expanded editor is smoother.
        if self.cfg.overlay && !active {
            ms = ms.min(if overlay_open { 33 } else { 80 });
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(ms));
    }
}

fn main() -> eframe::Result {
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([WINDOW_W, WINDOW_H])
            .with_resizable(false)
            .with_maximize_button(false)
            .with_title(APP_NAME),
        ..Default::default()
    };
    eframe::run_native(APP_NAME, opts, Box::new(|cc| Ok(Box::new(App::new(cc)))))
}
