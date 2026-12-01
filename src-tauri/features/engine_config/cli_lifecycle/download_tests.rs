#![allow(clippy::disallowed_methods, clippy::disallowed_types)]

use super::downloads::{self, Checksum, Hasher};
use super::maker_builds::{self, Target};
use super::node_runtime::{self, NODE_VERSION};

const FIXTURE: &[u8] = b"Misty checks every download.\n";
const FIXTURE_SHA256: &str = "aa131f23e45aaf3ea47b871577874cce99fc1e1e30d9c86f2e6f364491fd75c9";
const FIXTURE_SHA512: &str = "d16151b05acf9b41e518b5ef0be7c72c15b0400b6a0a07267e3ab965ce214afd494372da38736c6a536bbf3fc568b64814bf58bf9b6322d13f5b7cdb695a83fb";

#[test]
fn downloads_are_kept_only_when_they_match_the_published_checksum() {
    let dir = std::env::temp_dir().join(format!("misty-checksum-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("fixture.bin");
    std::fs::write(&file, FIXTURE).unwrap();

    let sha256 = Checksum::sha256_hex(FIXTURE_SHA256).unwrap();
    assert!(downloads::file_matches(&file, &sha256).unwrap());
    let upper = Checksum::sha256_hex(&FIXTURE_SHA256.to_ascii_uppercase()).unwrap();
    assert!(downloads::file_matches(&file, &upper).unwrap());
    let sha512 = Checksum::sha512_hex(FIXTURE_SHA512).unwrap();
    assert!(downloads::file_matches(&file, &sha512).unwrap());

    std::fs::write(&file, b"Misty checks every download!\n").unwrap();
    assert!(!downloads::file_matches(&file, &sha256).unwrap());
    assert!(!downloads::file_matches(&file, &sha512).unwrap());
    let mut hasher = Hasher::for_checksum(&sha256);
    hasher.update(FIXTURE);
    assert!(!hasher.matches(&sha512));

    assert_eq!(Checksum::sha256_hex("abc"), None);
    assert_eq!(Checksum::sha256_hex(&"z".repeat(64)), None);
    assert_eq!(Checksum::sha512_hex("abc"), None);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn node_comes_from_its_shasums_line() {
    let file = format!("node-v{NODE_VERSION}-darwin-arm64.tar.gz");
    let shasums = format!(
        "{}  node-v{NODE_VERSION}-darwin-arm64.tar.xz\n{FIXTURE_SHA256}  {file}\n\
         {}  node-v{NODE_VERSION}-win-x64.zip\n",
        "1".repeat(64),
        "2".repeat(64)
    );
    assert_eq!(
        downloads::sha256_from_shasums(&shasums, &file),
        Checksum::sha256_hex(FIXTURE_SHA256)
    );
    assert_eq!(
        downloads::sha256_from_shasums(&shasums, "node-v0-linux-x64.tar.gz"),
        None
    );
    assert_eq!(downloads::sha256_from_shasums(&shasums, "node"), None);

    let archive = node_runtime::node_archive("macos", "aarch64").unwrap();
    assert_eq!(archive.file, file);
    assert_eq!(
        node_runtime::archive_url(&archive),
        format!("https://nodejs.org/dist/v{NODE_VERSION}/{file}")
    );
    assert_eq!(
        node_runtime::node_archive("windows", "x86_64")
            .unwrap()
            .file,
        format!("node-v{NODE_VERSION}-win-x64.zip")
    );
    assert_eq!(node_runtime::node_archive("linux", "x86_64"), None);
    assert_eq!(node_runtime::node_archive("macos", "riscv64"), None);
}

#[test]
fn makers_builds_are_picked_for_this_system() {
    let target = |os, arch| Target { os, arch };
    assert_eq!(
        maker_builds::claude_platform(target("macos", "aarch64")).as_deref(),
        Some("darwin-arm64")
    );
    assert_eq!(
        maker_builds::claude_platform(target("windows", "aarch64")).as_deref(),
        Some("win32-arm64")
    );

    let manifest = serde_json::json!({
        "version": "2.1.0",
        "platforms": {
            "darwin-arm64": { "binary": "claude", "checksum": FIXTURE_SHA256, "size": 29 },
            "linux-x64": { "binary": "claude", "checksum": "not-a-hash" },
        }
    });
    assert_eq!(
        maker_builds::claude_checksum(&manifest, "darwin-arm64"),
        Checksum::sha256_hex(FIXTURE_SHA256)
    );
    assert_eq!(maker_builds::claude_checksum(&manifest, "linux-x64"), None);
    assert_eq!(maker_builds::claude_checksum(&manifest, "win32-x64"), None);
}

struct Heard(std::sync::Mutex<Vec<String>>);

impl super::support::Emit for Heard {
    fn emit_json(&self, _: &str, raw_json: &str) {
        self.0.lock().unwrap().push(raw_json.to_string());
    }
}

async fn serve_once(status: &'static str, body: &'static [u8]) -> String {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let mut request = [0u8; 4096];
        let _ = stream.read(&mut request).await;
        let head = format!(
            "HTTP/1.1 {status}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
            body.len()
        );
        let _ = stream.write_all(head.as_bytes()).await;
        let _ = stream.write_all(body).await;
        let _ = stream.shutdown().await;
    });
    format!("http://{address}/claude")
}

fn isolated_dir(name: &str) -> std::path::PathBuf {
    static ISOLATE: std::sync::Once = std::sync::Once::new();
    ISOLATE.call_once(file_access::paths::isolate_for_tests);
    let dir = std::env::temp_dir().join(format!("misty-{name}-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn reporter() -> (std::sync::Arc<Heard>, super::ProgressReporter) {
    let heard = std::sync::Arc::new(Heard(std::sync::Mutex::default()));
    let reporter =
        super::ProgressReporter::with_sink(heard.clone(), "run-1".into(), "claude".into());
    (heard, reporter)
}

#[tokio::test]
async fn a_download_that_matches_is_kept_and_its_progress_reported() {
    let dir = isolated_dir("download-ok");
    let dest = dir.join("bin").join("claude");
    let url = serve_once("200 OK", FIXTURE).await;
    let (heard, reporter) = reporter();
    let checksum = Checksum::sha256_hex(FIXTURE_SHA256).unwrap();
    downloads::download_verified(&url, &dest, &checksum, &reporter)
        .await
        .unwrap();
    assert_eq!(std::fs::read(&dest).unwrap(), FIXTURE);
    assert!(!dir.join("bin").join("claude.partial").exists());
    let heard = heard.0.lock().unwrap().join("\n");
    assert!(heard.contains(&format!("Downloading {url}")));
    assert!(heard.contains("100%"));
    assert!(heard.contains("matches its published checksum"));
    assert!(heard.contains("\"runId\":\"run-1\""));
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn a_download_that_doesnt_match_is_thrown_away() {
    let dir = isolated_dir("download-bad");
    let dest = dir.join("claude");
    let url = serve_once("200 OK", b"something else entirely\n").await;
    let (_, reporter) = reporter();
    let checksum = Checksum::sha512_hex(FIXTURE_SHA512).unwrap();
    let error = downloads::download_verified(&url, &dest, &checksum, &reporter)
        .await
        .unwrap_err();
    assert!(
        error.contains("didn't match its published checksum"),
        "{error}"
    );
    assert!(!dest.exists());
    assert!(!dir.join("claude.partial").exists());
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn a_download_the_server_refuses_leaves_nothing_behind() {
    let dir = isolated_dir("download-missing");
    let dest = dir.join("claude");
    let url = serve_once("404 Not Found", b"gone").await;
    let (_, reporter) = reporter();
    let checksum = Checksum::sha256_hex(FIXTURE_SHA256).unwrap();
    let error = downloads::download_verified(&url, &dest, &checksum, &reporter)
        .await
        .unwrap_err();
    assert!(error.contains("404"), "{error}");
    assert!(!dest.exists() && !dir.join("claude.partial").exists());
    let unreachable =
        downloads::download_verified("http://127.0.0.1:9/claude", &dest, &checksum, &reporter)
            .await
            .unwrap_err();
    assert!(
        unreachable.starts_with("Couldn't download"),
        "{unreachable}"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn metadata_is_read_as_text_or_json_from_its_address() {
    isolated_dir("metadata");
    let url = serve_once("200 OK", br#"{"version":"2.1.0"}"#).await;
    let json = downloads::fetch_json(&url).await.unwrap();
    assert_eq!(json["version"], "2.1.0");
    let url = serve_once("200 OK", b"not json").await;
    let error = downloads::fetch_json(&url).await.unwrap_err();
    assert_eq!(error, format!("{url} didn't send what Misty expected."));
    let url = serve_once("500 Internal Server Error", b"").await;
    let error = downloads::fetch_text(&url).await.unwrap_err();
    assert!(error.contains("500"), "{error}");
}
