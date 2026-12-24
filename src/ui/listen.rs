use super::App;
use super::theme::{Palette, icons};
use super::widgets::{SILENCE_DB, volume};
use crate::platform::{Platform, System};
use eframe::egui::{ComboBox, RichText, Ui};
use egui_phosphor::regular as icon;

impl App {
    pub(super) fn listen_bar(&mut self, ui: &mut Ui, p: Palette) {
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
                    if System::is_own_device(&d.device.name) {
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
                let mut value = self.engine.monitor_volume();
                if volume(ui, p, "Listening volume", &mut value, SILENCE_DB, p.level, width)
                    .changed()
                {
                    self.engine.set_monitor_volume(value);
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
