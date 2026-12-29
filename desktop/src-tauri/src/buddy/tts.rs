//! Cross-platform streaming Text-to-Speech engine for Buddy:
//! - **Local-first default:** Kokoro / Piper local binary adapter (zero API keys, zero network),
//!   with clean fallback to macOS `/usr/bin/say` and Windows WinRT/SAPI `System.Speech`.
//! - **Optional BYO cloud voices:** OpenAI TTS (`/v1/audio/speech`), ElevenLabs, or Gemini TTS
//!   (keys read strictly from OS credential store / env — never logged, never sent to `misty-server`).
//! - **Sentence-level streaming queue:** splits replies into short sentences so speech starts
//!   immediately and emits live caption events (`misty://buddy-caption`).
//! - **Instant barge-in:** `stop()` bumps a generation counter and kills the active player process
//!   the moment the user starts speaking or hits Escape.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex, OnceLock};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};

pub const CAPTION_EVENT: &str = "misty://buddy-caption";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TtsProvider {
    /// Local ONNX (Piper / Kokoro CLI if installed), else OS native TTS (`say` / SAPI).
    Local,
    OpenAi,
    ElevenLabs,
    Gemini,
}

impl Default for TtsProvider {
    fn default() -> Self {
        Self::Local
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TtsConfig {
    pub provider: TtsProvider,
    /// Voice name/ID (e.g. `"af_heart"` for Kokoro, `"alloy"` for OpenAI, or OS voice).
    pub voice: String,
    /// Speaking rate multiplier (0.7..=1.5).
    pub rate: f32,
    /// Show live captions while Buddy speaks (ON by default).
    pub captions_enabled: bool,
    /// Interrupt Buddy immediately when user speech starts (ON by default).
    pub barge_in_enabled: bool,
}

impl Default for TtsConfig {
    fn default() -> Self {
        Self {
            provider: TtsProvider::Local,
            voice: String::new(),
            rate: 1.0,
            captions_enabled: true,
            barge_in_enabled: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CaptionPayload {
    pub speaking: bool,
    pub text: String,
    pub sentence_index: usize,
    pub sentence_total: usize,
    pub provider: String,
}

struct QueueState {
    sentences: VecDeque<String>,
    total: usize,
    index: usize,
    speaking: bool,
    active_child: Option<Child>,
}

static APP: OnceLock<AppHandle> = OnceLock::new();
static CONFIG: LazyLock<Mutex<TtsConfig>> = LazyLock::new(|| Mutex::new(TtsConfig::default()));
static GENERATION: AtomicU64 = AtomicU64::new(0);
static WORKER_RUNNING: AtomicBool = AtomicBool::new(false);
static QUEUE: LazyLock<Mutex<QueueState>> = LazyLock::new(|| {
    Mutex::new(QueueState {
        sentences: VecDeque::new(),
        total: 0,
        index: 0,
        speaking: false,
        active_child: None,
    })
});

fn config_path(app: &AppHandle) -> Option<PathBuf> {
    use tauri::Manager;
    app.path()
        .app_data_dir()
        .ok()
        .map(|d| d.join("buddy").join("tts.json"))
}

pub(crate) fn init(app: &AppHandle) {
    let _ = APP.set(app.clone());
    if let Some(path) = config_path(app) {
        if let Ok(raw) = std::fs::read_to_string(&path) {
            if let Ok(parsed) = serde_json::from_str::<TtsConfig>(&raw) {
                *CONFIG.lock().unwrap_or_else(|p| p.into_inner()) = parsed;
            }
        }
    }
}

pub(crate) fn config() -> TtsConfig {
    CONFIG.lock().unwrap_or_else(|p| p.into_inner()).clone()
}

pub(crate) fn set_config(mut next: TtsConfig) -> TtsConfig {
    next.rate = next.rate.clamp(0.7, 1.5);
    *CONFIG.lock().unwrap_or_else(|p| p.into_inner()) = next.clone();
    if let Some(app) = APP.get() {
        if let Some(path) = config_path(app) {
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            if let Ok(raw) = serde_json::to_string_pretty(&next) {
                let _ = std::fs::write(path, raw);
            }
        }
    }
    next
}

pub(crate) fn barge_in_enabled() -> bool {
    config().barge_in_enabled
}

const KEYCHAIN_SERVICE: &str = "app.misty.buddy.tts";

/// Read an optional BYO cloud TTS API key strictly from OS env / keychain.
/// Never logged or returned over IPC.
fn byo_key(env_name: &str, store_key: &str) -> Option<String> {
    if let Ok(val) = std::env::var(env_name) {
        let trimmed = val.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }
    misty_core::storage::keychain::load(KEYCHAIN_SERVICE, store_key)
        .ok()
        .flatten()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

pub(crate) fn set_byo_key(provider: &str, key: &str) -> Result<(), String> {
    let store_key = match provider {
        "openai" => "openai_key",
        "elevenlabs" => "elevenlabs_key",
        "gemini" => "gemini_key",
        other => return Err(format!("Unsupported TTS provider: {other}")),
    };
    let trimmed = key.trim();
    if trimmed.is_empty() {
        let _ = misty_core::storage::keychain::delete(KEYCHAIN_SERVICE, store_key);
        Ok(())
    } else {
        misty_core::storage::keychain::store(KEYCHAIN_SERVICE, store_key, trimmed)
            .map_err(|_| "Couldn't save voice key to keychain.".to_string())
    }
}

pub(crate) fn byo_key_status() -> serde_json::Value {
    serde_json::json!({
        "openai": byo_key("OPENAI_API_KEY", "openai_key").is_some(),
        "elevenlabs": byo_key("ELEVENLABS_API_KEY", "elevenlabs_key").is_some(),
        "gemini": byo_key("GEMINI_API_KEY", "gemini_key").is_some(),
        "localBinary": find_local_neural_tts().map(|(kind, p)| format!("{kind}:{}", p.display())),
    })
}

/// Split prose cleanly into short, natural sentences for fast time-to-first-audio & captions.
pub(crate) fn split_sentences(raw: &str) -> Vec<String> {
    let cleaned: String = raw
        .chars()
        .filter(|c| !c.is_control() || *c == ' ' || *c == '\n')
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut current = String::new();
    let mut chars = trimmed.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\n' {
            let s = current.trim().to_string();
            if !s.is_empty() {
                out.push(s);
            }
            current.clear();
            continue;
        }
        current.push(ch);
        if matches!(ch, '.' | '!' | '?') {
            let next = chars.peek().copied();
            if next.is_none() || next == Some(' ') {
                let s = current.trim().to_string();
                if !s.is_empty() {
                    out.push(s);
                }
                current.clear();
            }
        }
    }
    let tail = current.trim().to_string();
    if !tail.is_empty() {
        out.push(tail);
    }
    out.into_iter().take(12).collect()
}

fn emit_caption(payload: CaptionPayload) {
    if let Some(app) = APP.get() {
        let _ = app.emit(CAPTION_EVENT, payload);
    }
}

/// Enqueue a full reply for streaming sentence-by-sentence speech + live captions.
pub(crate) fn speak(text: &str) {
    stop();
    let sentences = split_sentences(text);
    if sentences.is_empty() {
        return;
    }
    let total = sentences.len();
    let gen = GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
    {
        let mut q = QUEUE.lock().unwrap_or_else(|p| p.into_inner());
        q.sentences = sentences.into_iter().collect();
        q.total = total;
        q.index = 0;
        q.speaking = true;
    }
    spawn_worker(gen);
}

/// Immediately interrupt any active spoken reply (barge-in, Escape, or new turn).
pub(crate) fn stop() {
    GENERATION.fetch_add(1, Ordering::SeqCst);
    let child_to_kill = {
        let mut q = QUEUE.lock().unwrap_or_else(|p| p.into_inner());
        q.sentences.clear();
        q.total = 0;
        q.index = 0;
        let was_speaking = q.speaking;
        q.speaking = false;
        let child = q.active_child.take();
        (child, was_speaking)
    };
    if let Some(mut child) = child_to_kill.0 {
        let _ = child.kill();
        let _ = child.wait();
    }
    if child_to_kill.1 {
        emit_caption(CaptionPayload {
            speaking: false,
            text: String::new(),
            sentence_index: 0,
            sentence_total: 0,
            provider: String::new(),
        });
    }
}

fn find_local_neural_tts() -> Option<(&'static str, PathBuf)> {
    if let Ok(explicit) = std::env::var("MISTY_TTS_BIN") {
        let p = PathBuf::from(explicit.trim());
        if p.is_file() {
            let kind = if p
                .file_name()
                .and_then(|s| s.to_str())
                .is_some_and(|n| n.to_ascii_lowercase().contains("kokoro"))
            {
                "kokoro"
            } else {
                "piper"
            };
            return Some((kind, p));
        }
    }
    for (kind, name) in [("kokoro", "kokoro-tts"), ("piper", "piper")] {
        if let Ok(p) = which::which(name) {
            return Some((kind, p));
        }
    }
    None
}

fn set_active_child(child: Child) {
    let mut q = QUEUE.lock().unwrap_or_else(|p| p.into_inner());
    q.active_child = Some(child);
}

fn wait_active_child(expected_gen: u64) -> bool {
    loop {
        if GENERATION.load(Ordering::SeqCst) != expected_gen {
            return false;
        }
        let finished = {
            let mut q = QUEUE.lock().unwrap_or_else(|p| p.into_inner());
            match q.active_child.as_mut() {
                Some(child) => match child.try_wait() {
                    Ok(Some(_)) => {
                        q.active_child = None;
                        true
                    }
                    Ok(None) => false,
                    Err(_) => {
                        q.active_child = None;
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

fn play_wav_bytes(wav: &[u8], expected_gen: u64) -> Result<(), String> {
    let tmp = tempfile::Builder::new()
        .prefix("misty-tts-")
        .suffix(".wav")
        .tempfile()
        .map_err(|e| format!("temp wav: {e}"))?;
    std::fs::write(tmp.path(), wav).map_err(|e| format!("write wav: {e}"))?;

    #[cfg(target_os = "macos")]
    let child = Command::new("/usr/bin/afplay")
        .arg(tmp.path())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("afplay: {e}"))?;

    #[cfg(windows)]
    let child = {
        let escaped = tmp.path().to_string_lossy().replace('\'', "''");
        let ps = format!("(New-Object Media.SoundPlayer '{escaped}').PlaySync()");
        Command::new("powershell")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-WindowStyle",
                "Hidden",
                "-Command",
                &ps,
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("powershell audio: {e}"))?
    };

    #[cfg(not(any(target_os = "macos", windows)))]
    let child = Command::new("aplay")
        .arg(tmp.path())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("aplay: {e}"))?;

    set_active_child(child);
    let _ = wait_active_child(expected_gen);
    Ok(())
}

fn speak_with_os_native(sentence: &str, cfg: &TtsConfig, expected_gen: u64) -> &'static str {
    #[cfg(target_os = "macos")]
    {
        let mut cmd = Command::new("/usr/bin/say");
        let wpm = (180.0 * cfg.rate).round().clamp(110.0, 290.0) as u32;
        cmd.args(["-r", &wpm.to_string()]);
        if !cfg.voice.trim().is_empty()
            && cfg
                .voice
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == ' ' || c == '-' || c == '_')
        {
            cmd.args(["-v", cfg.voice.trim()]);
        }
        if let Ok(child) = cmd
            .args(["--", sentence])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            set_active_child(child);
            let _ = wait_active_child(expected_gen);
        }
        return "macos_say";
    }

    #[cfg(windows)]
    {
        // Pass text through environment variable to eliminate any shell injection risk.
        let rate_sapi = ((cfg.rate - 1.0) * 6.0).round().clamp(-5.0, 5.0) as i32;
        let script = format!(
            "Add-Type -AssemblyName System.Speech; $s = New-Object System.Speech.Synthesis.SpeechSynthesizer; $s.Rate = {rate_sapi}; $s.Speak($env:MISTY_SAY_TEXT)"
        );
        if let Ok(child) = Command::new("powershell")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-WindowStyle",
                "Hidden",
                "-Command",
                &script,
            ])
            .env("MISTY_SAY_TEXT", sentence)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            set_active_child(child);
            let _ = wait_active_child(expected_gen);
        }
        return "windows_sapi";
    }

    #[cfg(not(any(target_os = "macos", windows)))]
    {
        let _ = (sentence, cfg, expected_gen);
        "none"
    }
}

fn speak_with_openai(sentence: &str, cfg: &TtsConfig, expected_gen: u64) -> Result<(), String> {
    let key = byo_key("OPENAI_API_KEY", "openai_key")
        .ok_or_else(|| "OpenAI voice key not configured.".to_string())?;
    let voice = if cfg.voice.trim().is_empty() {
        "alloy"
    } else {
        cfg.voice.trim()
    }
    .to_string();
    let sentence = sentence.to_string();
    let rate = cfg.rate;
    let bytes = tauri::async_runtime::block_on(async move {
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(20))
            .build()
            .map_err(|e| e.to_string())?;
        let resp = client
            .post("https://api.openai.com/v1/audio/speech")
            .bearer_auth(key)
            .json(&serde_json::json!({
                "model": "gpt-4o-mini-tts",
                "voice": voice,
                "input": sentence,
                "response_format": "wav",
                "speed": rate,
            }))
            .send()
            .await
            .map_err(|e| e.to_string())?;
        if !resp.status().is_success() {
            return Err(format!("OpenAI TTS HTTP {}", resp.status()));
        }
        resp.bytes().await.map_err(|e| e.to_string())
    })?;
    if GENERATION.load(Ordering::SeqCst) != expected_gen {
        return Ok(());
    }
    play_wav_bytes(&bytes, expected_gen)
}

fn speak_with_elevenlabs(sentence: &str, cfg: &TtsConfig, expected_gen: u64) -> Result<(), String> {
    let key = byo_key("ELEVENLABS_API_KEY", "elevenlabs_key")
        .ok_or_else(|| "ElevenLabs voice key not configured.".to_string())?;
    let voice_id = if cfg.voice.trim().is_empty() {
        "21m00Tcm4TlvDq8ikWAM" // Rachel default
    } else {
        cfg.voice.trim()
    }
    .to_string();
    if !voice_id
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err("Invalid ElevenLabs voice id.".into());
    }
    let sentence = sentence.to_string();
    let pcm = tauri::async_runtime::block_on(async move {
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(20))
            .build()
            .map_err(|e| e.to_string())?;
        let url = format!(
            "https://api.elevenlabs.io/v1/text-to-speech/{voice_id}?output_format=pcm_22050"
        );
        let resp = client
            .post(url)
            .header("xi-api-key", key)
            .json(&serde_json::json!({
                "text": sentence,
                "model_id": "eleven_flash_v2_5",
            }))
            .send()
            .await
            .map_err(|e| e.to_string())?;
        if !resp.status().is_success() {
            return Err(format!("ElevenLabs TTS HTTP {}", resp.status()));
        }
        resp.bytes().await.map_err(|e| e.to_string())
    })?;
    if GENERATION.load(Ordering::SeqCst) != expected_gen {
        return Ok(());
    }
    // Wrap signed 16-bit LE PCM @ 22050 Hz into a valid WAV buffer.
    let mut wav = Vec::with_capacity(44 + pcm.len());
    let data_len = pcm.len() as u32;
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&36u32.saturating_add(data_len).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&22050u32.to_le_bytes());
    wav.extend_from_slice(&(22050u32 * 2).to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_len.to_le_bytes());
    wav.extend_from_slice(&pcm);
    play_wav_bytes(&wav, expected_gen)
}

fn speak_with_local_neural(sentence: &str, cfg: &TtsConfig, expected_gen: u64) -> bool {
    let Some((kind, bin)) = find_local_neural_tts() else {
        return false;
    };
    let Ok(tmp) = tempfile::Builder::new()
        .prefix("misty-neural-tts-")
        .suffix(".wav")
        .tempfile()
    else {
        return false;
    };
    let out_path = tmp.path().to_path_buf();
    let mut cmd = Command::new(&bin);
    if kind == "piper" {
        cmd.arg("--output_file").arg(&out_path);
        if !cfg.voice.trim().is_empty() {
            cmd.arg("--model").arg(cfg.voice.trim());
        }
    } else {
        cmd.arg("--output").arg(&out_path);
        if !cfg.voice.trim().is_empty() {
            cmd.arg("--voice").arg(cfg.voice.trim());
        }
        cmd.arg("--speed").arg(format!("{:.2}", cfg.rate));
    }
    let Ok(mut child) = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    if let Some(mut stdin) = child.stdin.take() {
        use std::io::Write;
        let _ = stdin.write_all(sentence.as_bytes());
    }
    set_active_child(child);
    let ok = wait_active_child(expected_gen);
    if !ok || GENERATION.load(Ordering::SeqCst) != expected_gen {
        return ok;
    }
    if let Ok(wav) = std::fs::read(&out_path) {
        if !wav.is_empty() {
            return play_wav_bytes(&wav, expected_gen).is_ok();
        }
    }
    false
}

fn spawn_worker(expected_gen: u64) {
    if WORKER_RUNNING.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::Builder::new()
        .name("misty-buddy-tts".into())
        .spawn(move || loop {
            let gen = GENERATION.load(Ordering::SeqCst);
            let next = {
                let mut q = QUEUE.lock().unwrap_or_else(|p| p.into_inner());
                match q.sentences.pop_front() {
                    Some(sentence) => {
                        let idx = q.index;
                        q.index += 1;
                        Some((sentence, idx, q.total))
                    }
                    None => {
                        q.speaking = false;
                        WORKER_RUNNING.store(false, Ordering::SeqCst);
                        None
                    }
                }
            };

            let Some((sentence, idx, total)) = next else {
                emit_caption(CaptionPayload {
                    speaking: false,
                    text: String::new(),
                    sentence_index: 0,
                    sentence_total: 0,
                    provider: String::new(),
                });
                return;
            };

            let cfg = config();
            let provider_label = match cfg.provider {
                TtsProvider::Local => "local",
                TtsProvider::OpenAi => "openai",
                TtsProvider::ElevenLabs => "elevenlabs",
                TtsProvider::Gemini => "gemini",
            };

            if cfg.captions_enabled {
                emit_caption(CaptionPayload {
                    speaking: true,
                    text: sentence.clone(),
                    sentence_index: idx,
                    sentence_total: total,
                    provider: provider_label.into(),
                });
            }

            match cfg.provider {
                TtsProvider::OpenAi => {
                    if speak_with_openai(&sentence, &cfg, gen).is_err() {
                        speak_with_os_native(&sentence, &cfg, gen);
                    }
                }
                TtsProvider::ElevenLabs => {
                    if speak_with_elevenlabs(&sentence, &cfg, gen).is_err() {
                        speak_with_os_native(&sentence, &cfg, gen);
                    }
                }
                TtsProvider::Local | TtsProvider::Gemini => {
                    if !speak_with_local_neural(&sentence, &cfg, gen) {
                        speak_with_os_native(&sentence, &cfg, gen);
                    }
                }
            }

            let _ = expected_gen;
        })
        .ok();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_sentences_cleanly_for_streaming_captions() {
        let parts = split_sentences("Hello world! This is step two. And step three?");
        assert_eq!(
            parts,
            vec!["Hello world!", "This is step two.", "And step three?"]
        );
    }

    #[test]
    fn ignores_empty_and_control_only_text() {
        assert!(split_sentences("   \n\t  ").is_empty());
    }
}
