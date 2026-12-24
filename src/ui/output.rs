use super::App;
use super::READING_WIDTH;
use super::theme::{Palette, bold, with_icon};
use super::widgets::{badge, card, logo, meter, reading};
use crate::platform::{Platform, System};
use eframe::egui::{Align, Button, Layout, RichText, Ui, vec2};
use egui_phosphor::regular as icon;
use std::sync::mpsc::channel;

impl App {
    pub(super) fn output(&mut self, ui: &mut Ui, p: Palette, dt: f32) {
        let live = self.engine.is_live();
        let missing = !live && self.scan.as_ref().is_some_and(|s| !s.mic_present);
        if missing {
            self.setup_card(ui, p);
            return;
        }
        let muted = self.engine.muted();
        let peak = self.engine.take_peak();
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
                    let title = format!("Select \u{201C}{}\u{201D} as input", System::MIC_NAME);
                    ui.label(RichText::new(title).font(bold(18.0)));
                    let hint = "in any app that uses a microphone";
                    ui.label(RichText::new(hint).color(p.weak));
                });
            });
            ui.add_space(4.0);
            let color = if muted { p.weak } else { p.accent_text };
            self.wave.show(ui, p, self.engine.waveform(), color, dt);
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
