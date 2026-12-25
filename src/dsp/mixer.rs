use super::{
    AUDIBLE, ChannelParams, Frame, LIMITER_CEILING, MAX_CHANNELS, MasterParams, Reader,
    WAVEFORM_PEAKS_PER_SECOND,
};
use rtrb::{Consumer, Producer};
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;

const TONE_PEAK: f32 = 0.25;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ChannelId(pub u64);

pub enum Input {
    Device(Reader),
    Tone { phase: f32, step: f32 },
}

impl Input {
    pub fn tone(out_rate: u32) -> Self {
        Input::Tone { phase: 0.0, step: 440.0 / out_rate as f32 }
    }
}

pub struct Channel {
    pub id: ChannelId,
    pub params: Arc<ChannelParams>,
    pub input: Input,
    level: f32,
    target_level: f32,
    mono: bool,
}

impl Channel {
    pub fn new(id: ChannelId, params: Arc<ChannelParams>, input: Input) -> Self {
        Self { id, params, input, level: 0.0, target_level: 0.0, mono: false }
    }

    fn begin_block(&mut self, frames: usize, any_solo: bool) {
        let params = &self.params;
        let silent = params.mute.load(Relaxed) || (any_solo && !params.solo.load(Relaxed));
        self.target_level = if silent { 0.0 } else { params.gain.get() };
        self.mono = params.mono.load(Relaxed);
        match &mut self.input {
            Input::Device(reader) => reader.begin_block(frames),
            Input::Tone { .. } => params.meter.push(TONE_PEAK),
        }
    }

    fn next(&mut self) -> Frame {
        let frame = match &mut self.input {
            Input::Device(reader) => reader.next(),
            Input::Tone { phase, step } => {
                *phase = (*phase + *step).fract();
                [(*phase * std::f32::consts::TAU).sin() * TONE_PEAK; 2]
            }
        };
        if self.mono { [(frame[0] + frame[1]) * 0.5; 2] } else { frame }
    }
}

pub enum Command {
    Add(Box<Channel>),
    Remove(ChannelId),
    SetMonitor(Option<Producer<Frame>>),
}

#[allow(dead_code)]
pub enum Trash {
    Channel(Box<Channel>),
    Monitor(Producer<Frame>),
}

pub struct Mixer {
    #[allow(clippy::vec_box)]
    channels: Vec<Box<Channel>>,
    commands: Consumer<Command>,
    trash: Producer<Trash>,
    monitor: Option<Producer<Frame>>,
    master: Arc<MasterParams>,
    master_level: f32,
    limiter: f32,
    wave_peak: f32,
    wave_frames: u32,
    frames_per_peak: u32,
    limiter_release: f32,
    smoothing: f32,
}

impl Mixer {
    pub fn new(
        commands: Consumer<Command>,
        trash: Producer<Trash>,
        master: Arc<MasterParams>,
        out_rate: u32,
    ) -> Self {
        let coefficient = |seconds: f32| 1.0 - (-1.0 / (seconds * out_rate as f32)).exp();
        Self {
            channels: Vec::with_capacity(MAX_CHANNELS),
            commands,
            trash,
            monitor: None,
            master,
            master_level: 0.0,
            limiter: 1.0,
            wave_peak: 0.0,
            wave_frames: 0,
            frames_per_peak: out_rate / WAVEFORM_PEAKS_PER_SECOND,
            limiter_release: coefficient(0.1),
            smoothing: coefficient(0.005),
        }
    }

    fn handle_commands(&mut self) {
        while let Ok(command) = self.commands.pop() {
            match command {
                Command::Add(channel) => {
                    if self.channels.len() < MAX_CHANNELS {
                        self.channels.push(channel);
                    } else {
                        let _ = self.trash.push(Trash::Channel(channel));
                    }
                }
                Command::Remove(id) => {
                    if let Some(i) = self.channels.iter().position(|c| c.id == id) {
                        let channel = self.channels.swap_remove(i);
                        let _ = self.trash.push(Trash::Channel(channel));
                    }
                }
                Command::SetMonitor(monitor) => {
                    if let Some(old) = std::mem::replace(&mut self.monitor, monitor) {
                        let _ = self.trash.push(Trash::Monitor(old));
                    }
                }
            }
        }
    }

    pub fn render(&mut self, frames: usize, mut write: impl FnMut(usize, Frame)) {
        self.handle_commands();

        let any_solo = self.channels.iter().any(|c| c.params.solo.load(Relaxed));
        for channel in &mut self.channels {
            channel.begin_block(frames, any_solo);
        }
        let master_target = if self.master.mute.load(Relaxed) { 0.0 } else { 1.0 };

        let (mut peak, mut loudest_input) = (0f32, 0f32);
        for i in 0..frames {
            let mut mix = [0f32; 2];
            for channel in &mut self.channels {
                let frame = channel.next();
                loudest_input = loudest_input.max(frame[0].abs()).max(frame[1].abs());
                channel.level += (channel.target_level - channel.level) * self.smoothing;
                mix[0] += frame[0] * channel.level;
                mix[1] += frame[1] * channel.level;
            }

            self.master_level += (master_target - self.master_level) * self.smoothing;
            let mut out = mix.map(|s| {
                let s = s * self.master_level;
                if s.is_finite() { s } else { 0.0 }
            });

            let level = out[0].abs().max(out[1].abs());
            self.limiter += (1.0 - self.limiter) * self.limiter_release;
            if level * self.limiter > LIMITER_CEILING {
                self.limiter = LIMITER_CEILING / level;
            }
            out = out.map(|s| s * self.limiter);

            let level = out[0].abs().max(out[1].abs());
            peak = peak.max(level);
            self.wave_peak = self.wave_peak.max(level);
            self.wave_frames += 1;
            if self.wave_frames >= self.frames_per_peak {
                self.master.waveform.push(self.wave_peak);
                self.wave_peak = 0.0;
                self.wave_frames = 0;
            }
            if let Some(monitor) = &mut self.monitor {
                let _ = monitor.push(out);
            }
            write(i, out);
        }
        self.master.meter.push(peak);
        if loudest_input > AUDIBLE {
            self.master.heard_input.store(true, Relaxed);
        }
    }
}
