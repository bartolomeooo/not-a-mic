use crate::audio::{AppInfo, Icon, OpenStream};
use crate::dsp::Frame;
use anyhow::{Result, bail};
use rtrb::Consumer;
use std::path::Path;

pub fn list_apps() -> Vec<AppInfo> {
    Vec::new()
}

pub fn app_icon(_: &Path, _: usize) -> Option<Icon> {
    None
}

pub fn record_app(
    app: &AppInfo,
    _: impl Fn(f32) + Send + 'static,
) -> Result<(OpenStream, Consumer<Frame>)> {
    bail!("recording {} is not supported on this system yet", app.device.name)
}
