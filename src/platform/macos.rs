use super::Setup;
use crate::audio::{DeviceInfo, Health, OpenStream, Render, write_frame};
use anyhow::{Context, Result, bail, ensure};
use objc2_core_audio::{
    AudioDeviceCreateIOProcID, AudioDeviceDestroyIOProcID, AudioDeviceIOProcID, AudioDeviceStart,
    AudioDeviceStop, AudioObjectGetPropertyData, AudioObjectID, AudioObjectPropertyAddress,
    kAudioDevicePropertyNominalSampleRate, kAudioHardwarePropertyTranslateUIDToDevice,
    kAudioObjectPropertyElementMain, kAudioObjectPropertyScopeGlobal, kAudioObjectSystemObject,
};
use objc2_core_audio_types::{AudioBufferList, AudioTimeStamp};
use objc2_core_foundation::CFString;
use std::ffi::c_void;
use std::path::Path;
use std::process::Command;
use std::ptr::{NonNull, null};

pub const MIC_NAME: &str = "Not a Mic";
const PLAYBACK_UID: &str = "NotAMic_2_UID";
const INSTALLED_DRIVER: &str = "/Library/Audio/Plug-Ins/HAL/NotAMic.driver";

pub const SETUP: Setup = Setup {
    text: "Add the Not a Mic microphone to your Mac. You only do this once. macOS will ask for \
           your password, and all sound will stop for a moment.",
    button: Some("Add microphone"),
    link: None,
};

const DRIVER_FILES: [(&str, &[u8]); 3] = [
    (
        "Contents/Info.plist",
        include_bytes!(concat!(env!("OUT_DIR"), "/NotAMic.driver/Contents/Info.plist")),
    ),
    (
        "Contents/MacOS/NotAMic",
        include_bytes!(concat!(env!("OUT_DIR"), "/NotAMic.driver/Contents/MacOS/NotAMic")),
    ),
    (
        "Contents/_CodeSignature/CodeResources",
        include_bytes!(concat!(
            env!("OUT_DIR"),
            "/NotAMic.driver/Contents/_CodeSignature/CodeResources"
        )),
    ),
];

pub fn is_own_device(name: &str) -> bool {
    name == MIC_NAME
}

pub fn prepare_mic() -> Result<()> {
    Ok(())
}

pub fn mic_present(_: &[DeviceInfo]) -> bool {
    playback_device().is_some()
}

pub fn install_mic() -> Result<()> {
    let dir = std::env::temp_dir().join(format!("not-a-mic-driver-{}", std::process::id()));
    let result = write_driver(&dir).and_then(|()| {
        let source = dir.join("NotAMic.driver");
        let source = source.to_str().context("unusual temporary folder path")?;
        ensure!(!source.contains(['\'', '"', '\\']), "unusual temporary folder path");
        run_as_admin(
            &format!(
                "mkdir -p /Library/Audio/Plug-Ins/HAL && rm -rf {INSTALLED_DRIVER} && \
                 cp -R '{source}' {INSTALLED_DRIVER} && \
                 chown -R root:wheel {INSTALLED_DRIVER} && killall coreaudiod"
            ),
            "Not a Mic wants to add its microphone.",
        )
    });
    let _ = std::fs::remove_dir_all(&dir);
    result
}

pub fn uninstall_mic() -> Result<()> {
    ensure!(Path::new(INSTALLED_DRIVER).exists(), "the Not a Mic microphone is not installed");
    run_as_admin(
        &format!("rm -rf {INSTALLED_DRIVER} && killall coreaudiod"),
        "Not a Mic wants to remove its microphone.",
    )
}

fn write_driver(dir: &Path) -> Result<()> {
    let bundle = dir.join("NotAMic.driver");
    for (name, bytes) in DRIVER_FILES {
        let path = bundle.join(name);
        std::fs::create_dir_all(path.parent().context("no parent folder")?)?;
        std::fs::write(&path, bytes)?;
    }
    use std::os::unix::fs::PermissionsExt;
    let binary = bundle.join("Contents/MacOS/NotAMic");
    std::fs::set_permissions(binary, std::fs::Permissions::from_mode(0o755))?;
    Ok(())
}

fn run_as_admin(command: &str, prompt: &str) -> Result<()> {
    let script = format!(
        "do shell script \"{command}\" with prompt \"{prompt}\" with administrator privileges"
    );
    let out = Command::new("/usr/bin/osascript").args(["-e", &script]).output()?;
    let error = String::from_utf8_lossy(&out.stderr);
    if error.contains("-128") {
        bail!("cancelled");
    }
    ensure!(out.status.success(), "{}", error.trim());
    Ok(())
}

fn property<T, Q>(
    object: AudioObjectID,
    selector: u32,
    qualifier: Option<&Q>,
    value: &mut T,
) -> bool {
    let mut address = AudioObjectPropertyAddress {
        mSelector: selector,
        mScope: kAudioObjectPropertyScopeGlobal,
        mElement: kAudioObjectPropertyElementMain,
    };
    let mut size = size_of::<T>() as u32;
    let status = unsafe {
        AudioObjectGetPropertyData(
            object,
            NonNull::from(&mut address),
            qualifier.map_or(0, |_| size_of::<Q>() as u32),
            qualifier.map_or(null(), |q| (q as *const Q).cast()),
            NonNull::from(&mut size),
            NonNull::from(value).cast(),
        )
    };
    status == 0
}

fn device_with_uid(uid: &str) -> Option<AudioObjectID> {
    let uid = CFString::from_str(uid);
    let uid: *const CFString = &*uid;
    let mut id: AudioObjectID = 0;
    let system = kAudioObjectSystemObject as AudioObjectID;
    let found = property(system, kAudioHardwarePropertyTranslateUIDToDevice, Some(&uid), &mut id);
    (found && id != 0).then_some(id)
}

fn playback_device() -> Option<AudioObjectID> {
    device_with_uid(PLAYBACK_UID)
}

struct State {
    render: Render,
    health: Health,
}

struct Playback {
    device: AudioObjectID,
    proc_id: AudioDeviceIOProcID,
    state: *mut State,
}

impl Drop for Playback {
    fn drop(&mut self) {
        unsafe {
            AudioDeviceStop(self.device, self.proc_id);
            AudioDeviceDestroyIOProcID(self.device, self.proc_id);
            drop(Box::from_raw(self.state));
        }
    }
}

unsafe extern "C-unwind" fn io_proc(
    _: AudioObjectID,
    _: NonNull<AudioTimeStamp>,
    _: NonNull<AudioBufferList>,
    _: NonNull<AudioTimeStamp>,
    output: NonNull<AudioBufferList>,
    _: NonNull<AudioTimeStamp>,
    state: *mut c_void,
) -> i32 {
    let (state, list) = unsafe { (&mut *state.cast::<State>(), output.as_ref()) };
    state.health.beat();
    let buffer = list.mBuffers[0];
    let channels = buffer.mNumberChannels as usize;
    if list.mNumberBuffers == 0 || channels == 0 || buffer.mData.is_null() {
        return 0;
    }
    let samples = buffer.mDataByteSize as usize / size_of::<f32>();
    let data = unsafe { std::slice::from_raw_parts_mut(buffer.mData.cast::<f32>(), samples) };
    (state.render)(samples / channels, &mut |i, frame| {
        write_frame(&mut data[i * channels..][..channels], frame)
    });
    0
}

pub fn open_mic(_: &cpal::Host, make_render: impl FnOnce(u32) -> Render) -> Result<OpenStream> {
    let device = playback_device().context("the Not a Mic microphone is not installed")?;
    let mut rate = 0f64;
    let known = property::<_, ()>(device, kAudioDevicePropertyNominalSampleRate, None, &mut rate);
    ensure!(known && rate > 0.0, "cannot read the microphone's sample rate");
    let rate = rate as u32;

    let health = Health::default();
    let state =
        Box::into_raw(Box::new(State { render: make_render(rate), health: health.clone() }));
    let mut proc_id: AudioDeviceIOProcID = None;
    let status = unsafe {
        AudioDeviceCreateIOProcID(device, Some(io_proc), state.cast(), NonNull::from(&mut proc_id))
    };
    if status != 0 {
        drop(unsafe { Box::from_raw(state) });
        bail!("cannot open the Not a Mic microphone (error {status})");
    }
    let playback = Playback { device, proc_id, state };
    let status = unsafe { AudioDeviceStart(device, proc_id) };
    ensure!(status == 0, "cannot start the Not a Mic microphone (error {status})");
    Ok(OpenStream::new(playback, rate, health))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_driver_has_a_valid_signature() {
        let dir = std::env::temp_dir().join(format!("not-a-mic-sign-test-{}", std::process::id()));
        write_driver(&dir).unwrap();
        let status = Command::new("codesign")
            .args(["--verify", "--strict"])
            .arg(dir.join("NotAMic.driver"))
            .status()
            .unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(status.success());
    }
}
