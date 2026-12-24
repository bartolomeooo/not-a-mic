//! Owns the audio streams and connects them to the mixer.
//!
//! Every source records into its own ring buffer. The output device's callback
//! runs the mixer, so the virtual microphone's clock drives everything.

use crate::config::{Config, DeviceRef, SourceConfig, SourceKind};
use crate::dsp::{
    Channel, ChannelParams, Command, Frame, Input, MAX_CHANNELS, MasterParams, Mixer, Reader,
    Trash, db_to_gain,
};
use crate::platform;
use anyhow::{Context, Result, anyhow, bail, ensure};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{ErrorKind, FromSample, SampleFormat, SizedSample, Stream, StreamConfig};
use rtrb::{Consumer, Producer, RingBuffer};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, Mutex};
use std::time::Duration;

const OPEN_TIMEOUT: Option<Duration> = Some(Duration::from_secs(3));

#[derive(Clone, Debug, PartialEq)]
pub struct DeviceInfo {
    pub device: DeviceRef,
    pub input: bool,
    pub output: bool,
}

pub fn host() -> cpal::Host {
    // PulseAudio's protocol (also spoken by PipeWire) can address the virtual
    // sink by name; plain ALSA cannot.
    #[cfg(target_os = "linux")]
    if let Ok(host) = cpal::host_from_id(cpal::HostId::PulseAudio) {
        return host;
    }
    cpal::default_host()
}

pub fn list_devices(host: &cpal::Host) -> Result<Vec<DeviceInfo>> {
    let mut devices: Vec<_> = host
        .devices()?
        .filter_map(|d| {
            Some(DeviceInfo {
                device: DeviceRef {
                    id: d.id().ok()?.to_string(),
                    name: d.description().ok()?.name().to_string(),
                },
                input: d.supports_input(),
                output: d.supports_output(),
            })
        })
        .collect();
    devices.sort_by_key(|d| d.device.name.to_lowercase());
    Ok(devices)
}

/// Set by a stream's error callback, read by the UI.
#[derive(Clone, Default)]
struct Health(Arc<Mutex<Option<String>>>);

impl Health {
    fn error(&self) -> Option<String> {
        self.0.lock().unwrap().clone()
    }
    fn callback(&self) -> impl FnMut(cpal::Error) + Send + 'static {
        let health = self.clone();
        move |e| match e.kind() {
            // The stream keeps running after these.
            ErrorKind::Xrun | ErrorKind::DeviceChanged | ErrorKind::RealtimeDenied => {}
            _ => *health.0.lock().unwrap() = Some(e.to_string()),
        }
    }
}

struct OpenStream {
    _stream: Stream,
    health: Health,
}

pub struct Source {
    id: u64,
    pub config: SourceConfig,
    pub params: Arc<ChannelParams>,
    stream: Option<OpenStream>,
    open_error: Option<String>,
}

impl Source {
    pub fn id(&self) -> u64 {
        self.id
    }
    pub fn error(&self) -> Option<String> {
        self.open_error.clone().or_else(|| self.stream.as_ref()?.health.error())
    }
    /// Copies the settings to the audio thread.
    pub fn apply(&self) {
        self.params.gain.set(db_to_gain(self.config.gain_db));
        self.params.mute.store(self.config.mute, Relaxed);
        self.params.solo.store(self.config.solo, Relaxed);
        self.params.mono.store(self.config.mono, Relaxed);
    }
}

struct Output {
    stream: OpenStream,
    rate: u32,
    commands: Producer<Command>,
    trash: Consumer<Trash>,
}

pub struct Engine {
    host: cpal::Host,
    next_id: u64,
    pub sources: Vec<Source>,
    pub master: Arc<MasterParams>,
    pub master_db: f32,
    pub master_mute: bool,
    pub monitor_db: f32,
    output_device: Option<DeviceRef>,
    output: Option<Output>,
    output_error: Option<String>,
    monitor_device: Option<DeviceRef>,
    monitor: Option<OpenStream>,
    monitor_error: Option<String>,
}

impl Engine {
    pub fn new(config: Config) -> Self {
        let mut engine = Self {
            host: host(),
            next_id: 0,
            sources: Vec::new(),
            master: Arc::default(),
            master_db: config.master_db,
            master_mute: config.master_mute,
            monitor_db: config.monitor_db,
            output_device: config.output,
            output: None,
            output_error: None,
            monitor_device: config.monitor,
            monitor: None,
            monitor_error: None,
        };
        for source in config.sources {
            engine.push_source(source);
        }
        engine.apply_master();
        engine.restart();
        engine
    }

    pub fn config(&self) -> Config {
        Config {
            output: self.output_device.clone(),
            monitor: self.monitor_device.clone(),
            monitor_db: self.monitor_db,
            master_db: self.master_db,
            master_mute: self.master_mute,
            sources: self.sources.iter().map(|s| s.config.clone()).collect(),
        }
    }

    pub fn output_device(&self) -> Option<&DeviceRef> {
        self.output_device.as_ref()
    }
    pub fn monitor_device(&self) -> Option<&DeviceRef> {
        self.monitor_device.as_ref()
    }
    pub fn output_error(&self) -> Option<String> {
        self.output_error.clone().or_else(|| self.output.as_ref()?.stream.health.error())
    }
    pub fn monitor_error(&self) -> Option<String> {
        self.monitor_error.clone().or_else(|| self.monitor.as_ref()?.health.error())
    }
    pub fn is_live(&self) -> bool {
        self.output.is_some() && self.output_error().is_none()
    }

    pub fn apply_master(&self) {
        self.master.gain.set(db_to_gain(self.master_db));
        self.master.mute.store(self.master_mute, Relaxed);
        self.master.monitor_gain.set(db_to_gain(self.monitor_db));
    }

    /// Whether a source would record the sound this app plays itself.
    fn check_feedback(
        sources: &[&SourceConfig],
        output: Option<&DeviceRef>,
        monitor: Option<&DeviceRef>,
    ) -> Result<()> {
        for s in sources {
            for played in [output, monitor].into_iter().flatten() {
                let conflict = match s.kind {
                    SourceKind::Input => platform::is_same_cable(&played.name, &s.device.name),
                    SourceKind::SystemAudio => played.id == s.device.id,
                    SourceKind::TestTone => false,
                };
                ensure!(
                    !conflict,
                    "\"{}\" cannot be a source while PatchMic plays to \"{}\": it would feed back",
                    s.device.name,
                    played.name
                );
            }
        }
        Ok(())
    }

    fn source_configs(&self) -> Vec<&SourceConfig> {
        self.sources.iter().map(|s| &s.config).collect()
    }

    fn push_source(&mut self, config: SourceConfig) {
        let source = Source {
            id: self.next_id,
            config,
            params: Arc::default(),
            stream: None,
            open_error: None,
        };
        source.apply();
        self.next_id += 1;
        self.sources.push(source);
    }

    pub fn add_source(&mut self, config: SourceConfig) -> Result<()> {
        ensure!(self.sources.len() < MAX_CHANNELS, "at most {MAX_CHANNELS} sources");
        let duplicate =
            |s: &Source| s.config.kind == config.kind && s.config.device.id == config.device.id;
        ensure!(!self.sources.iter().any(duplicate), "this source is already added");
        Self::check_feedback(
            &[&config],
            self.output_device.as_ref(),
            self.monitor_device.as_ref(),
        )?;
        self.push_source(config);
        self.open_source(self.sources.len() - 1);
        Ok(())
    }

    pub fn remove_source(&mut self, id: u64) {
        self.send(Command::Remove(id));
        self.sources.retain(|s| s.id != id);
    }

    pub fn set_output(&mut self, device: Option<DeviceRef>) -> Result<()> {
        if let (Some(out), Some(mon)) = (&device, &self.monitor_device) {
            ensure!(out.id != mon.id, "this device is already used for monitoring");
        }
        Self::check_feedback(&self.source_configs(), device.as_ref(), None)?;
        self.output_device = device;
        self.restart();
        Ok(())
    }

    pub fn set_monitor(&mut self, device: Option<DeviceRef>) -> Result<()> {
        if let (Some(mon), Some(out)) = (&device, &self.output_device) {
            ensure!(out.id != mon.id, "this device is already the virtual microphone");
        }
        Self::check_feedback(&self.source_configs(), None, device.as_ref())?;
        self.monitor_device = device;
        self.open_monitor();
        Ok(())
    }

    /// Reopens the output and everything that feeds it.
    fn restart(&mut self) {
        self.output = None;
        self.output_error = None;
        if let Some(device) = self.output_device.clone() {
            match self.open_output(&device) {
                Ok(output) => self.output = Some(output),
                Err(e) => self.output_error = Some(format!("{e:#}")),
            }
        }
        for i in 0..self.sources.len() {
            self.open_source(i);
        }
        self.open_monitor();
    }

    /// Call regularly. Frees what the audio thread is done with.
    pub fn collect_trash(&mut self) {
        if let Some(output) = &mut self.output {
            while output.trash.pop().is_ok() {}
        }
    }

    /// Reopens failed streams whose device is present again.
    pub fn reconnect(&mut self, present: &[DeviceInfo]) {
        let available = |d: &DeviceRef| present.iter().any(|p| p.device.id == d.id);
        if self.output_error().is_some() && self.output_device.as_ref().is_some_and(available) {
            self.restart();
            return;
        }
        for i in 0..self.sources.len() {
            if self.sources[i].error().is_some() && available(&self.sources[i].config.device) {
                self.open_source(i);
            }
        }
        if self.monitor_error().is_some() && self.monitor_device.as_ref().is_some_and(available) {
            self.open_monitor();
        }
    }

    fn send(&mut self, command: Command) {
        if let Some(output) = &mut self.output {
            // The queue only fills up if the output stalled; reopening it on
            // reconnect re-adds every source, so a lost command does no harm.
            let _ = output.commands.push(command);
        }
    }

    fn device(&self, device: &DeviceRef) -> Result<cpal::Device> {
        let id = device.id.parse().map_err(|e| anyhow!("bad device id: {e}"))?;
        self.host.device_by_id(&id).with_context(|| format!("{} is not connected", device.name))
    }

    fn open_source(&mut self, index: usize) {
        let id = self.sources[index].id;
        self.send(Command::Remove(id));
        self.sources[index].stream = None;
        self.sources[index].open_error = None;

        let out_rate = self.output.as_ref().map_or(48_000, |o| o.rate);
        let source = &self.sources[index];
        let params = source.params.clone();
        let input = if source.config.kind == SourceKind::TestTone {
            Ok(Input::tone(out_rate))
        } else {
            let config = source.config.clone();
            self.record(&config, params.clone(), out_rate).map(|(stream, reader)| {
                self.sources[index].stream = Some(stream);
                Input::Device(reader)
            })
        };
        match input {
            Ok(input) => self.send(Command::Add(Box::new(Channel::new(id, params, input)))),
            Err(e) => self.sources[index].open_error = Some(format!("{e:#}")),
        }
    }

    fn record(
        &self,
        source: &SourceConfig,
        params: Arc<ChannelParams>,
        out_rate: u32,
    ) -> Result<(OpenStream, Reader)> {
        let device = self.device(&source.device)?;
        // An input stream on an output device records what that device plays.
        let config = match source.kind {
            SourceKind::SystemAudio => device.default_output_config()?,
            _ => device.default_input_config()?,
        };
        let format = config.sample_format();
        let config = config.config();
        let (tx, rx) = RingBuffer::new(config.sample_rate as usize / 2);
        let health = Health::default();
        let stream = match format {
            SampleFormat::F32 => input_stream::<f32>(&device, config, tx, params, &health),
            SampleFormat::I16 => input_stream::<i16>(&device, config, tx, params, &health),
            SampleFormat::I32 => input_stream::<i32>(&device, config, tx, params, &health),
            other => bail!("unsupported sample format {other}"),
        }?;
        stream.play()?;
        let reader = Reader::new(rx, config.sample_rate, out_rate);
        Ok((OpenStream { _stream: stream, health }, reader))
    }

    fn open_output(&self, device: &DeviceRef) -> Result<Output> {
        let device = self.device(device)?;
        let rate = device.default_output_config()?.sample_rate();
        let (commands, command_rx) = RingBuffer::new(256);
        let (trash_tx, trash) = RingBuffer::new(256);
        let mut mixer = Mixer::new(command_rx, trash_tx, self.master.clone(), rate);
        let stream = play(&device, move |frames, write| mixer.render(frames, write))?;
        Ok(Output { stream, rate, commands, trash })
    }

    fn open_monitor(&mut self) {
        self.send(Command::SetMonitor(None));
        self.monitor = None;
        self.monitor_error = None;
        let (Some(device), Some(output)) = (&self.monitor_device, &self.output) else {
            return;
        };
        let mix_rate = output.rate;
        let opened = self.device(device).and_then(|device| {
            let rate = device.default_output_config()?.sample_rate();
            let (tx, rx) = RingBuffer::new(mix_rate as usize / 2);
            let mut reader = Reader::new(rx, mix_rate, rate);
            let master = self.master.clone();
            let stream = play(&device, move |frames, write| {
                let gain = master.monitor_gain.get();
                reader.begin_block(frames);
                for i in 0..frames {
                    write(i, reader.next().map(|s| s * gain));
                }
            })?;
            Ok((stream, tx))
        });
        match opened {
            Ok((stream, tx)) => {
                self.monitor = Some(stream);
                self.send(Command::SetMonitor(Some(tx)));
            }
            Err(e) => self.monitor_error = Some(format!("{e:#}")),
        }
    }
}

fn input_stream<T>(
    device: &cpal::Device,
    config: StreamConfig,
    mut tx: Producer<Frame>,
    params: Arc<ChannelParams>,
    health: &Health,
) -> Result<Stream>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let channels = config.channels as usize;
    let stream = device.build_input_stream(
        config,
        move |data: &[T], _| {
            let mut peak = 0f32;
            for frame in data.chunks_exact(channels) {
                let left = f32::from_sample_(frame[0]);
                let right = frame.get(1).map_or(left, |s| f32::from_sample_(*s));
                peak = peak.max(left.abs()).max(right.abs());
                // Full means nobody is reading right now; dropping is correct.
                let _ = tx.push([left, right]);
            }
            params.meter.push(peak);
        },
        health.callback(),
        OPEN_TIMEOUT,
    )?;
    Ok(stream)
}

/// Opens `device` and lets `render(frames, write)` fill it with stereo audio.
fn play<R>(device: &cpal::Device, render: R) -> Result<OpenStream>
where
    R: FnMut(usize, &mut dyn FnMut(usize, Frame)) + Send + 'static,
{
    fn build<T, R>(
        device: &cpal::Device,
        config: StreamConfig,
        mut render: R,
        health: &Health,
    ) -> Result<Stream>
    where
        T: SizedSample + FromSample<f32>,
        R: FnMut(usize, &mut dyn FnMut(usize, Frame)) + Send + 'static,
    {
        let channels = config.channels as usize;
        let stream = device.build_output_stream(
            config,
            move |data: &mut [T], _| {
                render(data.len() / channels, &mut |i, [left, right]| {
                    let out = &mut data[i * channels..][..channels];
                    if channels == 1 {
                        out[0] = T::from_sample_((left + right) * 0.5);
                    } else {
                        // Surround channels stay silent; cpal clears the buffer.
                        out[0] = T::from_sample_(left);
                        out[1] = T::from_sample_(right);
                    }
                });
            },
            health.callback(),
            OPEN_TIMEOUT,
        )?;
        Ok(stream)
    }

    let config = device.default_output_config()?;
    let health = Health::default();
    let stream = match config.sample_format() {
        SampleFormat::F32 => build::<f32, R>(device, config.config(), render, &health),
        SampleFormat::I16 => build::<i16, R>(device, config.config(), render, &health),
        SampleFormat::I32 => build::<i32, R>(device, config.config(), render, &health),
        other => bail!("unsupported sample format {other}"),
    }?;
    stream.play()?;
    Ok(OpenStream { _stream: stream, health })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(id: &str, name: &str) -> DeviceRef {
        DeviceRef { id: id.into(), name: name.into() }
    }

    #[test]
    fn feedback_is_refused() {
        let source = |kind, device| SourceConfig {
            kind,
            device,
            gain_db: 0.0,
            mute: false,
            solo: false,
            mono: false,
        };
        let hole = device("a", "BlackHole 2ch");
        let speakers = device("b", "Speakers");
        let mic = source(SourceKind::Input, device("c", "Mic"));
        let hole_mic = source(SourceKind::Input, hole.clone());
        let system = source(SourceKind::SystemAudio, speakers.clone());

        let check = |s: &SourceConfig, out, mon| Engine::check_feedback(&[s], out, mon).is_ok();
        assert!(check(&mic, Some(&hole), Some(&speakers)));
        assert!(check(&system, Some(&hole), None));
        assert!(!check(&system, Some(&hole), Some(&speakers)));
        assert!(!check(&hole_mic, Some(&hole), None));
    }

    /// End to end: play the tone into the virtual mic and record it back the way
    /// another app would. Needs a virtual cable, so it only runs on request:
    /// `cargo test -- --ignored`
    #[test]
    #[ignore]
    fn tone_comes_out_of_the_virtual_mic() {
        platform::ensure_virtual_mic().unwrap();
        let host = host();
        let devices = list_devices(&host).unwrap();
        let output = devices
            .iter()
            .find(|d| d.output && platform::is_virtual_output(&d.device.name))
            .expect("no virtual cable");
        let mic_name = platform::mic_name_for(&output.device.name);
        let mic = devices.iter().find(|d| d.input && d.device.name == mic_name).expect("no mic");
        println!("{} -> {}", output.device.name, mic.device.name);

        let mut engine = Engine::new(Config {
            output: Some(output.device.clone()),
            sources: vec![SourceConfig {
                kind: SourceKind::TestTone,
                device: device("tone", "Test tone"),
                gain_db: 0.0,
                mute: false,
                solo: false,
                mono: false,
            }],
            ..Default::default()
        });
        assert_eq!(engine.output_error(), None);

        let mic = engine.device(&mic.device).unwrap();
        let config = mic.default_input_config().unwrap();
        assert_eq!(config.sample_format(), SampleFormat::F32);
        let config = config.config();
        let (tx, mut rx) = RingBuffer::new(config.sample_rate as usize * 4);
        let health = Health::default();
        let _stream = input_stream::<f32>(&mic, config, tx, Arc::default(), &health).unwrap();
        _stream.play().unwrap();
        let mut record = |seconds: f32| {
            while rx.pop().is_ok() {}
            std::thread::sleep(Duration::from_secs_f32(seconds));
            std::iter::from_fn(|| rx.pop().ok()).map(|f| f[0]).collect::<Vec<f32>>()
        };
        record(1.0);

        let heard = record(2.0);
        assert!(heard.len() > config.sample_rate as usize, "recorded {}", heard.len());
        let peak = heard.iter().fold(0f32, |a, b| a.max(b.abs()));
        let rising = heard.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count();
        let hz = rising as f32 * config.sample_rate as f32 / heard.len() as f32;
        println!("peak {peak:.3}, {hz:.1} Hz");
        assert!((hz - 440.0).abs() < 3.0, "{hz} Hz");
        assert!((peak - 0.25).abs() < 0.02, "peak {peak}");

        engine.master_mute = true;
        engine.apply_master();
        record(0.5);
        let peak = record(0.5).iter().fold(0f32, |a, b| a.max(b.abs()));
        assert!(peak < 0.001, "muted, but peak is {peak}");
    }
}
