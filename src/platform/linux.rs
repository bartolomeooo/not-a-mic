use super::{Platform, Setup};
use crate::audio::{self, DeviceInfo, OpenStream, Render};
use anyhow::{Context, Result, bail, ensure};
use std::process::Command;

const SINK: &str = "not_a_mic_sink";
const SOURCE: &str = "not_a_mic";

pub struct System;

impl Platform for System {
    const MIC_NAME: &str = "Not a Mic";
    const SETUP: Setup = Setup {
        text: "Not a Mic could not create its microphone. It needs the pactl tool (package \
           pulseaudio-utils) and a running PipeWire with pipewire-pulse, or PulseAudio.",
        button: None,
        link: None,
    };

    fn is_own_device(name: &str) -> bool {
        name.to_lowercase().contains("not a mic")
    }

    fn prepare_mic() -> Result<()> {
        if !exists("sinks", SINK)? {
            pactl(&[
                "load-module",
                "module-null-sink",
                &format!("sink_name={SINK}"),
                "rate=48000",
                "sink_properties=\"device.description='Not a Mic Playback'\"",
            ])?;
        }
        if !exists("sources", SOURCE)? {
            pactl(&[
                "load-module",
                "module-remap-source",
                &format!("source_name={SOURCE}"),
                &format!("master={SINK}.monitor"),
                &format!("source_properties=\"device.description='{}'\"", Self::MIC_NAME),
            ])?;
        }
        Ok(())
    }

    fn mic_present(devices: &[DeviceInfo]) -> bool {
        playback_device(devices).is_some()
            && devices.iter().any(|d| d.device.name == Self::MIC_NAME)
    }

    fn install_mic() -> Result<()> {
        Self::prepare_mic()
    }

    fn uninstall_mic() -> Result<()> {
        for line in pactl(&["list", "short", "modules"])?.lines() {
            if line.contains(&format!("source_name={SOURCE}"))
                || line.contains(&format!("sink_name={SINK}"))
            {
                let id = line.split('\t').next().context("unexpected pactl output")?;
                pactl(&["unload-module", id])?;
            }
        }
        Ok(())
    }

    fn open_mic(host: &cpal::Host, make_render: impl FnOnce(u32) -> Render) -> Result<OpenStream> {
        let devices = audio::list_devices(host)?;
        let Some(sink) = playback_device(&devices) else {
            bail!("the Not a Mic microphone is missing");
        };
        let device = audio::find(host, &sink.device)?;
        let rate = audio::output_rate(&device)?;
        audio::play(&device, make_render(rate))
    }
}

fn playback_device(devices: &[DeviceInfo]) -> Option<&DeviceInfo> {
    devices.iter().find(|d| d.output && d.device.id.ends_with(SINK))
}

fn exists(kind: &str, name: &str) -> Result<bool> {
    Ok(pactl(&["list", "short", kind])?.lines().any(|l| l.split('\t').nth(1) == Some(name)))
}

fn pactl(args: &[&str]) -> Result<String> {
    let out = Command::new("pactl").args(args).output().context("cannot run pactl")?;
    ensure!(out.status.success(), "pactl: {}", String::from_utf8_lossy(&out.stderr).trim());
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}
