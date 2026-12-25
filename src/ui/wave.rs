use super::theme::Palette;
use super::widgets::approach;
use crate::dsp::{WAVEFORM_PEAKS_PER_SECOND, Waveform};
use eframe::egui::{Color32, Mesh, Painter, Rect, pos2, vec2};

const BAR_PITCH: f32 = 4.0;
const BAR_WIDTH: f32 = 2.5;
const SILENT_BAR_HEIGHT: f32 = 2.0;
const PEAKS_PER_BAR: usize = 3;
const FADED_SHARE: f32 = 0.45;

#[derive(Default)]
pub struct Wave {
    playhead: f64,
    moving: bool,
}

impl Wave {
    pub fn is_moving(&self) -> bool {
        self.moving
    }

    pub fn advance(&mut self, source: &Waveform, dt: f32) {
        const DELAY_PEAKS: f64 = 6.0;
        const LARGEST_DRIFT_PEAKS: f64 = 40.0;
        const DRIFT_CORRECTION_SECONDS: f32 = 0.5;

        let target = source.written() as f64 - DELAY_PEAKS;
        self.playhead += dt as f64 * WAVEFORM_PEAKS_PER_SECOND as f64;
        self.playhead += (target - self.playhead) * approach(dt, DRIFT_CORRECTION_SECONDS) as f64;
        if (target - self.playhead).abs() > LARGEST_DRIFT_PEAKS {
            self.playhead = target;
        }
    }

    pub fn loudness(&self, source: &Waveform, seconds_ago: f32) -> f32 {
        let peak = self.playhead - (seconds_ago * WAVEFORM_PEAKS_PER_SECOND as f32) as f64;
        visible_loudness(source, peak as i64 - PEAKS_PER_BAR as i64)
    }

    pub fn paint_flowing_right(
        &mut self,
        painter: &Painter,
        area: Rect,
        p: Palette,
        source: &Waveform,
        color: Color32,
    ) {
        let newest = self.playhead / PEAKS_PER_BAR as f64;
        let newest_bar = newest.floor() as i64;
        let bars = (area.width() / BAR_PITCH) as i64;
        let mut mesh = Mesh::default();
        mesh.reserve_vertices(bars as usize * 4);
        mesh.reserve_triangles(bars as usize * 2);
        self.moving = false;
        for bar in newest_bar - bars..newest_bar {
            let loudness = visible_loudness(source, bar * PEAKS_PER_BAR as i64);
            let bar_height = (loudness * area.height()).max(SILENT_BAR_HEIGHT);
            let silent = bar_height == SILENT_BAR_HEIGHT;
            self.moving |= !silent;
            let travelled = ((newest - bar as f64) as f32 - 0.5) * BAR_PITCH;
            let remaining = 1.0 - travelled / area.width();
            let opacity = (remaining / FADED_SHARE).clamp(0.0, 1.0);
            let ink = if silent { p.control } else { color };
            let center = pos2(area.left() + travelled, area.center().y);
            mesh.add_colored_rect(
                Rect::from_center_size(center, vec2(BAR_WIDTH, bar_height)),
                ink.gamma_multiply(opacity),
            );
        }
        painter.with_clip_rect(area).add(mesh);
    }
}

fn visible_loudness(source: &Waveform, first_peak: i64) -> f32 {
    usize::try_from(first_peak).map_or(0.0, |first| source.loudest(first, PEAKS_PER_BAR).sqrt())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mouth_follows_the_newest_sound() {
        let (source, mut wave) = (Waveform::default(), Wave::default());
        (0..200).for_each(|_| source.push(0.0));
        (0..20).for_each(|_| source.push(0.25));
        wave.advance(&source, 0.03);
        assert_eq!(wave.loudness(&source, 0.0), 0.5);
        assert_eq!(wave.loudness(&source, 1.0), 0.0);
    }
}
