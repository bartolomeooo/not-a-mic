use super::App;
use super::theme::{Palette, bold, icons, with_icon};
use super::widgets::{card, icon_button, meter, reading, source_picture, toggle, volume};
use super::{PERCENT_WIDTH, READING_WIDTH};
use crate::config::{SourceConfig, SourceKind};
use crate::dsp::ChannelId;
use eframe::egui::{Align, Button, Label, Layout, RichText, ScrollArea, Ui, vec2};
use egui_phosphor::regular as icon;

const PICTURE_SIZE: f32 = 40.0;
const MUTE_BUTTON_SIZE: f32 = 24.0;
const LEVEL_LINE_HEIGHT: f32 = 16.0;

struct Signal {
    db: f32,
    decibels: String,
    reaches_the_mix: bool,
}

impl App {
    pub(super) fn sources(&mut self, ui: &mut Ui, p: Palette, dt: f32) {
        let empty = self.engine.sources().is_empty();
        ui.horizontal(|ui| {
            ui.label(RichText::new("Sources").font(bold(15.0)));
            if !empty {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    self.add_menu(ui, p, Button::new(with_icon(icon::PLUS, "Add source")));
                });
            }
        });
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            card(ui, p, |ui| {
                if empty {
                    self.first_source(ui, p);
                } else {
                    self.source_list(ui, p, dt);
                }
            });
        });
    }

    fn first_source(&mut self, ui: &mut Ui, p: Palette) {
        ui.vertical_centered(|ui| {
            ui.add_space(16.0);
            ui.label(RichText::new("What should the ghost say?").font(bold(16.0)));
            let hint = "Add your microphone or the sound of an app.";
            ui.label(RichText::new(hint).color(p.weak));
            ui.add_space(8.0);
            let label = RichText::new("Add source").font(bold(14.0)).color(p.on_accent);
            let button = Button::new(label).fill(p.accent).min_size(vec2(120.0, 36.0));
            self.add_menu(ui, p, button);
            ui.add_space(16.0);
        });
    }

    fn source_list(&mut self, ui: &mut Ui, p: Palette, dt: f32) {
        let any_solo = self.engine.sources().iter().any(|s| s.config().solo);
        let mut removed = None;
        for index in 0..self.engine.sources().len() {
            if index > 0 {
                ui.separator();
            }
            removed = self.source_row(ui, p, index, any_solo, dt).or(removed);
        }
        if let Some(id) = removed {
            self.remove_source(id);
        }
    }

    fn source_row(
        &mut self,
        ui: &mut Ui,
        p: Palette,
        index: usize,
        any_solo: bool,
        dt: f32,
    ) -> Option<ChannelId> {
        let source = &self.engine.sources()[index];
        let id = source.id();
        let error = source.error();
        let mut config = source.config().clone();
        let level = self.levels.entry(id).or_default();
        level.update(source.take_peak(), dt);
        let signal = Signal {
            db: level.db(),
            decibels: level.text(),
            reaches_the_mix: !self.engine.muted() && !config.mute && (!any_solo || config.solo),
        };
        let picture = self.icons.get(&config.device.id).and_then(Option::as_ref);

        let mut removed = false;
        ui.push_id(id, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.spacing_mut().interact_size.y = LEVEL_LINE_HEIGHT;
            ui.horizontal(|ui| {
                source_picture(ui, p, picture, symbol(config.kind), PICTURE_SIZE, config.mute);
                ui.vertical(|ui| {
                    removed = name_and_switches(ui, p, &mut config);
                    match error {
                        Some(error) => {
                            ui.label(RichText::new(error).color(p.danger));
                        }
                        None => {
                            volume_line(ui, p, &mut config, &signal);
                            level_line(ui, p, &signal);
                        }
                    }
                });
            });
        });
        if config != *self.engine.sources()[index].config() {
            self.engine.configure(id, |current| *current = config);
        }
        removed.then_some(id)
    }
}

fn symbol(kind: SourceKind) -> &'static str {
    match kind {
        SourceKind::Input => icon::MICROPHONE,
        SourceKind::SystemAudio => icon::SPEAKER_HIGH,
        SourceKind::App => icon::APP_WINDOW,
        SourceKind::TestTone => icon::WAVE_SINE,
    }
}

fn name_and_switches(ui: &mut Ui, p: Palette, config: &mut SourceConfig) -> bool {
    let mut removed = false;
    ui.horizontal(|ui| {
        ui.set_height(24.0);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let trash = RichText::new(icon::TRASH).font(icons(16.0)).color(p.weak);
            removed = ui.add(Button::new(trash).frame(false)).on_hover_text("Remove").clicked();
            toggle(ui, p, "Mono", &mut config.mono)
                .on_hover_text("Play both channels in the middle");
            toggle(ui, p, "Solo", &mut config.solo).on_hover_text("Send only soloed sources");
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                let name = RichText::new(&config.device.name).font(bold(14.0));
                ui.add(Label::new(name).truncate());
            });
        });
    });
    removed
}

fn volume_line(ui: &mut Ui, p: Palette, config: &mut SourceConfig, signal: &Signal) {
    ui.horizontal(|ui| {
        let (symbol, ink, action) = if config.mute {
            (icon::SPEAKER_SLASH, p.danger, "Unmute")
        } else {
            (icon::SPEAKER_HIGH, p.text, "Mute")
        };
        if icon_button(ui, symbol, MUTE_BUTTON_SIZE, ink, action).clicked() {
            config.mute = !config.mute;
        }
        let width = ui.available_width() - READING_WIDTH - ui.spacing().item_spacing.x;
        let color = if signal.reaches_the_mix { p.level } else { p.hover };
        volume(ui, p, &config.device.name, &mut config.volume, color, width);
        let percent = format!("{:.0}%", config.volume.get() * 100.0);
        ui.add_space(READING_WIDTH - PERCENT_WIDTH);
        ui.spacing_mut().item_spacing.x = 0.0;
        reading(ui, percent, PERCENT_WIDTH, p.text);
    });
}

fn level_line(ui: &mut Ui, p: Palette, signal: &Signal) {
    ui.horizontal(|ui| {
        let gap = ui.spacing().item_spacing.x;
        ui.add_space(MUTE_BUTTON_SIZE + gap);
        let color = if signal.reaches_the_mix { p.accent_text } else { p.hover };
        meter(ui, p, signal.db, color, ui.available_width() - READING_WIDTH - gap);
        reading(ui, signal.decibels.clone(), READING_WIDTH, p.weak);
    });
}
