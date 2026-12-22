mod capture;
#[cfg(any(target_os = "windows", test))]
mod resample;
mod types;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
mod unsupported;
#[cfg(target_os = "windows")]
mod windows;

pub use capture::{start, start_share, Capture};

#[cfg(target_os = "windows")]
pub use resample::Resampler;

pub use types::{
    AudioSource, CaptureError, Channel, Format,
    PcmChunk, SAMPLE_RATE,
};
