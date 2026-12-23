use std::sync::Arc;

#[cfg(target_os = "macos")]
use crate::audio::macos as platform;
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
use crate::audio::unsupported as platform;
#[cfg(target_os = "windows")]
use crate::audio::windows as platform;
use crate::audio::CaptureError;

pub(crate) type Sink = Arc<dyn Fn(&[i16]) + Send + Sync + 'static>;
pub(crate) type FailureSink = Arc<dyn Fn(CaptureError) + Send + Sync + 'static>;

pub struct Capture {
    inner: Option<platform::Running>,
}

impl Capture {
    pub fn stop(self) {}
}

impl Drop for Capture {
    fn drop(&mut self) {
        if let Some(inner) = self.inner.take() {
            inner.stop();
        }
    }
}

/// Records the microphone as 16 kHz mono.
pub fn start(
    on_samples: impl Fn(&[i16]) + Send + Sync + 'static,
    on_failure: impl Fn(CaptureError) + Send + Sync + 'static,
) -> Result<Capture, CaptureError> {
    let running = platform::start(Arc::new(on_samples), Arc::new(on_failure))?;
    Ok(Capture {
        inner: Some(running),
    })
}

/// Records what the computer plays, without Misty's own sound, as 48 kHz stereo.
pub fn start_share(
    on_samples: impl Fn(&[i16]) + Send + Sync + 'static,
    on_failure: impl Fn(CaptureError) + Send + Sync + 'static,
) -> Result<Capture, CaptureError> {
    #[cfg(target_os = "macos")]
    {
        let running = platform::start_share(Arc::new(on_samples), Arc::new(on_failure))?;
        Ok(Capture {
            inner: Some(running),
        })
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (on_samples, on_failure);
        Err(CaptureError::Unsupported("Sharing a screen's sound"))
    }
}
