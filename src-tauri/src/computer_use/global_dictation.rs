//! Global voice-typing (dictation straight into any focused text box across any app).
//! Triggered by the configurable dictation hotkey (default **Right Option** / **Right Alt**).
//! Uses Misty's local Whisper engine with language auto-detection (~99–100+ languages),
//! shows a lightweight status pill on the notch/island, and pastes via clipboard-safe Cmd+V / Ctrl+V.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex};

use serde::Serialize;
use tauri::{AppHandle, Emitter};

use crate::audio::{AudioSource, Capture, SAMPLE_RATE};

pub const DICTATION_EVENT: &str = "misty://buddy-dictation";
const MAX_DICTATION_SAMPLES: usize = SAMPLE_RATE as usize * 120; // 2 minutes cap

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GlobalDictationState {
    pub active: bool,
    pub transcribing: bool,
    pub last_text: String,
    pub error: String,
}

struct ActiveSession {
    capture: Capture,
    samples: Arc<Mutex<Vec<i16>>>,
}

static SESSION: LazyLock<Mutex<Option<ActiveSession>>> = LazyLock::new(|| Mutex::new(None));
static TRANSCRIBING: AtomicBool = AtomicBool::new(false);

fn emit_state(app: &AppHandle, state: GlobalDictationState) {
    let _ = app.emit(DICTATION_EVENT, state);
}

pub(crate) fn is_active() -> bool {
    SESSION
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .is_some()
}

pub(crate) fn start(app: &AppHandle) -> Result<(), String> {
    if is_active() || TRANSCRIBING.load(Ordering::SeqCst) {
        return Ok(());
    }
    if !crate::voice::dictation::local_whisper_ready(app) {
        emit_state(
            app,
            GlobalDictationState {
                active: false,
                transcribing: false,
                last_text: String::new(),
                error: "Download a local Whisper model in Buddy settings to use voice-typing.".into(),
            },
        );
        return Err("No local Whisper model installed.".into());
    }
    // Interrupt Buddy speech immediately on user voice-typing start (barge-in).
    if super::tts::barge_in_enabled() {
        super::speech_reply::stop();
    }

    let samples = Arc::new(Mutex::new(Vec::<i16>::with_capacity(SAMPLE_RATE as usize * 10)));
    let sink = Arc::clone(&samples);
    let err_app = app.clone();
    let capture = crate::audio::start(
        AudioSource::Mic,
        move |chunk| {
            if let Ok(mut buf) = sink.lock() {
                if buf.len() < MAX_DICTATION_SAMPLES {
                    let take = (MAX_DICTATION_SAMPLES - buf.len()).min(chunk.samples.len());
                    buf.extend_from_slice(&chunk.samples[..take]);
                }
            }
        },
        move |err| {
            emit_state(
                &err_app,
                GlobalDictationState {
                    active: false,
                    transcribing: false,
                    last_text: String::new(),
                    error: err.to_string(),
                },
            );
        },
    )
    .map_err(|e| format!("Couldn't start microphone: {e}"))?;

    *SESSION.lock().unwrap_or_else(|p| p.into_inner()) = Some(ActiveSession { capture, samples });
    super::win_platform::set_edge_glow(true, true);
    emit_state(
        app,
        GlobalDictationState {
            active: true,
            transcribing: false,
            last_text: String::new(),
            error: String::new(),
        },
    );
    Ok(())
}

pub(crate) async fn stop_and_paste(app: &AppHandle) -> Result<String, String> {
    let Some(session) = SESSION.lock().unwrap_or_else(|p| p.into_inner()).take() else {
        return Ok(String::new());
    };
    session.capture.stop();
    let pcm = session
        .samples
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .clone();

    // Ignore ultra-short accidental taps (< 180 ms).
    if pcm.len() < (SAMPLE_RATE as usize * 180) / 1000 {
        super::win_platform::set_edge_glow(false, false);
        emit_state(
            app,
            GlobalDictationState {
                active: false,
                transcribing: false,
                last_text: String::new(),
                error: String::new(),
            },
        );
        return Ok(String::new());
    }

    TRANSCRIBING.store(true, Ordering::SeqCst);
    emit_state(
        app,
        GlobalDictationState {
            active: false,
            transcribing: true,
            last_text: String::new(),
            error: String::new(),
        },
    );

    let handle = app.clone();
    let result = crate::voice::dictation::transcribe_pcm_local(&handle, &pcm, Some("auto")).await;

    TRANSCRIBING.store(false, Ordering::SeqCst);
    super::win_platform::set_edge_glow(false, false);

    match result {
        Ok((text, _provider)) => {
            let trimmed = text.trim().to_string();
            if !trimmed.is_empty() {
                let to_paste = trimmed.clone();
                let paste_res = tokio::task::spawn_blocking(move || {
                    super::win_platform::paste_text_into_focused_field(&to_paste)
                })
                .await
                .map_err(|e| e.to_string())?;
                if let Err(err) = paste_res {
                    emit_state(
                        app,
                        GlobalDictationState {
                            active: false,
                            transcribing: false,
                            last_text: trimmed.clone(),
                            error: err.clone(),
                        },
                    );
                    return Err(err);
                }
            }
            emit_state(
                app,
                GlobalDictationState {
                    active: false,
                    transcribing: false,
                    last_text: trimmed.clone(),
                    error: String::new(),
                },
            );
            Ok(trimmed)
        }
        Err(err) => {
            emit_state(
                app,
                GlobalDictationState {
                    active: false,
                    transcribing: false,
                    last_text: String::new(),
                    error: err.clone(),
                },
            );
            Err(err)
        }
    }
}
