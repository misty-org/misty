use crate::audio::capture::{FailureSink, Sink};
use crate::audio::CaptureError;

pub(crate) struct Running;

impl Running {
    pub fn stop(self) {}
}

pub(crate) fn start(_: Sink, _: FailureSink) -> Result<Running, CaptureError> {
    Err(CaptureError::Unsupported("Audio capture"))
}
