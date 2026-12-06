//! Getting something from Misty's registry (an app's bundle, a tool): a download from the maker's
//! pinned release or the registry's mirror, its SHA-256 checked as it arrives, and an archive
//! unpacked with the system's own tar.
use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use sha2::{Digest as _, Sha256};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(20);
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(3600);

pub(crate) const PAUSED: &str = "The download is paused.";
pub(crate) const STOPPED: &str = "The download was stopped.";

const RUN: u8 = 0;
const PAUSE: u8 = 1;
const STOP: u8 = 2;

#[derive(Default)]
pub(crate) struct Control(AtomicU8);

impl Control {
    fn asked(&self) -> u8 {
        self.0.load(Ordering::Relaxed)
    }

    pub(crate) fn wants_pause(&self) -> bool {
        self.asked() == PAUSE
    }

    pub(crate) fn wants_stop(&self) -> bool {
        self.asked() == STOP
    }
}

static CONTROLS: LazyLock<Mutex<HashMap<String, Arc<Control>>>> = LazyLock::new(Default::default);

pub(crate) fn begin(key: &str) -> Arc<Control> {
    let control = Arc::new(Control::default());
    if let Ok(mut controls) = CONTROLS.lock() {
        controls.insert(key.to_owned(), Arc::clone(&control));
    }
    control
}

pub(crate) fn end(key: &str) {
    if let Ok(mut controls) = CONTROLS.lock() {
        controls.remove(key);
    }
}

fn ask(key: &str, wanted: u8) -> bool {
    let Ok(controls) = CONTROLS.lock() else {
        return false;
    };
    match controls.get(key) {
        Some(control) => {
            control.0.store(wanted, Ordering::Relaxed);
            true
        }
        None => false,
    }
}

pub(crate) fn pause(key: &str) -> bool {
    ask(key, PAUSE)
}

pub(crate) fn stop(key: &str) -> bool {
    ask(key, STOP)
}

fn hash_of(path: &Path, hasher: &mut Sha256) -> Result<u64, String> {
    use std::io::Read;
    let mut file = file_access::fs::File::open(path).map_err(|error| error.to_string())?;
    let mut buffer = vec![0u8; 1 << 20];
    let mut read: u64 = 0;
    loop {
        let count = file.read(&mut buffer).map_err(|error| error.to_string())?;
        if count == 0 {
            return Ok(read);
        }
        hasher.update(&buffer[..count]);
        read += count as u64;
    }
}

pub(crate) async fn download_to(
    url: &str,
    path: &Path,
    expected: u64,
    progress: &impl Fn(u64, u64),
    control: Option<&Control>,
) -> Result<String, String> {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let client = crate::engine_config::proxy::apply_to_client(
        reqwest::Client::builder()
            .user_agent(concat!("Misty/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(CONNECT_TIMEOUT)
            .timeout(DOWNLOAD_TIMEOUT),
    )
    .build()
    .map_err(|error| error.to_string())?;
    let mut hasher = Sha256::new();
    let mut kept = 0u64;
    if file_access::fs::is_file(path) {
        kept = hash_of(path, &mut hasher)?;
        if kept >= expected.max(1) {
            hasher = Sha256::new();
            kept = 0;
        }
    }
    let mut request = client.get(url);
    if kept > 0 {
        request = request.header(reqwest::header::RANGE, format!("bytes={kept}-"));
    }
    let mut response = request
        .send()
        .await
        .map_err(|_| "Misty couldn't reach where the model is kept. Try again.".to_string())?;
    if !response.status().is_success() {
        return Err(format!(
            "The model's download answered {}.",
            response.status()
        ));
    }
    let resumed = kept > 0 && response.status() == reqwest::StatusCode::PARTIAL_CONTENT;
    if !resumed {
        hasher = Sha256::new();
        kept = 0;
    }
    let total = response
        .content_length()
        .map(|length| length + kept)
        .unwrap_or(expected);
    let mut file = if resumed {
        file_access::fs::OpenOptions::new()
            .append(true)
            .open(path)
            .map_err(|error| error.to_string())?
    } else {
        file_access::fs::File::create(path).map_err(|error| error.to_string())?
    };
    let mut received: u64 = kept;
    let mut last = Instant::now();
    progress(received, total);
    loop {
        match control.map(Control::asked).unwrap_or(RUN) {
            PAUSE => {
                file.flush().map_err(|error| error.to_string())?;
                return Err(PAUSED.into());
            }
            STOP => {
                drop(file);
                let _ = file_access::fs::remove_file(path);
                return Err(STOPPED.into());
            }
            _ => {}
        }
        let Some(chunk) = response
            .chunk()
            .await
            .map_err(|_| "The download stopped. Try again.".to_string())?
        else {
            break;
        };
        hasher.update(&chunk);
        file.write_all(&chunk).map_err(|error| error.to_string())?;
        received += chunk.len() as u64;
        if last.elapsed() >= Duration::from_millis(250) {
            last = Instant::now();
            progress(received, total);
        }
        if received > expected.saturating_mul(2).max(1024) {
            return Err("The download is larger than the model should be.".into());
        }
    }
    file.flush().map_err(|error| error.to_string())?;
    progress(received, total);
    Ok(hex::encode(hasher.finalize()))
}

pub(crate) async fn unpack(archive: &Path, into: &Path) -> Result<(), String> {
    let mut command = tokio::process::Command::new(system_tar());
    command.arg("-xf").arg(archive).arg("-C").arg(into);
    command.kill_on_drop(true);
    let output = tokio::time::timeout(Duration::from_secs(900), command.output())
        .await
        .map_err(|_| "Unpacking the model took too long.".to_string())?
        .map_err(|_| "Misty couldn't unpack the model.".to_string())?;
    if output.status.success() {
        Ok(())
    } else {
        Err("Misty couldn't unpack the model.".into())
    }
}

#[allow(
    clippy::disallowed_methods,
    reason = "finds the system's own tar program, which lives outside the gate"
)]
fn system_tar() -> PathBuf {
    if cfg!(windows) {
        let root = std::env::var("SystemRoot")
            .ok()
            .filter(|root| !root.trim().is_empty())
            .unwrap_or_else(|| "C:\\Windows".to_string());
        return PathBuf::from(root).join("System32").join("tar.exe");
    }
    for candidate in ["/usr/bin/tar", "/bin/tar"] {
        if Path::new(candidate).is_file() {
            return PathBuf::from(candidate);
        }
    }
    PathBuf::from("tar")
}

#[cfg(test)]
#[path = "download_tests.rs"]
mod install_tests;
