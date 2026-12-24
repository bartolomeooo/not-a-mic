use super::theme::{Palette, bold, icons};
use crate::config::Volume;
use crate::dsp::{WAVEFORM_PEAKS_PER_SECOND, Waveform};
use eframe::egui::{
    self, Align2, Button, Color32, CornerRadius, CursorIcon, Mesh, Rect, Response, Sense,
    StrokeKind, TextureHandle, Ui, WidgetInfo, WidgetType, pos2, vec2,
};

pub const SILENCE_DB: f32 = -60.0;

fn to_db(gain: f32) -> f32 {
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

pub fn logo(ui: &mut Ui, logo: &TextureHandle, fill: Color32) {
    const SIZE: f32 = 56.0;
    let (rect, _) = ui.allocate_exact_size(vec2(SIZE, SIZE), Sense::hover());
    ui.painter().circle_filled(rect.center(), SIZE / 2.0, fill);
    let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    ui.painter().image(logo.id(), rect.shrink(8.0), whole, Color32::WHITE);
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
    let (fill, ink) = if *on { (p.accent, p.on_accent) } else { (p.control, p.weak) };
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

#[derive(Default)]
pub struct WaveView {
    position: f64,
    moving: bool,
}

impl WaveView {
    pub fn is_moving(&self) -> bool {
        self.moving
    }

    pub fn show(&mut self, ui: &mut Ui, p: Palette, source: &Waveform, color: Color32, dt: f32) {
        const HEIGHT: f32 = 48.0;
        const PITCH: f32 = 3.0;
        const PEAKS_PER_BAR: usize = 4;
        const DELAY: f64 = 6.0;
        const JUMP: f64 = 40.0;

        let target = source.written() as f64 - DELAY;
        self.position += dt as f64 * WAVEFORM_PEAKS_PER_SECOND as f64;
        self.position += (target - self.position) * approach(dt, 0.5) as f64;
        if (target - self.position).abs() > JUMP {
            self.position = target;
        }

        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), HEIGHT), Sense::hover());
        let painter = ui.painter().with_clip_rect(rect);
        let newest = self.position / PEAKS_PER_BAR as f64;
        let count = (rect.width() / PITCH) as i64 + 2;
        self.moving = false;
        let mut bars = Mesh::default();
        bars.reserve_vertices(count as usize * 4);
        bars.reserve_triangles(count as usize * 2);
        for bar in newest.floor() as i64 - count..newest.floor() as i64 {
            let first = usize::try_from(bar * PEAKS_PER_BAR as i64).ok();
            let peak = first.map_or(0.0, |first| source.loudest(first, PEAKS_PER_BAR));
            let height = (peak.sqrt() * HEIGHT).max(2.0);
            self.moving |= height > 2.0;
            let x = rect.right() - ((newest - bar as f64) as f32 - 0.5) * PITCH;
            let area = Rect::from_center_size(pos2(x, rect.center().y), vec2(2.0, height));
            bars.add_colored_rect(area, if height > 2.0 { color } else { p.control });
        }
        painter.add(bars);
    }
}

fn approach(dt: f32, seconds: f32) -> f32 {
    1.0 - (-dt / seconds).exp()
}

pub struct Level {
    recent: [f32; 3],
    frame: usize,
    shown: f32,
    text: f32,
    text_age: f32,
}

impl Default for Level {
    fn default() -> Self {
        Self { recent: [0.0; 3], frame: 0, shown: SILENCE_DB, text: SILENCE_DB, text_age: 0.0 }
    }
}

impl Level {
    pub fn update(&mut self, gain: f32, dt: f32) {
        const ATTACK: f32 = 0.03;
        const RELEASE: f32 = 0.35;
        const TEXT_INTERVAL: f32 = 0.2;

        self.recent[self.frame % self.recent.len()] = gain;
        self.frame += 1;
        let target = to_db(self.recent.iter().copied().fold(0.0, f32::max));
        let seconds = if target > self.shown { ATTACK } else { RELEASE };
        self.shown += (target - self.shown) * approach(dt, seconds);
        self.text_age += dt;
        if self.text_age >= TEXT_INTERVAL {
            self.text = self.shown;
            self.text_age = 0.0;
        }
    }

    pub fn is_moving(&self) -> bool {
        self.shown > SILENCE_DB + 0.1
    }

    pub fn db(&self) -> f32 {
        self.shown
    }

    pub fn text(&self) -> String {
        if self.text < SILENCE_DB + 0.5 {
            "-\u{221E} dB".into()
        } else {
            format!("{:.0} dB", self.text)
        }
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
    if share > 0.005 {
        let width = (rect.width() * share).max(rect.height());
        let filled = Rect::from_min_size(rect.min, vec2(width, rect.height()));
        ui.painter().rect_filled(filled, radius, color);
    }
}

pub fn volume(
    ui: &mut Ui,
    p: Palette,
    label: &str,
    volume: &mut Volume,
    level_db: f32,
    color: Color32,
    width: f32,
) -> Response {
    const KNOB: f32 = 8.0;
    let (rect, mut response) = ui.allocate_exact_size(vec2(width, 20.0), Sense::click_and_drag());
    let track = Rect::from_center_size(rect.center(), vec2(width, 6.0));
    let span = (track.left() + KNOB)..=(track.right() - KNOB);

    let mut value = volume.get();
    let before = value;
    if response.double_clicked() {
        value = 1.0;
    } else if let Some(pointer) = response.interact_pointer_pos().filter(|_| response.dragged()) {
        value = egui::remap_clamp(pointer.x, span.clone(), 0.0..=Volume::MAX);
        if (value - 1.0).abs() < 0.04 {
            value = 1.0;
        }
    }
    if response.has_focus() {
        let step = ui.input(|i| {
            i.num_presses(egui::Key::ArrowRight) as f32 - i.num_presses(egui::Key::ArrowLeft) as f32
        });
        value = (value + step * 0.05).clamp(0.0, Volume::MAX);
    }
    if value != before {
        *volume = Volume::new(value);
        response.mark_changed();
    }

    paint_level(ui, p, track, level_db, color);
    let x = egui::remap(value, 0.0..=Volume::MAX, span);
    let radius = if response.hovered() || response.has_focus() { KNOB + 1.0 } else { KNOB };
    let center = pos2(x, rect.center().y);
    ui.painter().circle(center, radius, p.text, (2.0, p.card));

    let shown = value as f64 * 100.0;
    response.widget_info(|| WidgetInfo {
        label: Some(label.to_owned()),
        value: Some(shown),
        ..WidgetInfo::new(WidgetType::Slider)
    });
    response
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text("Drag to change the volume, double-click for 100%")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn level_moves_smoothly_and_settles() {
        let mut level = Level::default();
        let mut last = level.db();
        for _ in 0..30 {
            level.update(0.5, 1.0 / 60.0);
            assert!(level.db() >= last);
            last = level.db();
        }
        assert!((last + 6.0).abs() < 0.1);
        level.update(0.0, 1.0 / 60.0);
        assert!((level.db() - last).abs() < 0.1);
        (0..3).for_each(|_| level.update(0.0, 1.0 / 60.0));
        assert!(level.db() < last && level.db() > last - 8.0);
        (0..300).for_each(|_| level.update(0.0, 1.0 / 60.0));
        assert_eq!(level.text(), "-\u{221E} dB");
    }
}
