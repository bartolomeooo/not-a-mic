mod add_menu;
mod ghost;
mod listen;
mod notice;
mod output;
mod sources;
mod theme;
mod updates;
mod waker;
mod wave;
mod widgets;

use crate::audio::{Snapshot, host};
use crate::config::Config;
use crate::dsp::ChannelId;
use crate::engine::Engine;
use crate::platform::{Platform, System};
use crate::update::Updater;
use anyhow::{Context as _, Result};
use eframe::egui::{self, ColorImage, Context, Margin, TextureHandle, TextureOptions};
use ghost::Ghost;
use notice::Notice;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};
use theme::palette;
use waker::Waker;
use wave::Wave;
use widgets::Level;

const READING_WIDTH: f32 = 44.0;
const PERCENT_WIDTH: f32 = 36.0;
const ICON_PIXELS: usize = 80;
const FRAME: Duration = Duration::from_millis(33);
const BACKGROUND_FRAME: Duration = Duration::from_millis(66);
const RESTING_FRAME: Duration = Duration::from_secs(1);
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
    wave: Wave,
    levels: HashMap<ChannelId, Level>,
    icons: HashMap<String, Option<TextureHandle>>,
    ghost: Ghost,
    notice: Option<Notice>,
    updater: Updater,
    waker: Waker,
}

impl App {
    pub fn new(
        cc: &eframe::CreationContext,
        config: Config,
        path: PathBuf,
        warning: Option<String>,
    ) -> Result<Self> {
        theme::install(&cc.egui_ctx);
        let saved = config.clone();
        let engine = Engine::new(config);
        let waker = Waker::start(cc.egui_ctx.clone(), engine.sound_sensor());
        Ok(Self {
            engine,
            saved,
            waker,
            path,
            last_save: Instant::now(),
            scans: start_scanning(),
            scan: None,
            install: None,
            master_level: Level::default(),
            wave: Wave::default(),
            levels: HashMap::new(),
            icons: HashMap::new(),
            ghost: Ghost::new(&cc.egui_ctx)?,
            notice: warning.map(Notice::Problem),
            updater: Updater::start(),
        })
    }

    fn report(&mut self, result: Result<()>) {
        self.notice = result.err().map(|e| Notice::Problem(format!("{e:#}")));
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

    fn schedule_next_frame(&self, ctx: &Context) {
        let (focused, hidden) = ctx.input(|i| {
            let window = i.viewport();
            (i.focused, window.minimized == Some(true))
        });
        let moving = self.wave.is_moving()
            || self.master_level.is_moving()
            || self.levels.values().any(Level::is_moving);
        self.waker.set_resting(!hidden && !moving);
        let wait = match (hidden || !moving, focused) {
            (true, _) => RESTING_FRAME,
            (false, true) => FRAME,
            (false, false) => BACKGROUND_FRAME,
        };
        ctx.request_repaint_after(wait);
    }

    fn save_if_changed(&mut self) {
        self.last_save = Instant::now();
        let config = self.engine.config();
        if config != self.saved {
            if let Err(e) = config.save(&self.path) {
                self.notice = Some(Notice::Problem(format!("Cannot save settings: {e:#}")));
            }
            self.saved = config;
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        let had_notice = self.notice.is_some();
        self.poll(ctx);
        let p = palette(ctx);
        let dt = ctx.input(|i| i.stable_dt).min(0.2);

        let bar = egui::Frame::new().fill(p.background).inner_margin(Margin::symmetric(16, 12));
        egui::TopBottomPanel::bottom("listen").frame(bar).show(ctx, |ui| self.listen_bar(ui, p));
        self.drop_old_notice();
        if self.notice.is_some() {
            egui::TopBottomPanel::bottom("notice")
                .frame(bar)
                .show(ctx, |ui| self.notice_bar(ui, p));
        }
        let frame = egui::Frame::new().fill(p.background).inner_margin(Margin::same(16));
        egui::CentralPanel::default().frame(frame).show(ctx, |ui| {
            self.update_bar(ui, p);
            self.output(ui, p, dt);
            self.sources(ui, p, dt);
        });
        self.schedule_next_frame(ctx);
        if self.notice.is_some() != had_notice {
            ctx.request_repaint();
        }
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
