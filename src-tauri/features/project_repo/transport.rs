use std::path::Path;

use base64::{engine::general_purpose::STANDARD, Engine as _};
use reqwest::Method;
use serde::Deserialize;
use serde_json::json;

use crate::server_api::{segment, Server};

use super::sync::{RemoteBranch, RemoteLog, RemotePack, RemoteUpdate, SyncError, Transport};

const MAX_PACK_DOWNLOAD: u64 = 2 << 30;

pub(crate) struct ServerTransport {
    server: Server,
}

impl ServerTransport {
    pub(crate) fn new(server: Server) -> Self {
        Self { server }
    }

    fn base(project_id: &str) -> String {
        format!("/projects/{}/repo", segment(project_id))
    }
}

#[derive(Deserialize)]
struct WireUpdate {
    log_seq: u64,
    record: String,
    signature: String,
}

#[derive(Deserialize)]
struct WirePack {
    id: String,
    seq: u64,
}

#[derive(Deserialize)]
struct WireBranch {
    name: String,
    owner_id: String,
    head_hash: String,
    seq: u64,
}

#[derive(Deserialize)]
struct WireLog {
    updates: Vec<WireUpdate>,
    packs: Vec<WirePack>,
    branches: Vec<WireBranch>,
}

fn server_error(error: crate::server_api::ServerError) -> SyncError {
    match error.code.as_str() {
        "stale" => SyncError::Stale,
        _ => SyncError::Server(error.message),
    }
}

fn decoded(text: &str) -> Result<Vec<u8>, SyncError> {
    STANDARD
        .decode(text)
        .map_err(|_| SyncError::Refused("The server sent a damaged answer."))
}

impl Transport for ServerTransport {
    fn log(&self, project_id: &str, since_update: u64, since_pack: u64) -> Result<RemoteLog, SyncError> {
        let path = format!(
            "{}/log?since_update={since_update}&since_pack={since_pack}",
            Self::base(project_id)
        );
        let wire: WireLog = tauri::async_runtime::block_on(self.server.json(Method::GET, &path, None))
            .map_err(server_error)?;
        Ok(RemoteLog {
            updates: wire
                .updates
                .into_iter()
                .map(|item| {
                    Ok(RemoteUpdate {
                        log_seq: item.log_seq,
                        record: decoded(&item.record)?,
                        signature: decoded(&item.signature)?,
                    })
                })
                .collect::<Result<_, SyncError>>()?,
            packs: wire
                .packs
                .into_iter()
                .filter(|pack| pack.id.len() == 64 && pack.id.bytes().all(|b| b.is_ascii_hexdigit()))
                .map(|pack| RemotePack { id: pack.id, seq: pack.seq })
                .collect(),
            branches: wire
                .branches
                .into_iter()
                .map(|branch| {
                    Ok(RemoteBranch {
                        name: branch.name,
                        owner_id: branch.owner_id,
                        head_hash: decoded(&branch.head_hash)?,
                        seq: branch.seq,
                    })
                })
                .collect::<Result<_, SyncError>>()?,
        })
    }

    fn upload_pack(&self, project_id: &str, pack_id: &str, sealed: &Path) -> Result<(), SyncError> {
        let path = format!("{}/packs/{}", Self::base(project_id), segment(pack_id));
        match tauri::async_runtime::block_on(self.server.put_own_file(&path, sealed)) {
            Ok(()) => Ok(()),
            Err(error) if error.code == "pack_exists" => Ok(()),
            Err(error) => Err(server_error(error)),
        }
    }

    fn download_pack(&self, project_id: &str, pack_id: &str, into: &Path) -> Result<(), SyncError> {
        let path = format!("{}/packs/{}", Self::base(project_id), segment(pack_id));
        tauri::async_runtime::block_on(self.server.download(&path, into, MAX_PACK_DOWNLOAD))
            .map(|_| ())
            .map_err(server_error)
    }

    fn push_update(&self, project_id: &str, record: &[u8], signature: &[u8]) -> Result<(), SyncError> {
        let path = format!("{}/updates", Self::base(project_id));
        let body = json!({ "record": STANDARD.encode(record), "signature": STANDARD.encode(signature) });
        tauri::async_runtime::block_on(self.server.send(Method::POST, &path, Some(body)))
            .map_err(server_error)
    }
}
