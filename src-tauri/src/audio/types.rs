use serde::Serialize;
use std::fmt;

pub const SAMPLE_RATE: u32 = 16_000;

pub const SHARE_SAMPLE_RATE: u32 = 48_000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Format {
    #[default]
    Speech,
    Share,
}

impl Format {
    pub fn sample_rate(self) -> u32 {
        match self {
            Format::Speech => SAMPLE_RATE,
            Format::Share => SHARE_SAMPLE_RATE,
        }
    }

    pub fn channels(self) -> u32 {
        match self {
            Format::Speech => 1,
            Format::Share => 2,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AudioSource {
    Mic,
    System { exclude_self: bool },
    Processes(Vec<u32>),
}

impl AudioSource {
    pub fn channel(&self) -> Channel {
        match self {
            AudioSource::Mic => Channel::Mic,
            _ => Channel::System,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Channel {
    Mic,
    System,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PcmChunk {
    pub channel: Channel,
    pub start_frame: u64,
    pub samples: Vec<i16>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CaptureError {
    PermissionDenied,
    Unsupported(&'static str),
    NoSuchProcess,
    Device(String),
}

impl fmt::Display for CaptureError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CaptureError::PermissionDenied => f.write_str("Audio access was not allowed."),
            CaptureError::Unsupported(what) => {
                write!(f, "{what} isn't available on this device.")
            }
            CaptureError::NoSuchProcess => f.write_str("That app isn't playing audio right now."),
            CaptureError::Device(message) => write!(f, "The audio device stopped: {message}"),
        }
    }
}

impl std::error::Error for CaptureError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mic_is_its_own_channel() {
        assert_eq!(AudioSource::Mic.channel(), Channel::Mic);
        assert_eq!(
            AudioSource::System { exclude_self: true }.channel(),
            Channel::System
        );
        assert_eq!(AudioSource::Processes(vec![7]).channel(), Channel::System);
    }
}
