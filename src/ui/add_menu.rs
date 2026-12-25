use super::App;
use super::theme::{Palette, with_icon};
use crate::audio::DeviceInfo;
use crate::config::{DeviceRef, SourceConfig, SourceKind};
use crate::platform::{Platform, System};
use eframe::egui::containers::menu::MenuButton;
use eframe::egui::{Button, RichText, ScrollArea, Ui, vec2};
use egui_phosphor::regular as icon;

impl App {
    pub(super) fn add_menu(&mut self, ui: &mut Ui, p: Palette, button: Button) {
        let mut add = None;
        MenuButton::from_button(button).ui(ui, |ui| {
            ui.set_min_width(260.0);
            ScrollArea::vertical().max_height(400.0).show(ui, |ui| {
                let devices = self.scan.as_ref().map_or(&[][..], |s| &s.devices);
                let sources = self.engine.sources();
                let icons = &self.icons;
                let mut section =
                    |ui: &mut Ui, title: &str, symbol: &str, kind, items: Vec<DeviceRef>| {
                        let items: Vec<_> = items
                            .into_iter()
                            .filter(|d| {
                                !sources.iter().any(|s| {
                                    s.config().kind == kind && s.config().device.id == d.id
                                })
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
                        .filter(|d| wanted(d) && !System::is_own_device(&d.device.name))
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
}

fn can_capture(d: &DeviceInfo) -> bool {
    let unsupported = cfg!(target_os = "linux") || (cfg!(target_os = "macos") && d.input);
    d.output && !unsupported
}
