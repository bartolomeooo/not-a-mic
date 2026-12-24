//! What differs between systems: where the virtual microphone comes from.

/// Playback side of known virtual cables. Audio played there comes out of a
/// matching microphone.
const VIRTUAL_OUTPUTS: &[&str] = &[
    "patchmic",
    "blackhole",
    "cable input",
    "cable-a input",
    "cable-b input",
    "voicemeeter input",
    "vb-cable",
    "soundflower",
];

pub fn is_virtual_output(name: &str) -> bool {
    let name = name.to_lowercase();
    VIRTUAL_OUTPUTS.iter().any(|v| name.contains(v))
}

/// Name of the microphone other apps should pick when we play to `output`.
pub fn mic_name_for(output: &str) -> String {
    if output.to_lowercase().contains("patchmic") {
        return "PatchMic".into();
    }
    // VB-Cable names its two ends from the cable's point of view.
    output.replace("CABLE Input", "CABLE Output").replace("CABLE In ", "CABLE Out ")
}

/// Whether `input` carries what we play to `output`, which would feed back.
pub fn is_same_cable(output: &str, input: &str) -> bool {
    if output == input {
        return true;
    }
    let (o, i) = (output.to_lowercase(), input.to_lowercase());
    (o.contains("patchmic") && i.contains("patchmic")) || i == mic_name_for(output).to_lowercase()
}

pub struct SetupHelp {
    pub text: &'static str,
    pub command: Option<&'static str>,
    pub link: Option<&'static str>,
}

#[cfg(target_os = "macos")]
pub fn setup_help() -> SetupHelp {
    let installed = std::fs::read_dir("/Library/Audio/Plug-Ins/HAL").is_ok_and(|dir| {
        dir.flatten().any(|e| e.file_name().to_string_lossy().starts_with("BlackHole"))
    });
    if installed {
        SetupHelp {
            text: "BlackHole is installed, but macOS has not loaded it yet. Restart your \
                   Mac, or run this command (it interrupts all sound for a moment):",
            command: Some("sudo killall coreaudiod"),
            link: None,
        }
    } else {
        SetupHelp {
            text: "macOS needs a driver to show a virtual microphone. Install the free, \
                   open source BlackHole:",
            command: Some("brew install blackhole-2ch"),
            link: Some("https://github.com/ExistentialAudio/BlackHole"),
        }
    }
}

#[cfg(target_os = "windows")]
pub fn setup_help() -> SetupHelp {
    SetupHelp {
        text: "Windows needs a driver to show a virtual microphone. Install VB-CABLE \
               (free, not open source) and restart your computer:",
        command: None,
        link: Some("https://vb-audio.com/Cable/"),
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub fn setup_help() -> SetupHelp {
    SetupHelp {
        text: "The virtual microphone could not be created. PatchMic needs PipeWire (with \
               pipewire-pulse) or PulseAudio, and the pactl tool. On Debian and Ubuntu:",
        command: Some("sudo apt install pulseaudio-utils"),
        link: None,
    }
}

/// Creates the virtual microphone where the system can do that without a driver.
/// It stays until the sound server restarts, so apps using it keep working when
/// PatchMic is closed.
#[cfg(target_os = "linux")]
pub fn ensure_virtual_mic() -> anyhow::Result<()> {
    use anyhow::{Context, ensure};
    let pactl = |args: &[&str]| -> anyhow::Result<String> {
        let out =
            std::process::Command::new("pactl").args(args).output().context("cannot run pactl")?;
        ensure!(out.status.success(), "pactl: {}", String::from_utf8_lossy(&out.stderr).trim());
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    };
    let exists = |kind: &str, name: &str| -> anyhow::Result<bool> {
        Ok(pactl(&["list", "short", kind])?.lines().any(|l| l.split('\t').nth(1) == Some(name)))
    };
    if !exists("sinks", "patchmic_sink")? {
        pactl(&[
            "load-module",
            "module-null-sink",
            "sink_name=patchmic_sink",
            "rate=48000",
            "sink_properties=device.description=PatchMic-Bus",
        ])?;
    }
    if !exists("sources", "patchmic")? {
        pactl(&[
            "load-module",
            "module-remap-source",
            "source_name=patchmic",
            "master=patchmic_sink.monitor",
            "source_properties=device.description=PatchMic",
        ])?;
    }
    Ok(())
}

#[cfg(not(target_os = "linux"))]
pub fn ensure_virtual_mic() -> anyhow::Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_cables() {
        assert!(is_virtual_output("BlackHole 2ch"));
        assert!(is_virtual_output("CABLE Input (VB-Audio Virtual Cable)"));
        assert!(!is_virtual_output("MacBook Pro Speakers"));
    }

    #[test]
    fn finds_the_other_end() {
        let input = "CABLE Input (VB-Audio Virtual Cable)";
        assert_eq!(mic_name_for(input), "CABLE Output (VB-Audio Virtual Cable)");
        assert!(is_same_cable(input, "CABLE Output (VB-Audio Virtual Cable)"));
        assert!(is_same_cable("BlackHole 2ch", "BlackHole 2ch"));
        assert!(is_same_cable("PatchMic-Bus", "Monitor of PatchMic-Bus"));
        assert!(!is_same_cable("BlackHole 2ch", "BlackHole 16ch"));
    }
}
