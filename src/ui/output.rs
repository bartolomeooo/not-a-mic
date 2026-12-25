use super::App;
use super::READING_WIDTH;
use super::ghost::Voice;
use super::theme::{Palette, bold, with_icon};
use super::widgets::{badge, card, reading};
use crate::platform::{Platform, System};
use eframe::egui::{Align, Button, Layout, Rect, RichText, Ui, pos2, vec2};
use egui_phosphor::regular as icon;
use std::sync::mpsc::channel;

const STREAM_HEIGHT: f32 = 84.0;
const GAP_AFTER_GHOST: f32 = 12.0;

impl App {
    pub(super) fn output(&mut self, ui: &mut Ui, p: Palette, dt: f32) {
        let live = self.engine.is_live();
        let missing = !live && self.scan.as_ref().is_some_and(|s| !s.mic_present);
        if missing {
            self.setup_card(ui, p);
            return;
        }
        let voice = match (live, self.engine.muted()) {
            (false, _) => Voice::Starting,
            (true, true) => Voice::Muted,
            (true, false) => Voice::Live,
        };
        let peak = self.engine.take_peak();
        self.master_level.update(if live { peak } else { 0.0 }, dt);

        self.output_header(ui, p, voice);
        ui.add_space(4.0);
        let title = format!("Select \u{201C}{}\u{201D} as input", System::MIC_NAME);
        ui.label(RichText::new(title).font(bold(20.0)));
        ui.label(RichText::new("in any app that uses a microphone").color(p.weak));
        self.talking_ghost(ui, p, voice, dt);
        if let Some(e) = self.engine.mic_error() {
            ui.colored_label(p.danger, e);
        }
    }

    fn output_header(&mut self, ui: &mut Ui, p: Palette, voice: Voice) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Output").font(bold(15.0)));
            match voice {
                Voice::Live => badge(ui, "Live", p.accent_text),
                Voice::Muted => badge(ui, "Muted", p.danger),
                Voice::Starting => badge(ui, "Starting", p.weak),
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let muted = self.engine.muted();
                let button = if muted {
                    let label = with_icon(icon::MICROPHONE, "Unmute");
                    Button::new(label).fill(p.danger.gamma_multiply(0.3))
                } else {
                    Button::new(with_icon(icon::MICROPHONE_SLASH, "Mute"))
                };
                if ui.add(button).on_hover_text("Silence everything at once").clicked() {
                    self.engine.set_muted(!muted);
                }
                reading(ui, self.master_level.text(), READING_WIDTH, p.weak);
            });
        });
    }

    fn talking_ghost(&mut self, ui: &mut Ui, p: Palette, voice: Voice, dt: f32) {
        let waveform = self.engine.waveform();
        self.wave.advance(waveform, dt);
        let mouth = self.ghost.show(ui, p, voice, &self.wave, waveform);
        let stream = Rect::from_min_max(
            mouth + vec2(GAP_AFTER_GHOST, -STREAM_HEIGHT / 2.0),
            pos2(ui.max_rect().right(), mouth.y + STREAM_HEIGHT / 2.0),
        );
        let color = if voice == Voice::Live { p.accent_text } else { p.weak };
        self.wave.paint_flowing_right(ui.painter(), stream, p, waveform, color);
    }

    fn setup_card(&mut self, ui: &mut Ui, p: Palette) {
        let setup = System::SETUP;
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
                        std::thread::spawn(move || tx.send(System::install_mic()));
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
}
