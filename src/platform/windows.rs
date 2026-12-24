use super::{Platform, Setup};
use crate::audio::{self, DeviceInfo, OpenStream, Render};
use anyhow::{Result, bail};

const PLAYBACK_NAME: &str = "CABLE Input";

pub struct System;

impl Platform for System {
    const MIC_NAME: &str = "CABLE Output";
    const SETUP: Setup = Setup {
        text: "Windows only accepts audio drivers signed by Microsoft, and Not a Mic does not have one \
           yet. Install the free VB-CABLE and restart your computer. Not a Mic will find it.",
        button: None,
        link: Some("https://vb-audio.com/Cable/"),
    };

    fn is_own_device(name: &str) -> bool {
        name.starts_with(Self::MIC_NAME) || name.starts_with(PLAYBACK_NAME)
    }

    fn mic_present(devices: &[DeviceInfo]) -> bool {
        playback_device(devices).is_some()
    }

    fn install_mic() -> Result<()> {
        bail!("{} {}", Self::SETUP.text, Self::SETUP.link.unwrap_or_default())
    }

    fn uninstall_mic() -> Result<()> {
        bail!("remove VB-CABLE in the Windows settings")
    }

    fn open_mic(host: &cpal::Host, make_render: impl FnOnce(u32) -> Render) -> Result<OpenStream> {
        let devices = audio::list_devices(host)?;
        let Some(cable) = playback_device(&devices) else {
            bail!("VB-CABLE is not installed");
        };
        let device = audio::find(host, &cable.device)?;
        let rate = audio::output_rate(&device)?;
        audio::play(&device, make_render(rate))
    }
}

fn playback_device(devices: &[DeviceInfo]) -> Option<&DeviceInfo> {
    devices.iter().find(|d| d.output && d.device.name.starts_with(PLAYBACK_NAME))
}
