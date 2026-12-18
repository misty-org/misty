use std::collections::HashMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD};
use base64::Engine as _;
use ed25519_dalek::SigningKey;
use protocol::{ClientMessage, HostEvent, Reply};
use rand::Rng as _;
use serde::Serialize;
use sha2::{Digest as _, Sha256};
use tauri::Emitter as _;
use zeroize::Zeroizing;

use super::commands::{
    agent_state_str, person_window, remote_bridges, ActiveRemoteBridge, RemoteAttachResult,
};

const MAX_EPHEMERAL_KEYS: usize = 32;

#[derive(Debug, Clone, Serialize)]
pub struct EphemeralKeyInfo {
    pub key_id: String,
    pub public_key: String,
    pub fingerprint: String,
}

struct EphemeralVmKey {
    #[allow(dead_code)]
    worktree_id: String,
    private_pem: Zeroizing<Vec<u8>>,
}

fn key_store() -> &'static Mutex<HashMap<String, EphemeralVmKey>> {
    static KEYS: OnceLock<Mutex<HashMap<String, EphemeralVmKey>>> = OnceLock::new();
    KEYS.get_or_init(Default::default)
}

fn push_ssh_bytes(out: &mut Vec<u8>, bytes: &[u8]) {
    out.extend_from_slice(&(bytes.len() as u32).to_be_bytes());
    out.extend_from_slice(bytes);
}

fn encode_openssh_ed25519(signing: &SigningKey, checkint: u32) -> (String, String, Zeroizing<Vec<u8>>) {
    let verifying = signing.verifying_key();
    let pub_bytes = verifying.as_bytes();
    let seed_bytes = Zeroizing::new(signing.to_bytes());

    let mut pub_blob = Vec::with_capacity(51);
    push_ssh_bytes(&mut pub_blob, b"ssh-ed25519");
    push_ssh_bytes(&mut pub_blob, pub_bytes);
    let pub_b64 = STANDARD.encode(&pub_blob);
    let public_key = format!("ssh-ed25519 {pub_b64}");
    let digest = Sha256::digest(&pub_blob);
    let fingerprint = format!("SHA256:{}", STANDARD_NO_PAD.encode(digest));

    let mut priv_section = Zeroizing::new(Vec::with_capacity(160));
    priv_section.extend_from_slice(&checkint.to_be_bytes());
    priv_section.extend_from_slice(&checkint.to_be_bytes());
    push_ssh_bytes(&mut priv_section, b"ssh-ed25519");
    push_ssh_bytes(&mut priv_section, pub_bytes);
    let mut combined = Zeroizing::new([0u8; 64]);
    combined[..32].copy_from_slice(&seed_bytes[..]);
    combined[32..].copy_from_slice(pub_bytes);
    push_ssh_bytes(&mut priv_section, &combined[..]);
    push_ssh_bytes(&mut priv_section, b"");
    let mut pad: u8 = 1;
    while priv_section.len() % 8 != 0 {
        priv_section.push(pad);
        pad = pad.wrapping_add(1);
    }

    let mut blob = Zeroizing::new(Vec::with_capacity(256));
    blob.extend_from_slice(b"openssh-key-v1\0");
    push_ssh_bytes(&mut blob, b"none");
    push_ssh_bytes(&mut blob, b"none");
    push_ssh_bytes(&mut blob, b"");
    blob.extend_from_slice(&1u32.to_be_bytes());
    push_ssh_bytes(&mut blob, &pub_blob);
    push_ssh_bytes(&mut blob, &priv_section);

    let b64 = Zeroizing::new(STANDARD.encode(&blob));
    let mut pem = Zeroizing::new(Vec::with_capacity(b64.len() + 96));
    pem.extend_from_slice(b"-----BEGIN ");
    pem.extend_from_slice(b"OPENSSH PRIVATE KEY-----\n");
    for chunk in b64.as_bytes().chunks(70) {
        pem.extend_from_slice(chunk);
        pem.push(b'\n');
    }
    pem.extend_from_slice(b"-----END ");
    pem.extend_from_slice(b"OPENSSH PRIVATE KEY-----\n");
    (public_key, fingerprint, pem)
}

struct TempSecretFile {
    dir: PathBuf,
    path: PathBuf,
    len: usize,
}

impl TempSecretFile {
    fn create(prefix: &str, contents: &[u8]) -> Result<Self, String> {
        let mut suffix = [0u8; 12];
        rand::rng().fill_bytes(&mut suffix);
        let hex: String = suffix.iter().map(|b| format!("{b:02x}")).collect();
        let dir = std::env::temp_dir().join(format!("misty-{prefix}-{hex}"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt as _;
            std::fs::DirBuilder::new()
                .mode(0o700)
                .create(&dir)
                .map_err(|e| format!("couldn't create ephemeral key folder: {e}"))?;
        }
        #[cfg(not(unix))]
        {
            std::fs::create_dir(&dir)
                .map_err(|e| format!("couldn't create ephemeral key folder: {e}"))?;
        }
        let path = dir.join("secret");
        let mut opts = std::fs::OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt as _;
            opts.mode(0o600);
        }
        let mut file = opts
            .open(&path)
            .map_err(|e| format!("couldn't write ephemeral secret file: {e}"))?;
        file.write_all(contents)
            .and_then(|_| file.sync_all())
            .map_err(|e| format!("couldn't flush ephemeral secret file: {e}"))?;
        Ok(Self {
            dir,
            path,
            len: contents.len(),
        })
    }
}

impl Drop for TempSecretFile {
    fn drop(&mut self) {
        if let Ok(mut file) = std::fs::OpenOptions::new().write(true).open(&self.path) {
            let zeros = vec![0u8; self.len.max(64)];
            let _ = file.write_all(&zeros);
            let _ = file.sync_all();
        }
        let _ = std::fs::remove_file(&self.path);
        let _ = std::fs::remove_dir(&self.dir);
    }
}

fn create_ephemeral_key_inner(worktree_id: String) -> Result<EphemeralKeyInfo, String> {
    let trimmed = worktree_id.trim();
    if trimmed.is_empty() || trimmed.len() > 128 {
        return Err("Invalid worktree identifier.".to_owned());
    }
    let mut seed = Zeroizing::new([0u8; 32]);
    rand::rng().fill_bytes(&mut seed[..]);
    let mut check_bytes = [0u8; 4];
    rand::rng().fill_bytes(&mut check_bytes);
    let checkint = u32::from_be_bytes(check_bytes);
    let signing = SigningKey::from_bytes(&seed);
    let (public_key, fingerprint, private_pem) = encode_openssh_ed25519(&signing, checkint);

    let mut id_bytes = [0u8; 12];
    rand::rng().fill_bytes(&mut id_bytes);
    let key_id = format!(
        "vmk_{}",
        id_bytes.iter().map(|b| format!("{b:02x}")).collect::<String>()
    );

    let mut store = key_store().lock().unwrap_or_else(PoisonError::into_inner);
    if store.len() >= MAX_EPHEMERAL_KEYS {
        if let Some(oldest) = store.keys().next().cloned() {
            store.remove(&oldest);
        }
    }
    store.insert(
        key_id.clone(),
        EphemeralVmKey {
            worktree_id: trimmed.to_owned(),
            private_pem,
        },
    );
    Ok(EphemeralKeyInfo {
        key_id,
        public_key,
        fingerprint,
    })
}

fn discard_ephemeral_key_inner(key_id: &str) -> bool {
    key_store()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .remove(key_id)
        .is_some()
}

fn known_hosts_entry(target: &str, host_key: &str) -> Result<String, String> {
    let clean_key = host_key.trim();
    if clean_key.is_empty() || clean_key.chars().any(|c| c.is_control()) {
        return Err("Invalid SSH host key.".to_owned());
    }
    let rest = target.strip_prefix("ssh://").unwrap_or(target);
    let host_port = rest.rsplit('@').next().unwrap_or(rest);
    let pattern = if let Some((host, port)) = host_port.rsplit_once(':') {
        if port.chars().all(|c| c.is_ascii_digit()) && !port.is_empty() && port != "22" {
            format!("[{host}]:{port}")
        } else {
            host.to_owned()
        }
    } else {
        host_port.to_owned()
    };
    Ok(format!("{pattern} {clean_key}\n"))
}

#[tauri::command]
pub async fn host_cloud_vm_key_create(
    webview: tauri::Webview,
    worktree_id: String,
) -> Result<EphemeralKeyInfo, String> {
    person_window(&webview)?;
    create_ephemeral_key_inner(worktree_id)
}

#[tauri::command]
pub async fn host_cloud_vm_key_discard(
    webview: tauri::Webview,
    key_id: String,
) -> Result<bool, String> {
    person_window(&webview)?;
    Ok(discard_ephemeral_key_inner(&key_id))
}

#[tauri::command]
pub async fn host_cloud_vm_attach(
    webview: tauri::Webview,
    key_id: String,
    vm_id: String,
    target: String,
    host_key: Option<String>,
    folder: Option<String>,
    cols: Option<u16>,
    rows: Option<u16>,
) -> Result<RemoteAttachResult, String> {
    person_window(&webview)?;
    protocol::remote::validate_target(&target)?;
    let paths = super::current_paths()?;
    let pem = {
        let store = key_store().lock().unwrap_or_else(PoisonError::into_inner);
        store
            .get(&key_id)
            .map(|entry| entry.private_pem.clone())
            .ok_or_else(|| "Ephemeral SSH key not found in memory; re-launch the cloud VM.".to_owned())?
    };

    let id_file = TempSecretFile::create("vmkey", &pem)?;
    let kh_file = match host_key.as_deref().map(str::trim).filter(|v| !v.is_empty()) {
        Some(hk) => {
            let line = known_hosts_entry(&target, hk)?;
            Some(TempSecretFile::create("vmkh", line.as_bytes())?)
        }
        None => None,
    };

    let connected = protocol::remote::connect_with_identity(
        Path::new("ssh"),
        &paths,
        &target,
        env!("CARGO_PKG_VERSION"),
        &id_file.path,
        kh_file.as_ref().map(|f| f.path.as_path()),
        None,
    )
    .await;

    // Zeroize and delete ephemeral files immediately after handshake.
    drop(id_file);
    drop(kh_file);

    let remote = connected.map_err(|err| err.to_string())?;
    let safe_vm: String = vm_id
        .chars()
        .map(|ch| if ch.is_ascii_alphanumeric() { ch.to_ascii_lowercase() } else { '-' })
        .take(24)
        .collect();
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let seq = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let id = format!("cloud-{safe_vm}-{stamp}-{seq}");
    let folder_path = folder
        .filter(|value| !value.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/workspace"));
    let events = remote.client().events();
    let opened = remote
        .client()
        .request(ClientMessage::TerminalOpen {
            id: id.clone(),
            account: super::signed_account().unwrap_or_default(),
            window: webview.label().to_owned(),
            folder: folder_path.clone(),
            lent: Vec::new(),
            engine_folders: Vec::new(),
            env: Vec::new(),
            cols: cols.unwrap_or(100),
            rows: rows.unwrap_or(30),
        })
        .await
        .map_err(|err| err.to_string())?;
    let opened_folder = match opened {
        Reply::Terminal(info) => info.folder.display().to_string(),
        _ => folder_path.display().to_string(),
    };
    let command = protocol::remote::bridge_command(&paths.channel, &paths.session)?;
    Ok(register_remote_bridge(
        webview,
        remote,
        events,
        id,
        vm_id,
        target,
        command,
        opened_folder,
        paths.session,
    ))
}

#[allow(clippy::too_many_arguments)]
pub(super) fn register_remote_bridge(
    webview: tauri::Webview,
    remote: protocol::remote::RemoteHost,
    mut events: tokio::sync::broadcast::Receiver<HostEvent>,
    id: String,
    name: String,
    target: String,
    command: String,
    folder: String,
    session: String,
) -> RemoteAttachResult {
    let bridge = Arc::new(ActiveRemoteBridge {
        host: Arc::new(tokio::sync::Mutex::new(Some(remote))),
        remote_id: id.clone(),
    });
    remote_bridges()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(id.clone(), bridge);

    let stream_id = id.clone();
    let target_webview = webview.clone();
    tauri::async_runtime::spawn(async move {
        loop {
            match events.recv().await {
                Ok(HostEvent::TerminalOutput { id, bytes, .. }) if id == stream_id => {
                    let data = String::from_utf8_lossy(&bytes).into_owned();
                    let _ = target_webview.emit(
                        "misty://terminal-output",
                        serde_json::json!([{ "id": stream_id, "data": data }]),
                    );
                }
                Ok(HostEvent::TerminalSnapshot { id, ansi, .. }) if id == stream_id => {
                    let data = String::from_utf8_lossy(&ansi).into_owned();
                    let _ = target_webview.emit(
                        "misty://terminal-output",
                        serde_json::json!([{ "id": stream_id, "data": data, "reset": true }]),
                    );
                }
                Ok(HostEvent::TerminalState {
                    id,
                    agent,
                    state,
                    title,
                    custom_label,
                    resume_command,
                    ..
                }) if id == stream_id => {
                    let _ = target_webview.emit(
                        "misty://terminal-state",
                        serde_json::json!({
                            "id": stream_id,
                            "agent": agent,
                            "state": agent_state_str(state),
                            "title": title,
                            "customLabel": custom_label,
                            "resumeCommand": resume_command,
                        }),
                    );
                }
                Ok(HostEvent::TerminalClosed { id, .. }) if id == stream_id => {
                    let _ = target_webview.emit(
                        "misty://terminal-closed",
                        serde_json::json!({ "id": stream_id }),
                    );
                    break;
                }
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                _ => {}
            }
        }
        let removed = remote_bridges()
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&stream_id);
        if let Some(entry) = removed {
            let host = entry.host.lock().await.take();
            if let Some(host) = host {
                host.close().await;
            }
        }
    });

    RemoteAttachResult {
        id,
        name,
        target,
        command,
        folder,
        bridged: true,
        session,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ephemeral_key_lifecycle_and_openssh_format() {
        let info = create_ephemeral_key_inner("repo-1/wt-1".to_owned()).expect("create key");
        assert!(info.key_id.starts_with("vmk_"));
        assert!(info.public_key.starts_with("ssh-ed25519 "));
        assert!(info.fingerprint.starts_with("SHA256:"));

        let pem = {
            let store = key_store().lock().unwrap();
            store.get(&info.key_id).expect("stored").private_pem.clone()
        };
        let temp = TempSecretFile::create("testkey", &pem).expect("temp file");
        let saved_path = temp.path.clone();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = std::fs::metadata(&saved_path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }
        if Path::new("/usr/bin/ssh-keygen").exists() {
            let out = std::process::Command::new("/usr/bin/ssh-keygen")
                .args(["-y", "-f"])
                .arg(&saved_path)
                .output()
                .expect("ssh-keygen");
            assert!(out.status.success(), "ssh-keygen failed: {}", String::from_utf8_lossy(&out.stderr));
            assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), info.public_key);
        }
        drop(temp);
        assert!(!saved_path.exists(), "temp key file must be removed on drop");
        assert!(discard_ephemeral_key_inner(&info.key_id));
        assert!(!discard_ephemeral_key_inner(&info.key_id));
    }

    #[test]
    fn known_hosts_formats_custom_port() {
        let entry = known_hosts_entry("ssh://misty@127.0.0.1:49222", "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5")
            .expect("entry");
        assert_eq!(entry, "[127.0.0.1]:49222 ssh-ed25519 AAAAC3NzaC1lZDI1NTE5\n");
    }
}
