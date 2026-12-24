use super::App;
use super::theme::{Palette, bold, icons};
use super::widgets::{card, picture_button, reading, round_button, toggle, volume};
use super::{PERCENT_WIDTH, READING_WIDTH};
use crate::config::SourceKind;
use eframe::egui::{self, Align, Button, Layout, Margin, RichText, ScrollArea, Ui};
use egui_phosphor::regular as icon;

impl App {
    pub(super) fn sources(&mut self, ui: &mut Ui, p: Palette, dt: f32) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Sources").font(bold(15.0)));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| self.add_menu(ui, p));
        });
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            let mut remove = None;
            card(ui, p, |ui| {
                if self.engine.sources().is_empty() {
                    ui.vertical_centered(|ui| {
                        ui.add_space(20.0);
                        ui.label(RichText::new("Nothing in the mix yet").font(bold(15.0)));
                        let hint = "Add your microphone or the sound of an app.";
                        ui.label(RichText::new(hint).color(p.weak));
                        ui.add_space(20.0);
                    });
                }
                let any_solo = self.engine.sources().iter().any(|s| s.config().solo);
                for i in 0..self.engine.sources().len() {
                    let id = self.engine.sources()[i].id();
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
        let source = &self.engine.sources()[i];
        let id = source.id();
        let peak = source.take_peak();
        let error = source.error();
        let mut config = source.config().clone();
        let level = self.levels.entry(id).or_default();
        level.update(peak, dt);
        let (db, decibels) = (level.db(), level.text());
        let picture = self.icons.get(&config.device.id).cloned().flatten();
        let before = config.clone();
        let c = &mut config;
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
                                let percent = format!("{:.0}%", c.volume.get() * 100.0);
                                reading(ui, percent, PERCENT_WIDTH, p.weak);
                                reading(ui, decibels, READING_WIDTH, p.text);
                            });
                        }
                    });
                });
            });
        });
        if config != before {
            self.engine.configure(id, |c| *c = config);
        }
        remove
    }
}
