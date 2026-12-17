// Adapted from T3 apps/server/src/speech/{stream,SpeechService}.ts.
// MIT © 2026 T3 Tools Inc. One viewer owns a monotonically revised preview.
// Only explicit finish can return the full text for insertion into the draft.
use super::{
    catalog, encode_wav_pcm16_mono, find_whisper_binary, local_speech_options, session_lock,
    whisper_models_dir, DictationStopOptions, DictationStopResult, MAX_RECORDING_SAMPLES,
    SAMPLE_RATE,
};
use crate::voice::whisper_server::{load_config, WhisperServerConfig};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    path::{Path, PathBuf},
    process::Stdio,
    sync::{Arc, Mutex},
    time::Duration,
};
use tauri::{ipc::Channel, AppHandle};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    sync::oneshot,
    time::timeout,
};

const RATE: usize = SAMPLE_RATE as usize;
const STEP: usize = RATE * 2;
const WINDOW: usize = RATE * 12;
const INVALID: &str =
    "Select an installed local model and enable draft previews in Voice settings.";
const UNAVAILABLE: &str =
    "Local transcription is unavailable. Check the selected model and whisper-cli.";
const OWNER: &str = "Only the active draft can finish this dictation.";

// Verifying a model can outlast its editor. Reserve the caller's nonce
// before awaiting any file IO, and revoke it on cancellation or window close.
static PENDING: Mutex<Option<Arc<Lease>>> = Mutex::new(None);

// An internal identity keeps a delayed verification, watchdog or cancelled
// final from claiming or closing another request with the same client nonce.
pub(super) struct Lease {
    owner: String,
    id: String,
    cancelled: tokio::sync::Notify,
}

pub(super) struct Reservation(Arc<Lease>);

pub(super) fn has_pending() -> bool {
    PENDING.lock().map_or(true, |slot| slot.is_some())
}

pub(super) fn reserve(owner: &str, id: Option<&str>) -> Result<Reservation, String> {
    let id = id.filter(|s| s.len() == 36).ok_or(OWNER)?;
    // Always take the session lock before PENDING, including on stop/close.
    let current = session_lock().lock().map_err(|_| OWNER)?;
    let mut slot = PENDING.lock().map_err(|_| OWNER)?;
    if current.is_some() || slot.is_some() {
        return Err("Another dictation is active.".into());
    }
    let lease = Arc::new(Lease {
        owner: owner.into(),
        id: id.into(),
        cancelled: tokio::sync::Notify::new(),
    });
    *slot = Some(lease.clone());
    Ok(Reservation(lease))
}

pub(super) fn revoke_pending(owner: &str, id: Option<&str>) -> bool {
    if let Ok(mut pending) = PENDING.lock() {
        if let Some(lease) =
            pending.take_if(|lease| lease.owner == owner && id.is_none_or(|id| id == lease.id))
        {
            lease.cancelled.notify_one();
            return true;
        }
    }
    false
}

impl Reservation {
    fn take(&self) -> Option<Arc<Lease>> {
        PENDING
            .lock()
            .ok()?
            .take_if(|lease| Arc::ptr_eq(lease, &self.0))
    }

    pub(super) fn claim(self) -> Result<Arc<Lease>, String> {
        self.take().ok_or_else(|| OWNER.into())
    }
}

impl Drop for Reservation {
    fn drop(&mut self) {
        let _ = self.take();
    }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Update {
    session_id: String,
    revision: u32,
    text: String,
}

#[derive(Clone)]
pub(super) struct Engine {
    binary: PathBuf,
    model: PathBuf,
    language: String,
    translate: bool,
}

fn matches(config: &WhisperServerConfig, opts: &DictationStopOptions) -> bool {
    config.mode == "cli"
        && config.preview_drafts
        && opts.mode.as_deref() == Some("local")
        && opts.model_id.as_deref() == Some(&config.model)
        && opts.translate_to_english.unwrap_or(false) == config.translate_drafts
        && opts.openai_api_key.is_none()
        && opts.openai_base_url.is_none()
        && !opts.include_audio.unwrap_or(false)
        && opts.preview_id.as_ref().is_some_and(|id| {
            id.len() == 36
                && uuid::Uuid::parse_str(id)
                    .is_ok_and(|uuid| uuid.get_version_num() == 4 && uuid.to_string() == *id)
        })
}

async fn verify(model: &Path, entry: &catalog::ModelCatalogEntry) -> Result<(), String> {
    let metadata = tokio::fs::symlink_metadata(model)
        .await
        .map_err(|_| INVALID)?;
    if !metadata.is_file() || metadata.len() != entry.bytes {
        return Err(INVALID.into());
    }
    let mut file = tokio::fs::File::open(model)
        .await
        .map_err(|_| INVALID)?
        .take(entry.bytes + 1);
    let mut hash = Sha256::new();
    let mut size = 0u64;
    let mut chunk = vec![0; 256 * 1024];
    loop {
        let n = file.read(&mut chunk).await.map_err(|_| INVALID)?;
        if n == 0 {
            break;
        }
        hash.update(&chunk[..n]);
        size += n as u64;
    }
    catalog::verify_download(entry, size, hash)
}

pub(super) async fn prepare(
    app: &AppHandle,
    opts: &DictationStopOptions,
    reservation: &Reservation,
) -> Result<Engine, String> {
    let config = load_config(app);
    if !matches(&config, opts) {
        return Err(INVALID.into());
    }
    let entry = catalog::WHISPER_MODELS
        .iter()
        .find(|m| m.id == config.model)
        .ok_or(INVALID)?;
    let binary = find_whisper_binary(Some(app))
        .filter(|p| p.is_absolute())
        .ok_or(INVALID)?;
    let model = whisper_models_dir(app)?.join(entry.filename);
    let language = opts.language.clone().unwrap_or_else(|| "en".into());
    local_speech_options(&model, &language, config.translate_drafts)?;
    tokio::select! {
        biased;
        _ = reservation.0.cancelled.notified() => return Err(OWNER.into()),
        result = verify(&model, entry) => result?,
    }
    if config != load_config(app) {
        return Err(INVALID.into());
    }
    Ok(Engine {
        binary,
        model,
        language,
        translate: config.translate_drafts,
    })
}

fn clean_output(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes)
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('['))
        .collect::<Vec<_>>()
        .join(" ")
}

// Use the binary's WAV stdin mode. Do not invoke the configured HTTP adapter,
// expose samples to the webview, create temporary recordings or log transcripts.
async fn infer(engine: &Engine, samples: &[i16], budget: Duration) -> Result<String, String> {
    const LIMIT: u64 = 64 * 1024;
    let wav = encode_wav_pcm16_mono(samples, SAMPLE_RATE);
    let mut child = tokio::process::Command::new(&engine.binary)
        .arg("-m")
        .arg(&engine.model)
        .args(["-f", "-", "--no-prints"])
        .args(local_speech_options(
            &engine.model,
            &engine.language,
            engine.translate,
        )?)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .map_err(|_| UNAVAILABLE)?;
    let mut input = child.stdin.take().ok_or(UNAVAILABLE)?;
    let mut output = child.stdout.take().ok_or(UNAVAILABLE)?.take(LIMIT + 1);
    timeout(budget, async {
        let mut bytes = Vec::new();
        tokio::try_join!(
            async move {
                input.write_all(&wav).await?;
                input.shutdown().await
            },
            output.read_to_end(&mut bytes)
        )
        .map_err(|_| UNAVAILABLE)?;
        if bytes.len() as u64 > LIMIT || !child.wait().await.map_err(|_| UNAVAILABLE)?.success() {
            return Err(UNAVAILABLE.into());
        }
        Ok(clean_output(&bytes))
    })
    .await
    .map_err(|_| UNAVAILABLE)?
}

fn next(samples: &[i16], cursor: &mut usize) -> Option<Vec<i16>> {
    if samples.len() < *cursor + STEP {
        return None;
    }
    let fresh = &samples[*cursor..];
    *cursor = samples.len();
    // Avoid file/model work on digital silence. Never drop samples from the
    // final pass, which uses the entire original recording.
    if !fresh.iter().any(|v| v.unsigned_abs() >= 128) {
        return None;
    }
    Some(samples[samples.len().saturating_sub(WINDOW)..].to_vec())
}

pub(super) struct Active {
    lease: Arc<Lease>,
    engine: Engine,
    reader: tokio::task::JoinHandle<()>,
    watchdog: tokio::task::JoinHandle<()>,
    finishing: Option<oneshot::Sender<()>>,
}

impl Drop for Active {
    fn drop(&mut self) {
        self.reader.abort();
        self.watchdog.abort();
    }
}

impl Active {
    pub(super) fn start(
        lease: Arc<Lease>,
        engine: Engine,
        samples: Arc<Mutex<Vec<i16>>>,
        channel: Channel<Update>,
    ) -> Self {
        let deadline = lease.clone();
        let watchdog = tokio::spawn(async move {
            // A suspended page cannot hold the microphone indefinitely.
            tokio::time::sleep(Duration::from_secs(305)).await;
            release(&deadline);
        });
        let model = engine.clone();
        let session = lease.clone();
        let reader = tokio::spawn(async move {
            let mut cursor = 0;
            let mut previous = String::new();
            let mut revision = 0;
            loop {
                tokio::time::sleep(Duration::from_secs(2)).await;
                let pcm = samples.lock().ok().and_then(|all| next(&all, &mut cursor));
                if let Some(pcm) = pcm {
                    let Ok(text) = infer(&model, &pcm, Duration::from_secs(15)).await else {
                        break;
                    };
                    if !text.is_empty() && text != previous {
                        revision += 1;
                        if channel
                            .send(Update {
                                session_id: session.id.clone(),
                                revision,
                                text: text.clone(),
                            })
                            .is_err()
                        {
                            release(&session);
                            return;
                        }
                        previous = text;
                    }
                }
                if cursor >= MAX_RECORDING_SAMPLES {
                    break;
                }
            }
        });
        Self {
            lease,
            engine,
            reader,
            watchdog,
            finishing: None,
        }
    }
}

fn release(lease: &Arc<Lease>) {
    if let Ok(mut guard) = session_lock().lock() {
        if guard.as_ref().is_some_and(|s| {
            s.owner == lease.owner
                && s.preview
                    .as_ref()
                    .is_some_and(|active| Arc::ptr_eq(&active.lease, lease))
        }) {
            guard.take();
        }
    }
}

pub(super) async fn stop(
    owner: &str,
    opts: &DictationStopOptions,
) -> Result<DictationStopResult, String> {
    let id = opts.preview_id.as_deref().ok_or(OWNER)?;
    let (capture, samples, engine, lease, mut cancelled) = {
        let mut guard = session_lock().lock().map_err(|_| OWNER)?;
        if opts.mode.as_deref() == Some("discard") && revoke_pending(owner, Some(id)) {
            return Ok(DictationStopResult {
                transcript: String::new(),
                provider: "none".into(),
                duration_ms: 0,
                sample_rate: SAMPLE_RATE,
                audio_wav_base64: None,
            });
        }
        let session = guard.as_mut().filter(|s| s.owner == owner).ok_or(OWNER)?;
        let active = session
            .preview
            .as_mut()
            .filter(|p| p.lease.id == id)
            .ok_or(OWNER)?;
        if opts.mode.as_deref() == Some("discard") {
            guard.take();
            return Ok(DictationStopResult {
                transcript: String::new(),
                provider: "none".into(),
                duration_ms: 0,
                sample_rate: SAMPLE_RATE,
                audio_wav_base64: None,
            });
        }
        if opts.mode.as_deref() != Some("local")
            || active.finishing.is_some()
            || opts.include_audio.unwrap_or(false)
            || opts.openai_api_key.is_some()
            || opts.openai_base_url.is_some()
        {
            return Err(OWNER.into());
        }
        let capture = session.capture.take().ok_or(OWNER)?;
        let (cancel, cancelled) = oneshot::channel();
        active.finishing = Some(cancel);
        active.reader.abort();
        active.watchdog.abort();
        (
            capture,
            session.samples.clone(),
            active.engine.clone(),
            active.lease.clone(),
            cancelled,
        )
    };
    capture.stop();
    let recorded = samples.lock().map(|all| all.clone()).unwrap_or_default();
    let result = if recorded.is_empty() {
        Ok(String::new())
    } else {
        tokio::select! {
            biased;
            _ = &mut cancelled => Err(OWNER.to_owned()),
            result = infer(&engine, &recorded, Duration::from_secs(120)) => result,
        }
    };
    release(&lease);
    Ok(DictationStopResult {
        transcript: result?,
        provider: "local-whisper".into(),
        duration_ms: recorded.len() as u64 * 1000 / SAMPLE_RATE as u64,
        sample_rate: SAMPLE_RATE,
        audio_wav_base64: None,
    })
}

#[cfg(test)]
mod tests;
