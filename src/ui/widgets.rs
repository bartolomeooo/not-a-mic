use super::theme::{Palette, bold, icons};
use crate::dsp::Waveform;
use eframe::egui::{
    self, Align2, Button, Color32, CornerRadius, CursorIcon, Rect, Response, Sense, StrokeKind,
    TextureHandle, Ui, WidgetInfo, WidgetType, pos2, vec2,
};

pub const MAX_VOLUME: f32 = 2.0;
const SILENCE_DB: f32 = -60.0;

pub fn to_db(gain: f32) -> f32 {
    (20.0 * gain.max(1e-6).log10()).clamp(SILENCE_DB, 0.0)
}

pub fn card(ui: &mut Ui, p: Palette, content: impl FnOnce(&mut Ui)) {
    egui::Frame::new().fill(p.card).corner_radius(14).inner_margin(14).show(ui, |ui| {
        ui.set_width(ui.available_width());
        content(ui)
    });
}

pub fn round_button(ui: &mut Ui, icon: &str, size: f32, fill: Color32, ink: Color32) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    let fill = if response.hovered() { fill.gamma_multiply(0.85) } else { fill };
    ui.painter().circle_filled(rect.center(), size / 2.0, fill);
    if response.has_focus() {
        ui.painter().circle_stroke(rect.center(), size / 2.0 + 2.0, (1.5, ink));
    }
    let font = icons(size * 0.48);
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, icon, font, ink);
    response.on_hover_cursor(CursorIcon::PointingHand)
}

pub fn picture_button(ui: &mut Ui, p: Palette, picture: &TextureHandle, off: bool) -> Response {
    const SIZE: f32 = 40.0;
    let (rect, response) = ui.allocate_exact_size(vec2(SIZE, SIZE), Sense::click());
    let strength = match (off, response.hovered()) {
        (true, _) => 0.35,
        (false, true) => 0.85,
        (false, false) => 1.0,
    };
    let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    let tint = Color32::WHITE.gamma_multiply(strength);
    ui.painter().image(picture.id(), rect, whole, tint);
    if off {
        let center = rect.right_bottom() - vec2(9.0, 9.0);
        ui.painter().circle(center, 10.0, p.danger, (2.0, p.card));
        let icon = egui_phosphor::regular::SPEAKER_SLASH;
        ui.painter().text(center, Align2::CENTER_CENTER, icon, icons(12.0), p.on_color);
    }
    if response.has_focus() {
        ui.painter().rect_stroke(rect, 10.0, (1.5, p.text), StrokeKind::Outside);
    }
    response.on_hover_cursor(CursorIcon::PointingHand)
}

pub fn toggle(ui: &mut Ui, p: Palette, text: &str, on: &mut bool) -> Response {
    let (fill, ink) = if *on { (p.accent, p.on_color) } else { (p.control, p.weak) };
    let label = egui::RichText::new(text).font(bold(12.0)).color(ink);
    ui.spacing_mut().button_padding = vec2(9.0, 4.0);
    let button = Button::new(label).fill(fill).min_size(vec2(0.0, 24.0));
    let response = ui.scope(|ui| {
        ui.spacing_mut().interact_size.y = 24.0;
        ui.add(button)
    });
    let response = response.inner;
    if response.clicked() {
        *on = !*on;
    }
    let state = *on;
    response.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, true, state, text));
    response.on_hover_cursor(CursorIcon::PointingHand)
}

pub fn reading(ui: &mut Ui, text: String, width: f32, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(width, 20.0), Sense::hover());
    let font = egui::FontId::proportional(12.0);
    ui.painter().text(rect.right_center(), Align2::RIGHT_CENTER, text, font, color);
}

pub fn decibels(db: f32) -> String {
    if db <= SILENCE_DB { "-\u{221E} dB".into() } else { format!("{db:.0} dB") }
}

pub fn waveform(ui: &mut Ui, p: Palette, source: &Waveform, color: Color32) {
    const HEIGHT: f32 = 48.0;
    const PITCH: f32 = 3.0;
    const PEAKS_PER_BAR: usize = 2;
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), HEIGHT), Sense::hover());
    let bars = source.bars((rect.width() / PITCH) as usize, PEAKS_PER_BAR);
    let start = rect.right() - bars.len() as f32 * PITCH;
    for (i, peak) in bars.into_iter().enumerate() {
        let height = (peak.sqrt() * HEIGHT).max(2.0);
        let center = pos2(start + (i as f32 + 0.5) * PITCH, rect.center().y);
        let color = if height > 2.0 { color } else { p.control };
        ui.painter().rect_filled(Rect::from_center_size(center, vec2(2.0, height)), 1.0, color);
    }
}

pub fn badge(ui: &mut Ui, text: &str, color: Color32) {
    egui::Frame::new()
        .fill(color.gamma_multiply(0.16))
        .corner_radius(8)
        .inner_margin(egui::Margin::symmetric(8, 3))
        .show(ui, |ui| ui.label(egui::RichText::new(text).font(bold(12.0)).color(color)));
}

pub fn meter(ui: &mut Ui, p: Palette, db: f32, color: Color32, width: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(width, 6.0), Sense::hover());
    paint_level(ui, p, rect, db, color);
}

fn paint_level(ui: &Ui, p: Palette, rect: Rect, db: f32, color: Color32) {
    let radius = CornerRadius::same(3);
    ui.painter().rect_filled(rect, radius, p.control);
    let share = (db - SILENCE_DB) / -SILENCE_DB;
    if share > 0.02 {
        let filled = Rect::from_min_size(rect.min, vec2(rect.width() * share, rect.height()));
        ui.painter().rect_filled(filled, radius, color);
    }
}

pub fn volume(
    ui: &mut Ui,
    p: Palette,
    label: &str,
    value: &mut f32,
    level_db: f32,
    color: Color32,
    width: f32,
) -> Response {
    const KNOB: f32 = 8.0;
    let (rect, mut response) = ui.allocate_exact_size(vec2(width, 20.0), Sense::click_and_drag());
    let track = Rect::from_center_size(rect.center(), vec2(width, 6.0));
    let span = (track.left() + KNOB)..=(track.right() - KNOB);

    let before = *value;
    if response.double_clicked() {
        *value = 1.0;
    } else if let Some(pointer) = response.interact_pointer_pos().filter(|_| response.dragged()) {
        *value = egui::remap_clamp(pointer.x, span.clone(), 0.0..=MAX_VOLUME);
        if (*value - 1.0).abs() < 0.04 {
            *value = 1.0;
        }
    }
    if response.has_focus() {
        let step = ui.input(|i| {
            i.num_presses(egui::Key::ArrowRight) as f32 - i.num_presses(egui::Key::ArrowLeft) as f32
        });
        *value = (*value + step * 0.05).clamp(0.0, MAX_VOLUME);
    }
    if *value != before {
        response.mark_changed();
    }

    paint_level(ui, p, track, level_db, color);
    let x = egui::remap(*value, 0.0..=MAX_VOLUME, span);
    let radius = if response.hovered() || response.has_focus() { KNOB + 1.0 } else { KNOB };
    let center = pos2(x, rect.center().y);
    ui.painter().circle(center, radius, p.text, (2.0, p.card));

    let shown = *value as f64 * 100.0;
    response.widget_info(|| WidgetInfo {
        label: Some(label.to_owned()),
        value: Some(shown),
        ..WidgetInfo::new(WidgetType::Slider)
    });
    response
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text("Drag to change the volume, double-click for 100%")
}
