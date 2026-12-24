#[cfg(target_os = "linux")]
#[path = "linux.rs"]
mod system;
#[cfg(target_os = "macos")]
#[path = "macos/mod.rs"]
mod system;
#[cfg(target_os = "windows")]
#[path = "windows.rs"]
mod system;

#[cfg(not(target_os = "macos"))]
mod no_apps;

pub use system::{
    MIC_NAME, SETUP, app_icon, install_mic, is_own_device, list_apps, mic_present, open_mic,
    prepare_mic, record_app, uninstall_mic,
};

pub struct Setup {
    pub text: &'static str,
    pub button: Option<&'static str>,
    pub link: Option<&'static str>,
}
