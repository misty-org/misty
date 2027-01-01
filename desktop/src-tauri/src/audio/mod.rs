mod capture;
#[cfg(any(target_os = "windows", test))]
mod resample;
mod types;

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "windows")]
mod windows;

pub use capture::{start, start_share, Capture};

#[cfg(target_os = "windows")]
pub use resample::Resampler;

pub use types::{CaptureError, SAMPLE_RATE};

pub(crate) mod voice;
