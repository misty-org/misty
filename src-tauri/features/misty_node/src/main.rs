//! Misty on a NAS (Synology, TrueNAS, Unraid, any Linux box): no window, only the folders it is told
//! to share, indexed and watched like any source and offered to the person's own computers over
//! iroh, through their own Misty server's relay. It signs in as the person with a session token
//! made for it, and shows up beside their computers in Files under Computers.
//!
//! It is set up by its environment: `MISTY_NODE_SERVER` (the person's Misty server), `MISTY_NODE_TOKEN`
//! (a session token for the account), `MISTY_NODE_NAME` (how it shows, the host's name by default),
//! `MISTY_NODE_DATA` (where it keeps its index and its device key, `/data` in the image) and
//! `MISTY_NODE_SHARE` (the folders to share, separated by `:`).
use std::{
    path::{Path, PathBuf},
    time::Duration,
};

use base64::Engine;
use futures_util::{SinkExt, StreamExt};
use rand::Rng;
use serde_json::{json, Value};
use sources::{peer, Origin, SourceKind, Sources};
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::Message;

struct Settings {
    server: url::Url,
    token: String,
    name: String,
    data: PathBuf,
    shares: Vec<PathBuf>,
}

fn setting(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .filter(|value| !value.trim().is_empty())
}

fn settings() -> Result<Settings, String> {
    let server = setting("MISTY_NODE_SERVER")
        .ok_or("Set MISTY_NODE_SERVER to your Misty server's address.")?;
    let server = url::Url::parse(&server).map_err(|error| format!("MISTY_NODE_SERVER: {error}"))?;
    let token = setting("MISTY_NODE_TOKEN")
        .ok_or("Set MISTY_NODE_TOKEN to a session token for your account.")?;
    let name = setting("MISTY_NODE_NAME")
        .or_else(|| setting("HOSTNAME"))
        .unwrap_or_else(|| "NAS".to_owned());
    let data = PathBuf::from(setting("MISTY_NODE_DATA").unwrap_or_else(|| "/data".to_owned()));
    let shares: Vec<PathBuf> = setting("MISTY_NODE_SHARE")
        .ok_or("Set MISTY_NODE_SHARE to the folders to share, separated by \":\".")?
        .split(':')
        .filter(|part| !part.trim().is_empty())
        .map(PathBuf::from)
        .collect();
    Ok(Settings {
        server,
        token,
        name,
        data,
        shares,
    })
}

fn identity(data: &Path) -> Result<(String, [u8; 32]), String> {
    let file = data.join("device.json");
    if let Ok(text) = file_access::fs::read_to_string(&file) {
        let saved: Value = serde_json::from_str(&text).map_err(|error| error.to_string())?;
        let id = saved["id"].as_str().unwrap_or_default().to_owned();
        let key = base64::engine::general_purpose::STANDARD
            .decode(saved["key"].as_str().unwrap_or_default())
            .map_err(|error| error.to_string())?;
        if let (false, Ok(key)) = (id.is_empty(), <[u8; 32]>::try_from(key.as_slice())) {
            return Ok((id, key));
        }
    }
    let id = format!("dev_{}", uuid::Uuid::new_v4().hyphenated());
    let mut key = [0u8; 32];
    rand::rng().fill_bytes(&mut key);
    let saved = json!({ "id": id, "key": base64::engine::general_purpose::STANDARD.encode(key) });
    file_access::fs::write(&file, saved.to_string()).map_err(|error| error.to_string())?;
    Ok((id, key))
}

fn share(sources: &'static Sources, folders: &[PathBuf]) {
    for folder in folders {
        file_access::allow_shared_folder(folder, file_access::Access::Write);
        let name = folder
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| folder.display().to_string());
        let added = sources.add(
            SourceKind::Folder,
            &name,
            Origin::Local {
                path: folder.clone(),
                volume: None,
            },
            true,
        );
        match added {
            Ok(source) => {
                let _ = sources.set_shared(&source.id, true);
                if let Err(error) = sources::index::index_now(&source) {
                    eprintln!("{name} couldn't be indexed: {error}");
                }
                sources::watch::start(sources, &source);
                eprintln!("Sharing {}", folder.display());
            }
            Err(error) => eprintln!("{} couldn't be shared: {error}", folder.display()),
        }
    }
}

async fn ticket(settings: &Settings) -> Result<String, String> {
    let url = settings
        .server
        .join("realtime/tickets")
        .map_err(|error| error.to_string())?;
    let answer: Value = reqwest::Client::new()
        .post(url)
        .bearer_auth(&settings.token)
        .json(&json!({ "after": -1 }))
        .send()
        .await
        .map_err(|error| error.to_string())?
        .error_for_status()
        .map_err(|error| error.to_string())?
        .json()
        .await
        .map_err(|error| error.to_string())?;
    answer["ticket"]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| "The server sent no ticket.".to_owned())
}

fn socket_url(settings: &Settings, ticket: &str) -> Option<url::Url> {
    let mut url = settings.server.clone();
    let scheme = if url.scheme() == "https" { "wss" } else { "ws" };
    url.set_scheme(scheme).ok()?;
    let path = format!("{}/realtime", url.path().trim_end_matches('/'));
    url.set_path(&path);
    url.query_pairs_mut()
        .clear()
        .append_pair("ticket", ticket)
        .append_pair("live", "1")
        .append_pair("only", "device.");
    Some(url)
}

fn hello(device: &str, name: &str) -> Option<String> {
    peer::hello_message(device, name, "nas").map(|message| message.to_string())
}

async fn connect_once(settings: &Settings, device: &str, key: [u8; 32]) -> Result<(), String> {
    let ticket = ticket(settings).await?;
    let url = socket_url(settings, &ticket).ok_or("The server's address can't be used.")?;
    let (socket, _) = tokio_tungstenite::connect_async(url.as_str())
        .await
        .map_err(|error| error.to_string())?;
    let (mut write, mut read) = socket.split();
    let (send, mut outgoing) = mpsc::unbounded_channel::<String>();
    if let Some(text) = hello(device, &settings.name) {
        let _ = send.send(text);
    }
    loop {
        tokio::select! {
            incoming = read.next() => match incoming {
                Some(Ok(Message::Text(text))) => {
                    let Ok(message) = serde_json::from_str::<Value>(text.as_str()) else { continue };
                    let kind = message.get("type").and_then(Value::as_str);
                    if matches!(kind, Some("hello") | Some("replay") | Some("device.peers"))
                        && peer::address().is_none()
                        && peer::start(key, peer::relay_of(&message).as_deref()).await.is_ok()
                    {
                        if let Some(text) = hello(device, &settings.name) {
                            let _ = send.send(text);
                        }
                    }
                    if kind == Some("device.peers") {
                        peer::set_peers(peer::peers_of(&message, device));
                    }
                }
                Some(Ok(Message::Close(_))) | Some(Err(_)) | None => return Ok(()),
                Some(Ok(_)) => {}
            },
            out = outgoing.recv() => match out {
                Some(text) => {
                    if write.send(Message::Text(text.into())).await.is_err() {
                        return Ok(());
                    }
                }
                None => return Ok(()),
            },
        }
    }
}

#[tokio::main]
async fn main() {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let settings = match settings() {
        Ok(settings) => settings,
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(2);
        }
    };
    file_access::allow_shared_folder(&settings.data, file_access::Access::Write);
    file_access::disk::allow_disk();
    if let Err(error) = file_access::fs::create_dir_all(&settings.data) {
        eprintln!("{} can't be used: {error}", settings.data.display());
        std::process::exit(2);
    }
    let (device, key) = match identity(&settings.data) {
        Ok(found) => found,
        Err(error) => {
            eprintln!("This node's identity couldn't be kept: {error}");
            std::process::exit(2);
        }
    };
    let sources = match Sources::open(&settings.data.join("sources")) {
        Ok(sources) => sources,
        Err(error) => {
            eprintln!("The index couldn't be opened: {error}");
            std::process::exit(2);
        }
    };
    let mut kinds = jobs::Kinds::new();
    sources::register_jobs(&mut kinds);
    let queue = match jobs::Jobs::open(
        &settings.data.join("jobs.db"),
        kinds,
        tokio::runtime::Handle::current(),
    ) {
        Ok(queue) => queue,
        Err(error) => {
            eprintln!("Background work couldn't start: {error}");
            std::process::exit(2);
        }
    };
    sources::index::attach_queue(&queue);
    let _ = queue.start();
    share(sources, &settings.shares);
    let mut wait = Duration::from_secs(1);
    loop {
        tokio::select! {
            outcome = connect_once(&settings, &device, key) => {
                match outcome {
                    Ok(()) => wait = Duration::from_secs(1),
                    Err(error) => eprintln!("The Misty server couldn't be reached: {error}"),
                }
            }
            _ = tokio::signal::ctrl_c() => {
                queue.shutdown().await;
                return;
            }
        }
        tokio::time::sleep(wait).await;
        wait = (wait * 2).min(Duration::from_secs(60));
    }
}
