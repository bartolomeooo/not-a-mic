use crate::audio::{self, OpenStream, Snapshot};
use crate::config::{Config, DeviceRef, SourceConfig, SourceKind, Volume};
use crate::dsp::{
    Channel, ChannelId, ChannelParams, Command, Input, MAX_CHANNELS, MasterParams, Mixer, Reader,
    Trash, Waveform,
};
use crate::platform::{Platform, System};
use anyhow::{Context, Result, ensure};
use rtrb::{Consumer, Producer, RingBuffer};
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;

pub struct Source {
    id: ChannelId,
    config: SourceConfig,
    params: Arc<ChannelParams>,
    stream: Option<OpenStream>,
    open_error: Option<String>,
    processes: Vec<u32>,
}

impl Source {
    pub fn config(&self) -> &SourceConfig {
        &self.config
    }

    pub fn take_peak(&self) -> f32 {
        self.params.meter.take() * self.config.volume.gain()
    }

    pub fn id(&self) -> ChannelId {
        self.id
    }

    pub fn error(&self) -> Option<String> {
        self.open_error.clone().or_else(|| self.stream.as_ref()?.error())
    }

    fn apply(&self) {
        self.params.gain.set(self.config.volume.gain());
        self.params.mute.store(self.config.mute, Relaxed);
        self.params.solo.store(self.config.solo, Relaxed);
        self.params.mono.store(self.config.mono, Relaxed);
    }
}

struct Mic {
    stream: OpenStream,
    commands: Producer<Command>,
    trash: Consumer<Trash>,
}

pub struct Engine {
    host: cpal::Host,
    next_id: u64,
    sources: Vec<Source>,
    master: Arc<MasterParams>,
    muted: bool,
    monitor_volume: Volume,
    mic: Option<Mic>,
    mic_error: Option<String>,
    monitor_device: Option<DeviceRef>,
    monitor: Option<OpenStream>,
    monitor_error: Option<String>,
}

impl Engine {
    pub fn new(config: Config) -> Self {
        let mut engine = Self {
            host: audio::host(),
            next_id: 0,
            sources: Vec::new(),
            master: Arc::default(),
            muted: config.muted,
            monitor_volume: config.monitor_volume,
            mic: None,
            mic_error: None,
            monitor_device: config.monitor,
            monitor: None,
            monitor_error: None,
        };
        for source in config.sources {
            let source = engine.new_source(source);
            engine.sources.push(source);
        }
        engine.apply_master();
        engine.restart();
        engine
    }

    pub fn config(&self) -> Config {
        Config {
            muted: self.muted,
            monitor: self.monitor_device.clone(),
            monitor_volume: self.monitor_volume,
            sources: self.sources.iter().map(|s| s.config.clone()).collect(),
        }
    }

    pub fn sources(&self) -> &[Source] {
        &self.sources
    }

    pub fn configure(&mut self, id: ChannelId, change: impl FnOnce(&mut SourceConfig)) {
        if let Some(source) = self.sources.iter_mut().find(|s| s.id == id) {
            change(&mut source.config);
            source.apply();
        }
    }

    pub fn take_peak(&self) -> f32 {
        self.master.meter.take()
    }

    pub fn sound_sensor(&self) -> impl Fn() -> bool + Send + 'static {
        let master = self.master.clone();
        move || master.heard_input.swap(false, Relaxed)
    }

    pub fn waveform(&self) -> &Waveform {
        &self.master.waveform
    }

    pub fn monitor_volume(&self) -> Volume {
        self.monitor_volume
    }

    pub fn set_monitor_volume(&mut self, volume: Volume) {
        self.monitor_volume = volume;
        self.apply_master();
    }

    pub fn monitor_device(&self) -> Option<&DeviceRef> {
        self.monitor_device.as_ref()
    }

    pub fn mic_error(&self) -> Option<String> {
        self.mic_error.clone().or_else(|| self.mic.as_ref()?.stream.error())
    }

    pub fn monitor_error(&self) -> Option<String> {
        self.monitor_error.clone().or_else(|| self.monitor.as_ref()?.error())
    }

    pub fn is_live(&self) -> bool {
        self.mic.is_some() && self.mic_error().is_none()
    }

    pub fn muted(&self) -> bool {
        self.muted
    }

    pub fn set_muted(&mut self, muted: bool) {
        self.muted = muted;
        self.apply_master();
    }

    fn apply_master(&self) {
        self.master.mute.store(self.muted, Relaxed);
        self.master.monitor_gain.set(self.monitor_volume.gain());
    }

    pub fn add_source(&mut self, config: SourceConfig) -> Result<()> {
        self.insert_source(self.sources.len(), config)
    }

    pub fn insert_source(&mut self, position: usize, config: SourceConfig) -> Result<()> {
        ensure!(self.sources.len() < MAX_CHANNELS, "at most {MAX_CHANNELS} sources");
        let duplicate =
            |s: &Source| s.config.kind == config.kind && s.config.device.id == config.device.id;
        ensure!(!self.sources.iter().any(duplicate), "{} is already added", config.device.name);
        check_feedback(&config, self.monitor_device.as_ref())?;
        let position = position.min(self.sources.len());
        let source = self.new_source(config);
        self.sources.insert(position, source);
        self.open_source(position);
        Ok(())
    }

    pub fn remove_source(&mut self, id: ChannelId) -> Option<(usize, SourceConfig)> {
        let position = self.sources.iter().position(|s| s.id == id)?;
        self.send(Command::Remove(id));
        Some((position, self.sources.remove(position).config))
    }

    pub fn set_monitor(&mut self, device: Option<DeviceRef>) -> Result<()> {
        for source in &self.sources {
            check_feedback(&source.config, device.as_ref())?;
        }
        self.monitor_device = device;
        self.open_monitor();
        Ok(())
    }

    pub fn tick(&mut self, now: &Snapshot) {
        if let Some(mic) = &mut self.mic {
            mic.stream.check_alive();
        }
        if let Some(monitor) = &mut self.monitor {
            monitor.check_alive();
        }
        for source in &mut self.sources {
            if source.config.kind == SourceKind::Input {
                source.stream.iter_mut().for_each(OpenStream::check_alive);
            }
        }

        if !now.mic_present && self.mic.is_some() {
            self.mic = None;
        }
        if now.mic_present && !self.is_live() {
            self.restart();
            return;
        }
        let present = |d: &DeviceRef| now.devices.iter().any(|p| p.device.id == d.id);
        for i in 0..self.sources.len() {
            let source = &self.sources[i];
            let failed = source.error().is_some();
            let reopen = match source.config.kind {
                SourceKind::App => {
                    let app = now.apps.iter().find(|a| a.device.id == source.config.device.id);
                    match app {
                        Some(app) => failed || app.processes != source.processes,
                        None => !failed,
                    }
                }
                _ => failed && present(&source.config.device),
            };
            if reopen {
                self.open_source(i);
            }
        }
        if self.monitor_error().is_some() && self.monitor_device.as_ref().is_some_and(present) {
            self.open_monitor();
        }
    }

    pub fn collect_trash(&mut self) {
        if let Some(mic) = &mut self.mic {
            while mic.trash.pop().is_ok() {}
        }
    }

    fn new_source(&mut self, config: SourceConfig) -> Source {
        let source = Source {
            id: ChannelId(self.next_id),
            config,
            params: Arc::default(),
            stream: None,
            open_error: None,
            processes: Vec::new(),
        };
        source.apply();
        self.next_id += 1;
        source
    }

    fn send(&mut self, command: Command) {
        if let Some(mic) = &mut self.mic {
            let _ = mic.commands.push(command);
        }
    }

    fn restart(&mut self) {
        self.mic = None;
        self.mic_error = None;
        match self.open_mic() {
            Ok(mic) => self.mic = Some(mic),
            Err(e) => self.mic_error = Some(format!("{e:#}")),
        }
        for i in 0..self.sources.len() {
            self.open_source(i);
        }
        self.open_monitor();
    }

    fn open_mic(&self) -> Result<Mic> {
        let (commands, command_rx) = RingBuffer::new(256);
        let (trash_tx, trash) = RingBuffer::new(256);
        let master = self.master.clone();
        let stream = System::open_mic(&self.host, move |rate| {
            let mut mixer = Mixer::new(command_rx, trash_tx, master, rate);
            Box::new(move |frames, write| mixer.render(frames, write))
        })?;
        Ok(Mic { stream, commands, trash })
    }

    fn open_source(&mut self, index: usize) {
        let out_rate = self.mic.as_ref().map_or(48_000, |m| m.stream.rate);
        let source = &mut self.sources[index];
        let id = source.id;
        source.stream = None;
        source.open_error = None;
        let params = source.params.clone();

        let input = if source.config.kind == SourceKind::TestTone {
            Ok(Input::tone(out_rate))
        } else {
            let meter = params.clone();
            let on_peak = move |peak| meter.meter.push(peak);
            let device = &source.config.device;
            let opened = match source.config.kind {
                SourceKind::App => System::list_apps()
                    .into_iter()
                    .find(|a| a.device.id == device.id)
                    .with_context(|| format!("{} is not running", device.name))
                    .and_then(|app| {
                        source.processes = app.processes.clone();
                        System::record_app(&app, on_peak)
                    }),
                kind => audio::find(&self.host, device)
                    .and_then(|d| audio::record(&d, kind == SourceKind::SystemAudio, on_peak)),
            };
            opened.map(|(stream, rx)| {
                let reader = Reader::new(rx, stream.rate, out_rate);
                source.stream = Some(stream);
                Input::Device(reader)
            })
        };
        let channel = match input {
            Ok(input) => Some(Box::new(Channel::new(id, params, input))),
            Err(e) => {
                source.open_error = Some(format!("{e:#}"));
                None
            }
        };
        self.send(Command::Remove(id));
        if let Some(channel) = channel {
            self.send(Command::Add(channel));
        }
    }

    fn open_monitor(&mut self) {
        self.send(Command::SetMonitor(None));
        self.monitor = None;
        self.monitor_error = None;
        let (Some(device), Some(mic)) = (&self.monitor_device, &self.mic) else {
            return;
        };
        let mix_rate = mic.stream.rate;
        let master = self.master.clone();
        let opened = audio::find(&self.host, device).and_then(|device| {
            let (tx, rx) = RingBuffer::new(mix_rate as usize / 2);
            let mut reader = Reader::new(rx, mix_rate, audio::output_rate(&device)?);
            let render = move |frames: usize, write: &mut dyn FnMut(usize, [f32; 2])| {
                let gain = master.monitor_gain.get();
                reader.begin_block(frames);
                for i in 0..frames {
                    write(i, reader.next().map(|s| s * gain));
                }
            };
            Ok((audio::play(&device, Box::new(render))?, tx))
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

fn check_feedback(source: &SourceConfig, monitor: Option<&DeviceRef>) -> Result<()> {
    if source.kind == SourceKind::TestTone {
        return Ok(());
    }
    let name = &source.device.name;
    ensure!(
        !System::is_own_device(name),
        "{name} already carries the mix, so adding it would cause feedback"
    );
    if let Some(monitor) = monitor {
        let heard = match source.kind {
            SourceKind::SystemAudio => source.device.id == monitor.id,
            _ => *name == format!("Monitor of {}", monitor.name),
        };
        ensure!(
            !heard,
            "You cannot listen on {} while its system audio is a source: it would cause feedback",
            monitor.name
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn device(id: &str, name: &str) -> DeviceRef {
        DeviceRef { id: id.into(), name: name.into() }
    }

    #[test]
    fn feedback_is_refused() {
        let speakers = device("b", "Speakers");
        let headphones = device("h", "Headphones");
        let mic = SourceConfig::new(SourceKind::Input, device("c", "Mic"));
        let own = SourceConfig::new(SourceKind::Input, device("a", System::MIC_NAME));
        let system = SourceConfig::new(SourceKind::SystemAudio, speakers.clone());
        let monitor = SourceConfig::new(SourceKind::Input, device("m", "Monitor of Speakers"));

        assert!(check_feedback(&mic, Some(&speakers)).is_ok());
        assert!(check_feedback(&system, None).is_ok());
        assert!(check_feedback(&system, Some(&headphones)).is_ok());
        assert!(check_feedback(&system, Some(&speakers)).is_err());
        assert!(check_feedback(&monitor, Some(&speakers)).is_err());
        assert!(check_feedback(&own, None).is_err());
    }

    #[test]
    #[ignore = "needs the virtual microphone"]
    fn tone_comes_out_of_the_virtual_mic() {
        System::prepare_mic().unwrap();
        let host = audio::host();
        let devices = audio::list_devices(&host).unwrap();
        let mic = devices
            .iter()
            .find(|d| d.input && d.device.name.starts_with(System::MIC_NAME))
            .expect("no virtual microphone");
        println!("Recording from {}", mic.device.name);

        let tone = SourceConfig::new(SourceKind::TestTone, device("tone", "Test tone"));
        let mut engine = Engine::new(Config { sources: vec![tone], ..Default::default() });
        assert_eq!(engine.mic_error(), None);

        let mic = audio::find(&host, &mic.device).unwrap();
        let (stream, mut rx) = audio::record(&mic, false, |_| {}).unwrap();
        let mut record = |blocks: usize| {
            while rx.pop().is_ok() {}
            let mut heard = Vec::new();
            for _ in 0..blocks {
                std::thread::sleep(Duration::from_millis(100));
                heard.extend(std::iter::from_fn(|| rx.pop().ok()).map(|f| f[0]));
            }
            heard
        };
        let peak = |heard: &[f32]| heard.iter().fold(0f32, |a, b| a.max(b.abs()));
        record(10);

        let heard = record(20);
        assert!(heard.len() > stream.rate as usize, "recorded {} samples", heard.len());
        let rising = heard.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count();
        let hz = rising as f32 * stream.rate as f32 / heard.len() as f32;
        println!("Heard {hz:.1} Hz with a peak of {:.3}", peak(&heard));
        assert!((hz - 440.0).abs() < 3.0, "{hz} Hz");
        assert!((peak(&heard) - 0.25).abs() < 0.02, "peak {}", peak(&heard));

        engine.set_muted(true);
        record(5);
        assert!(peak(&record(5)) < 0.001, "the tone is still there after muting");
    }
}
