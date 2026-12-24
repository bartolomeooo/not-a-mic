use super::{
    ChannelParams, Frame, LIMITER_CEILING, MAX_CHANNELS, MasterParams, Reader,
    WAVEFORM_PEAKS_PER_SECOND,
};
use rtrb::{Consumer, Producer};
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;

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
}

impl Channel {
    pub fn new(id: ChannelId, params: Arc<ChannelParams>, input: Input) -> Self {
        Self { id, params, input, level: 0.0 }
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
            if let Input::Device(reader) = &mut channel.input {
                reader.begin_block(frames);
            }
        }
        let master_target = if self.master.mute.load(Relaxed) { 0.0 } else { 1.0 };

        let mut peak = 0f32;
        for i in 0..frames {
            let mut mix = [0f32; 2];
            for channel in &mut self.channels {
                let mut frame = match &mut channel.input {
                    Input::Device(reader) => reader.next(),
                    Input::Tone { phase, step } => {
                        *phase = (*phase + *step).fract();
                        let v = (*phase * std::f32::consts::TAU).sin() * 0.25;
                        channel.params.meter.push(v);
                        [v, v]
                    }
                };
                let p = &channel.params;
                if p.mono.load(Relaxed) {
                    frame = [(frame[0] + frame[1]) * 0.5; 2];
                }
                let silent = p.mute.load(Relaxed) || (any_solo && !p.solo.load(Relaxed));
                let target = if silent { 0.0 } else { p.gain.get() };
                channel.level += (target - channel.level) * self.smoothing;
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
    }
}
