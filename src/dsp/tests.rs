use super::params::*;
use super::*;
use rtrb::RingBuffer;
use rtrb::{Consumer, Producer};
use std::f64::consts::TAU;
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;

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
        let channel = Channel::new(ChannelId(id), params.clone(), Input::tone(48_000));
        self.commands.push(Command::Add(Box::new(channel))).ok().unwrap();
        params
    }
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

fn run_reader(actual: f64, nominal: u32, out: u32, seconds: f64) -> (Vec<f32>, Reader) {
    let (mut tx, rx) = RingBuffer::new(nominal as usize);
    let mut reader = Reader::new(rx, nominal, out);
    let (mut produced, mut output) = (0u64, Vec::new());
    let block = 480;
    for b in 0..(seconds * out as f64 / block as f64) as u64 {
        let now = (b + 1) as f64 * block as f64 / out as f64;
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
    r.commands.push(Command::Remove(ChannelId(1))).ok().unwrap();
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
fn waveform_shows_the_latest_output() {
    let mut r = rig();
    let tone = r.add_tone(1);
    r.mixer.render(48_000, |_, _| {});
    tone.mute.store(true, Relaxed);
    r.mixer.render(24_000, |_, _| {});
    let wave = &r.master.waveform;
    assert_eq!(wave.written(), 150);
    assert!((wave.loudest(50, 50) - 0.25).abs() < 0.01);
    assert!(wave.loudest(110, 40) < 0.001);
}

#[test]
fn waveform_forgets_old_peaks() {
    let waveform = Waveform::default();
    assert_eq!(waveform.loudest(0, 4), 0.0);
    waveform.push(1.0);
    assert_eq!(waveform.loudest(0, 4), 1.0);
    (0..WAVEFORM_PEAKS).for_each(|_| waveform.push(0.5));
    assert_eq!(waveform.loudest(0, 1), 0.0);
    assert_eq!(waveform.loudest(WAVEFORM_PEAKS, 1), 0.5);
    assert_eq!(waveform.loudest(WAVEFORM_PEAKS + 1, 4), 0.0);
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

fn busy_mixer() -> (Rig, Vec<Producer<Frame>>) {
    let mut r = rig();
    let feeds = (0..MAX_CHANNELS as u64)
        .map(|id| {
            let (tx, rx) = RingBuffer::new(48_000);
            let input = Input::Device(Reader::new(rx, 44_100, 48_000));
            let channel = Channel::new(ChannelId(id), Arc::default(), input);
            r.commands.push(Command::Add(Box::new(channel))).ok().unwrap();
            tx
        })
        .collect();
    (r, feeds)
}

fn feed(feeds: &mut [Producer<Frame>], frames: usize) {
    for tx in feeds {
        for _ in 0..frames {
            let _ = tx.push([0.1; 2]);
        }
    }
}

#[test]
fn the_audio_thread_never_uses_the_allocator() {
    let (mut r, mut feeds) = busy_mixer();
    feed(&mut feeds, 8_820);
    let calls = no_alloc::allocator_calls(|| {
        for block in 0..20 {
            if block == 10 {
                let _ = r.commands.push(Command::Remove(ChannelId(3)));
            }
            r.mixer.render(480, |_, _| {});
        }
    });
    assert_eq!(calls, 0);
    assert!(r.master.meter.take() > 0.0);
}

#[test]
fn a_full_mixer_leaves_time_to_spare() {
    let (mut r, mut feeds) = busy_mixer();
    let mut spent = std::time::Duration::ZERO;
    for _ in 0..100 {
        feed(&mut feeds, 441);
        let start = std::time::Instant::now();
        r.mixer.render(480, |_, _| {});
        spent += start.elapsed();
    }
    println!("One second of {MAX_CHANNELS} sources took {spent:?}");
    assert!(spent.as_millis() < 250, "{spent:?}");
}
