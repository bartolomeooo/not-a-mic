use super::theme::{Palette, bold, icons};
use crate::config::Volume;
use eframe::egui::{
    self, Align2, Button, Color32, CornerRadius, CursorIcon, Mesh, Rect, Response, Sense,
    TextureHandle, Ui, WidgetInfo, WidgetType, pos2, vec2,
};

const SILENCE_DB: f32 = -60.0;
const LOUDNESS_MARKS_DB: [f32; 4] = [SILENCE_DB, -24.0, -10.0, -1.0];

fn to_db(gain: f32) -> f32 {
    (20.0 * gain.max(1e-6).log10()).clamp(SILENCE_DB, 0.0)
}

pub fn card(ui: &mut Ui, p: Palette, content: impl FnOnce(&mut Ui)) {
    egui::Frame::new().fill(p.card).corner_radius(14).inner_margin(14).show(ui, |ui| {
        ui.set_width(ui.available_width());
        content(ui)
    });
}

pub fn icon_button(ui: &mut Ui, symbol: &str, size: f32, ink: Color32, action: &str) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    if response.hovered() || response.has_focus() {
        ui.painter().rect_filled(rect, 8.0, ui.visuals().widgets.hovered.bg_fill);
    }
    let font = icons(size * 0.72);
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, symbol, font, ink);
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, action));
    response.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(action)
}

pub fn source_picture(
    ui: &mut Ui,
    p: Palette,
    picture: Option<&TextureHandle>,
    symbol: &str,
    size: f32,
    dimmed: bool,
) {
    let (rect, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    let strength = if dimmed { 0.35 } else { 1.0 };
    if let Some(picture) = picture {
        let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        let tint = Color32::WHITE.gamma_multiply(strength);
        ui.painter().image(picture.id(), rect, whole, tint);
    } else {
        ui.painter().circle_filled(rect.center(), size / 2.0, p.control);
        let ink = p.text.gamma_multiply(strength);
        let font = icons(size * 0.48);
        ui.painter().text(rect.center(), Align2::CENTER_CENTER, symbol, font, ink);
    }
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
    let (rect, _) = ui.allocate_exact_size(vec2(width, 16.0), Sense::hover());
    let font = egui::FontId::proportional(12.0);
    ui.painter().text(rect.right_center(), Align2::RIGHT_CENTER, text, font, color);
}

pub fn approach(dt: f32, seconds: f32) -> f32 {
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

pub fn meter(ui: &mut Ui, p: Palette, db: f32, reaches_the_mix: bool, width: f32) {
    const HEIGHT: f32 = 6.0;
    let (track, _) = ui.allocate_exact_size(vec2(width, HEIGHT), Sense::hover());
    paint_track(ui, track, p.control);
    if db <= SILENCE_DB + 0.3 {
        return;
    }
    let inner = track.shrink2(vec2(HEIGHT / 2.0, 0.0));
    let x_at = |db: f32| egui::remap_clamp(db, SILENCE_DB..=0.0, inner.x_range());
    let color_at = |db: f32| if reaches_the_mix { loudness_color(p, db) } else { p.hover };

    let mut bar = Mesh::default();
    let marks = LOUDNESS_MARKS_DB.into_iter().filter(|mark| *mark < db).chain([db]);
    for (i, mark) in (0u32..).zip(marks) {
        let (x, color) = (x_at(mark), color_at(mark));
        bar.colored_vertex(pos2(x, track.top()), color);
        bar.colored_vertex(pos2(x, track.bottom()), color);
        if i > 0 {
            let first = 2 * (i - 1);
            bar.add_triangle(first, first + 1, first + 2);
            bar.add_triangle(first + 1, first + 2, first + 3);
        }
    }
    let round_end = |db: f32| {
        let center = pos2(x_at(db), track.center().y);
        ui.painter().circle_filled(center, HEIGHT / 2.0, color_at(db));
    };
    round_end(SILENCE_DB);
    round_end(db);
    ui.painter().add(bar);
}

fn loudness_color(p: Palette, db: f32) -> Color32 {
    let [_, quiet_until, loud_at, too_loud_at] = LOUDNESS_MARKS_DB;
    if db < loud_at {
        p.quiet.lerp_to_gamma(p.loud, egui::remap_clamp(db, quiet_until..=loud_at, 0.0..=1.0))
    } else {
        p.loud.lerp_to_gamma(p.too_loud, egui::remap_clamp(db, loud_at..=too_loud_at, 0.0..=1.0))
    }
}

fn paint_track(ui: &Ui, rect: Rect, color: Color32) {
    ui.painter().rect_filled(rect, CornerRadius::same((rect.height() / 2.0) as u8), color);
}

pub fn volume(
    ui: &mut Ui,
    p: Palette,
    label: &str,
    volume: &mut Volume,
    color: Color32,
    width: f32,
) -> Response {
    const KNOB: f32 = 7.0;
    let (rect, mut response) = ui.allocate_exact_size(vec2(width, 20.0), Sense::click_and_drag());
    let track = Rect::from_center_size(rect.center(), vec2(width, 4.0));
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

    let x = egui::remap(value, 0.0..=Volume::MAX, span);
    let unchanged = Rect::from_center_size(rect.center(), vec2(2.0, 12.0));
    ui.painter().rect_filled(unchanged, 1.0, p.control);
    paint_track(ui, track, p.control);
    paint_track(ui, track.with_max_x(x), color);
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
    fn louder_sound_goes_from_green_through_yellow_to_red() {
        let p = crate::ui::theme::palette(&egui::Context::default());
        assert_eq!(loudness_color(p, -50.0), p.quiet);
        assert_eq!(loudness_color(p, -10.0), p.loud);
        assert_eq!(loudness_color(p, 0.0), p.too_loud);
    }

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
