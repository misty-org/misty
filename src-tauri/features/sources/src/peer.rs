// Adapted from Spacedrive (Apache-2.0, Copyright 2026 Spacedrive Technology Inc.). See NOTICE.
//! The person's other computers, peer to peer over iroh. Each computer is an Ed25519 key (its
//! device key), and every computer signed in to the same account is one of the person's own: the
//! Misty server lists them and passes their current addresses over the realtime connection, and
//! the relay is the person's own Misty server's, never a third party's. Connections start through
//! the relay and move to a direct path when the network allows; mDNS finds computers on the same
//! network with no relay at all. A connection from a key that isn't one of the account's computers
//! is closed at once.
//!
//! Two protocols. `misty/source/1` answers questions about the sources a computer shares (listing
//! them, a folder, an item, a range of bytes up to 8 MB, a whole listing for indexing); a source is
//! shared only once the person turns that on for it. `misty/transfer/1` receives a file into a
//! shared source, staged and landed without replacing anything. Each request is one stream: a
//! length-prefixed MessagePack request, then the answer the same way.
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, OnceLock},
};

use iroh::{
    endpoint::{presets, Connection, RecvStream, SendStream},
    Endpoint, EndpointAddr, EndpointId, RelayMap, RelayMode, RelayUrl, SecretKey,
};
use iroh_mdns_address_lookup::MdnsAddressLookup;
use serde::{Deserialize, Serialize};

use crate::{
    bytes::{Boxed, ByteProvider, Local, Stat, READ_MOST},
    store, Origin, Source, SourceError, SourceId, SourceResult, Sources,
};

pub const SOURCE_ALPN: &[u8] = b"misty/source/1";
pub const TRANSFER_ALPN: &[u8] = b"misty/transfer/1";
const MESSAGE_MOST: u32 = 16 * 1024 * 1024;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Peer {
    pub device: String,
    pub name: String,
    pub endpoint: String,
    #[serde(default)]
    pub addrs: Vec<String>,
    #[serde(default)]
    pub online: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SharedSource {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub records: u64,
    #[serde(default)]
    pub writable: bool,
}

type Received = dyn Fn(&str, &Path) + Send + Sync;

struct Inbox {
    dir: PathBuf,
    received: Box<Received>,
}

static INBOX: OnceLock<Inbox> = OnceLock::new();

pub fn set_inbox(dir: PathBuf, received: impl Fn(&str, &Path) + Send + Sync + 'static) {
    let _ = INBOX.set(Inbox {
        dir,
        received: Box::new(received),
    });
}

#[derive(Debug, Serialize, Deserialize)]
enum Request {
    ListSources,
    List {
        source: String,
        path: String,
    },
    Stat {
        source: String,
        path: String,
    },
    Read {
        source: String,
        path: String,
        offset: u64,
        len: u64,
    },
    Walk {
        source: String,
    },
    Put {
        source: String,
        folder: String,
        name: String,
        size: u64,
    },
    MakeFolder {
        source: String,
        folder: String,
        name: String,
    },
    Rename {
        source: String,
        path: String,
        name: String,
    },
    Move {
        source: String,
        path: String,
        to: String,
    },
    Trash {
        source: String,
        paths: Vec<String>,
    },
    Send {
        from: String,
        folder: String,
        name: String,
        size: u64,
    },
}

#[derive(Debug, Serialize, Deserialize)]
enum Answer {
    Sources(Vec<SharedSource>),
    Listing(Vec<Stat>),
    Item(Stat),
    Bytes(#[serde(with = "serde_bytes")] Vec<u8>),
    Ready,
    Landed { path: String },
    Refused(String),
}

pub struct Node {
    endpoint: Endpoint,
    peers: Mutex<HashMap<String, Peer>>,
    relay: Option<RelayUrl>,
}

static NETWORK: OnceLock<Arc<Node>> = OnceLock::new();

fn peer_error(error: impl std::fmt::Display) -> SourceError {
    SourceError::Peer(error.to_string())
}

fn network() -> SourceResult<&'static Arc<Node>> {
    NETWORK.get().ok_or_else(|| {
        SourceError::Peer("Misty isn't connected to your other computers yet.".into())
    })
}

impl Node {
    fn known(&self) -> MutexGuard<'_, HashMap<String, Peer>> {
        self.peers
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub async fn bind(
        secret: [u8; 32],
        relay: Option<&str>,
        mdns: bool,
    ) -> SourceResult<Arc<Node>> {
        bind_node(secret, relay, mdns).await
    }

    pub fn address(&self) -> (String, Vec<String>) {
        let addr = self.endpoint.addr();
        (
            self.endpoint.id().to_string(),
            addr.ip_addrs().map(|ip| ip.to_string()).collect(),
        )
    }

    pub fn bound(&self) -> Vec<std::net::SocketAddr> {
        self.endpoint.bound_sockets()
    }

    pub fn set_peers(&self, peers: Vec<Peer>) {
        let mut known = self.known();
        known.clear();
        for peer in peers {
            known.insert(peer.device.clone(), peer);
        }
    }

    pub fn peers(&self) -> Vec<Peer> {
        self.known().values().cloned().collect()
    }

    pub async fn shared_sources(&self, device: &str) -> SourceResult<Vec<SharedSource>> {
        match ask(self, device, SOURCE_ALPN, Request::ListSources).await? {
            Answer::Sources(sources) => Ok(sources),
            _ => Err(SourceError::Peer(
                "That computer answered something else.".into(),
            )),
        }
    }

    pub async fn read(
        &self,
        device: &str,
        source: &str,
        path: &str,
        offset: u64,
        len: u64,
    ) -> SourceResult<Vec<u8>> {
        match ask(
            self,
            device,
            SOURCE_ALPN,
            Request::Read {
                source: source.to_owned(),
                path: path.to_owned(),
                offset,
                len,
            },
        )
        .await?
        {
            Answer::Bytes(bytes) => Ok(bytes),
            _ => Err(SourceError::Peer(
                "That computer answered something else.".into(),
            )),
        }
    }
}

pub async fn start(secret: [u8; 32], relay: Option<&str>) -> SourceResult<String> {
    if let Some(network) = NETWORK.get() {
        return Ok(network.endpoint.id().to_string());
    }
    let node = bind_node(secret, relay, true).await?;
    let id = node.endpoint.id().to_string();
    let _ = NETWORK.set(node);
    Ok(id)
}

async fn bind_node(secret: [u8; 32], relay: Option<&str>, mdns: bool) -> SourceResult<Arc<Node>> {
    let relay = relay
        .filter(|url| !url.trim().is_empty())
        .map(|url| url.parse::<RelayUrl>())
        .transpose()
        .map_err(peer_error)?;
    let relay_mode = match &relay {
        Some(url) => RelayMode::Custom(RelayMap::from(url.clone())),
        None => RelayMode::Disabled,
    };
    let bind = |with_mdns: bool| {
        let mut builder = Endpoint::builder(presets::Minimal)
            .secret_key(SecretKey::from_bytes(&secret))
            .alpns(vec![SOURCE_ALPN.to_vec(), TRANSFER_ALPN.to_vec()])
            .relay_mode(relay_mode.clone());
        if with_mdns {
            builder = builder.address_lookup(MdnsAddressLookup::builder().service_name("misty"));
        }
        builder.bind()
    };
    let endpoint = match bind(mdns).await {
        Ok(endpoint) => endpoint,
        Err(_) if mdns => bind(false).await.map_err(peer_error)?,
        Err(error) => return Err(peer_error(error)),
    };
    let node = Arc::new(Node {
        endpoint,
        peers: Mutex::new(HashMap::new()),
        relay,
    });
    tokio::spawn(accept(node.clone()));
    Ok(node)
}

#[doc(hidden)]
pub fn start_with(node: Arc<Node>) -> bool {
    NETWORK.set(node).is_ok()
}

pub fn address() -> Option<(String, Vec<String>)> {
    Some(NETWORK.get()?.address())
}

pub fn peer_of(found: &serde_json::Value, mine: &str) -> Option<Peer> {
    let device = found
        .get("id")
        .or_else(|| found.get("device_id"))?
        .as_str()?
        .to_owned();
    if device.eq_ignore_ascii_case(mine) {
        return None;
    }
    let text = |key: &str| {
        found
            .get(key)
            .and_then(serde_json::Value::as_str)
            .unwrap_or("")
            .to_owned()
    };
    Some(Peer {
        device,
        name: text("name"),
        endpoint: text("endpoint_id"),
        addrs: found
            .get("addrs")
            .and_then(serde_json::Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|addr| addr.as_str().map(str::to_owned))
            .collect(),
        online: found
            .get("online")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false),
    })
}

pub fn peers_of(message: &serde_json::Value, mine: &str) -> Vec<Peer> {
    message
        .get("devices")
        .or_else(|| message.get("peers"))
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|found| peer_of(found, mine))
        .collect()
}

pub fn relay_of(message: &serde_json::Value) -> Option<String> {
    message
        .get("iroh_relay_url")
        .or_else(|| message.get("relay_url"))
        .and_then(serde_json::Value::as_str)
        .filter(|url| !url.trim().is_empty())
        .map(str::to_owned)
}

pub fn hello_message(device: &str, name: &str, platform: &str) -> Option<serde_json::Value> {
    let (endpoint_id, addrs) = address()?;
    Some(serde_json::json!({
        "type": "device.hello",
        "device_id": device,
        "name": name,
        "platform": platform,
        "endpoint_id": endpoint_id,
        "addrs": addrs,
    }))
}

pub fn set_peers(peers: Vec<Peer>) {
    if let Some(network) = NETWORK.get() {
        network.set_peers(peers);
    }
}

pub fn peers() -> Vec<Peer> {
    NETWORK
        .get()
        .map(|network| network.peers())
        .unwrap_or_default()
}

fn known_device(node: &Node, remote: &EndpointId) -> Option<Peer> {
    let remote = remote.to_string();
    node.known()
        .values()
        .find(|peer| peer.endpoint.eq_ignore_ascii_case(&remote))
        .cloned()
}

async fn accept(node: Arc<Node>) {
    while let Some(incoming) = node.endpoint.accept().await {
        let node = node.clone();
        tokio::spawn(async move {
            let Ok(connection) = incoming.await else {
                return;
            };
            if known_device(&node, &connection.remote_id()).is_none() {
                connection.close(1u32.into(), b"not one of this account's computers");
                return;
            }
            serve(connection).await;
        });
    }
}

async fn write_message<T: Serialize>(send: &mut SendStream, message: &T) -> SourceResult<()> {
    let bytes = rmp_serde::to_vec_named(message).map_err(peer_error)?;
    send.write_all(&(bytes.len() as u32).to_be_bytes())
        .await
        .map_err(peer_error)?;
    send.write_all(&bytes).await.map_err(peer_error)?;
    Ok(())
}

async fn read_message<T: for<'de> Deserialize<'de>>(recv: &mut RecvStream) -> SourceResult<T> {
    let mut length = [0u8; 4];
    recv.read_exact(&mut length).await.map_err(peer_error)?;
    let length = u32::from_be_bytes(length);
    if length > MESSAGE_MOST {
        return Err(SourceError::Peer("That message is too large.".into()));
    }
    let mut bytes = vec![0u8; length as usize];
    recv.read_exact(&mut bytes).await.map_err(peer_error)?;
    rmp_serde::from_slice(&bytes).map_err(peer_error)
}

fn shared(id: &str) -> SourceResult<Source> {
    let source = Sources::get()?.source(&SourceId(id.to_owned()))?;
    if !source.shared || source.local_root().is_none() {
        return Err(SourceError::Peer(
            "That source isn't shared with your other computers.".into(),
        ));
    }
    Ok(source)
}

fn writable(id: &str) -> SourceResult<Source> {
    let source = shared(id)?;
    if !source.peer_writes {
        return Err(SourceError::Peer(
            "Changing that place from your other computers isn't turned on there.".into(),
        ));
    }
    Ok(source)
}

fn single(name: &str) -> SourceResult<()> {
    if name.is_empty() || name == "." || name == ".." || name.contains(['/', '\\']) {
        return Err(SourceError::Invalid("That name can't be used.".into()));
    }
    Ok(())
}

fn root_of(source: &Source) -> PathBuf {
    source.local_root().unwrap_or(Path::new("")).to_path_buf()
}

fn landed_at(folder: &str, name: &str) -> String {
    if folder.is_empty() {
        name.to_owned()
    } else {
        format!("{folder}/{name}")
    }
}

fn plain(path: &str) -> SourceResult<()> {
    if path.split(['/', '\\']).any(|part| part == "..") || path.starts_with('/') {
        return Err(SourceError::Invalid("That path can't be used.".into()));
    }
    Ok(())
}

async fn answer(request: Request, recv: &mut RecvStream) -> Answer {
    let checked = match &request {
        Request::List { path, .. } | Request::Stat { path, .. } | Request::Read { path, .. } => {
            plain(path)
        }
        Request::Put { folder, name, .. } | Request::Send { folder, name, .. } => {
            plain(folder).and_then(|()| single(name))
        }
        Request::MakeFolder { folder, name, .. } => plain(folder).and_then(|()| single(name)),
        Request::Rename { path, name, .. } => plain(path).and_then(|()| single(name)),
        Request::Move { path, to, .. } => plain(path).and_then(|()| plain(to)),
        Request::Trash { paths, .. } => paths.iter().try_for_each(|path| plain(path)),
        _ => Ok(()),
    };
    if let Err(error) = checked {
        return Answer::Refused(error.to_string());
    }
    let result: SourceResult<Answer> = async {
        match request {
            Request::ListSources => {
                let sources = Sources::get()?;
                let listed = sources
                    .list()?
                    .into_iter()
                    .filter(|source| source.shared && source.local_root().is_some())
                    .map(|source| SharedSource {
                        writable: source.peer_writes,
                        id: source.id.0,
                        name: source.name,
                        kind: source.kind.as_str().to_owned(),
                        records: source.records,
                    })
                    .collect();
                Ok(Answer::Sources(listed))
            }
            Request::List { source, path } => {
                let source = shared(&source)?;
                let local = Local::new(source.local_root().unwrap_or(Path::new("")));
                Ok(Answer::Listing(local.list(&path).await?))
            }
            Request::Stat { source, path } => {
                let source = shared(&source)?;
                let local = Local::new(source.local_root().unwrap_or(Path::new("")));
                Ok(Answer::Item(local.stat(&path).await?))
            }
            Request::Read {
                source,
                path,
                offset,
                len,
            } => {
                let source = shared(&source)?;
                let local = Local::new(source.local_root().unwrap_or(Path::new("")));
                Ok(Answer::Bytes(
                    local.read_range(&path, offset, len.min(READ_MOST)).await?,
                ))
            }
            Request::Walk { source } => {
                let source = shared(&source)?;
                let store = Sources::get()?.store(&source.id)?;
                let mut out = Vec::new();
                let mut folders = vec![String::new()];
                while let Some(folder) = folders.pop() {
                    for record in store.children(&folder, 100_000)? {
                        if record.folder {
                            folders.push(record.path.clone());
                        }
                        out.push(Stat {
                            name: record.name,
                            folder: record.folder,
                            size: record.size,
                            modified: record.modified,
                            etag: record.content_id,
                            path: record.path,
                        });
                    }
                }
                Ok(Answer::Listing(out))
            }
            Request::Put {
                source,
                folder,
                name,
                size,
            } => {
                let source = writable(&source)?;
                let landed = receive(&root_of(&source), &folder, &name, size, recv).await?;
                Ok(Answer::Landed { path: landed })
            }
            Request::Send {
                from,
                folder,
                name,
                size,
            } => {
                let inbox = INBOX.get().ok_or_else(|| {
                    SourceError::Peer("This computer can't take files right now.".into())
                })?;
                let dir = store::absolute(&inbox.dir, &folder);
                file_access::fs::create_dir_all(&dir)?;
                let landed = receive(&inbox.dir, &folder, &name, size, recv).await?;
                (inbox.received)(&from, &store::absolute(&inbox.dir, &landed));
                Ok(Answer::Landed { path: landed })
            }
            Request::MakeFolder {
                source,
                folder,
                name,
            } => {
                let source = writable(&source)?;
                let made = store::absolute(&root_of(&source), &landed_at(&folder, &name));
                if !file_access::fs::is_dir(&made) {
                    file_access::fs::create_dir(&made)?;
                }
                Ok(Answer::Landed {
                    path: landed_at(&folder, &name),
                })
            }
            Request::Rename { source, path, name } => {
                let source = writable(&source)?;
                let root = root_of(&source);
                let folder = store::parent_of(&path).to_owned();
                let to = landed_at(&folder, &name);
                let target = store::absolute(&root, &to);
                if file_access::fs::exists(&target) {
                    return Err(SourceError::Invalid(format!("{name} is already there.")));
                }
                file_access::fs::rename(store::absolute(&root, &path), &target)?;
                Ok(Answer::Landed { path: to })
            }
            Request::Move { source, path, to } => {
                let source = writable(&source)?;
                let root = root_of(&source);
                let to = landed_at(to.trim_matches('/'), store::name_of(&path));
                let target = store::absolute(&root, &to);
                if file_access::fs::exists(&target) {
                    return Err(SourceError::Invalid(format!(
                        "{} is already there.",
                        store::name_of(&path)
                    )));
                }
                file_access::fs::rename(store::absolute(&root, &path), &target)?;
                Ok(Answer::Landed { path: to })
            }
            Request::Trash { source, paths } => {
                let source = writable(&source)?;
                let root = root_of(&source);
                for path in paths {
                    crate::sync::trash_here(&store::absolute(&root, &path))
                        .map_err(SourceError::Peer)?;
                }
                Ok(Answer::Ready)
            }
        }
    }
    .await;
    result.unwrap_or_else(|error| Answer::Refused(error.to_string()))
}

async fn receive(
    root: &Path,
    folder: &str,
    name: &str,
    size: u64,
    recv: &mut RecvStream,
) -> SourceResult<String> {
    use std::io::Write;
    if name.contains('/') || name.contains('\\') || name == ".." || name.is_empty() {
        return Err(SourceError::Invalid("That name can't be used.".into()));
    }
    if folder.split('/').any(|part| part == "..") {
        return Err(SourceError::Invalid("That folder can't be used.".into()));
    }
    let dir_path = store::absolute(root, folder);
    let dir = file_access::disk::CheckedDir::open(&dir_path, file_access::Access::Write)?;
    let part = std::ffi::OsString::from(format!(".misty-{}.part", uuid::Uuid::new_v4().simple()));
    let mut file = dir.create_file(&part)?;
    let mut left = size;
    let mut buffer = vec![0u8; 256 * 1024];
    while left > 0 {
        let want = (left as usize).min(buffer.len());
        recv.read_exact(&mut buffer[..want])
            .await
            .map_err(peer_error)?;
        file.write_all(&buffer[..want])?;
        left -= want as u64;
    }
    file.sync_all()?;
    drop(file);
    let landed =
        file_access::disk::place::rename_keep_both(&dir, &part, &dir, std::ffi::OsStr::new(name))
            .inspect_err(|_| {
            let _ = dir.remove_file(&part);
        })?;
    Ok(format!(
        "{}{}",
        if folder.is_empty() {
            String::new()
        } else {
            format!("{folder}/")
        },
        landed.to_string_lossy()
    ))
}

async fn serve(connection: Connection) {
    let alpn = connection.alpn().to_vec();
    while let Ok((mut send, mut recv)) = connection.accept_bi().await {
        let alpn = alpn.clone();
        tokio::spawn(async move {
            let Ok(request) = read_message::<Request>(&mut recv).await else {
                return;
            };
            let streamed = matches!(request, Request::Put { .. } | Request::Send { .. });
            let allowed = match alpn.as_slice() {
                TRANSFER_ALPN => streamed,
                SOURCE_ALPN => !streamed,
                _ => false,
            };
            let reply = if allowed {
                if streamed {
                    let _ = write_message(&mut send, &Answer::Ready).await;
                }
                answer(request, &mut recv).await
            } else {
                Answer::Refused("That isn't asked on this protocol.".into())
            };
            let _ = write_message(&mut send, &reply).await;
            let _ = send.finish();
        });
    }
}

fn target(network: &Node, device: &str) -> SourceResult<EndpointAddr> {
    let peer = network.known().get(device).cloned().ok_or_else(|| {
        SourceError::Peer("That computer isn't one of yours, or it's offline.".into())
    })?;
    let id: EndpointId = peer.endpoint.parse().map_err(peer_error)?;
    let mut addr = EndpointAddr::new(id);
    if let Some(url) = &network.relay {
        addr = addr.with_relay_url(url.clone());
    }
    for ip in &peer.addrs {
        if let Ok(ip) = ip.parse::<std::net::SocketAddr>() {
            addr = addr.with_ip_addr(ip);
        }
    }
    Ok(addr)
}

async fn ask(network: &Node, device: &str, alpn: &[u8], request: Request) -> SourceResult<Answer> {
    let addr = target(network, device)?;
    let connection = network
        .endpoint
        .connect(addr, alpn)
        .await
        .map_err(peer_error)?;
    let (mut send, mut recv) = connection.open_bi().await.map_err(peer_error)?;
    write_message(&mut send, &request).await?;
    let _ = send.finish();
    let answer = read_message::<Answer>(&mut recv).await?;
    if let Answer::Refused(reason) = answer {
        return Err(SourceError::Peer(reason));
    }
    Ok(answer)
}

pub async fn shared_sources(device: &str) -> SourceResult<Vec<SharedSource>> {
    network()?.shared_sources(device).await
}

pub async fn send_file(
    device: &str,
    source: &str,
    folder: &str,
    from: &Path,
) -> SourceResult<String> {
    stream(device, from, |name, size| Request::Put {
        source: source.to_owned(),
        folder: folder.to_owned(),
        name,
        size,
    })
    .await
}

pub async fn send_to_computer(
    device: &str,
    me: &str,
    folder: &str,
    from: &Path,
) -> SourceResult<String> {
    stream(device, from, |name, size| Request::Send {
        from: me.to_owned(),
        folder: folder.to_owned(),
        name,
        size,
    })
    .await
}

async fn stream(
    device: &str,
    from: &Path,
    request: impl FnOnce(String, u64) -> Request,
) -> SourceResult<String> {
    use std::io::Read;
    let name = from
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .ok_or_else(|| SourceError::Invalid("That isn't a file.".into()))?;
    let parent = from
        .parent()
        .ok_or_else(|| SourceError::Invalid("That isn't a file.".into()))?;
    let dir = file_access::disk::CheckedDir::open(parent, file_access::Access::Read)?;
    let mut file = dir.open_file(std::ffi::OsStr::new(&name))?;
    let size = file.metadata()?.len();
    let network = network()?;
    let addr = target(network, device)?;
    let connection = network
        .endpoint
        .connect(addr, TRANSFER_ALPN)
        .await
        .map_err(peer_error)?;
    let (mut send, mut recv) = connection.open_bi().await.map_err(peer_error)?;
    write_message(&mut send, &request(name, size)).await?;
    match read_message::<Answer>(&mut recv).await? {
        Answer::Ready => {}
        Answer::Refused(reason) => return Err(SourceError::Peer(reason)),
        _ => {
            return Err(SourceError::Peer(
                "That computer answered something else.".into(),
            ))
        }
    }
    let mut buffer = vec![0u8; 256 * 1024];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        send.write_all(&buffer[..read]).await.map_err(peer_error)?;
    }
    let _ = send.finish();
    match read_message::<Answer>(&mut recv).await? {
        Answer::Landed { path } => Ok(path),
        Answer::Refused(reason) => Err(SourceError::Peer(reason)),
        _ => Err(SourceError::Peer(
            "That computer answered something else.".into(),
        )),
    }
}

pub struct PeerProvider {
    device: String,
    source: String,
    root: String,
}

impl PeerProvider {
    pub fn for_source(source: &Source) -> SourceResult<Self> {
        let Origin::Computer {
            device,
            source: remote,
            root,
            ..
        } = &source.origin
        else {
            return Err(SourceError::Invalid(
                "That isn't on another computer.".into(),
            ));
        };
        Ok(Self {
            device: device.clone(),
            source: remote.clone(),
            root: root.trim_matches('/').to_owned(),
        })
    }

    fn full(&self, path: &str) -> String {
        match (self.root.is_empty(), path.is_empty()) {
            (true, _) => path.to_owned(),
            (false, true) => self.root.clone(),
            (false, false) => format!("{}/{path}", self.root),
        }
    }

    fn local(&self, path: String) -> String {
        if self.root.is_empty() {
            return path;
        }
        path.strip_prefix(&format!("{}/", self.root))
            .unwrap_or(&path)
            .to_owned()
    }

    async fn change(&self, request: Request) -> SourceResult<String> {
        match ask(network()?, &self.device, SOURCE_ALPN, request).await? {
            Answer::Landed { path } => Ok(self.local(path)),
            Answer::Ready => Ok(String::new()),
            _ => Err(SourceError::Peer(
                "That computer answered something else.".into(),
            )),
        }
    }

    pub async fn make_folder(&self, folder: &str, name: &str) -> SourceResult<String> {
        self.change(Request::MakeFolder {
            source: self.source.clone(),
            folder: self.full(folder),
            name: name.to_owned(),
        })
        .await
    }

    pub async fn rename(&self, path: &str, name: &str) -> SourceResult<String> {
        self.change(Request::Rename {
            source: self.source.clone(),
            path: self.full(path),
            name: name.to_owned(),
        })
        .await
    }

    pub async fn move_to(&self, path: &str, to: &str) -> SourceResult<String> {
        self.change(Request::Move {
            source: self.source.clone(),
            path: self.full(path),
            to: self.full(to),
        })
        .await
    }

    pub async fn trash(&self, paths: &[String]) -> SourceResult<()> {
        self.change(Request::Trash {
            source: self.source.clone(),
            paths: paths.iter().map(|path| self.full(path)).collect(),
        })
        .await
        .map(|_| ())
    }

    pub async fn put_file(&self, folder: &str, from: &Path) -> SourceResult<String> {
        send_file(&self.device, &self.source, &self.full(folder), from)
            .await
            .map(|path| self.local(path))
    }

    pub async fn walk(&self) -> SourceResult<Vec<Stat>> {
        match ask(
            network()?,
            &self.device,
            SOURCE_ALPN,
            Request::Walk {
                source: self.source.clone(),
            },
        )
        .await?
        {
            Answer::Listing(all) => Ok(all
                .into_iter()
                .filter(|stat| {
                    self.root.is_empty() || stat.path.starts_with(&format!("{}/", self.root))
                })
                .map(|mut stat| {
                    stat.path = self.local(stat.path);
                    stat
                })
                .collect()),
            _ => Err(SourceError::Peer(
                "That computer answered something else.".into(),
            )),
        }
    }
}

impl ByteProvider for PeerProvider {
    fn stat<'a>(&'a self, path: &'a str) -> Boxed<'a, Stat> {
        Box::pin(async move {
            match ask(
                network()?,
                &self.device,
                SOURCE_ALPN,
                Request::Stat {
                    source: self.source.clone(),
                    path: self.full(path),
                },
            )
            .await?
            {
                Answer::Item(mut stat) => {
                    stat.path = self.local(stat.path);
                    Ok(stat)
                }
                _ => Err(SourceError::Peer(
                    "That computer answered something else.".into(),
                )),
            }
        })
    }

    fn list<'a>(&'a self, path: &'a str) -> Boxed<'a, Vec<Stat>> {
        Box::pin(async move {
            match ask(
                network()?,
                &self.device,
                SOURCE_ALPN,
                Request::List {
                    source: self.source.clone(),
                    path: self.full(path),
                },
            )
            .await?
            {
                Answer::Listing(items) => Ok(items
                    .into_iter()
                    .map(|mut stat| {
                        stat.path = self.local(stat.path);
                        stat
                    })
                    .collect()),
                _ => Err(SourceError::Peer(
                    "That computer answered something else.".into(),
                )),
            }
        })
    }

    fn read_range<'a>(&'a self, path: &'a str, offset: u64, len: u64) -> Boxed<'a, Vec<u8>> {
        Box::pin(async move {
            match ask(
                network()?,
                &self.device,
                SOURCE_ALPN,
                Request::Read {
                    source: self.source.clone(),
                    path: self.full(path),
                    offset,
                    len,
                },
            )
            .await?
            {
                Answer::Bytes(bytes) => Ok(bytes),
                _ => Err(SourceError::Peer(
                    "That computer answered something else.".into(),
                )),
            }
        })
    }
}

pub fn provider(source: &Source) -> SourceResult<Arc<PeerProvider>> {
    PeerProvider::for_source(source).map(Arc::new)
}
