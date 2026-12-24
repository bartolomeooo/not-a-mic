use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceKind {
    Input,
    SystemAudio,
    App,
    TestTone,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DeviceRef {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(from = "f32", into = "f32")]
pub struct Volume(f32);

impl Volume {
    pub const MAX: f32 = 2.0;

    pub fn new(value: f32) -> Self {
        if value.is_finite() { Self(value.clamp(0.0, Self::MAX)) } else { Self::default() }
    }

    pub fn get(self) -> f32 {
        self.0
    }

    pub fn gain(self) -> f32 {
        self.0 * self.0
    }
}

impl Default for Volume {
    fn default() -> Self {
        Self(1.0)
    }
}

impl From<f32> for Volume {
    fn from(value: f32) -> Self {
        Self::new(value)
    }
}

impl From<Volume> for f32 {
    fn from(volume: Volume) -> Self {
        volume.get()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SourceConfig {
    pub kind: SourceKind,
    pub device: DeviceRef,
    #[serde(default)]
    pub volume: Volume,
    #[serde(default)]
    pub mute: bool,
    #[serde(default)]
    pub solo: bool,
    #[serde(default)]
    pub mono: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub muted: bool,
    pub monitor: Option<DeviceRef>,
    pub monitor_volume: Volume,
    pub sources: Vec<SourceConfig>,
}

impl SourceConfig {
    pub fn new(kind: SourceKind, device: DeviceRef) -> Self {
        Self { kind, device, volume: Volume::default(), mute: false, solo: false, mono: false }
    }
}

impl Config {
    pub fn default_path() -> Result<PathBuf> {
        Ok(dirs::config_dir().context("no config directory")?.join("not-a-mic/config.json"))
    }

    pub fn load(path: &Path) -> Result<Self> {
        match std::fs::read_to_string(path) {
            Ok(text) => serde_json::from_str(&text)
                .with_context(|| format!("cannot parse {}", path.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e).with_context(|| format!("cannot read {}", path.display())),
        }
    }

    pub fn load_or_reset(path: &Path) -> (Self, Option<String>) {
        let error = match Self::load(path) {
            Ok(config) => return (config, None),
            Err(e) => e,
        };
        let backup = path.with_extension("json.broken");
        let kept = match std::fs::rename(path, &backup) {
            Ok(()) => format!("The old file is now {}.", backup.display()),
            Err(e) => format!("The old file could not be kept: {e}."),
        };
        (Self::default(), Some(format!("Settings were reset: {error:#}. {kept}")))
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_string_pretty(self)?)?;
        std::fs::rename(&tmp, path)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn volume_stays_in_range() {
        let read = |text: &str| serde_json::from_str::<Volume>(text).unwrap().get();
        assert_eq!(read("1.5"), 1.5);
        assert_eq!(read("-3"), 0.0);
        assert_eq!(read("900"), Volume::MAX);
        assert_eq!(Volume::new(f32::NAN), Volume::default());
        assert_eq!(Volume::new(0.5).gain(), 0.25);
    }

    #[test]
    fn round_trip_and_errors() {
        let dir = std::env::temp_dir().join(format!("not-a-mic-test-{}", std::process::id()));
        let path = dir.join("config.json");
        assert_eq!(Config::load(&path).unwrap(), Config::default());

        let config = Config {
            muted: true,
            sources: vec![SourceConfig {
                kind: SourceKind::Input,
                device: DeviceRef { id: "coreaudio:x".into(), name: "Mic".into() },
                volume: Volume::new(1.5),
                mute: true,
                solo: false,
                mono: true,
            }],
            ..Default::default()
        };
        config.save(&path).unwrap();
        assert_eq!(Config::load(&path).unwrap(), config);

        std::fs::write(&path, "{broken").unwrap();
        assert!(Config::load(&path).is_err());
        let (config, warning) = Config::load_or_reset(&path);
        assert_eq!(config, Config::default());
        assert!(warning.is_some());
        assert_eq!(std::fs::read_to_string(dir.join("config.json.broken")).unwrap(), "{broken");
        assert_eq!(Config::load_or_reset(&path), (Config::default(), None));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
