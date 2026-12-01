//! Getting a model from Misty's registry, for every kind it lists (hearing models, text and picture
//! models): a download from the maker's pinned release or the registry's mirror, its SHA-256 checked
//! as it arrives, and an archive unpacked with the system's own tar.
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use sha2::{Digest as _, Sha256};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(20);
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(3600);

pub(crate) async fn download_to(
    url: &str,
    path: &Path,
    expected: u64,
    progress: &impl Fn(u64, u64),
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
    let mut response = client
        .get(url)
        .send()
        .await
        .map_err(|_| "Misty couldn't reach where the model is kept. Try again.".to_string())?;
    if !response.status().is_success() {
        return Err(format!(
            "The model's download answered {}.",
            response.status()
        ));
    }
    let total = response.content_length().unwrap_or(expected);
    let mut file = file_access::fs::File::create(path).map_err(|error| error.to_string())?;
    let mut hasher = Sha256::new();
    let mut received: u64 = 0;
    let mut last = Instant::now();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| "The download stopped. Try again.".to_string())?
    {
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
#[path = "install_tests.rs"]
mod install_tests;
