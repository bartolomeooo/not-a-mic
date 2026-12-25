use super::App;
use super::theme::{Palette, icons};
use crate::config::SourceConfig;
use crate::dsp::ChannelId;
use eframe::egui::{Align, Button, Label, Layout, RichText, Ui};
use egui_phosphor::regular as icon;
use std::time::{Duration, Instant};

const UNDO_TIME: Duration = Duration::from_secs(8);

pub enum Notice {
    Problem(String),
    Removed { source: SourceConfig, position: usize, at: Instant },
}

impl Notice {
    fn is_over(&self) -> bool {
        matches!(self, Self::Removed { at, .. } if at.elapsed() > UNDO_TIME)
    }
}

impl App {
    pub(super) fn remove_source(&mut self, id: ChannelId) {
        self.levels.remove(&id);
        if let Some((position, source)) = self.engine.remove_source(id) {
            self.notice = Some(Notice::Removed { source, position, at: Instant::now() });
        }
    }

    pub(super) fn drop_old_notice(&mut self) {
        if self.notice.as_ref().is_some_and(Notice::is_over) {
            self.notice = None;
        }
    }

    pub(super) fn notice_bar(&mut self, ui: &mut Ui, p: Palette) {
        let (text, color, can_undo) = match &self.notice {
            None => return,
            Some(Notice::Problem(text)) => (text.clone(), p.danger, false),
            Some(Notice::Removed { source, .. }) => {
                (format!("{} removed", source.device.name), p.text, true)
            }
        };
        let (mut undo, mut dismiss) = (false, false);
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let close = RichText::new(icon::X).font(icons(14.0)).color(p.weak);
                dismiss =
                    ui.add(Button::new(close).frame(false)).on_hover_text("Dismiss").clicked();
                undo = can_undo && ui.button("Undo").clicked();
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.add(Label::new(RichText::new(text).color(color)).wrap());
                });
            });
        });
        if undo {
            if let Some(Notice::Removed { source, position, .. }) = self.notice.take() {
                let result = self.engine.insert_source(position, source);
                self.report(result);
            }
        } else if dismiss {
            self.notice = None;
        }
    }
}
