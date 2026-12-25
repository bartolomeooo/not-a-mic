use eframe::egui::{
    self, Align, Color32, Context, CornerRadius, FontData, FontDefinitions, FontFamily, FontId,
    Stroke, TextStyle, Theme, Visuals,
    text::{LayoutJob, TextFormat},
    vec2,
};
use std::sync::Arc;

#[derive(Clone, Copy)]
pub struct Palette {
    pub background: Color32,
    pub card: Color32,
    pub control: Color32,
    pub hover: Color32,
    pub text: Color32,
    pub weak: Color32,
    pub accent: Color32,
    pub accent_text: Color32,
    pub on_accent: Color32,
    pub level: Color32,
    pub quiet: Color32,
    pub loud: Color32,
    pub too_loud: Color32,
    pub danger: Color32,
}

const HONEY: Color32 = Color32::from_rgb(242, 181, 68);
pub const INK: Color32 = Color32::from_rgb(32, 31, 29);

const DARK: Palette = Palette {
    background: Color32::from_rgb(22, 21, 20),
    card: Color32::from_rgb(32, 31, 29),
    control: Color32::from_rgb(50, 48, 45),
    hover: Color32::from_rgb(64, 62, 58),
    text: Color32::from_rgb(245, 243, 239),
    weak: Color32::from_rgb(160, 156, 149),
    accent: HONEY,
    accent_text: HONEY,
    on_accent: INK,
    level: Color32::from_rgb(172, 166, 156),
    quiet: Color32::from_rgb(126, 178, 88),
    loud: Color32::from_rgb(240, 196, 72),
    too_loud: Color32::from_rgb(228, 78, 56),
    danger: Color32::from_rgb(232, 112, 88),
};

const LIGHT: Palette = Palette {
    background: Color32::from_rgb(244, 242, 238),
    card: Color32::from_rgb(255, 254, 252),
    control: Color32::from_rgb(231, 228, 222),
    hover: Color32::from_rgb(219, 215, 208),
    text: Color32::from_rgb(31, 29, 27),
    weak: Color32::from_rgb(107, 103, 97),
    accent: HONEY,
    accent_text: Color32::from_rgb(158, 102, 6),
    on_accent: INK,
    level: Color32::from_rgb(138, 132, 123),
    quiet: Color32::from_rgb(98, 152, 62),
    loud: Color32::from_rgb(226, 170, 30),
    too_loud: Color32::from_rgb(204, 54, 36),
    danger: Color32::from_rgb(190, 62, 44),
};

pub fn palette(ctx: &Context) -> Palette {
    if ctx.theme() == Theme::Dark { DARK } else { LIGHT }
}

pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}

pub fn icons(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("icons".into()))
}

pub fn with_icon(icon: &str, text: &str) -> LayoutJob {
    let format = |font| TextFormat {
        font_id: font,
        color: Color32::PLACEHOLDER,
        valign: Align::Center,
        ..Default::default()
    };
    let mut job = LayoutJob::default();
    job.append(icon, 0.0, format(icons(16.0)));
    job.append(text, 8.0, format(FontId::proportional(14.0)));
    job
}

pub fn install(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    let mut add = |name: &str, bytes: &'static [u8]| {
        fonts.font_data.insert(name.into(), Arc::new(FontData::from_static(bytes)));
    };
    add("icons", egui_phosphor::Variant::Regular.font_bytes());
    add("inter", include_bytes!("../../assets/Inter-Regular.ttf"));
    add("inter-bold", include_bytes!("../../assets/Inter-SemiBold.ttf"));
    let regular = fonts.families.entry(FontFamily::Proportional).or_default();
    regular.splice(0..0, ["inter".into()]);
    let mut headings = regular.clone();
    headings.insert(0, "inter-bold".into());
    fonts.families.insert(FontFamily::Name("bold".into()), headings);
    fonts.families.insert(FontFamily::Name("icons".into()), vec!["icons".into()]);
    ctx.set_fonts(fonts);

    for (theme, colors, base) in
        [(Theme::Dark, DARK, Visuals::dark()), (Theme::Light, LIGHT, Visuals::light())]
    {
        ctx.set_visuals_of(theme, visuals(colors, base));
    }
    ctx.all_styles_mut(|style| {
        style.text_styles = [
            (TextStyle::Body, FontId::proportional(14.0)),
            (TextStyle::Button, FontId::proportional(14.0)),
            (TextStyle::Small, FontId::proportional(12.0)),
            (TextStyle::Heading, bold(18.0)),
            (TextStyle::Monospace, FontId::monospace(13.0)),
        ]
        .into();
        style.spacing.item_spacing = vec2(8.0, 8.0);
        style.spacing.button_padding = vec2(12.0, 6.0);
        style.spacing.menu_margin = egui::Margin::same(8);
        style.spacing.interact_size.y = 30.0;
        style.interaction.selectable_labels = false;
    });
}

fn visuals(p: Palette, mut v: Visuals) -> Visuals {
    v.panel_fill = p.background;
    v.window_fill = p.card;
    v.window_stroke = Stroke::new(1.0, p.control);
    v.window_corner_radius = CornerRadius::same(12);
    v.menu_corner_radius = CornerRadius::same(12);
    v.override_text_color = Some(p.text);
    v.weak_text_color = Some(p.weak);
    v.hyperlink_color = p.accent_text;
    v.selection.bg_fill = p.accent.gamma_multiply(0.3);
    v.selection.stroke = Stroke::new(1.0, p.text);
    let widgets = &mut v.widgets;
    for (widget, fill) in [
        (&mut widgets.noninteractive, p.card),
        (&mut widgets.inactive, p.control),
        (&mut widgets.hovered, p.hover),
        (&mut widgets.active, p.hover),
        (&mut widgets.open, p.hover),
    ] {
        widget.bg_fill = fill;
        widget.weak_bg_fill = fill;
        widget.bg_stroke = Stroke::NONE;
        widget.fg_stroke = Stroke::new(1.5, p.text);
        widget.corner_radius = CornerRadius::same(8);
        widget.expansion = 0.0;
    }
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.control);
    v
}
