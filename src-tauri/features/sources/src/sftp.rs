//! SFTP on every system, spoken in Rust with no ssh program: russh for SSH and russh-sftp for the
//! files. Misty connects only to a server whose key this computer knows: in `~/.ssh/known_hosts`, or
//! in Misty's own `known_hosts` beside its places, where a server goes once the person has seen its
//! fingerprint and trusted it (`server_key`, `trust`). A key that differs from the one known is
//! refused, and Misty never writes to `~/.ssh`. Signing in takes the place's key file (its passphrase, when it has
//! one, from the keychain) or, with no key file named, the keys the running SSH agent holds. One
//! connection is kept while the place is open and made again when the server has closed it. SFTP
//! can't promise a write won't replace someone else's, so agents don't write here; a new file is
//! made only when nothing has that name yet.
use std::{
    collections::BTreeMap,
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

use crate::{bytes::Stat, store, SourceError, SourceResult};

const CONNECT_WAIT: Duration = Duration::from_secs(20);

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

fn standing_in(checked: Result<bool, keys::Error>) -> Standing {
    match checked {
        Ok(true) => Standing::Known,
        Err(keys::Error::KeyChanged { .. }) => Standing::Changed,
        _ => Standing::Unknown,
    }
}

fn standing(host: &str, port: u16, key: &keys::PublicKey) -> Standing {
    let theirs = standing_in(keys::check_known_hosts(host, port, key));
    if theirs != Standing::Unknown {
        return theirs;
    }
    match KNOWN_HOSTS.get().filter(|path| path.exists()) {
        Some(path) => standing_in(keys::check_known_hosts_path(host, port, key, path)),
        None => Standing::Unknown,
    }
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
        client::connect(
            Arc::new(client::Config::default()),
            (host.as_str(), port),
            checker,
        ),
    )
    .await
    .map_err(|_| SourceError::Cloud("The server didn't answer in time.".into()))?;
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
    Ok(ServerKey {
        algorithm: key.algorithm().to_string(),
        fingerprint: key.fingerprint(keys::HashAlg::Sha256).to_string(),
        key: key
            .to_openssh()
            .map_err(|error| SourceError::Cloud(error.to_string()))?,
        standing: match refused {
            None => Standing::Known,
            Some(HostKey::Changed) => Standing::Changed,
            Some(_) => Standing::Unknown,
        },
        host,
        port,
    })
}

pub fn trust(host: &str, port: u16, key: &str) -> SourceResult<()> {
    let key = keys::PublicKey::from_openssh(key)
        .map_err(|_| SourceError::Invalid("That isn't a server key.".into()))?;
    match standing(host, port, &key) {
        Standing::Known => return Ok(()),
        Standing::Changed => return Err(SourceError::Invalid(
            "This server's key isn't the one this computer knows for it, so Misty won't trust it."
                .into(),
        )),
        Standing::Unknown => {}
    }
    let path = KNOWN_HOSTS
        .get()
        .ok_or_else(|| SourceError::Cloud("Misty can't keep server keys yet.".into()))?;
    keys::known_hosts::learn_known_hosts_path(host, port, &key, path)
        .map_err(|error| SourceError::Cloud(format!("The server's key couldn't be kept: {error}")))
}

struct Held {
    handle: client::Handle<Checker>,
    session: Arc<SftpSession>,
    root: String,
}

pub struct Sftp {
    host: String,
    port: u16,
    user: String,
    key: Option<PathBuf>,
    passphrase: Option<String>,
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
    Ok((user, host, port))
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

fn sftp_error(error: SftpError) -> SourceError {
    let text = match &error {
        SftpError::Status(status) => match status.status_code {
            StatusCode::NoSuchFile => "It isn't there any more.".to_owned(),
            StatusCode::PermissionDenied => {
                "The server refused: check the account's access.".to_owned()
            }
            _ if !status.error_message.is_empty() => {
                format!("The server refused: {}", status.error_message)
            }
            code => format!("The server refused: {code}"),
        },
        SftpError::Timeout => "The server stopped answering.".to_owned(),
        other => other.to_string(),
    };
    SourceError::Cloud(text)
}

fn io_error(error: std::io::Error) -> SourceError {
    SourceError::Cloud(error.to_string())
}

fn ssh_error(error: russh::Error) -> SourceError {
    SourceError::Cloud(format!("The server didn't answer: {error}"))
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
        name: store::name_of(&clean).to_owned(),
        folder: meta.is_dir(),
        size: if meta.is_dir() { 0 } else { meta.len() },
        modified: meta.mtime.map_or(0, |seconds| i64::from(seconds) * 1000),
        etag: None,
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
            .map(expanded);
        let passphrase = secrets
            .get("passphrase")
            .filter(|passphrase| !passphrase.is_empty())
            .cloned();
        Ok(Self {
            host,
            port,
            user,
            key,
            passphrase,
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
        let config = Arc::new(client::Config::default());
        let reached = tokio::time::timeout(
            CONNECT_WAIT,
            client::connect(config, (self.host.as_str(), self.port), checker),
        )
        .await
        .map_err(|_| SourceError::Cloud("The server didn't answer in time.".into()))?;
        let mut handle = match reached {
            Ok(handle) => handle,
            Err(error) => {
                let verdict = seen.lock().ok().and_then(|seen| seen.refused);
                return Err(match verdict {
                    Some(HostKey::Unknown) => SourceError::Cloud(
                        "Misty doesn't know this server's key on this computer yet. Add the place again to see the key and trust it."
                            .into(),
                    ),
                    Some(HostKey::Changed) => SourceError::Cloud(
                        "This server's key isn't the one this computer knows for it, so Misty won't connect. Check with whoever runs the server."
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
        let signed_in = match &self.key {
            Some(path) => {
                let key =
                    keys::load_secret_key(path, self.passphrase.as_deref()).map_err(|error| {
                        match error {
                            keys::Error::KeyIsEncrypted => {
                                SourceError::Invalid("The key file needs its passphrase.".into())
                            }
                            keys::Error::IO(error)
                                if error.kind() == std::io::ErrorKind::NotFound =>
                            {
                                SourceError::Invalid(format!(
                                    "There's no key file at {}.",
                                    path.display()
                                ))
                            }
                            other => SourceError::Invalid(format!(
                                "The key file couldn't be read: {other}"
                            )),
                        }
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
            None => agent_signs_in(&mut handle, &self.user).await,
        };
        if !signed_in {
            return Err(SourceError::Cloud(match self.key {
                Some(_) => "The server didn't accept this user and key.".into(),
                None => {
                    "The server didn't accept any key the SSH agent holds. Name a key file instead."
                        .into()
                }
            }));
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

    pub async fn exists(&self, path: &str) -> SourceResult<bool> {
        self.run(|session, root| async move {
            match session.metadata(joined(&root, path)).await {
                Ok(_) => Ok(true),
                Err(error) if missing(&error) => Ok(false),
                Err(error) => Err(error),
            }
        })
        .await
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

    pub async fn walk(&self) -> SourceResult<Vec<Stat>> {
        let mut found = Vec::new();
        let mut folders = vec![String::new()];
        while let Some(folder) = folders.pop() {
            let folder = folder.as_str();
            let entries = self
                .run(|session, root| async move {
                    let mut seen = Vec::new();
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
                        seen.push(stat_of(&inner, &meta));
                    }
                    Ok(seen)
                })
                .await?;
            for entry in entries {
                if entry.path == ".trash" {
                    continue;
                }
                if entry.folder {
                    folders.push(entry.path.clone());
                }
                found.push(entry);
            }
        }
        Ok(found)
    }

    pub async fn read_range(&self, path: &str, offset: u64, len: u64) -> SourceResult<Vec<u8>> {
        self.run(|session, root| async move {
            let mut file = session.open(joined(&root, path)).await?;
            let size = file.metadata().await?.len();
            let end = offset
                .saturating_add(len.min(crate::bytes::READ_MOST))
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

    async fn parent_folder(&self, path: &str) -> SourceResult<()> {
        match path.trim_matches('/').rsplit_once('/') {
            Some((parent, _)) => self.make_folder(parent).await,
            None => Ok(()),
        }
    }

    pub async fn create_file(&self, path: &str) -> SourceResult<Stat> {
        self.parent_folder(path).await?;
        self.run(|session, root| async move {
            let file = session
                .open_with_flags(
                    joined(&root, path),
                    OpenFlags::CREATE | OpenFlags::EXCLUDE | OpenFlags::WRITE,
                )
                .await?;
            file.close()
                .await
                .map_err(|error| SftpError::IO(error.to_string()))
        })
        .await?;
        self.stat(path).await
    }

    pub async fn upload(&self, path: &str) -> SourceResult<SftpUpload> {
        self.parent_folder(path).await?;
        let (session, root) = self.session().await?;
        let full = joined(&root, path);
        let file = session
            .open_with_flags(
                full.clone(),
                OpenFlags::CREATE | OpenFlags::EXCLUDE | OpenFlags::WRITE,
            )
            .await
            .map_err(sftp_error)?;
        Ok(SftpUpload {
            file,
            session,
            path: full,
        })
    }

    pub async fn rename(&self, from: &str, to: &str) -> SourceResult<()> {
        self.parent_folder(to).await?;
        self.run(|session, root| async move {
            session.rename(joined(&root, from), joined(&root, to)).await
        })
        .await
    }
}

pub struct SftpUpload {
    file: File,
    session: Arc<SftpSession>,
    path: String,
}

impl SftpUpload {
    pub async fn put(&mut self, bytes: Vec<u8>) -> SourceResult<()> {
        self.file.write_all(&bytes).await.map_err(io_error)
    }

    pub async fn finish(self) -> SourceResult<()> {
        self.file.close().await.map_err(io_error)
    }

    pub async fn abandon(self) {
        let _ = self.file.close().await;
        let _ = self.session.remove_file(self.path).await;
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
        assert_eq!(address("[::1]:23").unwrap(), (None, "::1".into(), 23));
        assert_eq!(address("fe80::1").unwrap(), (None, "fe80::1".into(), 22));
        assert!(address("nas.local:port").is_err());
        assert!(address("").is_err());
    }
}
