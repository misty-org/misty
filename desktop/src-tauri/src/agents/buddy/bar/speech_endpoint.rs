//! Hears where a spoken request ends.

use super::*;

pub(crate) const VAD_RMS_THRESHOLD: f64 = 380.0;
pub(crate) const VAD_MIN_SPEECH_MS: u64 = 80;
pub(crate) const VAD_EARLY_TRANSCRIBE_MS: u64 = 120;
pub(crate) const VAD_SILENCE_STOP_MS: u64 = 260;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum VadDecision {
    Idle,
    Speaking,
    EarlyTranscribe,
    EndOfSpeech,
}

pub(crate) struct SpeechEndpointDetector {
    pub(super) speech_ms: u64,
    pub(super) silence_ms: u64,
    pub(super) spoke: bool,
    pub(super) early_fired: bool,
    pub(super) last_voiced_at: Option<Instant>,
}

impl SpeechEndpointDetector {
    pub(crate) fn new() -> Self {
        Self {
            speech_ms: 0,
            silence_ms: 0,
            spoke: false,
            early_fired: false,
            last_voiced_at: None,
        }
    }

    pub(crate) fn push_chunk(&mut self, samples: &[i16], now: Instant) -> VadDecision {
        let chunk_ms = (samples.len() as u64 * 1000) / u64::from(SAMPLE_RATE).max(1);
        if chunk_rms(samples) >= VAD_RMS_THRESHOLD {
            self.speech_ms = self.speech_ms.saturating_add(chunk_ms);
            self.silence_ms = 0;
            self.early_fired = false;
            self.last_voiced_at = Some(now);
            if self.speech_ms >= VAD_MIN_SPEECH_MS {
                self.spoke = true;
            }
            return VadDecision::Speaking;
        }
        if !self.spoke {
            return VadDecision::Idle;
        }
        self.silence_ms = self.silence_ms.saturating_add(chunk_ms);
        if self.silence_ms >= VAD_SILENCE_STOP_MS {
            return VadDecision::EndOfSpeech;
        }
        if !self.early_fired && self.silence_ms >= VAD_EARLY_TRANSCRIBE_MS {
            self.early_fired = true;
            return VadDecision::EarlyTranscribe;
        }
        VadDecision::Speaking
    }

    pub(crate) fn last_voiced_at(&self) -> Option<Instant> {
        self.last_voiced_at
    }
}
