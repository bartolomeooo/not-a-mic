mod theme;
mod widgets;

use crate::audio::{DeviceInfo, Snapshot, host};
use crate::config::{Config, DeviceRef, SourceConfig, SourceKind};
use crate::dsp::volume_to_gain;
use crate::engine::Engine;
use crate::platform;
use eframe::egui::{
    self, Align, Button, ColorImage, ComboBox, Context, Layout, Margin, RichText, ScrollArea,
    TextureHandle, TextureOptions, Ui, vec2,
};
use egui_phosphor::regular as icon;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};
use theme::{Palette, bold, icons, palette, with_icon};
use widgets::{
    Level, SILENCE_DB, WaveView, badge, card, logo, meter, picture_button, reading, round_button,
    toggle, volume,
};

const READING_WIDTH: f32 = 44.0;
const PERCENT_WIDTH: f32 = 36.0;
const GHOST: &[u8] = include_bytes!("../../assets/ghost.png");
const GHOST_MUTED: &[u8] = include_bytes!("../../assets/ghost-muted.png");
const ICON_PIXELS: usize = 80;
const FRAME: Duration = Duration::from_millis(16);
const BACKGROUND_FRAME: Duration = Duration::from_millis(33);
const SCAN_INTERVAL: Duration = Duration::from_secs(2);

fn picture(ctx: &Context, name: &str, png: &[u8]) -> TextureHandle {
    let png = eframe::icon_data::from_png_bytes(png).expect("a valid built-in picture");
    let size = [png.width as usize, png.height as usize];
    let image = ColorImage::from_rgba_unmultiplied(size, &png.rgba);
    ctx.load_texture(name, image, TextureOptions::LINEAR)
}

pub struct App {
    engine: Engine,
    path: PathBuf,
    saved: Config,
    last_save: Instant,
    scans: Receiver<Snapshot>,
    scan: Option<Snapshot>,
    install: Option<Receiver<anyhow::Result<()>>>,
    master_level: Level,
    wave: WaveView,
    levels: HashMap<u64, Level>,
    icons: HashMap<String, Option<TextureHandle>>,
    ghost: TextureHandle,
    ghost_muted: TextureHandle,
    message: Option<String>,
}

impl App {
    pub fn new(
        cc: &eframe::CreationContext,
        config: Config,
        path: PathBuf,
        message: Option<String>,
    ) -> Self {
        theme::install(&cc.egui_ctx);
        Self {
            saved: config.clone(),
            engine: Engine::new(config),
            path,
            last_save: Instant::now(),
            scans: start_scanning(),
            scan: None,
            install: None,
            master_level: Level::default(),
            wave: WaveView::default(),
            levels: HashMap::new(),
            icons: HashMap::new(),
            ghost: picture(&cc.egui_ctx, "ghost", GHOST),
            ghost_muted: picture(&cc.egui_ctx, "ghost-muted", GHOST_MUTED),
            message,
        }
    }

    fn report(&mut self, result: anyhow::Result<()>) {
        self.message = result.err().map(|e| format!("{e:#}"));
    }

    fn load_icons(&mut self, ctx: &Context) {
        for app in self.scan.iter().flat_map(|s| &s.apps) {
            self.icons.entry(app.device.id.clone()).or_insert_with(|| {
                let icon = platform::app_icon(&app.bundle, ICON_PIXELS)?;
                let size = [icon.size, icon.size];
                let image = ColorImage::from_rgba_premultiplied(size, &icon.rgba);
                Some(ctx.load_texture(&app.device.id, image, TextureOptions::LINEAR))
            });
        }
    }

    fn poll(&mut self, ctx: &Context) {
        self.engine.collect_trash();
        if let Some(scan) = self.scans.try_iter().last() {
            self.engine.tick(&scan);
            self.scan = Some(scan);
            self.load_icons(ctx);
        }
        if let Some(result) = self.install.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.install = None;
            self.report(result);
        }
        if self.last_save.elapsed() > Duration::from_secs(1) {
            self.save_if_changed();
        }
    }

    fn save_if_changed(&mut self) {
        self.last_save = Instant::now();
        let config = self.engine.config();
        if config != self.saved {
            if let Err(e) = config.save(&self.path) {
                self.message = Some(format!("Cannot save settings: {e:#}"));
            }
            self.saved = config;
        }
    }

    fn output(&mut self, ui: &mut Ui, p: Palette, dt: f32) {
        let live = self.engine.is_live();
        let missing = !live && self.scan.as_ref().is_some_and(|s| !s.mic_present);
        if missing {
            self.setup_card(ui, p);
            return;
        }
        let muted = self.engine.muted();
        let peak = self.engine.master.meter.take();
        self.master_level.update(if live { peak } else { 0.0 }, dt);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Output").font(bold(15.0)));
            match (live, muted) {
                (true, false) => badge(ui, "Live", p.accent_text),
                (true, true) => badge(ui, "Muted", p.danger),
                _ => badge(ui, "Starting", p.weak),
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let button = if muted {
                    let label = with_icon(icon::MICROPHONE, "Unmute");
                    Button::new(label).fill(p.danger.gamma_multiply(0.3))
                } else {
                    Button::new(with_icon(icon::MICROPHONE_SLASH, "Mute"))
                };
                if ui.add(button).clicked() {
                    self.engine.set_muted(!muted);
                }
            });
        });
        ui.add_space(4.0);
        ui.vertical(|ui| {
            ui.horizontal(|ui| {
                let (ghost, fill) = match (live, muted) {
                    (_, true) => (&self.ghost_muted, p.danger),
                    (true, _) => (&self.ghost, p.accent),
                    _ => (&self.ghost, p.weak),
                };
                logo(ui, ghost, fill);
                ui.add_space(4.0);
                ui.vertical(|ui| {
                    ui.add_space(4.0);
                    let title = format!("Select \u{201C}{}\u{201D} as input", platform::MIC_NAME);
                    ui.label(RichText::new(title).font(bold(18.0)));
                    let hint = "in any app that uses a microphone";
                    ui.label(RichText::new(hint).color(p.weak));
                });
            });
            ui.add_space(4.0);
            let color = if muted { p.weak } else { p.accent_text };
            self.wave.show(ui, p, &self.engine.master.waveform, color, dt);
            ui.horizontal(|ui| {
                let width = ui.available_width() - READING_WIDTH - 8.0;
                let color = if muted { p.weak } else { p.level };
                meter(ui, p, self.master_level.db(), color, width);
                reading(ui, self.master_level.text(), READING_WIDTH, p.text);
            });
            if let Some(e) = self.engine.mic_error() {
                ui.colored_label(p.danger, e);
            }
        });
    }

    fn setup_card(&mut self, ui: &mut Ui, p: Palette) {
        let setup = platform::SETUP;
        card(ui, p, |ui| {
            ui.label(RichText::new("One step left").font(bold(18.0)));
            ui.label(RichText::new(setup.text).color(p.weak));
            if let Some(text) = setup.button {
                let busy = self.install.is_some();
                let label = RichText::new(text).font(bold(14.0)).color(p.on_accent);
                let button = Button::new(label).fill(p.accent).min_size(vec2(0.0, 36.0));
                ui.horizontal(|ui| {
                    if ui.add_enabled(!busy, button).clicked() {
                        let (tx, rx) = channel();
                        std::thread::spawn(move || tx.send(platform::install_mic()));
                        self.install = Some(rx);
                    }
                    if busy {
                        ui.spinner();
                    }
                });
            }
            if let Some(link) = setup.link {
                ui.hyperlink(link);
            }
        });
    }

    fn sources(&mut self, ui: &mut Ui, p: Palette, dt: f32) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Sources").font(bold(15.0)));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| self.add_menu(ui, p));
        });
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            let mut remove = None;
            card(ui, p, |ui| {
                if self.engine.sources.is_empty() {
                    ui.vertical_centered(|ui| {
                        ui.add_space(20.0);
                        ui.label(RichText::new("Nothing in the mix yet").font(bold(15.0)));
                        let hint = "Add your microphone or the sound of an app.";
                        ui.label(RichText::new(hint).color(p.weak));
                        ui.add_space(20.0);
                    });
                }
                let any_solo = self.engine.sources.iter().any(|s| s.config.solo);
                for i in 0..self.engine.sources.len() {
                    let id = self.engine.sources[i].id();
                    if i > 0 {
                        ui.separator();
                    }
                    if self.source_row(ui, p, i, any_solo, dt) {
                        remove = Some(id);
                    }
                }
            });
            if let Some(id) = remove {
                self.engine.remove_source(id);
                self.levels.remove(&id);
            }
        });
    }

    fn source_row(&mut self, ui: &mut Ui, p: Palette, i: usize, any_solo: bool, dt: f32) -> bool {
        let source = &self.engine.sources[i];
        let id = source.id();
        let peak = source.params.meter.take() * volume_to_gain(source.config.volume);
        let level = self.levels.entry(id).or_default();
        level.update(peak, dt);
        let (db, decibels) = (level.db(), level.text());
        let device_id = &self.engine.sources[i].config.device.id;
        let picture = self.icons.get(device_id).cloned().flatten();
        let source = &mut self.engine.sources[i];
        let error = source.error();
        let before = source.config.clone();
        let c = &mut source.config;
        let heard = !c.mute && (!any_solo || c.solo);
        let mut remove = false;
        ui.push_id(id, |ui| {
            egui::Frame::new().inner_margin(Margin::symmetric(0, 6)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    let symbol = match (c.mute, c.kind) {
                        (true, SourceKind::Input) => icon::MICROPHONE_SLASH,
                        (true, _) => icon::SPEAKER_SLASH,
                        (_, SourceKind::Input) => icon::MICROPHONE,
                        (_, SourceKind::SystemAudio) => icon::SPEAKER_HIGH,
                        (_, SourceKind::App) => icon::APP_WINDOW,
                        (_, SourceKind::TestTone) => icon::WAVE_SINE,
                    };
                    let (fill, ink) = if c.mute {
                        (p.danger.gamma_multiply(0.16), p.danger)
                    } else {
                        (p.control, p.text)
                    };
                    let hint = if c.mute { "Unmute" } else { "Mute" };
                    let button = match &picture {
                        Some(picture) => picture_button(ui, p, picture, c.mute),
                        None => round_button(ui, symbol, 40.0, fill, ink),
                    };
                    if button.on_hover_text(hint).clicked() {
                        c.mute = !c.mute;
                    }
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.set_height(24.0);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let trash = RichText::new(icon::TRASH).font(icons(16.0));
                                let trash = Button::new(trash.color(p.weak)).frame(false);
                                remove = ui.add(trash).on_hover_text("Remove").clicked();
                                toggle(ui, p, "Mono", &mut c.mono)
                                    .on_hover_text("Play both channels in the middle");
                                toggle(ui, p, "Solo", &mut c.solo)
                                    .on_hover_text("Send only soloed sources");
                                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                                    let name = RichText::new(&c.device.name).font(bold(14.0));
                                    ui.add(egui::Label::new(name).truncate());
                                });
                            });
                        });
                        if let Some(e) = &error {
                            ui.label(RichText::new(e).color(p.danger));
                        } else {
                            let color = if heard { p.level } else { p.hover };
                            ui.horizontal(|ui| {
                                let readings = PERCENT_WIDTH + READING_WIDTH + 16.0;
                                let width = ui.available_width() - readings;
                                volume(ui, p, &c.device.name, &mut c.volume, db, color, width);
                                let percent = format!("{:.0}%", c.volume * 100.0);
                                reading(ui, percent, PERCENT_WIDTH, p.weak);
                                reading(ui, decibels, READING_WIDTH, p.text);
                            });
                        }
                    });
                });
            });
        });
        if source.config != before {
            source.apply();
        }
        remove
    }

    fn add_menu(&mut self, ui: &mut Ui, p: Palette) {
        let mut add = None;
        let label = with_icon(icon::PLUS, "Add source");
        ui.menu_button(label, |ui| {
            ui.set_min_width(260.0);
            ScrollArea::vertical().max_height(400.0).show(ui, |ui| {
                let devices = self.scan.as_ref().map_or(&[][..], |s| &s.devices);
                let sources = &self.engine.sources;
                let icons = &self.icons;
                let mut section =
                    |ui: &mut Ui, title: &str, symbol: &str, kind, items: Vec<DeviceRef>| {
                        let items: Vec<_> = items
                            .into_iter()
                            .filter(|d| {
                                !sources
                                    .iter()
                                    .any(|s| s.config.kind == kind && s.config.device.id == d.id)
                            })
                            .collect();
                        if items.is_empty() {
                            return;
                        }
                        ui.label(RichText::new(title).small().color(p.weak));
                        for device in items {
                            let button = match icons.get(&device.id).and_then(Option::as_ref) {
                                Some(picture) => Button::image_and_text(
                                    (picture.id(), vec2(20.0, 20.0)),
                                    &device.name,
                                ),
                                None => Button::new(with_icon(symbol, &device.name)),
                            };
                            if ui.add(button.frame_when_inactive(false)).clicked() {
                                add = Some((kind, device));
                                ui.close();
                            }
                        }
                        ui.add_space(6.0);
                    };
                let pick = |wanted: fn(&DeviceInfo) -> bool| -> Vec<DeviceRef> {
                    devices
                        .iter()
                        .filter(|d| wanted(d) && !platform::is_own_device(&d.device.name))
                        .map(|d| d.device.clone())
                        .collect()
                };
                section(ui, "Microphones", icon::MICROPHONE, SourceKind::Input, pick(|d| d.input));
                let apps =
                    self.scan.iter().flat_map(|s| &s.apps).map(|a| a.device.clone()).collect();
                section(ui, "Apps", icon::APP_WINDOW, SourceKind::App, apps);
                section(
                    ui,
                    "Everything playing on",
                    icon::SPEAKER_HIGH,
                    SourceKind::SystemAudio,
                    pick(can_capture),
                );
                let tone = DeviceRef { id: "tone".into(), name: "Test tone".into() };
                section(ui, "Try it out", icon::WAVE_SINE, SourceKind::TestTone, vec![tone]);
            });
        });
        if let Some((kind, device)) = add {
            let result = self.engine.add_source(SourceConfig::new(kind, device));
            self.report(result);
        }
    }

    fn listen_bar(&mut self, ui: &mut Ui, p: Palette) {
        let mut choice = None;
        ui.horizontal(|ui| {
            ui.label(RichText::new(icon::HEADPHONES).font(icons(20.0)));
            ui.label("Listen");
            let selected = self.engine.monitor_device().cloned();
            let name = selected.as_ref().map_or("Off", |d| &d.name);
            let combo =
                ComboBox::from_id_salt("listen").selected_text(name).width(170.0).truncate();
            let response = combo.show_ui(ui, |ui| {
                if ui.selectable_label(selected.is_none(), "Off").clicked() {
                    choice = Some(None);
                }
                for d in self.scan.iter().flat_map(|s| &s.devices).filter(|d| d.output) {
                    if platform::is_own_device(&d.device.name) {
                        continue;
                    }
                    let current = selected.as_ref().is_some_and(|s| s.id == d.device.id);
                    if ui.selectable_label(current, &d.device.name).clicked() {
                        choice = Some(Some(d.device.clone()));
                    }
                }
            });
            response.response.on_hover_text("Hear the mix yourself. Use headphones.");
            if selected.is_some() {
                let width = ui.available_width();
                let value = &mut self.engine.monitor_volume;
                if volume(ui, p, "Listening volume", value, SILENCE_DB, p.level, width).changed() {
                    self.engine.apply_master();
                }
            }
        });
        if let Some(e) = self.engine.monitor_error() {
            ui.colored_label(p.danger, e);
        }
        if let Some(device) = choice {
            let result = self.engine.set_monitor(device);
            self.report(result);
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        self.poll(ctx);
        let p = palette(ctx);
        let dt = ctx.input(|i| i.stable_dt).min(0.2);

        egui::TopBottomPanel::bottom("listen")
            .frame(egui::Frame::new().fill(p.background).inner_margin(Margin::symmetric(16, 12)))
            .show(ctx, |ui| self.listen_bar(ui, p));
        let frame = egui::Frame::new().fill(p.background).inner_margin(Margin::same(16));
        egui::CentralPanel::default().frame(frame).show(ctx, |ui| {
            self.output(ui, p, dt);
            if let Some(message) = self.message.clone() {
                ui.horizontal(|ui| {
                    if ui
                        .button(RichText::new(icon::X).font(icons(14.0)))
                        .on_hover_text("Dismiss")
                        .clicked()
                    {
                        self.message = None;
                    }
                    ui.add(egui::Label::new(RichText::new(message).color(p.danger)).wrap());
                });
            }
            ui.add_space(8.0);
            self.sources(ui, p, dt);
        });
        let focused = ctx.input(|i| i.focused);
        ctx.request_repaint_after(if focused { FRAME } else { BACKGROUND_FRAME });
    }

    fn save(&mut self, _: &mut dyn eframe::Storage) {
        self.save_if_changed();
    }

    fn auto_save_interval(&self) -> Duration {
        Duration::from_secs(5)
    }

    fn persist_egui_memory(&self) -> bool {
        false
    }

    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        self.save_if_changed();
    }
}

fn can_capture(d: &DeviceInfo) -> bool {
    let unsupported = cfg!(target_os = "linux") || (cfg!(target_os = "macos") && d.input);
    d.output && !unsupported
}

fn start_scanning() -> Receiver<Snapshot> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let host = host();
        loop {
            if let Ok(snapshot) =
                Snapshot::take(&host).inspect_err(|e| eprintln!("cannot list devices: {e:#}"))
            {
                if tx.send(snapshot).is_err() {
                    return;
                }
            }
            std::thread::sleep(SCAN_INTERVAL);
        }
    });
    rx
}
