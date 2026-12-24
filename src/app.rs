use crate::config::{Config, DeviceRef, SourceConfig, SourceKind};
use crate::engine::{DeviceInfo, Engine, host, list_devices};
use crate::platform;
use eframe::egui::{
    self, Align, Button, Color32, ComboBox, CornerRadius, Layout, Margin, RichText, ScrollArea,
    Sense, Slider, Stroke, Ui, vec2,
};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

const GREEN: Color32 = Color32::from_rgb(64, 190, 120);
const YELLOW: Color32 = Color32::from_rgb(230, 180, 60);
const RED: Color32 = Color32::from_rgb(225, 85, 80);
const PANEL: Color32 = Color32::from_rgb(34, 36, 42);

pub struct App {
    engine: Engine,
    path: PathBuf,
    saved: Config,
    last_save: Instant,
    devices: Vec<DeviceInfo>,
    device_updates: Receiver<Vec<DeviceInfo>>,
    scanned: bool,
    /// Displayed meter levels, by source id. `None` is the master.
    levels: HashMap<Option<u64>, f32>,
    message: Option<String>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext, config: Config, path: PathBuf) -> Self {
        let mut visuals = egui::Visuals::dark();
        visuals.panel_fill = Color32::from_rgb(24, 25, 30);
        cc.egui_ctx.set_theme(egui::Theme::Dark);
        cc.egui_ctx.set_visuals(visuals);

        // Listing devices can take a while, so it never runs on the UI thread.
        let (tx, device_updates) = channel();
        std::thread::spawn(move || {
            let host = host();
            loop {
                if list_devices(&host).is_ok_and(|devices| tx.send(devices).is_err()) {
                    return;
                }
                std::thread::sleep(Duration::from_secs(2));
            }
        });

        Self {
            saved: config.clone(),
            engine: Engine::new(config),
            path,
            last_save: Instant::now(),
            devices: Vec::new(),
            device_updates,
            scanned: false,
            levels: HashMap::new(),
            message: None,
        }
    }

    fn report(&mut self, result: anyhow::Result<()>) {
        self.message = result.err().map(|e| format!("{e:#}"));
    }

    fn update_devices(&mut self) {
        let Some(devices) = self.device_updates.try_iter().last() else { return };
        self.devices = devices;
        self.scanned = true;
        self.engine.reconnect(&self.devices);
        if self.engine.output_device().is_none() {
            let cable = self
                .devices
                .iter()
                .find(|d| d.output && platform::is_virtual_output(&d.device.name))
                .map(|d| d.device.clone());
            if cable.is_some() {
                let result = self.engine.set_output(cable);
                self.report(result);
            }
        }
    }

    fn save_if_changed(&mut self) {
        let config = self.engine.config();
        if config != self.saved {
            if let Err(e) = config.save(&self.path) {
                self.message = Some(format!("Cannot save settings: {e:#}"));
            }
            self.saved = config;
        }
        self.last_save = Instant::now();
    }

    /// Falls smoothly after a peak, like a hardware meter.
    fn level(&mut self, key: Option<u64>, peak: f32, dt: f32) -> f32 {
        let db = 20.0 * peak.max(1e-6).log10();
        let shown = self.levels.entry(key).or_insert(-60.0);
        *shown = db.max(*shown - 30.0 * dt).clamp(-60.0, 0.0);
        *shown
    }

    fn header(&mut self, ui: &mut Ui, dt: f32) {
        let live = self.engine.is_live();
        let mut choice = None;
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Virtual mic").strong());
                let selected = self.engine.output_device().cloned();
                let name = selected.as_ref().map_or("Not selected", |d| &d.name);
                ComboBox::from_id_salt("output").selected_text(name).width(230.0).show_ui(
                    ui,
                    |ui| {
                        let (cables, others): (Vec<_>, Vec<_>) = self
                            .devices
                            .iter()
                            .filter(|d| d.output)
                            .partition(|d| platform::is_virtual_output(&d.device.name));
                        let mut item = |ui: &mut Ui, d: &DeviceInfo| {
                            let is_selected =
                                selected.as_ref().is_some_and(|s| s.id == d.device.id);
                            if ui.selectable_label(is_selected, &d.device.name).clicked() {
                                choice = Some(d.device.clone());
                            }
                        };
                        cables.into_iter().for_each(|d| item(ui, d));
                        ui.separator();
                        ui.weak("Not virtual microphones");
                        others.into_iter().for_each(|d| item(ui, d));
                    },
                );
                let (text, color) = match (live, self.engine.master_mute) {
                    (true, false) => ("LIVE", GREEN),
                    (true, true) => ("MUTED", RED),
                    _ => ("OFF", Color32::GRAY),
                };
                ui.label(RichText::new(text).strong().color(color));

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let muted = self.engine.master_mute;
                    let text = if muted { "Unmute all" } else { "Mute all" };
                    if ui.add(toggle(text, muted, RED).min_size(vec2(96.0, 28.0))).clicked() {
                        self.engine.master_mute = !muted;
                        self.engine.apply_master();
                    }
                });
            });
            ui.horizontal(|ui| {
                let peak = self.engine.master.meter.take();
                let db = self.level(None, if live { peak } else { 0.0 }, dt);
                let width = (ui.available_width() - 190.0).max(80.0);
                meter(ui, db, width);
                if gain_slider(ui, &mut self.engine.master_db, 12.0) {
                    self.engine.apply_master();
                }
            });
            if let Some(d) = self.engine.output_device().filter(|_| live) {
                if platform::is_virtual_output(&d.name) {
                    let mic = platform::mic_name_for(&d.name);
                    ui.weak(format!(
                        "In Zoom, Discord, OBS and others, choose the microphone \"{mic}\"."
                    ));
                } else {
                    ui.colored_label(
                        YELLOW,
                        "This is a regular output, so other apps cannot use it as a microphone.",
                    );
                }
            }
            if let Some(e) = self.engine.output_error() {
                ui.colored_label(RED, e);
            }
        });
        if let Some(device) = choice {
            let result = self.engine.set_output(Some(device));
            self.report(result);
        }
    }

    fn setup(&self, ui: &mut Ui) {
        let has_cable =
            self.devices.iter().any(|d| d.output && platform::is_virtual_output(&d.device.name));
        if !self.scanned || has_cable {
            return;
        }
        let help = platform::setup_help();
        card(ui, |ui| {
            ui.colored_label(YELLOW, RichText::new("No virtual microphone found").strong());
            ui.label(help.text);
            if let Some(command) = help.command {
                ui.horizontal(|ui| {
                    ui.code(command);
                    if ui.button("Copy").clicked() {
                        ui.ctx().copy_text(command.into());
                    }
                });
            }
            if let Some(link) = help.link {
                ui.hyperlink(link);
            }
        });
    }

    fn sources(&mut self, ui: &mut Ui, dt: f32) {
        let mut remove = None;
        for i in 0..self.engine.sources.len() {
            let id = self.engine.sources[i].id();
            let peak = self.engine.sources[i].params.meter.take();
            let db = self.level(Some(id), peak, dt);
            let source = &mut self.engine.sources[i];
            let error = source.error();
            let c = &mut source.config;
            let before = c.clone();
            ui.push_id(id, |ui| {
                card(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&c.device.name).strong());
                        ui.weak(match c.kind {
                            SourceKind::Input => "input",
                            SourceKind::SystemAudio => "system audio",
                            SourceKind::TestTone => "440 Hz",
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.button("Remove").clicked() {
                                remove = Some(id);
                            }
                            for (text, hint, on, color) in [
                                ("Mono", "Play both channels in the middle", &mut c.mono, GREEN),
                                ("Solo", "Send only soloed sources", &mut c.solo, YELLOW),
                                ("Mute", "Leave this source out of the mix", &mut c.mute, RED),
                            ] {
                                if ui.add(toggle(text, *on, color)).on_hover_text(hint).clicked() {
                                    *on = !*on;
                                }
                            }
                        });
                    });
                    ui.horizontal(|ui| {
                        let width = (ui.available_width() - 190.0).max(80.0);
                        meter(ui, db, width);
                        gain_slider(ui, &mut c.gain_db, 24.0);
                    });
                    if let Some(e) = &error {
                        ui.colored_label(RED, e);
                    }
                });
            });
            if source.config != before {
                source.apply();
            }
        }
        if let Some(id) = remove {
            self.engine.remove_source(id);
            self.levels.remove(&Some(id));
        }
        if self.engine.sources.is_empty() {
            ui.vertical_centered(|ui| {
                ui.add_space(24.0);
                ui.weak("No sources yet. Add a microphone, system audio or a test tone.");
                ui.add_space(8.0);
            });
        }
        ui.vertical_centered(|ui| self.add_menu(ui));
    }

    fn add_menu(&mut self, ui: &mut Ui) {
        let mut add = None;
        ui.menu_button("+ Add source", |ui| {
            ui.set_min_width(240.0);
            let output = self.engine.output_device();
            ui.weak("Inputs");
            for d in self.devices.iter().filter(|d| d.input) {
                if output.is_some_and(|o| platform::is_same_cable(&o.name, &d.device.name)) {
                    continue;
                }
                if ui.button(&d.device.name).clicked() {
                    add = Some((SourceKind::Input, d.device.clone()));
                    ui.close();
                }
            }
            ui.separator();
            ui.weak("System audio playing on");
            for d in self.devices.iter().filter(|d| can_capture(d)) {
                if ui.button(&d.device.name).clicked() {
                    add = Some((SourceKind::SystemAudio, d.device.clone()));
                    ui.close();
                }
            }
            ui.separator();
            if ui.button("Test tone").clicked() {
                let device = DeviceRef { id: "tone".into(), name: "Test tone".into() };
                add = Some((SourceKind::TestTone, device));
                ui.close();
            }
        });
        if let Some((kind, device)) = add {
            let result = self.engine.add_source(SourceConfig {
                kind,
                device,
                gain_db: 0.0,
                mute: false,
                solo: false,
                mono: false,
            });
            self.report(result);
        }
    }

    fn monitor(&mut self, ui: &mut Ui) {
        let mut choice = None;
        ui.horizontal(|ui| {
            ui.label("Listen to the mix on");
            let selected = self.engine.monitor_device().cloned();
            let name = selected.as_ref().map_or("Off", |d| &d.name);
            ComboBox::from_id_salt("monitor").selected_text(name).width(200.0).show_ui(ui, |ui| {
                if ui.selectable_label(selected.is_none(), "Off").clicked() {
                    choice = Some(None);
                }
                for d in self.devices.iter().filter(|d| d.output) {
                    if platform::is_virtual_output(&d.device.name) {
                        continue;
                    }
                    let is_selected = selected.as_ref().is_some_and(|s| s.id == d.device.id);
                    if ui.selectable_label(is_selected, &d.device.name).clicked() {
                        choice = Some(Some(d.device.clone()));
                    }
                }
            });
            if selected.is_some() {
                if gain_slider(ui, &mut self.engine.monitor_db, 6.0) {
                    self.engine.apply_master();
                }
            } else {
                ui.weak("Use headphones, or the mic will pick it up.");
            }
        });
        if let Some(e) = self.engine.monitor_error() {
            ui.colored_label(RED, e);
        }
        if let Some(device) = choice {
            let result = self.engine.set_monitor(device);
            self.report(result);
        }
    }
}

/// On macOS a device that also records gives its input, not what it plays. On
/// Linux, system audio is already listed among the inputs, as "Monitor of ...".
fn can_capture(d: &DeviceInfo) -> bool {
    let unsupported = cfg!(target_os = "linux") || (cfg!(target_os = "macos") && d.input);
    d.output && !unsupported && !platform::is_virtual_output(&d.device.name)
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        let dt = ctx.input(|i| i.stable_dt).min(0.2);
        self.update_devices();
        self.engine.collect_trash();

        egui::TopBottomPanel::bottom("monitor")
            .frame(egui::Frame::new().fill(PANEL).inner_margin(Margin::symmetric(14, 10)))
            .show(ctx, |ui| self.monitor(ui));
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            self.header(ui, dt);
            self.setup(ui);
            if let Some(message) = self.message.clone() {
                ui.horizontal(|ui| {
                    if ui.button("OK").clicked() {
                        self.message = None;
                    }
                    ui.colored_label(RED, message);
                });
            }
            ScrollArea::vertical().auto_shrink(false).show(ui, |ui| self.sources(ui, dt));
        });

        if self.last_save.elapsed() > Duration::from_secs(1) {
            self.save_if_changed();
        }
        ctx.request_repaint_after(Duration::from_millis(33));
    }

    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        self.save_if_changed();
    }
}

fn card(ui: &mut Ui, content: impl FnOnce(&mut Ui)) {
    egui::Frame::new().fill(PANEL).corner_radius(8).inner_margin(12).show(ui, |ui| {
        ui.set_width(ui.available_width());
        content(ui)
    });
}

fn toggle(text: &str, on: bool, color: Color32) -> Button<'_> {
    if on {
        Button::new(RichText::new(text).strong().color(Color32::BLACK)).fill(color)
    } else {
        Button::new(text)
    }
}

/// Returns whether the value changed. -60 dB means silence.
fn gain_slider(ui: &mut Ui, db: &mut f32, max: f32) -> bool {
    ui.spacing_mut().slider_width = 100.0;
    let slider = Slider::new(db, -60.0..=max)
        .step_by(0.5)
        .custom_formatter(|v, _| if v <= -60.0 { "off".into() } else { format!("{v:+.1} dB") });
    let response = ui.add(slider).on_hover_text("Double-click for 0 dB");
    if response.double_clicked() {
        *db = 0.0;
        return true;
    }
    response.changed()
}

fn meter(ui: &mut Ui, db: f32, width: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(width, 10.0), Sense::hover());
    let painter = ui.painter();
    let radius = CornerRadius::same(3);
    painter.rect_filled(rect, radius, Color32::from_rgb(18, 19, 23));
    let x = |db: f32| rect.left() + rect.width() * (db + 60.0) / 60.0;
    let color = match db {
        d if d > -3.0 => RED,
        d if d > -12.0 => YELLOW,
        _ => GREEN,
    };
    if db > -60.0 {
        let mut filled = rect;
        filled.set_right(x(db));
        painter.rect_filled(filled, radius, color);
    }
    for mark in [-12.0, -3.0] {
        painter.vline(x(mark), rect.y_range(), Stroke::new(1.0, Color32::from_gray(80)));
    }
}
