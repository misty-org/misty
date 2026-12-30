//! On-device text-to-speech playback for reading assistant replies aloud (CHAT-26).
//!
//! Strictly local-only: reply text is NEVER sent to any cloud TTS service or network endpoint.
//! Uses the operating system's installed speech engine:
//! - macOS: `/usr/bin/say`
//! - Windows: `System.Speech.Synthesis.SpeechSynthesizer` (text passed via environment variable)
//! - Linux: `spd-say`, `espeak-ng`, or `espeak` when installed locally
//!
//! Keeps its own worker queue and generation counter separate from Buddy's TTS so Buddy's voice
//! settings, live captions, and optional cloud providers never leak into reply playback.

use std::collections::VecDeque;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Webview};

use crate::project::person_window;

pub const READ_ALOUD_STATE_EVENT: &str = "misty://read-aloud-state";

/// Upper bound on text accepted for a single read-aloud invocation (64 KiB).
const MAX_SPOKEN_BYTES: usize = 64 * 1024;
const MAX_CHUNK_CHARS: usize = 360;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadAloudStatus {
    pub available: bool,
    pub engine: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadAloudStatePayload {
    pub speaking: bool,
    pub message_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

struct PlaybackState {
    message_id: String,
    chunks: VecDeque<String>,
    voice: String,
    rate: f32,
    speaking: bool,
    active_child: Option<Child>,
    app: Option<AppHandle>,
}

static GENERATION: AtomicU64 = AtomicU64::new(0);
static WORKER_RUNNING: AtomicBool = AtomicBool::new(false);
static STATE: LazyLock<Mutex<PlaybackState>> = LazyLock::new(|| {
    Mutex::new(PlaybackState {
        message_id: String::new(),
        chunks: VecDeque::new(),
        voice: String::new(),
        rate: 1.0,
        speaking: false,
        active_child: None,
        app: None,
    })
});

fn detect_engine() -> Option<&'static str> {
    #[cfg(target_os = "macos")]
    {
        if std::path::Path::new("/usr/bin/say").is_file() {
            return Some("macos_say");
        }
        None
    }

    #[cfg(windows)]
    {
        Some("windows_sapi")
    }

    #[cfg(not(any(target_os = "macos", windows)))]
    {
        for name in ["spd-say", "espeak-ng", "espeak"] {
            if which::which(name).is_ok() {
                return Some(name);
            }
        }
        None
    }
}

fn sanitize_voice(raw: Option<String>) -> String {
    let trimmed = raw.unwrap_or_default().trim().to_string();
    if trimmed.len() <= 80
        && trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.' | '(' | ')'))
    {
        trimmed
    } else {
        String::new()
    }
}

/// Splits cleaned reply text into natural spoken chunks so playback starts promptly and stops
/// cleanly mid-reply when interrupted.
fn split_chunks(raw: &str) -> Vec<String> {
    let mut bounded = String::new();
    for ch in raw.chars() {
        if bounded.len() + ch.len_utf8() > MAX_SPOKEN_BYTES {
            break;
        }
        if !ch.is_control() || matches!(ch, '\n' | '\t' | ' ') {
            bounded.push(ch);
        }
    }

    let mut out = Vec::new();
    let mut current = String::new();
    let mut chars = bounded.trim().chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\n' {
            let trimmed = current.trim();
            if !trimmed.is_empty() {
                out.push(trimmed.to_string());
            }
            current.clear();
            continue;
        }
        current.push(ch);
        let at_sentence_end = matches!(ch, '.' | '!' | '?')
            && matches!(chars.peek(), None | Some(' ') | Some('\n') | Some('\t'));
        let too_long = current.chars().count() >= MAX_CHUNK_CHARS && ch.is_whitespace();
        if at_sentence_end || too_long {
            let trimmed = current.trim();
            if !trimmed.is_empty() {
                out.push(trimmed.to_string());
            }
            current.clear();
        }
    }
    let tail = current.trim();
    if !tail.is_empty() {
        out.push(tail.to_string());
    }
    out
}

fn emit_state(app: Option<&AppHandle>, payload: ReadAloudStatePayload) {
    if let Some(handle) = app {
        let _ = handle.emit(READ_ALOUD_STATE_EVENT, payload);
    }
}

fn set_active_child(child: Child) {
    let mut state = STATE.lock().unwrap_or_else(|p| p.into_inner());
    state.active_child = Some(child);
}

fn wait_active_child(expected_gen: u64) -> bool {
    loop {
        if GENERATION.load(Ordering::SeqCst) != expected_gen {
            return false;
        }
        let finished = {
            let mut state = STATE.lock().unwrap_or_else(|p| p.into_inner());
            match state.active_child.as_mut() {
                Some(child) => match child.try_wait() {
                    Ok(Some(_)) => {
                        state.active_child = None;
                        true
                    }
                    Ok(None) => false,
                    Err(_) => {
                        state.active_child = None;
                        true
                    }
                },
                None => true,
            }
        };
        if finished {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(35));
    }
}

fn speak_chunk(chunk: &str, voice: &str, rate: f32, expected_gen: u64) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        let mut cmd = Command::new("/usr/bin/say");
        let wpm = (180.0 * rate).round().clamp(110.0, 320.0) as u32;
        cmd.args(["-r", &wpm.to_string()]);
        if !voice.is_empty() {
            cmd.args(["-v", voice]);
        }
        let child = cmd
            .args(["--", chunk])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("Couldn't start macOS speech engine: {e}"))?;
        set_active_child(child);
        let _ = wait_active_child(expected_gen);
        return Ok(());
    }

    #[cfg(windows)]
    {
        let rate_sapi = ((rate - 1.0) * 6.0).round().clamp(-6.0, 6.0) as i32;
        let script = format!(
            "Add-Type -AssemblyName System.Speech; \
             $s = New-Object System.Speech.Synthesis.SpeechSynthesizer; \
             $s.Rate = {rate_sapi}; \
             if ($env:MISTY_READ_ALOUD_VOICE) {{ try {{ $s.SelectVoice($env:MISTY_READ_ALOUD_VOICE) }} catch {{}} }}; \
             $s.Speak($env:MISTY_READ_ALOUD_TEXT)"
        );
        let child = Command::new("powershell")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-WindowStyle",
                "Hidden",
                "-Command",
                &script,
            ])
            .env("MISTY_READ_ALOUD_TEXT", chunk)
            .env("MISTY_READ_ALOUD_VOICE", voice)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("Couldn't start Windows speech engine: {e}"))?;
        set_active_child(child);
        let _ = wait_active_child(expected_gen);
        return Ok(());
    }

    #[cfg(not(any(target_os = "macos", windows)))]
    {
        let Some(engine) = detect_engine() else {
            return Err("No on-device speech engine is installed on this computer.".into());
        };
        let mut cmd = Command::new(engine);
        if engine == "spd-say" {
            let spd_rate = ((rate - 1.0) * 60.0).round().clamp(-60.0, 60.0) as i32;
            cmd.args(["-w", "-r", &spd_rate.to_string()]);
            if !voice.is_empty() {
                cmd.args(["-t", voice]);
            }
            cmd.args(["--", chunk]);
        } else {
            let wpm = (175.0 * rate).round().clamp(90.0, 320.0) as u32;
            cmd.args(["-s", &wpm.to_string()]);
            if !voice.is_empty() {
                cmd.args(["-v", voice]);
            }
            cmd.args(["--", chunk]);
        }
        let child = cmd
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("Couldn't start {engine}: {e}"))?;
        set_active_child(child);
        let _ = wait_active_child(expected_gen);
        Ok(())
    }
}

pub(crate) fn stop_internal(emit: bool) {
    GENERATION.fetch_add(1, Ordering::SeqCst);
    let (child, was_speaking, app) = {
        let mut state = STATE.lock().unwrap_or_else(|p| p.into_inner());
        state.chunks.clear();
        state.message_id.clear();
        let was_speaking = state.speaking;
        state.speaking = false;
        let child = state.active_child.take();
        (child, was_speaking, state.app.clone())
    };
    if let Some(mut child) = child {
        let _ = child.kill();
        let _ = child.wait();
    }
    if emit && was_speaking {
        emit_state(
            app.as_ref(),
            ReadAloudStatePayload {
                speaking: false,
                message_id: String::new(),
                error: None,
            },
        );
    }
}

fn spawn_worker() {
    if WORKER_RUNNING.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::Builder::new()
        .name("misty-read-aloud".into())
        .spawn(move || loop {
            let gen = GENERATION.load(Ordering::SeqCst);
            let next = {
                let mut state = STATE.lock().unwrap_or_else(|p| p.into_inner());
                match state.chunks.pop_front() {
                    Some(chunk) => Some((
                        chunk,
                        state.message_id.clone(),
                        state.voice.clone(),
                        state.rate,
                        state.app.clone(),
                    )),
                    None => {
                        let was_speaking = state.speaking;
                        let app = state.app.clone();
                        state.speaking = false;
                        state.message_id.clear();
                        WORKER_RUNNING.store(false, Ordering::SeqCst);
                        if was_speaking {
                            emit_state(
                                app.as_ref(),
                                ReadAloudStatePayload {
                                    speaking: false,
                                    message_id: String::new(),
                                    error: None,
                                },
                            );
                        }
                        None
                    }
                }
            };

            let Some((chunk, _message_id, voice, rate, app)) = next else {
                return;
            };

            if let Err(error) = speak_chunk(&chunk, &voice, rate, gen) {
                if GENERATION.load(Ordering::SeqCst) == gen {
                    let mut state = STATE.lock().unwrap_or_else(|p| p.into_inner());
                    state.chunks.clear();
                    state.speaking = false;
                    state.message_id.clear();
                    WORKER_RUNNING.store(false, Ordering::SeqCst);
                    emit_state(
                        app.as_ref(),
                        ReadAloudStatePayload {
                            speaking: false,
                            message_id: String::new(),
                            error: Some(error),
                        },
                    );
                    return;
                }
            }
        })
        .ok();
}

#[tauri::command]
pub fn read_aloud_status(webview: Webview) -> Result<ReadAloudStatus, String> {
    person_window(&webview)?;
    let engine = detect_engine();
    Ok(ReadAloudStatus {
        available: engine.is_some(),
        engine: engine.unwrap_or("none").to_string(),
    })
}

#[tauri::command]
pub fn read_aloud_speak(
    app: AppHandle,
    webview: Webview,
    message_id: String,
    text: String,
    voice: Option<String>,
    rate: Option<f32>,
) -> Result<(), String> {
    person_window(&webview)?;
    if detect_engine().is_none() {
        return Err("No on-device speech engine is available on this computer.".into());
    }
    let chunks = split_chunks(&text);
    if chunks.is_empty() {
        return Err("Nothing to read aloud in this reply.".into());
    }
    stop_internal(false);
    GENERATION.fetch_add(1, Ordering::SeqCst);
    {
        let mut state = STATE.lock().unwrap_or_else(|p| p.into_inner());
        state.message_id = message_id.clone();
        state.chunks = chunks.into_iter().collect();
        state.voice = sanitize_voice(voice);
        state.rate = rate.unwrap_or(1.0).clamp(0.6, 2.0);
        state.speaking = true;
        state.app = Some(app.clone());
    }
    emit_state(
        Some(&app),
        ReadAloudStatePayload {
            speaking: true,
            message_id,
            error: None,
        },
    );
    spawn_worker();
    Ok(())
}

#[tauri::command]
pub fn read_aloud_stop(webview: Webview) -> Result<(), String> {
    person_window(&webview)?;
    stop_internal(true);
    Ok(())
}
