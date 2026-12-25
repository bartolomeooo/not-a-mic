mod mixer;
#[cfg(test)]
mod no_alloc;
mod params;
mod reader;
#[cfg(test)]
mod tests;

pub use mixer::{Channel, ChannelId, Command, Input, Mixer, Trash};
pub use params::{ChannelParams, MasterParams, Waveform};
pub use reader::Reader;

pub type Frame = [f32; 2];

pub const MAX_CHANNELS: usize = 32;
pub const WAVEFORM_PEAKS_PER_SECOND: u32 = 100;
const WAVEFORM_PEAKS: usize = 4096;
const LIMITER_CEILING: f32 = 0.97;
const AUDIBLE: f32 = 0.001;
