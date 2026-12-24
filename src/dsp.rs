//! Real-time mixing core. Nothing here allocates, locks or does I/O once built,
//! so all of it is safe to run inside an audio callback and easy to test offline.

use rtrb::{Consumer, Producer};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};

pub type Frame = [f32; 2];

pub const MAX_CHANNELS: usize = 32;
const LIMITER_CEILING: f32 = 0.97;

/// An `f32` that the UI and audio threads can share without locking.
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

/// Peak meter: the audio thread raises it, the UI takes the value and resets it.
#[derive(Default)]
pub struct Meter(AtomicU32);

impl Meter {
    pub fn push(&self, peak: f32) {
        // For non-negative floats, bit patterns order the same way as the values.
        if peak.is_finite() {
            self.0.fetch_max(peak.abs().to_bits(), Relaxed);
        }
    }
    pub fn take(&self) -> f32 {
        f32::from_bits(self.0.swap(0, Relaxed))
    }
}

pub fn db_to_gain(db: f32) -> f32 {
    if db <= -60.0 { 0.0 } else { 10f32.powf(db / 20.0) }
}

/// Controls of one channel strip.
pub struct ChannelParams {
    pub gain: AtomicF32,
    pub mute: AtomicBool,
    pub solo: AtomicBool,
    pub mono: AtomicBool,
    /// Level before gain, so a muted source still shows that it has signal.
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

/// Controls of the final mix.
pub struct MasterParams {
    pub gain: AtomicF32,
    pub mute: AtomicBool,
    pub meter: Meter,
    pub monitor_gain: AtomicF32,
}

impl Default for MasterParams {
    fn default() -> Self {
        Self {
            gain: AtomicF32::new(1.0),
            mute: AtomicBool::new(false),
            meter: Meter::default(),
            monitor_gain: AtomicF32::new(1.0),
        }
    }
}

/// Reads a ring buffer filled by another device's clock.
///
/// Two devices never run at exactly the same speed, even at the same nominal
/// rate. The reader resamples with cubic interpolation and nudges its ratio by at
/// most 0.5% to hold the buffer near `target`. After an underrun it refills
/// before playing again and raises the target, so latency adapts to the machine.
pub struct Reader {
    rx: Consumer<Frame>,
    hist: [Frame; 4],
    pos: f64,
    nominal: f64,
    step: f64,
    target: f64,
    max_target: f64,
    fill: f64,
    priming: bool,
    pub underruns: u32,
}

impl Reader {
    pub fn new(rx: Consumer<Frame>, in_rate: u32, out_rate: u32) -> Self {
        let nominal = in_rate as f64 / out_rate as f64;
        let target = in_rate as f64 * 0.020;
        Self {
            rx,
            hist: [[0.0; 2]; 4],
            pos: 0.0,
            nominal,
            step: nominal,
            target,
            max_target: in_rate as f64 * 0.150,
            fill: target,
            priming: true,
            underruns: 0,
        }
    }

    /// Call once per output block, before `next`.
    pub fn begin_block(&mut self, frames: usize) {
        let needed = frames as f64 * self.nominal;
        self.target = self.target.max(needed * 1.5);
        let available = self.rx.slots() as f64;

        if self.priming {
            if available < self.target {
                return;
            }
            self.priming = false;
            self.fill = self.target;
        }
        // Audio piled up (for example after the output stalled): drop the backlog.
        if available > self.target * 4.0 {
            let excess = (available - self.target) as usize;
            if let Ok(chunk) = self.rx.read_chunk(excess) {
                chunk.commit_all();
            }
            self.fill = self.target;
        } else {
            self.fill += (available - self.fill) * 0.05;
        }
        let error = (self.fill - self.target) / self.target;
        self.step = self.nominal * (1.0 + (error * 0.01).clamp(-0.005, 0.005));
    }

    pub fn next(&mut self) -> Frame {
        if self.priming {
            return [0.0; 2];
        }
        self.pos += self.step;
        while self.pos >= 1.0 {
            match self.rx.pop() {
                Ok(frame) => {
                    self.hist.rotate_left(1);
                    self.hist[3] = frame;
                    self.pos -= 1.0;
                }
                Err(_) => {
                    self.underruns += 1;
                    self.priming = true;
                    self.target = (self.target * 1.25).min(self.max_target);
                    self.hist = [[0.0; 2]; 4];
                    self.pos = 0.0;
                    return [0.0; 2];
                }
            }
        }
        let t = self.pos as f32;
        let [a, b, c, d] = self.hist;
        std::array::from_fn(|i| hermite(a[i], b[i], c[i], d[i], t))
    }
}

fn hermite(a: f32, b: f32, c: f32, d: f32, t: f32) -> f32 {
    let c1 = 0.5 * (c - a);
    let c2 = a - 2.5 * b + 2.0 * c - 0.5 * d;
    let c3 = 0.5 * (d - a) + 1.5 * (b - c);
    ((c3 * t + c2) * t + c1) * t + b
}

pub enum Input {
    Device(Reader),
    /// Built-in 440 Hz tone, for checking the virtual mic without a microphone.
    Tone {
        phase: f32,
        step: f32,
    },
}

impl Input {
    pub fn tone(out_rate: u32) -> Self {
        Input::Tone { phase: 0.0, step: 440.0 / out_rate as f32 }
    }
}

pub struct Channel {
    pub id: u64,
    pub params: Arc<ChannelParams>,
    pub input: Input,
    /// Smoothed gain; starts at zero so new sources fade in.
    level: f32,
}

impl Channel {
    pub fn new(id: u64, params: Arc<ChannelParams>, input: Input) -> Self {
        Self { id, params, input, level: 0.0 }
    }
}

/// Sent from the UI thread. Boxed so that the audio thread only moves pointers.
pub enum Command {
    Add(Box<Channel>),
    Remove(u64),
    SetMonitor(Option<Producer<Frame>>),
}

/// Objects the audio thread is done with, sent back to be freed elsewhere.
#[allow(dead_code)] // The payloads exist only to be dropped.
pub enum Trash {
    Channel(Box<Channel>),
    Monitor(Producer<Frame>),
}

pub struct Mixer {
    // Boxed so that a removed channel goes to the trash without allocating.
    #[allow(clippy::vec_box)]
    channels: Vec<Box<Channel>>,
    commands: Consumer<Command>,
    trash: Producer<Trash>,
    monitor: Option<Producer<Frame>>,
    master: Arc<MasterParams>,
    master_level: f32,
    limiter: f32,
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

    /// Produces `frames` frames, handing each one to `write`.
    pub fn render(&mut self, frames: usize, mut write: impl FnMut(usize, Frame)) {
        self.handle_commands();

        let any_solo = self.channels.iter().any(|c| c.params.solo.load(Relaxed));
        for channel in &mut self.channels {
            if let Input::Device(reader) = &mut channel.input {
                reader.begin_block(frames);
            }
        }
        let master_target =
            if self.master.mute.load(Relaxed) { 0.0 } else { self.master.gain.get() };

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

            // Peak limiter: instant attack, slow release. Never exceeds the ceiling.
            let level = out[0].abs().max(out[1].abs());
            self.limiter += (1.0 - self.limiter) * self.limiter_release;
            if level * self.limiter > LIMITER_CEILING {
                self.limiter = LIMITER_CEILING / level;
            }
            out = out.map(|s| s * self.limiter);

            peak = peak.max(out[0].abs()).max(out[1].abs());
            if let Some(monitor) = &mut self.monitor {
                let _ = monitor.push(out);
            }
            write(i, out);
        }
        self.master.meter.push(peak);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rtrb::RingBuffer;
    use std::f64::consts::TAU;

    struct Rig {
        mixer: Mixer,
        commands: Producer<Command>,
        master: Arc<MasterParams>,
        _trash: Consumer<Trash>,
    }

    fn rig() -> Rig {
        let (commands, rx) = RingBuffer::new(64);
        let (tx, trash) = RingBuffer::new(64);
        let master = Arc::new(MasterParams::default());
        let mixer = Mixer::new(rx, tx, master.clone(), 48_000);
        Rig { mixer, commands, master, _trash: trash }
    }

    impl Rig {
        fn add_tone(&mut self, id: u64) -> Arc<ChannelParams> {
            let params = Arc::new(ChannelParams::default());
            let channel = Channel::new(id, params.clone(), Input::tone(48_000));
            self.commands.push(Command::Add(Box::new(channel))).ok().unwrap();
            params
        }
        /// Peak of the second half of a 200 ms render, after smoothing settles.
        fn settled_peak(&mut self) -> f32 {
            let mut peak = 0f32;
            self.mixer.render(9_600, |i, f| {
                if i >= 4_800 {
                    peak = peak.max(f[0].abs()).max(f[1].abs())
                }
            });
            peak
        }
    }

    /// Runs a sine through `Reader` with a producer whose real clock may differ
    /// from its nominal one. Returns the output and the reader.
    fn run_reader(actual: f64, nominal: u32, out: u32, seconds: f64) -> (Vec<f32>, Reader) {
        let (mut tx, rx) = RingBuffer::new(nominal as usize);
        let mut reader = Reader::new(rx, nominal, out);
        let (mut produced, mut output) = (0u64, Vec::new());
        let block = 480;
        for b in 0..(seconds * out as f64 / block as f64) as u64 {
            let now = (b + 1) as f64 * block as f64 / out as f64;
            // The input device also delivers whole blocks.
            while (produced + 512) as f64 <= now * actual {
                for _ in 0..512 {
                    let v = (produced as f64 * 1000.0 / nominal as f64 * TAU).sin() as f32 * 0.5;
                    tx.push([v, v]).unwrap();
                    produced += 1;
                }
            }
            reader.begin_block(block);
            output.extend((0..block).map(|_| reader.next()[0]));
        }
        (output, reader)
    }

    #[test]
    fn clock_drift_never_underruns_once_settled() {
        for actual in [48_000.0, 47_985.0, 48_015.0] {
            let (_, warm) = run_reader(actual, 48_000, 48_000, 10.0);
            let (_, long) = run_reader(actual, 48_000, 48_000, 300.0);
            assert_eq!(long.underruns, warm.underruns, "clock {actual}");
            let slots = long.rx.slots() as f64;
            assert!(slots < long.target * 2.0, "clock {actual}: {slots} buffered");
        }
    }

    #[test]
    fn resampling_keeps_a_sine_clean() {
        for rate in [16_000, 44_100, 48_000, 96_000] {
            let (out, _) = run_reader(rate as f64, rate, 48_000, 4.0);
            // Short windows, so the tiny pitch correction does not count as noise.
            let tail = &out[out.len() - 4_800..];
            for window in tail.chunks(480) {
                let (mut s, mut c) = (0f64, 0f64);
                for (i, v) in window.iter().enumerate() {
                    let w = i as f64 * 1000.0 / 48_000.0 * TAU;
                    s += *v as f64 * w.sin() / 240.0;
                    c += *v as f64 * w.cos() / 240.0;
                }
                let noise: f64 = window
                    .iter()
                    .enumerate()
                    .map(|(i, v)| {
                        let w = i as f64 * 1000.0 / 48_000.0 * TAU;
                        (*v as f64 - s * w.sin() - c * w.cos()).powi(2)
                    })
                    .sum::<f64>()
                    / 480.0;
                let snr = 10.0 * ((s * s + c * c) / 2.0 / noise.max(1e-12)).log10();
                assert!(snr > 35.0, "{rate} Hz: SNR {snr:.1} dB");
            }
        }
    }

    #[test]
    fn reader_recovers_after_the_device_goes_quiet() {
        let (mut tx, rx) = RingBuffer::new(48_000);
        let mut reader = Reader::new(rx, 48_000, 48_000);
        let mut run = |feed: bool| {
            let mut last = 0.0;
            for _ in 0..50 {
                if feed {
                    (0..480).for_each(|_| tx.push([0.5; 2]).unwrap());
                }
                reader.begin_block(480);
                (0..480).for_each(|_| last = reader.next()[0]);
            }
            last
        };
        assert!((run(true) - 0.5).abs() < 0.01);
        assert_eq!(run(false), 0.0);
        assert!((run(true) - 0.5).abs() < 0.01);
    }

    #[test]
    fn mute_solo_and_remove() {
        let mut r = rig();
        let a = r.add_tone(1);
        let b = r.add_tone(2);
        assert!((r.settled_peak() - 0.5).abs() < 0.01);
        a.mute.store(true, Relaxed);
        assert!((r.settled_peak() - 0.25).abs() < 0.01);
        a.mute.store(false, Relaxed);
        a.gain.set(0.5);
        a.solo.store(true, Relaxed);
        assert!((r.settled_peak() - 0.125).abs() < 0.01);
        a.solo.store(false, Relaxed);
        r.commands.push(Command::Remove(1)).ok().unwrap();
        assert!((r.settled_peak() - 0.25).abs() < 0.01);
        b.gain.set(0.0);
        assert!(r.settled_peak() < 0.001);
    }

    #[test]
    fn master_mute_silences_the_mix() {
        let mut r = rig();
        r.add_tone(1);
        r.master.mute.store(true, Relaxed);
        assert!(r.settled_peak() < 0.001);
    }

    #[test]
    fn limiter_holds_the_ceiling() {
        let mut r = rig();
        for id in 0..10 {
            r.add_tone(id).gain.set(8.0);
        }
        let mut peak = 0f32;
        r.mixer.render(48_000, |_, f| peak = peak.max(f[0].abs()));
        assert!(peak <= LIMITER_CEILING + 1e-4 && peak > 0.9, "{peak}");
    }

    #[test]
    fn monitor_gets_the_same_mix() {
        let mut r = rig();
        r.add_tone(1);
        let (tx, mut rx) = RingBuffer::new(1_000);
        r.commands.push(Command::SetMonitor(Some(tx))).ok().unwrap();
        let mut main = Vec::new();
        r.mixer.render(1_000, |_, f| main.push(f));
        let monitor: Vec<Frame> = std::iter::from_fn(|| rx.pop().ok()).collect();
        assert_eq!(main, monitor);
    }
}
