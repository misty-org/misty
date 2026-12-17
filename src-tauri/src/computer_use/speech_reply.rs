// Adapted from Freefall (MIT, Copyright (c) 2026 Walid Boulanouar) spoken replies feature.
//! On-device spoken replies (off by default, zero API key, zero network).
//! Uses macOS `say` with fixed arguments (never `sh -c`); immediately interrupted by Escape,
//! the talk shortcut, or a new turn.

use std::process::{Child, Command, Stdio};
use std::sync::{LazyLock, Mutex};

static ACTIVE_SPEECH: LazyLock<Mutex<Option<Child>>> = LazyLock::new(|| Mutex::new(None));

/// Speak a short reply aloud on-device. Stops any previous speech first.
pub(crate) fn speak(text: &str) {
    stop();
    let cleaned: String = text
        .trim()
        .chars()
        .filter(|c| !c.is_control() || *c == ' ')
        .take(500)
        .collect();
    if cleaned.is_empty() {
        return;
    }

    #[cfg(target_os = "macos")]
    {
        if let Ok(child) = Command::new("/usr/bin/say")
            .args(["--", &cleaned])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            if let Ok(mut guard) = ACTIVE_SPEECH.lock() {
                *guard = Some(child);
            }
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = cleaned;
    }
}

/// Immediately interrupt any active spoken reply.
pub(crate) fn stop() {
    if let Ok(mut guard) = ACTIVE_SPEECH.lock() {
        if let Some(mut child) = guard.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}
