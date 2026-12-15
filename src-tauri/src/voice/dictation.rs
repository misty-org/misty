use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex, OnceLock};

use base64::Engine;
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use tauri::{
    ipc::{Channel, InvokeResponseBody},
    AppHandle, Manager, Webview,
};
use tokio::io::AsyncWriteExt;

use crate::audio::{AudioSource, Capture, SAMPLE_RATE};

const STREAM_CHUNK_SAMPLES: usize = 1_600; // 100ms at 16kHz
const MAX_RECORDING_SAMPLES: usize = SAMPLE_RATE as usize * 300; // 5 minutes max

struct ActiveDictation {
    owner: String,
    capture: Capture,
    samples: Arc<Mutex<Vec<i16>>>,
}

static DICTATION_SESSION: OnceLock<Mutex<Option<ActiveDictation>>> = OnceLock::new();

fn session_lock() -> &'static Mutex<Option<ActiveDictation>> {
    DICTATION_SESSION.get_or_init(|| Mutex::new(None))
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DictationSessionInfo {
    pub sample_rate: u32,
    pub channels: u16,
    pub whisper_binary_available: bool,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct DictationStopOptions {
    pub mode: Option<String>,
    pub model_id: Option<String>,
    pub language: Option<String>,
    pub openai_api_key: Option<String>,
    pub openai_base_url: Option<String>,
    pub include_audio: Option<bool>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DictationStopResult {
    pub transcript: String,
    pub provider: String,
    pub duration_ms: u64,
    pub sample_rate: u32,
    pub audio_wav_base64: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WhisperModelInfo {
    pub id: String,
    pub name: String,
    pub filename: String,
    pub size_mb: u32,
    pub download_url: String,
    pub installed: bool,
    pub path: String,
    pub binary_available: bool,
    pub binary_path: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DictationDownloadProgress {
    pub model_id: String,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
}

struct ModelCatalogEntry {
    id: &'static str,
    name: &'static str,
    filename: &'static str,
    size_mb: u32,
    url: &'static str,
}

const WHISPER_MODELS: &[ModelCatalogEntry] = &[
    ModelCatalogEntry {
        id: "ggml-base.en",
        name: "Whisper Base (English)",
        filename: "ggml-base.en.bin",
        size_mb: 142,
        url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base.en.bin",
    },
    ModelCatalogEntry {
        id: "ggml-small.en",
        name: "Whisper Small (English)",
        filename: "ggml-small.en.bin",
        size_mb: 466,
        url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-small.en.bin",
    },
];

fn whisper_models_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let data_dir = app
        .path()
        .app_data_dir()
        .map_err(|err| format!("Couldn't resolve app data directory: {err}"))?;
    Ok(data_dir.join("models").join("whisper"))
}

fn find_whisper_binary(app: Option<&AppHandle>) -> Option<PathBuf> {
    if let Ok(explicit) = std::env::var("MISTY_WHISPER_BIN") {
        let p = PathBuf::from(explicit.trim());
        if p.is_file() {
            return Some(p);
        }
    }
    if let Some(app) = app {
        if let Ok(data_dir) = app.path().app_data_dir() {
            for candidate in ["whisper-cli", "whisper-cpp", "whisper"] {
                let p = data_dir.join("bin").join(candidate);
                if p.is_file() {
                    return Some(p);
                }
            }
        }
    }
    for name in ["whisper-cli", "whisper-cpp", "whisper"] {
        if let Ok(found) = which::which(name) {
            return Some(found);
        }
    }
    None
}

pub(crate) fn encode_wav_pcm16_mono(samples: &[i16], sample_rate: u32) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let byte_rate = sample_rate * 2;
    let mut out = Vec::with_capacity(44 + data_len as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36u32.saturating_add(data_len)).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes()); // PCM fmt chunk size
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM format
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes()); // block align
    out.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for sample in samples {
        out.extend_from_slice(&sample.to_le_bytes());
    }
    out
}

fn run_local_whisper(
    binary: &Path,
    model_path: &Path,
    wav_bytes: &[u8],
    language: &str,
) -> Result<String, String> {
    let temp = tempfile::Builder::new()
        .prefix("misty-dictation-")
        .suffix(".wav")
        .tempfile()
        .map_err(|err| format!("Couldn't create temporary audio file: {err}"))?;
    std::fs::write(temp.path(), wav_bytes)
        .map_err(|err| format!("Couldn't write temporary audio file: {err}"))?;

    let lang = language.split('-').next().unwrap_or("en");
    let output = Command::new(binary)
        .args([
            "-m",
            &model_path.to_string_lossy(),
            "-f",
            &temp.path().to_string_lossy(),
            "-l",
            lang,
            "--no-timestamps",
            "-nt",
        ])
        .output()
        .map_err(|err| format!("Couldn't start local Whisper ({}): {err}", binary.display()))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        return Err(if stderr.is_empty() {
            format!("Local Whisper exited with status {}", output.status)
        } else {
            stderr
        });
    }

    let raw = String::from_utf8_lossy(&output.stdout);
    let cleaned = raw
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('['))
        .collect::<Vec<_>>()
        .join(" ");
    Ok(cleaned)
}

async fn transcribe_openai_whisper(
    wav_bytes: &[u8],
    api_key: &str,
    base_url: Option<&str>,
    language: Option<&str>,
) -> Result<String, String> {
    let endpoint = format!(
        "{}/audio/transcriptions",
        base_url
            .unwrap_or("https://api.openai.com/v1")
            .trim_end_matches('/')
    );
    let boundary = format!("----MistyDictation{}", uuid::Uuid::new_v4().simple());
    let mut body = Vec::with_capacity(wav_bytes.len() + 512);

    body.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"model\"\r\n\r\nwhisper-1\r\n"
        )
        .as_bytes(),
    );
    if let Some(lang) = language.and_then(|l| l.split('-').next()).filter(|l| !l.is_empty()) {
        body.extend_from_slice(
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"language\"\r\n\r\n{lang}\r\n"
            )
            .as_bytes(),
        );
    }
    body.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"dictation.wav\"\r\nContent-Type: audio/wav\r\n\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(wav_bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());

    let client = reqwest::Client::new();
    let response = client
        .post(&endpoint)
        .bearer_auth(api_key.trim())
        .header(
            reqwest::header::CONTENT_TYPE,
            format!("multipart/form-data; boundary={boundary}"),
        )
        .body(body)
        .send()
        .await
        .map_err(|err| format!("Cloud Whisper request failed: {err}"))?;

    if !response.status().is_success() {
        let status = response.status();
        let detail = response.text().await.unwrap_or_default();
        return Err(format!("Cloud Whisper returned {status}: {detail}"));
    }

    let payload: serde_json::Value = response
        .json()
        .await
        .map_err(|err| format!("Couldn't parse Cloud Whisper response: {err}"))?;
    Ok(payload["text"].as_str().unwrap_or("").trim().to_owned())
}

#[tauri::command]
pub async fn voice_dictation_start(
    webview: Webview,
    audio: Channel<InvokeResponseBody>,
    ended: Channel<String>,
) -> Result<DictationSessionInfo, String> {
    if !crate::browser::app_windows::is_person_window(webview.label()) {
        return Err("Main Misty window required.".into());
    }

    let mut guard = session_lock().lock().map_err(|_| "Dictation is busy.")?;
    if let Some(previous) = guard.take() {
        previous.capture.stop();
    }

    let samples = Arc::new(Mutex::new(Vec::<i16>::with_capacity(SAMPLE_RATE as usize * 15)));
    let samples_sink = Arc::clone(&samples);
    let pending = Mutex::new(Vec::<u8>::with_capacity(STREAM_CHUNK_SAMPLES * 2));

    let capture = crate::audio::start(
        AudioSource::Mic,
        move |chunk| {
            if let Ok(mut recorded) = samples_sink.lock() {
                if recorded.len() < MAX_RECORDING_SAMPLES {
                    let room = MAX_RECORDING_SAMPLES - recorded.len();
                    let take = room.min(chunk.samples.len());
                    recorded.extend_from_slice(&chunk.samples[..take]);
                }
            }
            if let Ok(mut buf) = pending.lock() {
                buf.extend(chunk.samples.iter().flat_map(|sample| sample.to_le_bytes()));
                if buf.len() >= STREAM_CHUNK_SAMPLES * 2 {
                    let bytes =
                        std::mem::replace(&mut *buf, Vec::with_capacity(STREAM_CHUNK_SAMPLES * 2));
                    let _ = audio.send(InvokeResponseBody::Raw(bytes));
                }
            }
        },
        move |error| {
            let _ = ended.send(error.to_string());
        },
    )
    .map_err(|error| error.to_string())?;

    *guard = Some(ActiveDictation {
        owner: webview.label().to_owned(),
        capture,
        samples,
    });

    Ok(DictationSessionInfo {
        sample_rate: SAMPLE_RATE,
        channels: 1,
        whisper_binary_available: find_whisper_binary(None).is_some(),
    })
}

#[tauri::command]
pub async fn voice_dictation_stop(
    app: AppHandle,
    webview: Webview,
    options: Option<DictationStopOptions>,
) -> Result<DictationStopResult, String> {
    if !crate::browser::app_windows::is_person_window(webview.label()) {
        return Err("Main Misty window required.".into());
    }

    let opts = options.unwrap_or_default();
    let active = {
        let mut guard = session_lock().lock().map_err(|_| "Dictation is busy.")?;
        guard.take()
    };

    let Some(session) = active else {
        return Ok(DictationStopResult {
            transcript: String::new(),
            provider: "none".into(),
            duration_ms: 0,
            sample_rate: SAMPLE_RATE,
            audio_wav_base64: None,
        });
    };

    session.capture.stop();
    let recorded = session
        .samples
        .lock()
        .map(|buf| buf.clone())
        .unwrap_or_default();
    let duration_ms = recorded.len() as u64 * 1000 / SAMPLE_RATE as u64;
    if recorded.is_empty() {
        return Ok(DictationStopResult {
            transcript: String::new(),
            provider: "none".into(),
            duration_ms: 0,
            sample_rate: SAMPLE_RATE,
            audio_wav_base64: None,
        });
    }

    let wav_bytes = encode_wav_pcm16_mono(&recorded, SAMPLE_RATE);
    let mode = opts.mode.as_deref().unwrap_or("auto");

    if mode == "local" || mode == "auto" {
        if let Some(binary) = find_whisper_binary(Some(&app)) {
            if let Ok(models_dir) = whisper_models_dir(&app) {
                let preferred = opts
                    .model_id
                    .as_deref()
                    .and_then(|id| WHISPER_MODELS.iter().find(|m| m.id == id))
                    .map(|m| models_dir.join(m.filename))
                    .filter(|p| p.is_file())
                    .or_else(|| {
                        WHISPER_MODELS
                            .iter()
                            .map(|m| models_dir.join(m.filename))
                            .find(|p| p.is_file())
                    });

                if let Some(model_path) = preferred {
                    let lang = opts.language.clone().unwrap_or_else(|| "en".into());
                    let wav_clone = wav_bytes.clone();
                    let transcript = tokio::task::spawn_blocking(move || {
                        run_local_whisper(&binary, &model_path, &wav_clone, &lang)
                    })
                    .await
                    .map_err(|err| err.to_string())??;
                    return Ok(DictationStopResult {
                        transcript,
                        provider: "local-whisper".into(),
                        duration_ms,
                        sample_rate: SAMPLE_RATE,
                        audio_wav_base64: opts
                            .include_audio
                            .unwrap_or(false)
                            .then(|| base64::engine::general_purpose::STANDARD.encode(&wav_bytes)),
                    });
                }
            }
        }
        if mode == "local" {
            return Err(
                "Local Whisper requires whisper-cli on PATH and a downloaded Whisper model."
                    .into(),
            );
        }
    }

    let openai_key = opts
        .openai_api_key
        .clone()
        .filter(|k| !k.trim().is_empty())
        .or_else(|| std::env::var("OPENAI_API_KEY").ok().filter(|k| !k.trim().is_empty()));

    if (mode == "openai" || mode == "auto") && openai_key.is_some() {
        let transcript = transcribe_openai_whisper(
            &wav_bytes,
            openai_key.as_deref().unwrap_or(""),
            opts.openai_base_url.as_deref(),
            opts.language.as_deref(),
        )
        .await?;
        return Ok(DictationStopResult {
            transcript,
            provider: "openai-whisper".into(),
            duration_ms,
            sample_rate: SAMPLE_RATE,
            audio_wav_base64: opts
                .include_audio
                .unwrap_or(false)
                .then(|| base64::engine::general_purpose::STANDARD.encode(&wav_bytes)),
        });
    }

    Ok(DictationStopResult {
        transcript: String::new(),
        provider: "raw-pcm".into(),
        duration_ms,
        sample_rate: SAMPLE_RATE,
        audio_wav_base64: Some(base64::engine::general_purpose::STANDARD.encode(&wav_bytes)),
    })
}

#[tauri::command]
pub async fn voice_dictation_models(app: AppHandle) -> Result<Vec<WhisperModelInfo>, String> {
    let models_dir = whisper_models_dir(&app)?;
    let binary = find_whisper_binary(Some(&app));
    let binary_path = binary.as_ref().map(|p| p.to_string_lossy().into_owned());
    let binary_available = binary.is_some();

    Ok(WHISPER_MODELS
        .iter()
        .map(|entry| {
            let path = models_dir.join(entry.filename);
            WhisperModelInfo {
                id: entry.id.to_owned(),
                name: entry.name.to_owned(),
                filename: entry.filename.to_owned(),
                size_mb: entry.size_mb,
                download_url: entry.url.to_owned(),
                installed: path.is_file(),
                path: path.to_string_lossy().into_owned(),
                binary_available,
                binary_path: binary_path.clone(),
            }
        })
        .collect())
}

#[tauri::command]
pub async fn voice_dictation_download_model(
    app: AppHandle,
    model_id: String,
    progress: Channel<DictationDownloadProgress>,
) -> Result<WhisperModelInfo, String> {
    let entry = WHISPER_MODELS
        .iter()
        .find(|m| m.id == model_id)
        .ok_or_else(|| format!("Unknown Whisper model: {model_id}"))?;

    let models_dir = whisper_models_dir(&app)?;
    tokio::fs::create_dir_all(&models_dir)
        .await
        .map_err(|err| format!("Couldn't create models directory: {err}"))?;

    let target = models_dir.join(entry.filename);
    let partial = models_dir.join(format!("{}.part", entry.filename));

    let client = reqwest::Client::new();
    let response = client
        .get(entry.url)
        .send()
        .await
        .map_err(|err| format!("Download failed for {}: {err}", entry.id))?;
    if !response.status().is_success() {
        return Err(format!(
            "Model server returned {} for {}",
            response.status(),
            entry.id
        ));
    }

    let total_bytes = response.content_length();
    let mut file = tokio::fs::File::create(&partial)
        .await
        .map_err(|err| format!("Couldn't create model file: {err}"))?;
    let mut stream = response.bytes_stream();
    let mut downloaded_bytes: u64 = 0;

    while let Some(chunk) = stream.next().await {
        let bytes = chunk.map_err(|err| format!("Download interrupted: {err}"))?;
        file.write_all(&bytes)
            .await
            .map_err(|err| format!("Failed writing model chunk: {err}"))?;
        downloaded_bytes += bytes.len() as u64;
        let _ = progress.send(DictationDownloadProgress {
            model_id: entry.id.to_owned(),
            downloaded_bytes,
            total_bytes,
        });
    }
    file.flush()
        .await
        .map_err(|err| format!("Failed flushing model file: {err}"))?;
    drop(file);

    tokio::fs::rename(&partial, &target)
        .await
        .map_err(|err| format!("Couldn't finalize downloaded model: {err}"))?;

    let binary = find_whisper_binary(Some(&app));
    Ok(WhisperModelInfo {
        id: entry.id.to_owned(),
        name: entry.name.to_owned(),
        filename: entry.filename.to_owned(),
        size_mb: entry.size_mb,
        download_url: entry.url.to_owned(),
        installed: true,
        path: target.to_string_lossy().into_owned(),
        binary_available: binary.is_some(),
        binary_path: binary.map(|p| p.to_string_lossy().into_owned()),
    })
}

pub fn close_dictation_window(label: &str) {
    let Ok(mut guard) = session_lock().lock() else {
        return;
    };
    if guard.as_ref().is_some_and(|session| session.owner == label) {
        if let Some(session) = guard.take() {
            session.capture.stop();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_valid_16khz_mono_wav_header() {
        let wav = encode_wav_pcm16_mono(&[0, 1000, -1000, 500], 16_000);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(&wav[12..16], b"fmt ");
        assert_eq!(&wav[36..40], b"data");
        assert_eq!(wav.len(), 44 + 8);
        assert_eq!(u32::from_le_bytes(wav[24..28].try_into().unwrap()), 16_000);
        assert_eq!(u32::from_le_bytes(wav[40..44].try_into().unwrap()), 8);
    }
}
