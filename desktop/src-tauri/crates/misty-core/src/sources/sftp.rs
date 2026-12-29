//! SFTP on every system, spoken in Rust with no ssh program: russh for SSH and russh-sftp for the
//! files. Misty connects only to a server whose key this computer knows: in `~/.ssh/known_hosts`, or
//! in Misty's own `known_hosts` beside its places, where a server goes once the person has seen its
//! fingerprint and trusted it (`server_key`, `trust`). A key that differs from the one known is
//! refused, and Misty never writes to `~/.ssh`. Signing in takes the place's key file (its
//! passphrase, when it has one, from the keychain), or its password (from there too), or, with
//! neither, the keys the running SSH agent holds. A password goes out only once the server's key is
//! known, both when the server takes it at once and when it asks for it as a question. One
//! connection is kept while the place is open and made again when the server has closed it. A new
//! file goes up under a hidden name and takes its own only once it is whole and the name is free.
use std::{
    borrow::Cow,
    collections::{BTreeMap, HashMap},
    future::Future,
    path::PathBuf,
    sync::{Arc, Mutex as StdMutex, OnceLock},
    time::Duration,
};

use russh::{
    client,
    keys::{self, agent::client::AgentClient, agent::AgentIdentity, PrivateKeyWithHashAlg},
};
use russh_sftp::{
    client::{error::Error as SftpError, fs::File, SftpSession},
    protocol::{OpenFlags, StatusCode},
};
use serde::Serialize;
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncSeekExt, AsyncWrite, AsyncWriteExt},
    sync::Mutex,
};

use crate::sources::{names, reach::Stat, SourceError, SourceResult};

const CONNECT_WAIT: Duration = Duration::from_secs(20);
const MOST_QUESTIONS: usize = 4;

static KNOWN_HOSTS: OnceLock<PathBuf> = OnceLock::new();

pub fn set_known_hosts(path: PathBuf) {
    let _ = KNOWN_HOSTS.set(path);
}

#[derive(Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Standing {
    Known,
    Unknown,
    Changed,
}

#[cfg(feature = "computer")]
fn opened(path: &std::path::Path) -> std::io::Result<()> {
    crate::files::fs::File::open(path).map(drop)
}

#[cfg(not(feature = "computer"))]
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "a phone's app can only open its own folder"
)]
fn opened(path: &std::path::Path) -> std::io::Result<()> {
    std::fs::File::open(path).map(drop)
}

/// Every key this computer knows for a server: the person's own `known_hosts`, then Misty's.
fn known_keys(host: &str, port: u16) -> Result<Vec<keys::PublicKey>, keys::Error> {
    let theirs = home().map(|home| home.join(".ssh").join("known_hosts"));
    let mut found = Vec::new();
    for path in theirs.iter().chain(KNOWN_HOSTS.get()) {
        // The reader below takes a list it can't open for an empty one.
        match opened(path) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            opened => opened.map_err(keys::Error::IO)?,
        }
        let listed = keys::known_hosts::known_host_keys_path(host, port, path)?;
        found.extend(listed.into_iter().map(|(_, key)| key));
    }
    Ok(found)
}

/// A server that is known, but shows a key that isn't one of those known for it, has changed, even
/// when the new key is of another kind. A list that can't be read never counts as an empty one.
fn standing(host: &str, port: u16, key: &keys::PublicKey) -> Standing {
    match known_keys(host, port) {
        Ok(known) if known.iter().any(|one| one.key_data() == key.key_data()) => Standing::Known,
        Ok(known) if known.is_empty() => Standing::Unknown,
        _ => Standing::Changed,
    }
}

/// Asks a known server first for the kinds of key it is known by, so one that has several isn't
/// taken for changed.
fn config(host: &str, port: u16) -> Arc<client::Config> {
    let known: Vec<String> = known_keys(host, port)
        .unwrap_or_default()
        .iter()
        .map(|key| key.algorithm().to_string())
        .collect();
    let mut config = client::Config::default();
    let mut kinds = config.preferred.key.to_vec();
    kinds.sort_by_key(|kind| {
        let name = match kind {
            keys::Algorithm::Rsa { .. } => "ssh-rsa".to_owned(),
            other => other.to_string(),
        };
        !known.contains(&name)
    });
    config.preferred.key = Cow::Owned(kinds);
    Arc::new(config)
}

#[derive(Clone, Copy, PartialEq)]
enum HostKey {
    Unknown,
    Changed,
    Certificate,
}

#[derive(Default)]
struct Seen {
    refused: Option<HostKey>,
    key: Option<keys::PublicKey>,
}

struct Checker {
    host: String,
    port: u16,
    looking: bool,
    seen: Arc<StdMutex<Seen>>,
}

impl client::Handler for Checker {
    type Error = russh::Error;

    async fn check_server_key(
        &mut self,
        offered: &keys::PublicKeyOrCertificate,
    ) -> Result<bool, Self::Error> {
        let (verdict, key) = match offered {
            keys::PublicKeyOrCertificate::PublicKey { key, .. } => {
                let verdict = match standing(&self.host, self.port, key) {
                    Standing::Known => None,
                    Standing::Unknown => Some(HostKey::Unknown),
                    Standing::Changed => Some(HostKey::Changed),
                };
                (verdict, Some(key.clone()))
            }
            keys::PublicKeyOrCertificate::Certificate(_) => (Some(HostKey::Certificate), None),
        };
        if let Ok(mut seen) = self.seen.lock() {
            seen.refused = verdict;
            seen.key = key;
        }
        Ok(verdict.is_none() && !self.looking)
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerKey {
    pub host: String,
    pub port: u16,
    pub algorithm: String,
    pub fingerprint: String,
    pub key: String,
    pub standing: Standing,
}

pub async fn server_key(endpoint: &str) -> SourceResult<ServerKey> {
    let (_, host, port) = address(endpoint)?;
    let seen = Arc::new(StdMutex::new(Seen::default()));
    let checker = Checker {
        host: host.clone(),
        port,
        looking: true,
        seen: seen.clone(),
    };
    let reached = tokio::time::timeout(
        CONNECT_WAIT,
        client::connect(config(&host, port), (host.as_str(), port), checker),
    )
    .await
    .map_err(|_| SourceError::Offline("The server didn't answer in time.".into()))?;
    let found = seen
        .lock()
        .ok()
        .and_then(|seen| seen.key.clone().map(|key| (key, seen.refused)));
    let Some((key, refused)) = found else {
        return Err(match reached {
            Err(error) => ssh_error(error),
            Ok(_)
                if seen
                    .lock()
                    .is_ok_and(|seen| seen.refused == Some(HostKey::Certificate)) =>
            {
                SourceError::Cloud(
                    "This server signs in with a certificate, which Misty doesn't check yet."
                        .into(),
                )
            }
            Ok(_) => SourceError::Cloud("The server didn't show its key.".into()),
        });
    };
    let shown = key
        .to_openssh()
        .map_err(|_| SourceError::Cloud("The server's key couldn't be read.".into()))?;
    if let Ok(mut offered) = OFFERED.lock() {
        offered
            .get_or_insert_with(HashMap::new)
            .insert((host.clone(), port), key.clone());
    }
    Ok(ServerKey {
        algorithm: key.algorithm().to_string(),
        fingerprint: key.fingerprint(keys::HashAlg::Sha256).to_string(),
        key: shown,
        standing: match refused {
            None => Standing::Known,
            Some(HostKey::Changed) => Standing::Changed,
            Some(_) => Standing::Unknown,
        },
        host,
        port,
    })
}

type Offered = HashMap<(String, u16), keys::PublicKey>;

/// The key each server last showed Misty, so only a key a server really has can be trusted.
static OFFERED: StdMutex<Option<Offered>> = StdMutex::new(None);

/// Remembers a server's key once the person has accepted the fingerprint `server_key` showed.
pub fn trust(host: &str, port: u16, key: &str) -> SourceResult<()> {
    let key = keys::PublicKey::from_openssh(key)
        .map_err(|_| SourceError::Invalid("That isn't a server key.".into()))?;
    match standing(host, port, &key) {
        Standing::Known => return Ok(()),
        Standing::Changed => return Err(SourceError::Invalid(
            "This server's key isn't the one this device knows for it, so Misty won't trust it."
                .into(),
        )),
        Standing::Unknown => {}
    }
    let offered = OFFERED.lock().is_ok_and(|offered| {
        offered
            .as_ref()
            .and_then(|offered| offered.get(&(host.to_owned(), port)))
            .is_some_and(|seen| seen.key_data() == key.key_data())
    });
    if !offered {
        return Err(SourceError::Invalid(
            "That isn't the key this server showed. Look at its key again.".into(),
        ));
    }
    let path = KNOWN_HOSTS
        .get()
        .ok_or_else(|| SourceError::Cloud("Misty can't keep server keys yet.".into()))?;
    keys::known_hosts::learn_known_hosts_path(host, port, &key, path)
        .map_err(|_| SourceError::Cloud("The server's key couldn't be kept.".into()))
}

struct Held {
    handle: client::Handle<Checker>,
    session: Arc<SftpSession>,
    root: String,
}

/// The person's own key: a file on this computer, or on a phone the text of one, kept as a secret.
enum Key {
    File(PathBuf),
    Text(String),
}

pub struct Sftp {
    host: String,
    port: u16,
    user: String,
    key: Option<Key>,
    passphrase: Option<String>,
    password: Option<String>,
    root: String,
    held: Mutex<Option<Held>>,
}

fn home() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}

fn expanded(path: &str) -> PathBuf {
    match path.strip_prefix("~/").or_else(|| path.strip_prefix("~\\")) {
        Some(rest) => home().map_or_else(|| PathBuf::from(path), |home| home.join(rest)),
        None if path == "~" => home().unwrap_or_else(|| PathBuf::from(path)),
        None => PathBuf::from(path),
    }
}

fn address(endpoint: &str) -> SourceResult<(Option<String>, String, u16)> {
    let rest = endpoint
        .trim()
        .trim_start_matches("ssh://")
        .trim_start_matches("sftp://")
        .trim_end_matches('/');
    let (user, rest) = match rest.rsplit_once('@') {
        Some((user, rest)) => (Some(user.to_owned()).filter(|user| !user.is_empty()), rest),
        None => (None, rest),
    };
    let bad = || SourceError::Invalid("Write the server's address, such as nas.local:22.".into());
    let (host, port) = if let Some(bracketed) = rest.strip_prefix('[') {
        let (host, after) = bracketed.split_once(']').ok_or_else(bad)?;
        let port = match after.strip_prefix(':') {
            Some(port) => port.parse().map_err(|_| bad())?,
            None if after.is_empty() => 22,
            None => return Err(bad()),
        };
        (host.to_owned(), port)
    } else {
        match rest.rsplit_once(':') {
            Some((host, port)) if !host.contains(':') => {
                (host.to_owned(), port.parse().map_err(|_| bad())?)
            }
            _ => (rest.to_owned(), 22),
        }
    };
    if host.is_empty() || host.contains('/') {
        return Err(bad());
    }
    // A name is one server however it is typed, and lists of known keys hold it in lower case.
    Ok((user, host.to_ascii_lowercase(), port))
}

fn missing(error: &SftpError) -> bool {
    matches!(error, SftpError::Status(status) if status.status_code == StatusCode::NoSuchFile)
}

fn broken(error: &SftpError) -> bool {
    matches!(
        error,
        SftpError::IO(_) | SftpError::Timeout | SftpError::UnexpectedPacket
    )
}

/// A server's own words are left out: they may hold anything, and end up on the page.
fn sftp_error(error: SftpError) -> SourceError {
    match error {
        SftpError::Status(status) => match status.status_code {
            StatusCode::NoSuchFile => SourceError::Missing,
            StatusCode::PermissionDenied => SourceError::Refused,
            StatusCode::NoConnection | StatusCode::ConnectionLost => lost(),
            StatusCode::OpUnsupported => SourceError::Cloud("The server can't do that.".into()),
            _ => SourceError::Cloud("The server couldn't do that.".into()),
        },
        SftpError::Timeout => SourceError::Offline("The server stopped answering.".into()),
        SftpError::IO(_) => lost(),
        SftpError::UnexpectedBehavior(why) => SourceError::Cloud(why),
        _ => SourceError::Cloud("The server's answer couldn't be read.".into()),
    }
}

fn lost() -> SourceError {
    SourceError::Offline("The connection to the server was lost.".into())
}

fn ssh_error(_: russh::Error) -> SourceError {
    SourceError::Offline("The server can't be reached.".into())
}

fn joined(root: &str, path: &str) -> String {
    let path = path.trim_matches('/');
    if path.is_empty() {
        root.to_owned()
    } else if root.ends_with('/') {
        format!("{root}{path}")
    } else {
        format!("{root}/{path}")
    }
}

fn stat_of(path: &str, meta: &russh_sftp::client::fs::Metadata) -> Stat {
    let clean = path.trim_matches('/').to_owned();
    Stat {
        name: names::name_of(&clean).to_owned(),
        folder: meta.is_dir(),
        size: if meta.is_dir() { 0 } else { meta.len() },
        modified: meta.mtime.map_or(0, |seconds| i64::from(seconds) * 1000),
        etag: None,
        online_only: false,
        path: clean,
    }
}

async fn by_agent<S>(
    handle: &mut client::Handle<Checker>,
    user: &str,
    mut agent: AgentClient<S>,
) -> bool
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let Ok(identities) = agent.request_identities().await else {
        return false;
    };
    let hash = handle
        .best_supported_rsa_hash()
        .await
        .ok()
        .flatten()
        .flatten();
    for identity in identities {
        let AgentIdentity::PublicKey { key, .. } = identity else {
            continue;
        };
        if let Ok(answer) = handle
            .authenticate_publickey_with(user, key, hash, &mut agent)
            .await
        {
            if answer.success() {
                return true;
            }
        }
    }
    false
}

#[cfg(unix)]
async fn agent_signs_in(handle: &mut client::Handle<Checker>, user: &str) -> bool {
    match AgentClient::connect_env().await {
        Ok(agent) => by_agent(handle, user, agent).await,
        Err(_) => false,
    }
}

#[cfg(windows)]
async fn agent_signs_in(handle: &mut client::Handle<Checker>, user: &str) -> bool {
    if let Ok(agent) = AgentClient::connect_named_pipe(r"\\.\pipe\openssh-ssh-agent").await {
        if by_agent(handle, user, agent).await {
            return true;
        }
    }
    match AgentClient::connect_pageant().await {
        Ok(agent) => by_agent(handle, user, agent).await,
        Err(_) => false,
    }
}

#[cfg(not(any(unix, windows)))]
async fn agent_signs_in(_: &mut client::Handle<Checker>, _: &str) -> bool {
    false
}

/// Signs in with a password, given outright or as the answer to the server's one hidden question.
async fn password_signs_in(
    handle: &mut client::Handle<Checker>,
    user: &str,
    password: &str,
) -> SourceResult<bool> {
    let answer = handle
        .authenticate_password(user, password)
        .await
        .map_err(ssh_error)?;
    if answer.success() {
        return Ok(true);
    }
    let mut asked = handle
        .authenticate_keyboard_interactive_start(user, None::<String>)
        .await
        .map_err(ssh_error)?;
    let mut answered = false;
    for _ in 0..MOST_QUESTIONS {
        let prompts = match asked {
            client::KeyboardInteractiveAuthResponse::Success => return Ok(true),
            client::KeyboardInteractiveAuthResponse::Failure { .. } => return Ok(false),
            client::KeyboardInteractiveAuthResponse::InfoRequest { prompts, .. } => prompts,
        };
        // The password answers one question that hides what is typed, and no other.
        let answers = match prompts.as_slice() {
            [] => Vec::new(),
            [only] if !only.echo && !answered => {
                answered = true;
                vec![password.to_owned()]
            }
            _ => return Ok(false),
        };
        asked = handle
            .authenticate_keyboard_interactive_respond(answers)
            .await
            .map_err(ssh_error)?;
    }
    Ok(false)
}

impl Sftp {
    pub fn new(
        root: &str,
        options: &BTreeMap<String, String>,
        secrets: &BTreeMap<String, String>,
    ) -> SourceResult<Self> {
        let endpoint = options
            .get("endpoint")
            .map(String::as_str)
            .filter(|endpoint| !endpoint.trim().is_empty())
            .ok_or_else(|| SourceError::Invalid("The storage needs endpoint.".into()))?;
        let (named, host, port) = address(endpoint)?;
        let user = options
            .get("user")
            .map(|user| user.trim().to_owned())
            .filter(|user| !user.is_empty())
            .or(named)
            .ok_or_else(|| SourceError::Invalid("The storage needs user.".into()))?;
        let key = options
            .get("key")
            .map(|key| key.trim())
            .filter(|key| !key.is_empty())
            .map(|key| Key::File(expanded(key)));
        let secret = |name: &str| secrets.get(name).filter(|text| !text.is_empty()).cloned();
        let key = secret("private_key").map(Key::Text).or(key);
        Ok(Self {
            host,
            port,
            user,
            key,
            passphrase: secret("passphrase"),
            password: secret("password"),
            root: root.trim().to_owned(),
            held: Mutex::new(None),
        })
    }

    async fn connect(&self) -> SourceResult<Held> {
        let seen = Arc::new(StdMutex::new(Seen::default()));
        let checker = Checker {
            host: self.host.clone(),
            port: self.port,
            looking: false,
            seen: seen.clone(),
        };
        let reached = tokio::time::timeout(
            CONNECT_WAIT,
            client::connect(
                config(&self.host, self.port),
                (self.host.as_str(), self.port),
                checker,
            ),
        )
        .await
        .map_err(|_| SourceError::Offline("The server didn't answer in time.".into()))?;
        let mut handle = match reached {
            Ok(handle) => handle,
            Err(error) => {
                let verdict = seen.lock().ok().and_then(|seen| seen.refused);
                return Err(match verdict {
                    Some(HostKey::Unknown) => SourceError::Cloud(
                        "Misty doesn't know this server's key on this device yet. Add the place again to see the key and trust it."
                            .into(),
                    ),
                    Some(HostKey::Changed) => SourceError::Cloud(
                        "This server's key isn't the one this device knows for it, so Misty won't connect. Check with whoever runs the server."
                            .into(),
                    ),
                    Some(HostKey::Certificate) => SourceError::Cloud(
                        "This server signs in with a certificate, which Misty doesn't check yet."
                            .into(),
                    ),
                    None => ssh_error(error),
                });
            }
        };
        let signed_in = match (&self.key, &self.password) {
            (Some(key), _) => {
                let passphrase = self.passphrase.as_deref();
                let read = match key {
                    Key::File(path) => keys::load_secret_key(path, passphrase),
                    Key::Text(text) => keys::decode_secret_key(text.trim(), passphrase),
                };
                let key = read.map_err(|error| match (error, key) {
                    (keys::Error::KeyIsEncrypted, _) => {
                        SourceError::Invalid("The key needs its passphrase.".into())
                    }
                    (keys::Error::IO(error), Key::File(path))
                        if error.kind() == std::io::ErrorKind::NotFound =>
                    {
                        SourceError::Invalid(format!("There's no key file at {}.", path.display()))
                    }
                    _ => SourceError::Invalid(
                        "The key couldn't be read. Check its passphrase.".into(),
                    ),
                })?;
                let hash = handle
                    .best_supported_rsa_hash()
                    .await
                    .ok()
                    .flatten()
                    .flatten();
                handle
                    .authenticate_publickey(
                        self.user.as_str(),
                        PrivateKeyWithHashAlg::new(Arc::new(key), hash),
                    )
                    .await
                    .map_err(ssh_error)?
                    .success()
            }
            (None, Some(password)) => password_signs_in(&mut handle, &self.user, password).await?,
            (None, None) => agent_signs_in(&mut handle, &self.user).await,
        };
        if !signed_in {
            return Err(SourceError::Cloud(
                match (&self.key, &self.password) {
                    (Some(_), _) => "The server didn't accept this user and key.",
                    (None, Some(_)) => "The server didn't accept this user and password.",
                    (None, None) => {
                        "The server didn't accept any key the SSH agent holds. Name a key file or write a password instead."
                    }
                }
                .into(),
            ));
        }
        let channel = handle.channel_open_session().await.map_err(ssh_error)?;
        channel
            .request_subsystem(true, "sftp")
            .await
            .map_err(ssh_error)?;
        let session = SftpSession::new(channel.into_stream())
            .await
            .map_err(sftp_error)?;
        let root = match self.root.as_str() {
            "" | "~" | "." => session.canonicalize(".").await.map_err(sftp_error)?,
            absolute if absolute.starts_with('/') => absolute.trim_end_matches('/').to_owned(),
            relative => session
                .canonicalize(relative.trim_start_matches("~/"))
                .await
                .map_err(sftp_error)?,
        };
        let root = if root.is_empty() {
            "/".to_owned()
        } else {
            root
        };
        Ok(Held {
            handle,
            session: Arc::new(session),
            root,
        })
    }

    async fn session(&self) -> SourceResult<(Arc<SftpSession>, String)> {
        let mut held = self.held.lock().await;
        if let Some(open) = held.as_ref().filter(|open| !open.handle.is_closed()) {
            return Ok((open.session.clone(), open.root.clone()));
        }
        let open = self.connect().await?;
        let answer = (open.session.clone(), open.root.clone());
        *held = Some(open);
        Ok(answer)
    }

    async fn forget(&self) {
        *self.held.lock().await = None;
    }

    async fn run<T, F, Fut>(&self, op: F) -> SourceResult<T>
    where
        F: Fn(Arc<SftpSession>, String) -> Fut,
        Fut: Future<Output = Result<T, SftpError>>,
    {
        let (session, root) = self.session().await?;
        match op(session, root).await {
            Err(error) if broken(&error) => {
                self.forget().await;
                let (session, root) = self.session().await?;
                op(session, root).await.map_err(sftp_error)
            }
            other => other.map_err(sftp_error),
        }
    }

    pub async fn check(&self) -> SourceResult<()> {
        let folder = self
            .run(|session, root| async move { session.metadata(root).await })
            .await?;
        if folder.is_dir() {
            Ok(())
        } else {
            Err(SourceError::Invalid(
                "The folder on the server isn't a folder.".into(),
            ))
        }
    }

    pub async fn stat(&self, path: &str) -> SourceResult<Stat> {
        let meta = self
            .run(|session, root| async move { session.metadata(joined(&root, path)).await })
            .await?;
        Ok(stat_of(path, &meta))
    }

    pub async fn list(&self, path: &str) -> SourceResult<Vec<Stat>> {
        let folder = path.trim_matches('/').to_owned();
        let folder = folder.as_str();
        self.run(|session, root| async move {
            let mut found = Vec::new();
            for entry in session.read_dir(joined(&root, folder)).await? {
                let name = entry.file_name();
                let inner = if folder.is_empty() {
                    name.clone()
                } else {
                    format!("{folder}/{name}")
                };
                let mut meta = entry.metadata();
                if meta.is_symlink() {
                    match session.metadata(joined(&root, &inner)).await {
                        Ok(followed) => meta = followed,
                        Err(_) => continue,
                    }
                }
                found.push(stat_of(&inner, &meta));
            }
            Ok(found)
        })
        .await
    }

    /// The names of a folder's links.
    pub(crate) async fn links(&self, folder: &str) -> SourceResult<Vec<String>> {
        self.run(|session, root| async move {
            Ok(session
                .read_dir(joined(&root, folder))
                .await?
                .filter(|entry| entry.metadata().is_symlink())
                .map(|entry| entry.file_name())
                .collect())
        })
        .await
    }

    pub(crate) async fn is_link(&self, path: &str) -> SourceResult<bool> {
        self.run(|session, root| async move {
            Ok(session
                .symlink_metadata(joined(&root, path))
                .await?
                .is_symlink())
        })
        .await
    }

    /// Removes a folder that has nothing in it, which the server itself makes sure of.
    pub(crate) async fn remove_empty(&self, folder: &str) -> SourceResult<()> {
        let (session, root) = self.session().await?;
        session
            .remove_dir(joined(&root, folder))
            .await
            .map_err(sftp_error)
    }

    /// What is in a folder, but its links.
    pub(crate) async fn entries(&self, folder: &str) -> SourceResult<Vec<Stat>> {
        self.run(|session, root| async move {
            let mut found = Vec::new();
            for entry in session.read_dir(joined(&root, folder)).await? {
                let meta = entry.metadata();
                if meta.is_symlink() {
                    continue;
                }
                let name = entry.file_name();
                let inner = if folder.is_empty() {
                    name
                } else {
                    format!("{folder}/{name}")
                };
                found.push(stat_of(&inner, &meta));
            }
            Ok(found)
        })
        .await
    }

    pub async fn read_range(&self, path: &str, offset: u64, len: u64) -> SourceResult<Vec<u8>> {
        self.run(|session, root| async move {
            let mut file = session.open(joined(&root, path)).await?;
            let size = file.metadata().await?.len();
            let end = offset
                .saturating_add(len.min(crate::sources::reach::READ_MOST))
                .min(size);
            if offset >= end {
                return Ok(Vec::new());
            }
            file.seek(std::io::SeekFrom::Start(offset))
                .await
                .map_err(|error| SftpError::IO(error.to_string()))?;
            let mut buffer = vec![0u8; (end - offset) as usize];
            let mut filled = 0;
            while filled < buffer.len() {
                let read = file
                    .read(&mut buffer[filled..])
                    .await
                    .map_err(|error| SftpError::IO(error.to_string()))?;
                if read == 0 {
                    break;
                }
                filled += read;
            }
            buffer.truncate(filled);
            Ok(buffer)
        })
        .await
    }

    pub async fn make_folder(&self, path: &str) -> SourceResult<()> {
        let path = path.trim_matches('/');
        if path.is_empty() {
            return Ok(());
        }
        let mut walked = String::new();
        for part in path.split('/').filter(|part| !part.is_empty()) {
            if !walked.is_empty() {
                walked.push('/');
            }
            walked.push_str(part);
            let step = walked.as_str();
            self.run(|session, root| async move {
                let full = joined(&root, step);
                match session.metadata(full.clone()).await {
                    Ok(meta) if meta.is_dir() => Ok(()),
                    Ok(_) => Err(SftpError::UnexpectedBehavior(format!(
                        "{step} is a file, not a folder."
                    ))),
                    Err(error) if missing(&error) => session.create_dir(full).await,
                    Err(error) => Err(error),
                }
            })
            .await?;
        }
        Ok(())
    }

    pub async fn upload(&self, path: &str, size: u64) -> SourceResult<SftpUpload> {
        let (session, root) = self.session().await?;
        let hidden = joined(&root, &crate::sources::cloud::beside(path));
        let file = session
            .open_with_flags(
                hidden.clone(),
                OpenFlags::CREATE | OpenFlags::EXCLUDE | OpenFlags::WRITE,
            )
            .await
            .map_err(sftp_error)?;
        Ok(SftpUpload {
            file,
            session,
            hidden,
            to: joined(&root, path),
            size,
        })
    }

    pub async fn rename(&self, from: &str, to: &str) -> SourceResult<()> {
        let (session, root) = self.session().await?;
        move_free(&session, &joined(&root, from), &joined(&root, to)).await
    }

    /// Deletes a file, or a folder with all that is in it. A link goes, not what it leads to.
    pub async fn delete(&self, path: &str) -> SourceResult<()> {
        let (session, root) = self.session().await?;
        let top = joined(&root, path);
        let meta = session
            .symlink_metadata(top.clone())
            .await
            .map_err(sftp_error)?;
        if !meta.is_dir() {
            return session.remove_file(top).await.map_err(sftp_error);
        }
        let mut open = vec![top];
        let mut folders = Vec::new();
        while let Some(folder) = open.pop() {
            for entry in session.read_dir(folder.clone()).await.map_err(sftp_error)? {
                let inner = format!("{folder}/{}", entry.file_name());
                if entry.metadata().is_dir() {
                    open.push(inner);
                } else {
                    session.remove_file(inner).await.map_err(sftp_error)?;
                }
            }
            folders.push(folder);
        }
        for folder in folders.into_iter().rev() {
            session.remove_dir(folder).await.map_err(sftp_error)?;
        }
        Ok(())
    }
}

/// SFTP's own rename refuses a name in use, but not every server keeps to that, so it is looked
/// for first.
async fn move_free(session: &SftpSession, from: &str, to: &str) -> SourceResult<()> {
    match session.symlink_metadata(to.to_owned()).await {
        Ok(_) => return Err(SourceError::Taken(names::name_of(to).to_owned())),
        Err(error) if missing(&error) => {}
        Err(error) => return Err(sftp_error(error)),
    }
    session
        .rename(from.to_owned(), to.to_owned())
        .await
        .map_err(sftp_error)
}

pub struct SftpUpload {
    file: File,
    session: Arc<SftpSession>,
    hidden: String,
    to: String,
    size: u64,
}

impl SftpUpload {
    pub async fn put(&mut self, bytes: Vec<u8>) -> SourceResult<()> {
        self.file.write_all(&bytes).await.map_err(|_| lost())
    }

    pub async fn finish(self) -> SourceResult<()> {
        let Self {
            file,
            session,
            hidden,
            to,
            size,
        } = self;
        let done = async {
            file.close().await.map_err(|_| lost())?;
            let there = session
                .metadata(hidden.clone())
                .await
                .map_err(sftp_error)?
                .len();
            if there != size {
                return Err(SourceError::Changed);
            }
            move_free(&session, &hidden, &to).await
        }
        .await;
        if done.is_err() {
            let _ = session.remove_file(hidden).await;
        }
        done
    }

    pub async fn abandon(self) {
        let _ = self.file.close().await;
        let _ = self.session.remove_file(self.hidden).await;
    }
}

#[cfg(test)]
mod tests {
    use super::address;

    #[test]
    fn an_address_is_read_with_or_without_its_parts() {
        assert_eq!(
            address("nas.local").unwrap(),
            (None, "nas.local".into(), 22)
        );
        assert_eq!(
            address("ssh://ana@nas.local:2222/").unwrap(),
            (Some("ana".into()), "nas.local".into(), 2222)
        );
        assert_eq!(
            address("Ana@NAS.Local").unwrap(),
            (Some("Ana".into()), "nas.local".into(), 22)
        );
        assert_eq!(address("[::1]:23").unwrap(), (None, "::1".into(), 23));
        assert_eq!(address("fe80::1").unwrap(), (None, "fe80::1".into(), 22));
        assert!(address("nas.local:port").is_err());
        assert!(address("").is_err());
    }
}
