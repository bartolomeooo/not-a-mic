use super::picture;
use super::theme::{INK, Palette};
use super::wave::Wave;
use crate::dsp::Waveform;
use anyhow::Result;
use eframe::egui::{
    Color32, Context, CornerRadius, Painter, Pos2, Rect, Sense, Shape, TextureHandle, Ui, Vec2,
    pos2, vec2,
};
use std::time::{Duration, Instant};

const BODY: &[u8] = include_bytes!("../../assets/ghost-body.png");
const LOGO_CENTER: Pos2 = pos2(256.0, 263.0);
const LOGO_CROP: f32 = 400.0;
const EYES: [Pos2; 2] = [pos2(206.0, 200.0), pos2(306.0, 200.0)];
const EYE_RADIUS: Vec2 = vec2(20.0, 28.0);
const MOUTH_Y: f32 = 298.0;
const MOUTH_BARS: [MouthBar; 5] = [
    MouthBar { x: 188.0, share: 0.45, seconds_behind: 0.08 },
    MouthBar { x: 222.0, share: 0.75, seconds_behind: 0.04 },
    MouthBar { x: 256.0, share: 1.0, seconds_behind: 0.0 },
    MouthBar { x: 290.0, share: 0.75, seconds_behind: 0.04 },
    MouthBar { x: 324.0, share: 0.45, seconds_behind: 0.08 },
];
const LINE_WIDTH: f32 = 20.0;
const WIDEST_MOUTH: f32 = 104.0;

const CIRCLE_RADIUS: f32 = 46.0;
const LARGEST_AURA_RADIUS: f32 = 56.0;
const BODY_SIZE: f32 = 86.0;
const FALLS_ASLEEP_AFTER: Duration = Duration::from_secs(6);

struct MouthBar {
    x: f32,
    share: f32,
    seconds_behind: f32,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Voice {
    Starting,
    Muted,
    Live,
}

pub struct Ghost {
    body: TextureHandle,
    last_sound: Instant,
}

impl Ghost {
    pub fn new(ctx: &Context) -> Result<Self> {
        Ok(Self { body: picture(ctx, "ghost-body", BODY)?, last_sound: Instant::now() })
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        p: Palette,
        voice: Voice,
        wave: &Wave,
        source: &Waveform,
    ) -> Pos2 {
        let size = vec2(2.0 * CIRCLE_RADIUS, 2.0 * LARGEST_AURA_RADIUS);
        let (area, response) = ui.allocate_exact_size(size, Sense::hover());
        let loudness = if voice == Voice::Live { wave.loudness(source, 0.0) } else { 0.0 };
        if loudness > 0.05 {
            self.last_sound = Instant::now();
        }
        let asleep = voice == Voice::Starting
            || (voice == Voice::Live
                && self.last_sound.elapsed() > FALLS_ASLEEP_AFTER
                && !response.hovered());

        let color = match voice {
            Voice::Live => p.accent,
            Voice::Muted => p.danger,
            Voice::Starting => p.weak,
        };
        let painter = ui.painter();
        paint_aura(painter, area.center(), loudness, color);
        painter.circle_filled(area.center(), CIRCLE_RADIUS, color);

        let face = Face::new(area.center(), loudness);
        let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        painter.image(self.body.id(), face.body, whole, Color32::WHITE);
        if asleep {
            face.paint_closed_eyes(painter);
            face.paint_line(painter, pos2(256.0, MOUTH_Y), vec2(34.0, LINE_WIDTH));
        } else {
            let pointer = ui.input(|i| i.pointer.latest_pos());
            let time = ui.input(|i| i.time);
            if loudness > 0.0 && is_blinking(time) {
                face.paint_closed_eyes(painter);
            } else {
                face.paint_open_eyes(painter, pointer);
            }
            match voice {
                Voice::Muted => {
                    face.paint_line(painter, pos2(256.0, MOUTH_Y), vec2(116.0, LINE_WIDTH));
                }
                _ => face.paint_talking_mouth(painter, wave, source),
            }
        }
        pos2(area.center().x + CIRCLE_RADIUS, face.place(pos2(256.0, MOUTH_Y)).y)
    }
}

fn paint_aura(painter: &Painter, center: Pos2, loudness: f32, color: Color32) {
    if loudness > 0.0 {
        let radius = CIRCLE_RADIUS + (LARGEST_AURA_RADIUS - CIRCLE_RADIUS) * loudness;
        painter.circle_filled(center, radius, color.gamma_multiply(0.28));
    }
}

fn is_blinking(time: f64) -> bool {
    const INTERVAL: f64 = 3.7;
    const DURATION: f64 = 0.13;
    time % INTERVAL < DURATION
}

struct Face {
    body: Rect,
}

impl Face {
    fn new(center: Pos2, loudness: f32) -> Self {
        let stretch = vec2(1.0 - 0.05 * loudness, 1.0 + 0.09 * loudness);
        let lift = vec2(0.0, -3.0 * loudness);
        Self { body: Rect::from_center_size(center + lift, stretch * BODY_SIZE) }
    }

    fn place(&self, logo: Pos2) -> Pos2 {
        self.body.center() + (logo - LOGO_CENTER) / LOGO_CROP * self.body.size()
    }

    fn paint_line(&self, painter: &Painter, center: Pos2, size: Vec2) {
        let size = size / LOGO_CROP * self.body.size();
        let radius = CornerRadius::same((size.min_elem() / 2.0).ceil() as u8);
        painter.rect_filled(Rect::from_center_size(self.place(center), size), radius, INK);
    }

    fn paint_open_eyes(&self, painter: &Painter, looking_at: Option<Pos2>) {
        const REACH: f32 = 9.0;
        const FULL_REACH_DISTANCE: f32 = 120.0;
        let gaze = looking_at.map_or(Vec2::ZERO, |target| {
            let away = target - self.place(pos2(256.0, EYES[0].y));
            away / away.length().max(FULL_REACH_DISTANCE) * REACH
        });
        for eye in EYES {
            let radius = EYE_RADIUS / LOGO_CROP * self.body.size();
            painter.add(Shape::ellipse_filled(self.place(eye + gaze), radius, INK));
        }
    }

    fn paint_closed_eyes(&self, painter: &Painter) {
        for eye in EYES {
            self.paint_line(painter, eye + vec2(0.0, 10.0), vec2(48.0, 14.0));
        }
    }

    fn paint_talking_mouth(&self, painter: &Painter, wave: &Wave, source: &Waveform) {
        for bar in MOUTH_BARS {
            let opening = wave.loudness(source, bar.seconds_behind) * bar.share;
            let height = LINE_WIDTH + (WIDEST_MOUTH - LINE_WIDTH) * opening;
            self.paint_line(painter, pos2(bar.x, MOUTH_Y), vec2(LINE_WIDTH, height));
        }
    }
}
