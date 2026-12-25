use super::WAVEFORM_PEAKS;
use std::sync::atomic::{
    AtomicBool, AtomicU32, AtomicUsize,
    Ordering::{Acquire, Relaxed, Release},
};

#[derive(Default)]
pub struct AtomicF32(AtomicU32);

impl AtomicF32 {
    pub fn new(v: f32) -> Self {
        Self(AtomicU32::new(v.to_bits()))
    }
    pub fn get(&self) -> f32 {
        f32::from_bits(self.0.load(Relaxed))
    }
    pub fn set(&self, v: f32) {
        self.0.store(v.to_bits(), Relaxed)
    }
}

#[derive(Default)]
pub struct Meter(AtomicU32);

impl Meter {
    pub fn push(&self, peak: f32) {
        if peak.is_finite() {
            self.0.fetch_max(peak.abs().to_bits(), Relaxed);
        }
    }
    pub fn take(&self) -> f32 {
        f32::from_bits(self.0.swap(0, Relaxed))
    }
}

pub struct Waveform {
    peaks: [AtomicF32; WAVEFORM_PEAKS],
    written: AtomicUsize,
}

impl Default for Waveform {
    fn default() -> Self {
        Self { peaks: std::array::from_fn(|_| AtomicF32::default()), written: AtomicUsize::new(0) }
    }
}

impl Waveform {
    pub fn push(&self, peak: f32) {
        let index = self.written.load(Relaxed);
        self.peaks[index % WAVEFORM_PEAKS].set(peak);
        self.written.store(index + 1, Release);
    }

    pub fn written(&self) -> usize {
        self.written.load(Acquire)
    }

    pub fn loudest(&self, from: usize, count: usize) -> f32 {
        let written = self.written();
        (from..from + count)
            .filter(|i| *i < written && i + WAVEFORM_PEAKS > written)
            .map(|i| self.peaks[i % WAVEFORM_PEAKS].get())
            .fold(0.0, f32::max)
    }
}

pub struct ChannelParams {
    pub gain: AtomicF32,
    pub mute: AtomicBool,
    pub solo: AtomicBool,
    pub mono: AtomicBool,
    pub meter: Meter,
}

impl Default for ChannelParams {
    fn default() -> Self {
        Self {
            gain: AtomicF32::new(1.0),
            mute: AtomicBool::new(false),
            solo: AtomicBool::new(false),
            mono: AtomicBool::new(false),
            meter: Meter::default(),
        }
    }
}

pub struct MasterParams {
    pub heard_input: AtomicBool,
    pub mute: AtomicBool,
    pub meter: Meter,
    pub waveform: Waveform,
    pub monitor_gain: AtomicF32,
}

impl Default for MasterParams {
    fn default() -> Self {
        Self {
            heard_input: AtomicBool::new(false),
            mute: AtomicBool::new(false),
            meter: Meter::default(),
            waveform: Waveform::default(),
            monitor_gain: AtomicF32::new(1.0),
        }
    }
}
