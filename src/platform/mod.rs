#[cfg(target_os = "linux")]
#[path = "linux.rs"]
mod system;
#[cfg(target_os = "macos")]
#[path = "macos.rs"]
mod system;
#[cfg(target_os = "windows")]
#[path = "windows.rs"]
mod system;

pub use system::{
    MIC_NAME, SETUP, install_mic, is_own_device, mic_present, open_mic, prepare_mic, uninstall_mic,
};

pub struct Setup {
    pub text: &'static str,
    pub button: Option<&'static str>,
    pub link: Option<&'static str>,
}
