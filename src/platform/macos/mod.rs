#![allow(unsafe_code)]

mod apps;
mod device;
mod icon;

use super::{Platform, Setup};
use crate::audio::{AppInfo, DeviceInfo, Health, Icon, OpenStream, Render, write_frame};
use crate::dsp::Frame;
use anyhow::{Context, Result, bail, ensure};
use device::{DeviceIo, device_rate, device_with_uid};
use objc2_core_audio::AudioObjectID;
use rtrb::Consumer;
use std::path::Path;
use std::process::Command;

const APP_DEVICE_PREFIX: &str = "Not a Mic: ";
const SYSTEM_AUDIO_DEVICE_PREFIX: &str = "Cpal loopback aggregate";
const PLAYBACK_UID: &str = "NotAMic_2_UID";
const INSTALLED_DRIVER: &str = "/Library/Audio/Plug-Ins/HAL/NotAMic.driver";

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

pub struct System;

impl Platform for System {
    const MIC_NAME: &'static str = "Not a Mic";
    const SETUP: Setup = Setup {
        text: "Add the Not a Mic microphone to your Mac. You only do this once. macOS will ask for \
           your password, and all sound will stop for a moment.",
        button: Some("Add microphone"),
        link: None,
    };

    fn is_own_device(name: &str) -> bool {
        name == Self::MIC_NAME
            || name.starts_with(APP_DEVICE_PREFIX)
            || name.starts_with(SYSTEM_AUDIO_DEVICE_PREFIX)
    }

    fn mic_present(_: &[DeviceInfo]) -> bool {
        playback_device().is_some()
    }

    fn install_mic() -> Result<()> {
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

    fn uninstall_mic() -> Result<()> {
        ensure!(Path::new(INSTALLED_DRIVER).exists(), "the Not a Mic microphone is not installed");
        run_as_admin(
            &format!("rm -rf {INSTALLED_DRIVER} && killall coreaudiod"),
            "Not a Mic wants to remove its microphone.",
        )
    }

    fn open_mic(_: &cpal::Host, make_render: impl FnOnce(u32) -> Render) -> Result<OpenStream> {
        let device = playback_device().context("the Not a Mic microphone is not installed")?;
        let rate = device_rate(device)?;
        let mut render = make_render(rate);
        let health = Health::default();
        let io = DeviceIo::start(device, health.clone(), move |_, output| {
            let channels = output.channels;
            render(output.samples.len() / channels, &mut |i, frame| {
                write_frame(&mut output.samples[i * channels..][..channels], frame)
            });
        })?;
        Ok(OpenStream::new(io, rate, health))
    }

    fn list_apps() -> Vec<AppInfo> {
        apps::list()
    }

    fn app_icon(bundle: &Path, size: usize) -> Option<Icon> {
        icon::draw(bundle, size)
    }

    fn record_app(
        app: &AppInfo,
        on_peak: impl Fn(f32) + Send + 'static,
    ) -> Result<(OpenStream, Consumer<Frame>)> {
        apps::record(app, on_peak)
    }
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

fn playback_device() -> Option<AudioObjectID> {
    device_with_uid(PLAYBACK_UID)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn own_devices_are_hidden() {
        assert!(System::is_own_device("Not a Mic"));
        assert!(System::is_own_device("Not a Mic: Spotify"));
        assert!(System::is_own_device("Cpal loopback aggregate 12.0"));
        assert!(!System::is_own_device("MacBook Pro Microphone"));
    }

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
