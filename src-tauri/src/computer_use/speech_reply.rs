// Adapted from Freefall (MIT, Copyright (c) 2026 Walid Boulanouar) spoken replies feature.
//! Spoken replies entrypoint — delegates to `tts.rs` for cross-platform streaming sentence TTS
//! (local-first Kokoro/Piper/OS native + optional BYO OpenAI/ElevenLabs/Gemini), live captions,
//! and instant barge-in interruption.

/// Speak a short reply aloud with live caption sync. Stops any previous speech first.
pub(crate) fn speak(text: &str) {
    super::tts::speak(text);
}

/// Immediately interrupt any active spoken reply (barge-in, Escape, or new turn).
pub(crate) fn stop() {
    super::tts::stop();
}
