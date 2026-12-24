use crate::audio::{AppInfo, OpenStream};
use crate::dsp::Frame;
use anyhow::{Result, bail};
use rtrb::Consumer;

pub fn list_apps() -> Vec<AppInfo> {
    Vec::new()
}

pub fn record_app(
    app: &AppInfo,
    _: impl Fn(f32) + Send + 'static,
) -> Result<(OpenStream, Consumer<Frame>)> {
    bail!("recording {} is not supported on this system yet", app.device.name)
}
