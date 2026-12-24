use super::App;
use super::theme::Palette;
use crate::update::State;
use eframe::egui::{Align, Layout, RichText, Ui, ViewportCommand};

enum Action {
    Install,
    Restart,
    Dismiss,
}

impl App {
    pub(super) fn update_bar(&mut self, ui: &mut Ui, p: Palette) {
        let (text, button) = match self.updater.state() {
            State::Idle => return,
            State::Available(release) => (
                format!("Version {} is available", release.version),
                Some(("Update", Action::Install)),
            ),
            State::Installing(version) => (format!("Downloading version {version}"), None),
            State::Ready(version) => {
                (format!("Version {version} is ready"), Some(("Restart", Action::Restart)))
            }
            State::Failed(error) => (error.clone(), Some(("Dismiss", Action::Dismiss))),
        };
        let failed = matches!(self.updater.state(), State::Failed(_));
        let mut action = None;
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                match button {
                    Some((label, then)) if ui.button(label).clicked() => action = Some(then),
                    Some(_) => {}
                    None => {
                        ui.spinner();
                    }
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    let color = if failed { p.danger } else { p.text };
                    ui.add(eframe::egui::Label::new(RichText::new(text).color(color)).wrap());
                });
            });
        });
        ui.separator();
        match action {
            Some(Action::Install) => self.updater.install(),
            Some(Action::Dismiss) => self.updater.dismiss(),
            Some(Action::Restart) => {
                self.save_if_changed();
                if self.updater.restart() {
                    ui.ctx().send_viewport_cmd(ViewportCommand::Close);
                }
            }
            None => {}
        }
    }
}
