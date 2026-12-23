//! Configurable local Whisper server adapter.
//!
//! Misty never spawns or supervises a Whisper server process itself. Instead, users point Misty
//! at their own running local Whisper server (`whisper.cpp` `/inference` or OpenAI-compatible
//! `/v1/audio/transcriptions` such as `faster-whisper-server`, `mlx-whisper`, or `speaches`),
//! or fall back to local `whisper-cli`.

use std::path::PathBuf;
use std::sync::{LazyLock, Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, Webview};

use super::dictation::{
    encode_wav_pcm16_mono, find_whisper_binary, installed_whisper_model_ids,
    resolve_installed_model_path, run_local_whisper_blocking,
};
use crate::audio::SAMPLE_RATE;

const CONFIG_FILE: &str = "whisper-server.json";
const DEFAULT_URL: &str = "http://127.0.0.1:8178";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WhisperServerConfig {
    /// "external" (user's own running Whisper server) or "cli" (local `whisper-cli` fallback).
    pub mode: String,
    /// Base URL or full endpoint URL for the running Whisper server.
    pub url: String,
    /// "auto" | "whisper_cpp" (/inference) | "openai" (/v1/audio/transcriptions).
    pub protocol: String,
    /// Model name (OpenAI-compatible `model` field or GGML model id for `whisper-cli` fallback).
    pub model: String,
    /// Spoken language code ("en", "auto", etc.).
    pub language: String,
    /// Applies to local draft dictation only, never live calls or Buddy commands.
    #[serde(default)]
    pub translate_drafts: bool,
    /// Rolling previews are opt-in and bound to one installed local draft model.
    #[serde(default)]
    pub preview_drafts: bool,
}

impl Default for WhisperServerConfig {
    fn default() -> Self {
        let env_url = std::env::var("MISTY_WHISPER_SERVER_URL")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        Self {
            mode: "external".into(),
            url: env_url.unwrap_or_else(|| DEFAULT_URL.into()),
            protocol: "auto".into(),
            model: "whisper-1".into(),
            language: "en".into(),
            translate_drafts: false,
            preview_drafts: false,
        }
    }
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct WhisperServerConfigPatch {
    pub mode: Option<String>,
    pub url: Option<String>,
    pub protocol: Option<String>,
    pub model: Option<String>,
    pub language: Option<String>,
    pub translate_drafts: Option<bool>,
    pub preview_drafts: Option<bool>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WhisperServerStatus {
    pub config: WhisperServerConfig,
    pub active_endpoint: Option<String>,
    pub cli_binary_available: bool,
    pub installed_models: Vec<String>,
    pub reachable: bool,
    pub probe_latency_ms: Option<u64>,
    pub probe_error: Option<String>,
}

static CONFIG_CACHE: LazyLock<Mutex<Option<WhisperServerConfig>>> =
    LazyLock::new(|| Mutex::new(None));
static HTTP_CLIENT: OnceLock<reqwest::Client> = OnceLock::new();

fn http_client() -> &'static reqwest::Client {
    HTTP_CLIENT.get_or_init(|| {
        let _ = rustls::crypto::ring::default_provider().install_default();
        reqwest::Client::builder()
            .connect_timeout(Duration::from_millis(350))
            .timeout(Duration::from_secs(15))
            .pool_idle_timeout(Duration::from_secs(90))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new())
    })
}

fn config_path(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|err| format!("Couldn't resolve app data directory: {err}"))?;
    Ok(dir.join(CONFIG_FILE))
}

pub(crate) fn validate_server_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Enter a Whisper server URL (for example http://127.0.0.1:8178).".into());
    }
    let parsed =
        url::Url::parse(trimmed).map_err(|err| format!("Invalid Whisper server URL: {err}"))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err("Whisper server URL must start with http:// or https://.".into());
    }
    if parsed.host_str().is_none() {
        return Err("Whisper server URL must include a host.".into());
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err("Do not embed credentials in the Whisper server URL.".into());
    }
    Ok(trimmed.trim_end_matches('/').to_string())
}

pub(crate) fn load_config(app: &AppHandle) -> WhisperServerConfig {
    if let Ok(guard) = CONFIG_CACHE.lock() {
        if let Some(cfg) = guard.as_ref() {
            return cfg.clone();
        }
    }
    let mut loaded = config_path(app)
        .ok()
        .and_then(|path| std::fs::read_to_string(path).ok())
        .and_then(|raw| serde_json::from_str::<WhisperServerConfig>(&raw).ok())
        .unwrap_or_default();
    if !matches!(loaded.mode.as_str(), "external" | "cli") {
        loaded.mode = "external".into();
    }
    if let Ok(mut guard) = CONFIG_CACHE.lock() {
        *guard = Some(loaded.clone());
    }
    loaded
}

fn save_config(app: &AppHandle, config: &WhisperServerConfig) -> Result<(), String> {
    let path = config_path(app)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|err| format!("Couldn't create config directory: {err}"))?;
    }
    let json = serde_json::to_string_pretty(config)
        .map_err(|err| format!("Couldn't serialize Whisper server config: {err}"))?;
    std::fs::write(&path, json)
        .map_err(|err| format!("Couldn't save Whisper server config: {err}"))?;
    if let Ok(mut guard) = CONFIG_CACHE.lock() {
        *guard = Some(config.clone());
    }
    Ok(())
}

fn active_base_url(config: &WhisperServerConfig) -> Option<String> {
    if config.mode != "external" {
        return None;
    }
    let trimmed = config.url.trim().trim_end_matches('/');
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

/// Returns true when an external Whisper server URL is configured, enabling 120 ms speculative
/// early transcription during the end-of-speech pause.
pub(crate) fn warm_server_enabled(app: &AppHandle) -> bool {
    active_base_url(&load_config(app)).is_some()
}

fn resolve_endpoints(base_url: &str, protocol: &str) -> Vec<(String, &'static str)> {
    let clean = base_url.trim_end_matches('/');
    if clean.ends_with("/inference") {
        return vec![(clean.to_string(), "whisper_cpp")];
    }
    if clean.ends_with("/audio/transcriptions") {
        return vec![(clean.to_string(), "openai")];
    }
    match protocol {
        "whisper_cpp" => vec![(format!("{clean}/inference"), "whisper_cpp")],
        "openai" => {
            let path = if clean.ends_with("/v1") {
                format!("{clean}/audio/transcriptions")
            } else {
                format!("{clean}/v1/audio/transcriptions")
            };
            vec![(path, "openai")]
        }
        _ => {
            let openai_path = if clean.ends_with("/v1") {
                format!("{clean}/audio/transcriptions")
            } else {
                format!("{clean}/v1/audio/transcriptions")
            };
            vec![
                (format!("{clean}/inference"), "whisper_cpp"),
                (openai_path, "openai"),
            ]
        }
    }
}

async fn post_multipart_transcription(
    endpoint: &str,
    protocol: &str,
    wav_bytes: &[u8],
    model: &str,
    language: Option<&str>,
) -> Result<Result<String, u16>, String> {
    let boundary = format!("----MistyWhisper{}", uuid::Uuid::new_v4().simple());
    let mut body = Vec::with_capacity(wav_bytes.len() + 512);

    if protocol == "openai" {
        let model_name = if model.trim().is_empty() {
            "whisper-1"
        } else {
            model.trim()
        };
        body.extend_from_slice(
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"model\"\r\n\r\n{model_name}\r\n"
            )
            .as_bytes(),
        );
    } else {
        body.extend_from_slice(
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"response_format\"\r\n\r\njson\r\n"
            )
            .as_bytes(),
        );
    }

    if let Some(lang) = language
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.eq_ignore_ascii_case("auto"))
        .and_then(|l| l.split('-').next())
    {
        body.extend_from_slice(
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"language\"\r\n\r\n{lang}\r\n"
            )
            .as_bytes(),
        );
    }

    body.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"voice.wav\"\r\nContent-Type: audio/wav\r\n\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(wav_bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());

    let response = http_client()
        .post(endpoint)
        .header(
            reqwest::header::CONTENT_TYPE,
            format!("multipart/form-data; boundary={boundary}"),
        )
        .body(body)
        .send()
        .await
        .map_err(|err| format!("Whisper server at {endpoint} unreachable: {err}"))?;

    let status = response.status();
    if status.as_u16() == 404 || status.as_u16() == 405 {
        return Ok(Err(status.as_u16()));
    }
    if !status.is_success() {
        let detail = response.text().await.unwrap_or_default();
        return Err(format!(
            "Whisper server returned {}: {}",
            status,
            detail.trim()
        ));
    }

    let raw = response
        .text()
        .await
        .map_err(|err| format!("Couldn't read Whisper server response: {err}"))?;
    let trimmed = raw.trim();
    if let Ok(payload) = serde_json::from_str::<serde_json::Value>(trimmed) {
        if let Some(text) = payload["text"].as_str() {
            return Ok(Ok(text.trim().to_owned()));
        }
    }
    Ok(Ok(trimmed.to_owned()))
}

pub(crate) async fn transcribe_wav_via_url(
    base_url: &str,
    protocol: &str,
    model: &str,
    wav_bytes: &[u8],
    language: Option<&str>,
) -> Result<(String, String), String> {
    let candidates = resolve_endpoints(base_url, protocol);
    let mut last_status = None;
    for (endpoint, proto) in candidates {
        match post_multipart_transcription(&endpoint, proto, wav_bytes, model, language).await {
            Ok(Ok(text)) => return Ok((text, format!("whisper-server:{proto}"))),
            Ok(Err(code)) => {
                last_status = Some((endpoint, code));
                continue;
            }
            Err(err) => return Err(err),
        }
    }
    if let Some((endpoint, code)) = last_status {
        Err(format!(
            "Whisper server endpoint {endpoint} returned HTTP {code}. Check the API format setting."
        ))
    } else {
        Err("No Whisper server endpoint configured.".into())
    }
}

/// Transcribe mono 16 kHz PCM samples via the user's configured Whisper server URL,
/// falling back to local `whisper-cli` if configured or available.
pub(crate) async fn transcribe_pcm_with_adapter(
    app: &AppHandle,
    samples: &[i16],
    language_override: Option<&str>,
) -> Result<(String, String), String> {
    if samples.is_empty() {
        return Ok((String::new(), "none".into()));
    }
    let config = load_config(app);
    let wav_bytes = encode_wav_pcm16_mono(samples, SAMPLE_RATE);
    let language = language_override.unwrap_or(config.language.as_str());

    if let Some(base_url) = active_base_url(&config) {
        match transcribe_wav_via_url(
            &base_url,
            &config.protocol,
            &config.model,
            &wav_bytes,
            Some(language),
        )
        .await
        {
            Ok(res) => return Ok(res),
            Err(server_err) => {
                if let (Some(binary), Some(model_path)) = (
                    find_whisper_binary(Some(app)),
                    resolve_installed_model_path(app, Some(&config.model)),
                ) {
                    let lang = language.to_string();
                    let wav_clone = wav_bytes.clone();
                    let transcript = tokio::task::spawn_blocking(move || {
                        run_local_whisper_blocking(&binary, &model_path, &wav_clone, &lang)
                    })
                    .await
                    .map_err(|err| err.to_string())??;
                    return Ok((transcript, "whisper-cli".into()));
                }
                return Err(server_err);
            }
        }
    }

    if let (Some(binary), Some(model_path)) = (
        find_whisper_binary(Some(app)),
        resolve_installed_model_path(app, Some(&config.model)),
    ) {
        let lang = language.to_string();
        let transcript = tokio::task::spawn_blocking(move || {
            run_local_whisper_blocking(&binary, &model_path, &wav_bytes, &lang)
        })
        .await
        .map_err(|err| err.to_string())??;
        return Ok((transcript, "whisper-cli".into()));
    }

    Err(
        "Voice requires your own running Whisper server (Settings → Agents → Buddy → Whisper server URL) or whisper-cli with a downloaded Whisper model."
            .into(),
    )
}

async fn probe_endpoint(base_url: &str) -> (bool, Option<u64>, Option<String>) {
    let clean = base_url.trim_end_matches('/');
    let root = clean
        .strip_suffix("/v1/audio/transcriptions")
        .or_else(|| clean.strip_suffix("/audio/transcriptions"))
        .or_else(|| clean.strip_suffix("/inference"))
        .unwrap_or(clean);

    let t0 = Instant::now();
    for path in ["/health", "/v1/models", "/"] {
        let url = format!("{root}{path}");
        match http_client().get(&url).send().await {
            Ok(resp) => {
                let ms = t0.elapsed().as_millis() as u64;
                if resp.status().is_success()
                    || resp.status().as_u16() == 404
                    || resp.status().as_u16() == 405
                {
                    return (true, Some(ms), None);
                }
            }
            Err(err) => {
                if path == "/" {
                    return (false, None, Some(format!("Couldn't reach {root}: {err}")));
                }
            }
        }
    }
    (false, None, Some(format!("Couldn't reach {root}.")))
}

async fn build_status(app: &AppHandle, probe: bool) -> WhisperServerStatus {
    let config = load_config(app);
    let active_endpoint = active_base_url(&config);
    let (reachable, probe_latency_ms, probe_error) = match (probe, active_endpoint.as_deref()) {
        (true, Some(url)) => probe_endpoint(url).await,
        _ => (false, None, None),
    };
    WhisperServerStatus {
        config,
        active_endpoint,
        cli_binary_available: find_whisper_binary(Some(app)).is_some(),
        installed_models: installed_whisper_model_ids(app),
        reachable,
        probe_latency_ms,
        probe_error,
    }
}

fn check_allowed_window(webview: &Webview) -> Result<(), String> {
    let label = webview.label();
    #[cfg(any(target_os = "macos", windows))]
    let from_buddy = label == crate::buddy::bar::LABEL;
    #[cfg(not(any(target_os = "macos", windows)))]
    let from_buddy = false;
    if crate::browser::app_windows::is_person_window(label) || from_buddy {
        Ok(())
    } else {
        Err("Only Misty windows can configure Whisper server.".into())
    }
}

#[tauri::command]
pub async fn voice_whisper_server_status(
    app: AppHandle,
    webview: Webview,
    probe: Option<bool>,
) -> Result<WhisperServerStatus, String> {
    check_allowed_window(&webview)?;
    Ok(build_status(&app, probe.unwrap_or(false)).await)
}

#[tauri::command]
pub async fn voice_whisper_server_configure(
    app: AppHandle,
    webview: Webview,
    patch: WhisperServerConfigPatch,
) -> Result<WhisperServerStatus, String> {
    check_allowed_window(&webview)?;
    let mut cfg = load_config(&app);
    let previous_model = cfg.model.clone();

    if let Some(mode) = patch.mode {
        if !matches!(mode.as_str(), "external" | "cli") {
            return Err(format!("Unsupported Whisper mode \"{mode}\"."));
        }
        cfg.mode = mode;
    }
    if let Some(url) = patch.url {
        cfg.url = validate_server_url(&url)?;
    }
    if let Some(protocol) = patch.protocol {
        if !matches!(protocol.as_str(), "auto" | "whisper_cpp" | "openai") {
            return Err(format!("Unsupported Whisper API format \"{protocol}\"."));
        }
        cfg.protocol = protocol;
    }
    if let Some(model) = patch.model {
        let trimmed = model.trim();
        if !trimmed.is_empty() {
            cfg.model = trimmed.chars().take(128).collect();
        }
    }
    if let Some(language) = patch.language {
        let trimmed = language.trim();
        if !trimmed.is_empty() {
            cfg.language = trimmed.chars().take(16).collect();
        }
    }

    if let Some(translate) = patch.translate_drafts {
        if translate && (cfg.mode != "cli" || !super::dictation::multilingual(&cfg.model)) {
            return Err("Choose a local multilingual model to translate drafts.".into());
        }
        cfg.translate_drafts = translate;
    }
    if cfg.mode != "cli" || !super::dictation::multilingual(&cfg.model) {
        cfg.translate_drafts = false;
    }
    if cfg.mode != "cli" || cfg.model != previous_model {
        cfg.preview_drafts = false;
    }
    if let Some(preview) = patch.preview_drafts {
        if preview
            && (cfg.mode != "cli"
                || !installed_whisper_model_ids(&app).contains(&cfg.model)
                || find_whisper_binary(Some(&app)).is_none())
        {
            return Err("Select an installed local model for draft previews.".into());
        }
        cfg.preview_drafts = preview;
    }
    save_config(&app, &cfg)?;
    Ok(build_status(&app, cfg.mode == "external").await)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn existing_transcription_preferences_do_not_enable_translation() {
        let config: WhisperServerConfig = serde_json::from_value(serde_json::json!({
            "mode":"cli", "model":"ggml-small.en", "language":"en", "url":"", "protocol":"auto"
        }))
        .unwrap();
        assert!(!config.translate_drafts);
        assert!(!config.preview_drafts);
    }
    use axum::{routing::post, Router};

    #[test]
    fn validates_and_rejects_bad_urls() {
        assert_eq!(
            validate_server_url("http://127.0.0.1:8178/").unwrap(),
            "http://127.0.0.1:8178"
        );
        assert!(validate_server_url("file:///etc/passwd").is_err());
        assert!(validate_server_url("http://user:pass@127.0.0.1:8178").is_err());
        assert!(validate_server_url("").is_err());
    }

    #[test]
    fn resolves_whisper_cpp_and_openai_endpoints() {
        assert_eq!(
            resolve_endpoints("http://127.0.0.1:8178", "auto"),
            vec![
                ("http://127.0.0.1:8178/inference".into(), "whisper_cpp"),
                (
                    "http://127.0.0.1:8178/v1/audio/transcriptions".into(),
                    "openai"
                ),
            ]
        );
        assert_eq!(
            resolve_endpoints("http://127.0.0.1:8000/v1", "openai"),
            vec![(
                "http://127.0.0.1:8000/v1/audio/transcriptions".into(),
                "openai"
            )]
        );
        assert_eq!(
            resolve_endpoints("http://127.0.0.1:8178/inference", "auto"),
            vec![("http://127.0.0.1:8178/inference".into(), "whisper_cpp")]
        );
    }

    #[tokio::test]
    async fn adapter_auto_detects_both_whisper_cpp_and_openai_servers() {
        let wav = encode_wav_pcm16_mono(&vec![0i16; 320], SAMPLE_RATE);

        let app_cpp = Router::new().route(
            "/inference",
            post(|| async {
                (
                    [(axum::http::header::CONTENT_TYPE, "application/json")],
                    r#"{"text":"scroll down"}"#,
                )
            }),
        );
        let listener_cpp = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr_cpp = listener_cpp.local_addr().unwrap();
        let handle_cpp = tokio::spawn(async move {
            let _ = axum::serve(listener_cpp, app_cpp).await;
        });

        let t0 = Instant::now();
        let (text, proto) = transcribe_wav_via_url(
            &format!("http://{addr_cpp}"),
            "auto",
            "base.en",
            &wav,
            Some("en"),
        )
        .await
        .unwrap();
        let rtt_cpp = t0.elapsed().as_millis();
        assert_eq!(text, "scroll down");
        assert_eq!(proto, "whisper-server:whisper_cpp");
        handle_cpp.abort();

        let app_oai = Router::new().route(
            "/v1/audio/transcriptions",
            post(|| async {
                (
                    [(axum::http::header::CONTENT_TYPE, "application/json")],
                    r#"{"text":"point to the mute button"}"#,
                )
            }),
        );
        let listener_oai = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr_oai = listener_oai.local_addr().unwrap();
        let handle_oai = tokio::spawn(async move {
            let _ = axum::serve(listener_oai, app_oai).await;
        });

        let (text2, proto2) = transcribe_wav_via_url(
            &format!("http://{addr_oai}"),
            "auto",
            "whisper-1",
            &wav,
            Some("en"),
        )
        .await
        .unwrap();
        assert_eq!(text2, "point to the mute button");
        assert_eq!(proto2, "whisper-server:openai");
        handle_oai.abort();

        eprintln!("[bench] whisper_server loopback adapter RTT: {rtt_cpp} ms");
    }
}
