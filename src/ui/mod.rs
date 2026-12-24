mod add_menu;
mod listen;
mod output;
mod sources;
mod theme;
mod updates;
mod widgets;

use crate::audio::{Snapshot, host};
use crate::config::Config;
use crate::dsp::ChannelId;
use crate::engine::Engine;
use crate::platform::{Platform, System};
use crate::update::Updater;
use anyhow::{Context as _, Result};
use eframe::egui::{self, ColorImage, Context, Margin, RichText, TextureHandle, TextureOptions};
use egui_phosphor::regular as icon;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};
use theme::{icons, palette};
use widgets::{Level, WaveView};

const READING_WIDTH: f32 = 44.0;
const PERCENT_WIDTH: f32 = 36.0;
const GHOST: &[u8] = include_bytes!("../../assets/ghost.png");
const GHOST_MUTED: &[u8] = include_bytes!("../../assets/ghost-muted.png");
const ICON_PIXELS: usize = 80;
const FRAME: Duration = Duration::from_millis(33);
const BACKGROUND_FRAME: Duration = Duration::from_millis(66);
const QUIET_FRAME: Duration = Duration::from_millis(250);
const HIDDEN_FRAME: Duration = Duration::from_secs(1);
const SCAN_INTERVAL: Duration = Duration::from_secs(2);

fn picture(ctx: &Context, name: &str, png: &[u8]) -> Result<TextureHandle> {
    let png = eframe::icon_data::from_png_bytes(png).context("broken built-in picture")?;
    let size = [png.width as usize, png.height as usize];
    let image = ColorImage::from_rgba_unmultiplied(size, &png.rgba);
    Ok(ctx.load_texture(name, image, TextureOptions::LINEAR))
}

pub struct App {
    engine: Engine,
    path: PathBuf,
    saved: Config,
    last_save: Instant,
    scans: Receiver<Snapshot>,
    scan: Option<Snapshot>,
    install: Option<Receiver<Result<()>>>,
    master_level: Level,
    wave: WaveView,
    levels: HashMap<ChannelId, Level>,
    icons: HashMap<String, Option<TextureHandle>>,
    ghost: TextureHandle,
    ghost_muted: TextureHandle,
    message: Option<String>,
    updater: Updater,
}

impl App {
    pub fn new(
        cc: &eframe::CreationContext,
        config: Config,
        path: PathBuf,
        message: Option<String>,
    ) -> Result<Self> {
        theme::install(&cc.egui_ctx);
        Ok(Self {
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
            ghost: picture(&cc.egui_ctx, "ghost", GHOST)?,
            ghost_muted: picture(&cc.egui_ctx, "ghost-muted", GHOST_MUTED)?,
            message,
            updater: Updater::start(),
        })
    }

    fn report(&mut self, result: Result<()>) {
        self.message = result.err().map(|e| format!("{e:#}"));
    }

    fn load_icons(&mut self, ctx: &Context) {
        for app in self.scan.iter().flat_map(|s| &s.apps) {
            self.icons.entry(app.device.id.clone()).or_insert_with(|| {
                let icon = System::app_icon(&app.bundle, ICON_PIXELS)?;
                let size = [icon.size, icon.size];
                let image = ColorImage::from_rgba_premultiplied(size, &icon.rgba);
                Some(ctx.load_texture(&app.device.id, image, TextureOptions::LINEAR))
            });
        }
    }

    fn poll(&mut self, ctx: &Context) {
        self.engine.collect_trash();
        self.updater.poll();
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

    fn frame_time(&self, ctx: &Context) -> Duration {
        let (focused, hidden) = ctx.input(|i| {
            let window = i.viewport();
            (i.focused, window.minimized == Some(true))
        });
        let moving = self.wave.is_moving()
            || self.master_level.is_moving()
            || self.levels.values().any(Level::is_moving);
        match (hidden, moving, focused) {
            (true, _, _) => HIDDEN_FRAME,
            (_, false, _) => QUIET_FRAME,
            (_, _, true) => FRAME,
            (_, _, false) => BACKGROUND_FRAME,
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
            self.update_bar(ui, p);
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
        ctx.request_repaint_after(self.frame_time(ctx));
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

fn start_scanning() -> Receiver<Snapshot> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let host = host();
        loop {
            if let Ok(snapshot) =
                Snapshot::take(&host).inspect_err(|e| eprintln!("cannot list devices: {e:#}"))
                && tx.send(snapshot).is_err()
            {
                return;
            }
            std::thread::sleep(SCAN_INTERVAL);
        }
    });
    rx
}
