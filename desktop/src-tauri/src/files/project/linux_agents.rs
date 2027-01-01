//! Where Misty's program for Linux servers comes from, checked against the SHA-256 this copy of Misty knows.
//!
//! A development build uses what `scripts/linux_agents.sh program` made. A released one carries only the checksums,
//! from `build.rs`, and downloads the file from the release with the same version.

use std::path::{Path, PathBuf};
use std::time::Duration;

use sha2::{Digest as _, Sha256};

const RELEASES: &str = "https://github.com/misty-org/misty/releases/download";
const LARGEST: u64 = 512 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Cpu {
    X86_64,
    Aarch64,
}

impl Cpu {
    /// From what `uname -m` says.
    pub(super) fn named(machine: &str) -> Option<Self> {
        match machine {
            "x86_64" | "amd64" => Some(Self::X86_64),
            "aarch64" | "arm64" => Some(Self::Aarch64),
            _ => None,
        }
    }

    fn file(self) -> &'static str {
        match self {
            Self::X86_64 => "misty-agents-linux-x86_64",
            Self::Aarch64 => "misty-agents-linux-aarch64",
        }
    }

    fn released(self) -> Option<&'static str> {
        match self {
            Self::X86_64 => option_env!("MISTY_LINUX_AGENTS_X86_64_SHA256"),
            Self::Aarch64 => option_env!("MISTY_LINUX_AGENTS_AARCH64_SHA256"),
        }
        .filter(|sum| !sum.is_empty())
    }
}

#[derive(Debug, Clone)]
pub(super) struct Program {
    cpu: Cpu,
    pub(super) sha256: String,
    /// A development build's own file.
    built: Option<PathBuf>,
}

#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "reads and keeps only Misty's own program"
)]
fn sum_of(path: &Path) -> std::io::Result<String> {
    let mut hash = Sha256::new();
    std::io::copy(&mut std::fs::File::open(path)?, &mut hash)?;
    Ok(hex::encode(hash.finalize()))
}

fn built_here(cpu: Cpu) -> Option<PathBuf> {
    if !cfg!(debug_assertions) {
        return None;
    }
    let folder = std::env::var_os("MISTY_LINUX_AGENTS_DIR").map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("target/linux-agents"),
        PathBuf::from,
    );
    Some(folder.join(cpu.file()))
}

/// The program for that kind of server, or why this copy of Misty has none.
pub(super) fn find(cpu: Cpu) -> Result<Program, String> {
    if let Some(built) = built_here(cpu).filter(|path| path.is_file()) {
        let sha256 = sum_of(&built).map_err(|error| error.to_string())?;
        return Ok(Program {
            cpu,
            sha256,
            built: Some(built),
        });
    }
    if let Some(sum) = cpu.released() {
        return Ok(Program {
            cpu,
            sha256: sum.to_owned(),
            built: None,
        });
    }
    Err(if cfg!(debug_assertions) {
        "This development build of Misty has no program for that server yet. Run `bash scripts/linux_agents.sh program`, then try again.".into()
    } else {
        "This version of Misty came without its program for Linux servers. Update Misty, then try again.".into()
    })
}

impl Program {
    /// The checked file on this computer, downloaded once.
    pub(super) async fn file(&self) -> Result<PathBuf, String> {
        if let Some(built) = &self.built {
            return Ok(built.clone());
        }
        let folder = misty_core::protocol::paths::misty_root()
            .ok_or("Misty has no folder on this computer.")?
            .join("shared/linux-agents");
        let kept = folder.join(&self.sha256);
        let checked = kept.clone();
        let sum = tokio::task::spawn_blocking(move || sum_of(&checked).ok())
            .await
            .map_err(|error| error.to_string())?;
        if sum.as_deref() == Some(self.sha256.as_str()) {
            return Ok(kept);
        }
        let url = format!(
            "{RELEASES}/v{}/{}",
            env!("CARGO_PKG_VERSION"),
            self.cpu.file()
        );
        download(&url, &self.sha256, &folder, &kept).await?;
        Ok(kept)
    }
}

#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "reads and keeps only Misty's own program"
)]
async fn download(url: &str, sha256: &str, folder: &Path, kept: &Path) -> Result<(), String> {
    use futures_util::StreamExt as _;
    use tokio::io::AsyncWriteExt as _;
    let failed = |why: String| {
        format!("Misty\u{2019}s program for that server didn\u{2019}t download: {why}")
    };
    let client = crate::config::proxy::apply_to_client(
        reqwest::Client::builder()
            .user_agent("Misty")
            .https_only(!cfg!(test))
            .connect_timeout(Duration::from_secs(20))
            .read_timeout(Duration::from_secs(60)),
    )
    .build()
    .map_err(|error| failed(error.to_string()))?;
    let answer = client
        .get(url)
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(|error| failed(error.without_url().to_string()))?;
    tokio::fs::create_dir_all(folder)
        .await
        .map_err(|error| failed(error.to_string()))?;
    let part = folder.join(format!("{}.part", uuid::Uuid::new_v4()));
    let written = async {
        let mut file = tokio::fs::File::create(&part)
            .await
            .map_err(|error| failed(error.to_string()))?;
        let (mut hash, mut size) = (Sha256::new(), 0_u64);
        let mut body = answer.bytes_stream();
        while let Some(piece) = body.next().await {
            let piece = piece.map_err(|error| failed(error.without_url().to_string()))?;
            size += piece.len() as u64;
            if size > LARGEST {
                return Err(failed("it is too large.".into()));
            }
            hash.update(&piece);
            file.write_all(&piece)
                .await
                .map_err(|error| failed(error.to_string()))?;
        }
        file.sync_all()
            .await
            .map_err(|error| failed(error.to_string()))?;
        if hex::encode(hash.finalize()) != sha256 {
            return Err(failed(
                "it isn\u{2019}t the file this version of Misty expects.".into(),
            ));
        }
        tokio::fs::rename(&part, kept)
            .await
            .map_err(|error| failed(error.to_string()))
    }
    .await;
    if written.is_err() {
        let _ = tokio::fs::remove_file(&part).await;
    }
    written
}

#[cfg(test)]
#[allow(clippy::disallowed_methods, clippy::disallowed_types)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

    async fn serve(body: &'static str) -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            let _ = stream.read(&mut [0_u8; 4096]).await;
            let head = format!("HTTP/1.1 200 OK\r\ncontent-length: {}\r\n\r\n", body.len());
            stream.write_all(head.as_bytes()).await.unwrap();
            stream.write_all(body.as_bytes()).await.unwrap();
        });
        format!("http://{address}/misty-agents")
    }

    #[tokio::test]
    async fn only_the_expected_file_is_kept() {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let dir = tempfile::tempdir().unwrap();
        let kept = dir.path().join("kept");
        let sum = hex::encode(Sha256::digest("the program"));
        let wrong = download(&serve("something else").await, &sum, dir.path(), &kept).await;
        assert!(wrong.unwrap_err().contains("expects"));
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
        download(&serve("the program").await, &sum, dir.path(), &kept)
            .await
            .unwrap();
        assert_eq!(std::fs::read_to_string(&kept).unwrap(), "the program");
        assert_eq!(sum_of(&kept).unwrap(), sum);
    }

    #[test]
    fn a_server_gets_the_build_for_its_own_processor() {
        assert_eq!(Cpu::named("amd64"), Some(Cpu::X86_64));
        assert_eq!(Cpu::named("aarch64"), Some(Cpu::Aarch64));
        assert_eq!(Cpu::named("armv7l"), None);
    }
}
