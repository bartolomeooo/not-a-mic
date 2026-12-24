#[cfg(target_os = "linux")]
#[path = "linux.rs"]
mod system;
#[cfg(target_os = "macos")]
#[path = "macos/mod.rs"]
mod system;
#[cfg(target_os = "windows")]
#[path = "windows.rs"]
mod system;

pub use system::System;

use crate::audio::{AppInfo, DeviceInfo, Icon, OpenStream, Render};
use crate::dsp::Frame;
use anyhow::{Result, bail};
use rtrb::Consumer;
use std::path::Path;

pub struct Setup {
    pub text: &'static str,
    pub button: Option<&'static str>,
    pub link: Option<&'static str>,
}

pub trait Platform {
    const MIC_NAME: &'static str;
    const SETUP: Setup;

    fn is_own_device(name: &str) -> bool;
    fn mic_present(devices: &[DeviceInfo]) -> bool;
    fn install_mic() -> Result<()>;
    fn uninstall_mic() -> Result<()>;
    fn open_mic(host: &cpal::Host, make_render: impl FnOnce(u32) -> Render) -> Result<OpenStream>;

    fn prepare_mic() -> Result<()> {
        Ok(())
    }

    fn list_apps() -> Vec<AppInfo> {
        Vec::new()
    }

    fn app_icon(_bundle: &Path, _size: usize) -> Option<Icon> {
        None
    }

    fn record_app(
        app: &AppInfo,
        _on_peak: impl Fn(f32) + Send + 'static,
    ) -> Result<(OpenStream, Consumer<Frame>)> {
        bail!("recording {} is not supported on this system yet", app.device.name)
    }
}
