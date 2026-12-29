use crate::config::DeviceRef;
use crate::dsp::Frame;
use crate::platform::{Platform, System};
use anyhow::{Context, Result, anyhow, bail};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{
    BufferSize, ErrorKind, FromSample, SampleFormat, SizedSample, Stream, StreamConfig,
    SupportedBufferSize, SupportedStreamConfig,
};
use rtrb::{Consumer, Producer, RingBuffer};
use std::any::Any;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

const OPEN_TIMEOUT: Option<Duration> = Some(Duration::from_secs(3));
const STALLED_CHECKS: u32 = 3;
const DELIVERIES_PER_SECOND: u32 = 100;

pub type Render = Box<dyn FnMut(usize, &mut dyn FnMut(usize, Frame)) + Send>;

#[derive(Clone, Debug, PartialEq)]
pub struct DeviceInfo {
    pub device: DeviceRef,
    pub input: bool,
    pub output: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AppInfo {
    pub device: DeviceRef,
    pub processes: Vec<u32>,
    pub bundle: PathBuf,
}

pub struct Icon {
    pub size: usize,
    pub rgba: Vec<u8>,
}

pub struct Snapshot {
    pub devices: Vec<DeviceInfo>,
    pub apps: Vec<AppInfo>,
    pub mic_present: bool,
}

impl Snapshot {
    pub fn take(host: &cpal::Host) -> Result<Self> {
        let mut devices = list_devices(host)?;
        if !System::mic_present(&devices) && System::prepare_mic().is_ok() {
            devices = list_devices(host)?;
        }
        let mic_present = System::mic_present(&devices);
        Ok(Self { devices, apps: System::list_apps(), mic_present })
    }
}

pub fn host() -> cpal::Host {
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

pub fn find(host: &cpal::Host, device: &DeviceRef) -> Result<cpal::Device> {
    let id = device.id.parse().map_err(|e| anyhow!("bad device id: {e}"))?;
    host.device_by_id(&id).with_context(|| format!("{} is not connected", device.name))
}

#[derive(Clone, Default)]
pub struct Health(Arc<HealthState>);

#[derive(Default)]
struct HealthState {
    error: Mutex<Option<String>>,
    beats: AtomicU32,
}

impl Health {
    pub fn beat(&self) {
        self.0.beats.fetch_add(1, Relaxed);
    }

    pub fn error(&self) -> Option<String> {
        self.lock().clone()
    }

    fn lock(&self) -> MutexGuard<'_, Option<String>> {
        self.0.error.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn fail(&self, message: String) {
        *self.lock() = Some(message);
    }

    fn callback(&self) -> impl FnMut(cpal::Error) + Send + 'static {
        let health = self.clone();
        move |e| match e.kind() {
            ErrorKind::Xrun | ErrorKind::DeviceChanged | ErrorKind::RealtimeDenied => {}
            _ => health.fail(e.to_string()),
        }
    }
}

pub struct OpenStream {
    _stream: Box<dyn Any>,
    pub rate: u32,
    health: Health,
    last_beat: u32,
    silent_checks: u32,
}

impl OpenStream {
    pub fn new(stream: impl Any, rate: u32, health: Health) -> Self {
        Self { _stream: Box::new(stream), rate, health, last_beat: 0, silent_checks: 0 }
    }

    pub fn error(&self) -> Option<String> {
        self.health.error()
    }

    pub fn check_alive(&mut self) {
        let beat = self.health.0.beats.load(Relaxed);
        self.silent_checks = if beat == self.last_beat { self.silent_checks + 1 } else { 0 };
        self.last_beat = beat;
        if self.silent_checks >= STALLED_CHECKS && self.error().is_none() {
            self.health.fail("the device stopped responding".into());
        }
    }
}

pub fn record(
    device: &cpal::Device,
    system_audio: bool,
    on_peak: impl Fn(f32) + Send + 'static,
) -> Result<(OpenStream, Consumer<Frame>)> {
    let config = if system_audio {
        device.default_output_config()?
    } else {
        device.default_input_config()?
    };
    let format = config.sample_format();
    let config = stream_config(&config);
    let rate = config.sample_rate;
    let (tx, rx) = RingBuffer::new(rate as usize / 2);
    let health = Health::default();
    let stream = match format {
        SampleFormat::F32 => build_input::<f32>(device, config, tx, on_peak, &health),
        SampleFormat::I16 => build_input::<i16>(device, config, tx, on_peak, &health),
        SampleFormat::I32 => build_input::<i32>(device, config, tx, on_peak, &health),
        other => bail!("unsupported sample format {other}"),
    }?;
    stream.play()?;
    Ok((OpenStream::new(stream, rate, health), rx))
}

pub fn output_rate(device: &cpal::Device) -> Result<u32> {
    Ok(device.default_output_config()?.sample_rate())
}

pub fn play(device: &cpal::Device, render: Render) -> Result<OpenStream> {
    let config = device.default_output_config()?;
    let format = config.sample_format();
    let config = stream_config(&config);
    let health = Health::default();
    let stream = match format {
        SampleFormat::F32 => build_output::<f32>(device, config, render, &health),
        SampleFormat::I16 => build_output::<i16>(device, config, render, &health),
        SampleFormat::I32 => build_output::<i32>(device, config, render, &health),
        other => bail!("unsupported sample format {other}"),
    }?;
    stream.play()?;
    Ok(OpenStream::new(stream, config.sample_rate, health))
}

fn stream_config(supported: &SupportedStreamConfig) -> StreamConfig {
    let mut config = supported.config();
    if cfg!(target_os = "linux") {
        config.buffer_size = short_deliveries(config.sample_rate, *supported.buffer_size());
    }
    config
}

fn short_deliveries(rate: u32, sizes: SupportedBufferSize) -> BufferSize {
    match sizes {
        SupportedBufferSize::Range { min, max } if min <= max => {
            BufferSize::Fixed((rate / DELIVERIES_PER_SECOND).clamp(min, max))
        }
        _ => BufferSize::Default,
    }
}

pub fn write_frame<T: Copy + FromSample<f32>>(out: &mut [T], [left, right]: Frame) {
    match out {
        [] => {}
        [mono] => *mono = T::from_sample_((left + right) * 0.5),
        [l, r, ..] => {
            *l = T::from_sample_(left);
            *r = T::from_sample_(right);
        }
    }
}

fn build_input<T>(
    device: &cpal::Device,
    config: StreamConfig,
    mut tx: Producer<Frame>,
    on_peak: impl Fn(f32) + Send + 'static,
    health: &Health,
) -> Result<Stream>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let channels = config.channels as usize;
    let alive = health.clone();
    let stream = device.build_input_stream(
        config,
        move |data: &[T], _| {
            alive.beat();
            let mut peak = 0f32;
            for frame in data.chunks_exact(channels) {
                let left = f32::from_sample_(frame[0]);
                let right = frame.get(1).map_or(left, |s| f32::from_sample_(*s));
                peak = peak.max(left.abs()).max(right.abs());
                let _ = tx.push([left, right]);
            }
            on_peak(peak);
        },
        health.callback(),
        OPEN_TIMEOUT,
    )?;
    Ok(stream)
}

fn build_output<T>(
    device: &cpal::Device,
    config: StreamConfig,
    mut render: Render,
    health: &Health,
) -> Result<Stream>
where
    T: SizedSample + FromSample<f32>,
{
    let channels = config.channels as usize;
    let alive = health.clone();
    let stream = device.build_output_stream(
        config,
        move |data: &mut [T], _| {
            alive.beat();
            render(data.len() / channels, &mut |i, frame| {
                write_frame(&mut data[i * channels..][..channels], frame)
            });
        },
        health.callback(),
        OPEN_TIMEOUT,
    )?;
    Ok(stream)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sound_moves_in_short_deliveries() {
        let range = |min, max| SupportedBufferSize::Range { min, max };
        assert_eq!(short_deliveries(48_000, range(1, 1 << 20)), BufferSize::Fixed(480));
        assert_eq!(short_deliveries(48_000, range(1024, 8192)), BufferSize::Fixed(1024));
        assert_eq!(short_deliveries(48_000, SupportedBufferSize::Unknown), BufferSize::Default);
    }
}
