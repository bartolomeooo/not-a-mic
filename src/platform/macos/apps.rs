use super::device::{DeviceIo, SYSTEM, device_rate, number, objects};
use super::{APP_DEVICE_PREFIX, is_own_device};
use crate::audio::{AppInfo, Health, OpenStream};
use crate::config::DeviceRef;
use crate::dsp::Frame;
use anyhow::{Result, ensure};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{AnyThread, Message};
use objc2_core_audio::{
    AudioHardwareCreateAggregateDevice, AudioHardwareCreateProcessTap,
    AudioHardwareDestroyAggregateDevice, AudioHardwareDestroyProcessTap, AudioObjectID,
    CATapDescription, kAudioHardwarePropertyProcessObjectList, kAudioProcessPropertyPID,
};
use objc2_core_foundation::CFDictionary;
use objc2_foundation::{NSArray, NSDictionary, NSNumber, NSString};
use rtrb::{Consumer, RingBuffer};
use std::collections::BTreeMap;
use std::ffi::{c_char, c_int, c_void};
use std::path::{Path, PathBuf};
use std::ptr::NonNull;

const SYSTEM_SERVICES: &str = "/System/Library/";

unsafe extern "C" {
    fn proc_pidpath(pid: c_int, buffer: *mut c_void, size: u32) -> c_int;
    fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void;
}

pub fn list_apps() -> Vec<AppInfo> {
    let mut apps = BTreeMap::<String, AppInfo>::new();
    for process in objects(SYSTEM, kAudioHardwarePropertyProcessObjectList) {
        let Some(pid) = number::<c_int>(process, kAudioProcessPropertyPID) else { continue };
        let Some(bundle) = app_of(pid) else { continue };
        let Some(name) = bundle.file_stem().and_then(|n| n.to_str()).map(str::to_owned) else {
            continue;
        };
        if is_own_device(&name) {
            continue;
        }
        let app = apps.entry(name).or_insert_with_key(|name| AppInfo {
            device: DeviceRef { id: format!("app:{name}"), name: name.clone() },
            processes: Vec::new(),
            bundle,
        });
        app.processes.push(process);
    }
    let mut apps: Vec<_> = apps.into_values().collect();
    apps.iter_mut().for_each(|app| app.processes.sort_unstable());
    apps
}

fn app_of(pid: c_int) -> Option<PathBuf> {
    if pid == std::process::id() as c_int {
        return None;
    }
    let path = process_path(pid)?;
    app_bundle(&path).or_else(|| app_bundle(&process_path(responsible_process(pid)?)?))
}

fn app_bundle(path: &Path) -> Option<PathBuf> {
    if path.starts_with(SYSTEM_SERVICES) {
        return None;
    }
    let outermost = path.ancestors().filter(|p| p.extension().is_some_and(|e| e == "app")).last();
    outermost.map(Path::to_owned)
}

fn process_path(pid: c_int) -> Option<PathBuf> {
    let mut buffer = vec![0u8; 4096];
    let length = unsafe { proc_pidpath(pid, buffer.as_mut_ptr().cast(), buffer.len() as u32) };
    buffer.truncate(usize::try_from(length).ok().filter(|l| *l > 0)?);
    Some(String::from_utf8(buffer).ok()?.into())
}

fn responsible_process(pid: c_int) -> Option<c_int> {
    const RTLD_DEFAULT: *mut c_void = -2isize as *mut c_void;
    let name = c"responsibility_get_pid_responsible_for_pid";
    let symbol = NonNull::new(unsafe { dlsym(RTLD_DEFAULT, name.as_ptr()) })?;
    let find: extern "C" fn(c_int) -> c_int = unsafe { std::mem::transmute(symbol.as_ptr()) };
    Some(find(pid)).filter(|p| *p > 0)
}

struct Tap(AudioObjectID);

impl Drop for Tap {
    fn drop(&mut self) {
        unsafe { AudioHardwareDestroyProcessTap(self.0) };
    }
}

struct Aggregate(AudioObjectID);

impl Drop for Aggregate {
    fn drop(&mut self) {
        unsafe { AudioHardwareDestroyAggregateDevice(self.0) };
    }
}

struct AppStream {
    _io: DeviceIo,
    _aggregate: Aggregate,
    _tap: Tap,
}

pub fn record_app(
    app: &AppInfo,
    on_peak: impl Fn(f32) + Send + 'static,
) -> Result<(OpenStream, Consumer<Frame>)> {
    let name = &app.device.name;
    let processes: Vec<_> = app.processes.iter().map(|p| NSNumber::new_u32(*p)).collect();
    let description = unsafe {
        let description = CATapDescription::initStereoMixdownOfProcesses(
            CATapDescription::alloc(),
            &NSArray::from_retained_slice(&processes),
        );
        description.setName(&NSString::from_str(&format!("{APP_DEVICE_PREFIX}{name}")));
        description.setPrivate(true);
        description
    };
    let mut id = 0;
    let status = unsafe { AudioHardwareCreateProcessTap(Some(&description), &mut id) };
    ensure!(status == 0, "cannot record {name} (error {status})");
    let tap = Tap(id);

    let tap_uid = unsafe { description.UUID() }.UUIDString();
    let settings = aggregate_settings(name, &tap_uid);
    let settings: &CFDictionary = unsafe { &*Retained::as_ptr(&settings).cast() };
    let mut id = 0;
    let status = unsafe { AudioHardwareCreateAggregateDevice(settings, NonNull::from(&mut id)) };
    ensure!(status == 0, "cannot record {name} (error {status})");
    let aggregate = Aggregate(id);

    let rate = device_rate(aggregate.0)?;
    let (mut tx, rx) = RingBuffer::new(rate as usize / 2);
    let health = Health::default();
    let io = DeviceIo::start(aggregate.0, health.clone(), move |input, _| {
        let mut peak = 0f32;
        for frame in input.samples.chunks_exact(input.channels) {
            let left = frame[0];
            let right = *frame.get(1).unwrap_or(&left);
            peak = peak.max(left.abs()).max(right.abs());
            let _ = tx.push([left, right]);
        }
        on_peak(peak);
    })?;
    let stream = AppStream { _io: io, _aggregate: aggregate, _tap: tap };
    Ok((OpenStream::new(stream, rate, health), rx))
}

fn aggregate_settings(
    name: &str,
    tap_uid: &NSString,
) -> Retained<NSDictionary<NSString, AnyObject>> {
    fn object<T: Message>(value: Retained<T>) -> Retained<AnyObject> {
        unsafe { Retained::cast_unchecked(value) }
    }
    fn dictionary(
        entries: Vec<(&str, Retained<AnyObject>)>,
    ) -> Retained<NSDictionary<NSString, AnyObject>> {
        let (keys, values): (Vec<_>, Vec<_>) =
            entries.into_iter().map(|(k, v)| (NSString::from_str(k), v)).unzip();
        let keys: Vec<&NSString> = keys.iter().map(|k| &**k).collect();
        NSDictionary::from_retained_objects(&keys, &values)
    }
    let yes = || object(NSNumber::new_bool(true));
    let tap = dictionary(vec![("uid", object(tap_uid.retain())), ("drift", yes())]);
    dictionary(vec![
        ("name", object(NSString::from_str(&format!("{APP_DEVICE_PREFIX}{name}")))),
        ("uid", object(NSString::from_str(&format!("io.github.not-a-mic.tap.{tap_uid}")))),
        ("private", yes()),
        ("taps", object(NSArray::from_retained_slice(&[tap]))),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn helpers_belong_to_their_app() {
        let bundle = |path: &str| app_bundle(Path::new(path));
        let spotify = bundle("/Applications/Spotify.app/Contents/MacOS/Spotify").unwrap();
        assert_eq!(spotify, Path::new("/Applications/Spotify.app"));
        let helper = "/Applications/Google Chrome.app/Contents/Helpers/Helper.app/Contents/MacOS/H";
        assert_eq!(bundle(helper).unwrap(), Path::new("/Applications/Google Chrome.app"));
        assert_eq!(bundle("/System/Library/CoreServices/Siri.app/Contents/MacOS/Siri"), None);
        assert_eq!(bundle("/usr/bin/afplay"), None);
    }

    #[test]
    fn this_process_has_a_path() {
        let path = process_path(std::process::id() as c_int).unwrap();
        assert_eq!(path, std::env::current_exe().unwrap());
    }

    #[test]
    #[ignore = "plays a quiet tone and needs permission to record system audio"]
    fn records_only_the_chosen_process() {
        const RATE: u32 = 48_000;
        let samples: Vec<u8> = (0..RATE * 5)
            .map(|i| (i as f32 * 440.0 / RATE as f32 * std::f32::consts::TAU).sin() * 0.004)
            .flat_map(|v| ((v * i16::MAX as f32) as i16).to_le_bytes())
            .collect();
        let mut wav = Vec::new();
        wav.extend(b"RIFF");
        wav.extend((36 + samples.len() as u32).to_le_bytes());
        wav.extend(b"WAVEfmt ");
        wav.extend(16u32.to_le_bytes());
        wav.extend([1, 0, 1, 0]);
        wav.extend(RATE.to_le_bytes());
        wav.extend((RATE * 2).to_le_bytes());
        wav.extend([2, 0, 16, 0]);
        wav.extend(b"data");
        wav.extend((samples.len() as u32).to_le_bytes());
        wav.extend(samples);
        let path = std::env::temp_dir().join(format!("not-a-mic-{}.wav", std::process::id()));
        std::fs::write(&path, wav).unwrap();

        let mut player = std::process::Command::new("afplay").arg(&path).spawn().unwrap();
        std::thread::sleep(std::time::Duration::from_secs(1));
        let process = objects(SYSTEM, kAudioHardwarePropertyProcessObjectList)
            .into_iter()
            .find(|p| number(*p, kAudioProcessPropertyPID) == Some(player.id() as c_int))
            .expect("the player is not using audio");
        let app = AppInfo {
            device: DeviceRef { id: "app:afplay".into(), name: "afplay".into() },
            processes: vec![process],
            bundle: PathBuf::new(),
        };
        let (stream, mut rx) = record_app(&app, |_| {}).unwrap();
        let mut heard = Vec::new();
        for _ in 0..20 {
            std::thread::sleep(std::time::Duration::from_millis(100));
            heard.extend(std::iter::from_fn(|| rx.pop().ok()).map(|f| f[0]));
        }
        player.wait().unwrap();
        std::fs::remove_file(path).unwrap();

        let heard = &heard[heard.len() / 2..];
        let peak = heard.iter().fold(0f32, |a, b| a.max(b.abs()));
        let rising = heard.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count();
        let hz = rising as f32 * stream.rate as f32 / heard.len() as f32;
        println!("Heard {hz:.1} Hz with a peak of {peak:.4} at {} Hz", stream.rate);
        assert!(peak > 0.0, "only silence: allow system audio recording for your terminal");
        assert!((hz - 440.0).abs() < 3.0, "{hz} Hz");
    }
}
