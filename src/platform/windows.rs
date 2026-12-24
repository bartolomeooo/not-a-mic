use super::Setup;
pub use super::no_apps::{app_icon, list_apps, record_app};
use crate::audio::{self, DeviceInfo, OpenStream, Render};
use anyhow::{Result, bail};

pub const MIC_NAME: &str = "CABLE Output";
const PLAYBACK_NAME: &str = "CABLE Input";

pub const SETUP: Setup = Setup {
    text: "Windows only accepts audio drivers signed by Microsoft, and Not a Mic does not have one \
           yet. Install the free VB-CABLE and restart your computer. Not a Mic will find it.",
    button: None,
    link: Some("https://vb-audio.com/Cable/"),
};

pub fn is_own_device(name: &str) -> bool {
    name.starts_with(MIC_NAME) || name.starts_with(PLAYBACK_NAME)
}

pub fn prepare_mic() -> Result<()> {
    Ok(())
}

pub fn mic_present(devices: &[DeviceInfo]) -> bool {
    playback_device(devices).is_some()
}

pub fn install_mic() -> Result<()> {
    bail!("{} {}", SETUP.text, SETUP.link.unwrap_or_default())
}

pub fn uninstall_mic() -> Result<()> {
    bail!("remove VB-CABLE in the Windows settings")
}

pub fn open_mic(host: &cpal::Host, make_render: impl FnOnce(u32) -> Render) -> Result<OpenStream> {
    let devices = audio::list_devices(host)?;
    let Some(cable) = playback_device(&devices) else {
        bail!("VB-CABLE is not installed");
    };
    let device = audio::find(host, &cable.device)?;
    let rate = audio::output_rate(&device)?;
    audio::play(&device, make_render(rate))
}

fn playback_device(devices: &[DeviceInfo]) -> Option<&DeviceInfo> {
    devices.iter().find(|d| d.output && d.device.name.starts_with(PLAYBACK_NAME))
}
