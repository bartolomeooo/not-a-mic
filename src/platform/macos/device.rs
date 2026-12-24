use crate::audio::Health;
use anyhow::{Result, bail, ensure};
use objc2_core_audio::{
    AudioDeviceCreateIOProcID, AudioDeviceDestroyIOProcID, AudioDeviceIOProcID, AudioDeviceStart,
    AudioDeviceStop, AudioObjectGetPropertyData, AudioObjectGetPropertyDataSize, AudioObjectID,
    AudioObjectPropertyAddress, kAudioDevicePropertyNominalSampleRate,
    kAudioHardwarePropertyTranslateUIDToDevice, kAudioObjectPropertyElementMain,
    kAudioObjectPropertyScopeGlobal, kAudioObjectSystemObject,
};
use objc2_core_audio_types::{AudioBufferList, AudioTimeStamp};
use objc2_core_foundation::CFString;
use std::ffi::c_void;
use std::ptr::{NonNull, null};

pub const SYSTEM: AudioObjectID = kAudioObjectSystemObject as AudioObjectID;

fn global(selector: u32) -> AudioObjectPropertyAddress {
    AudioObjectPropertyAddress {
        mSelector: selector,
        mScope: kAudioObjectPropertyScopeGlobal,
        mElement: kAudioObjectPropertyElementMain,
    }
}

pub fn number<T: Default + Copy>(object: AudioObjectID, selector: u32) -> Option<T> {
    query::<T, ()>(object, selector, None)
}

fn query<T: Default + Copy, Q>(
    object: AudioObjectID,
    selector: u32,
    qualifier: Option<&Q>,
) -> Option<T> {
    let mut value = T::default();
    let mut size = size_of::<T>() as u32;
    let status = unsafe {
        AudioObjectGetPropertyData(
            object,
            NonNull::from(&mut global(selector)),
            qualifier.map_or(0, |_| size_of::<Q>() as u32),
            qualifier.map_or(null(), |q| (q as *const Q).cast()),
            NonNull::from(&mut size),
            NonNull::from(&mut value).cast(),
        )
    };
    (status == 0).then_some(value)
}

pub fn objects(object: AudioObjectID, selector: u32) -> Vec<AudioObjectID> {
    let mut address = global(selector);
    let mut size = 0u32;
    let status = unsafe {
        AudioObjectGetPropertyDataSize(
            object,
            NonNull::from(&mut address),
            0,
            null(),
            NonNull::from(&mut size),
        )
    };
    if status != 0 || size == 0 {
        return Vec::new();
    }
    let mut ids = vec![0 as AudioObjectID; size as usize / size_of::<AudioObjectID>()];
    let status = unsafe {
        AudioObjectGetPropertyData(
            object,
            NonNull::from(&mut address),
            0,
            null(),
            NonNull::from(&mut size),
            NonNull::from(ids.as_mut_slice()).cast(),
        )
    };
    ids.truncate(if status == 0 { size as usize / size_of::<AudioObjectID>() } else { 0 });
    ids
}

pub fn device_with_uid(uid: &str) -> Option<AudioObjectID> {
    let uid = CFString::from_str(uid);
    let uid: *const CFString = &*uid;
    query(SYSTEM, kAudioHardwarePropertyTranslateUIDToDevice, Some(&uid)).filter(|id| *id != 0)
}

pub fn device_rate(device: AudioObjectID) -> Result<u32> {
    let rate = number::<f64>(device, kAudioDevicePropertyNominalSampleRate).unwrap_or_default();
    ensure!(rate > 0.0, "cannot read the sample rate");
    Ok(rate as u32)
}

pub struct Samples<'a> {
    pub samples: &'a mut [f32],
    pub channels: usize,
}

type Callback = Box<dyn FnMut(Samples, Samples) + Send>;

struct State {
    callback: Callback,
    health: Health,
}

pub struct DeviceIo {
    device: AudioObjectID,
    proc_id: AudioDeviceIOProcID,
    state: *mut State,
}

impl DeviceIo {
    pub fn start(
        device: AudioObjectID,
        health: Health,
        callback: impl FnMut(Samples, Samples) + Send + 'static,
    ) -> Result<Self> {
        let state = Box::into_raw(Box::new(State { callback: Box::new(callback), health }));
        let mut proc_id: AudioDeviceIOProcID = None;
        let status = unsafe {
            AudioDeviceCreateIOProcID(
                device,
                Some(io_proc),
                state.cast(),
                NonNull::from(&mut proc_id),
            )
        };
        if status != 0 {
            drop(unsafe { Box::from_raw(state) });
            bail!("cannot open the audio device (error {status})");
        }
        let io = Self { device, proc_id, state };
        let status = unsafe { AudioDeviceStart(device, proc_id) };
        ensure!(status == 0, "cannot start the audio device (error {status})");
        Ok(io)
    }
}

impl Drop for DeviceIo {
    fn drop(&mut self) {
        unsafe {
            AudioDeviceStop(self.device, self.proc_id);
            AudioDeviceDestroyIOProcID(self.device, self.proc_id);
            drop(Box::from_raw(self.state));
        }
    }
}

unsafe fn first_buffer<'a>(list: NonNull<AudioBufferList>) -> Samples<'a> {
    let list = unsafe { list.as_ref() };
    let buffer = list.mBuffers[0];
    if list.mNumberBuffers == 0 || buffer.mNumberChannels == 0 || buffer.mData.is_null() {
        return Samples { samples: &mut [], channels: 1 };
    }
    let count = buffer.mDataByteSize as usize / size_of::<f32>();
    let samples = unsafe { std::slice::from_raw_parts_mut(buffer.mData.cast::<f32>(), count) };
    Samples { samples, channels: buffer.mNumberChannels as usize }
}

unsafe extern "C-unwind" fn io_proc(
    _: AudioObjectID,
    _: NonNull<AudioTimeStamp>,
    input: NonNull<AudioBufferList>,
    _: NonNull<AudioTimeStamp>,
    output: NonNull<AudioBufferList>,
    _: NonNull<AudioTimeStamp>,
    state: *mut c_void,
) -> i32 {
    let state = unsafe { &mut *state.cast::<State>() };
    state.health.beat();
    unsafe { (state.callback)(first_buffer(input), first_buffer(output)) };
    0
}
