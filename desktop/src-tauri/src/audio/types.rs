use std::fmt;

pub const SAMPLE_RATE: u32 = 16_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CaptureError {
    #[cfg(target_os = "macos")]
    PermissionDenied,
    Unsupported(&'static str),
    Device(String),
}

impl fmt::Display for CaptureError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            #[cfg(target_os = "macos")]
            CaptureError::PermissionDenied => f.write_str("Audio access was not allowed."),
            CaptureError::Unsupported(what) => {
                write!(f, "{what} isn't available on this device.")
            }
            CaptureError::Device(message) => write!(f, "The audio device stopped: {message}"),
        }
    }
}

impl std::error::Error for CaptureError {}
