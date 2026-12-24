//! Files' storage accounts on this phone: Google Drive, OneDrive, Dropbox, S3, WebDAV and SFTP.
//!
//! The phone speaks to each service itself, with the desktop's own client (`sources`). What signs in
//! is kept in the phone's keychain and goes only to its own service: Misty's server has no part in
//! this, and the app is never told a password, a key or a token.

use crate::{keychain, transport};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sources::{
    cloud::{self, CloudProvider},
    names,
    reach::{ByteProvider, Stat},
    sftp,
    sign_in::{self, ClientIds, ClientsChange, CloudClients, Secrets, SignIn},
    sums::{Summed, Sums},
    Availability, Origin, Source, SourceError, SourceId, SourceKind,
};
use std::{
    collections::{BTreeMap, HashMap},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, MutexGuard, OnceLock,
    },
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const PLACES: &str = "storage-places";
const CLIENTS: &str = "storage-clients";
const GOOGLE_SECRET: &str = "storage-google-client";
/// What is read or sent at once. A picture arrives in one, and a long file still says how far it is.
const PIECE: u64 = 2 * 1024 * 1024;
const MOST_DEPTH: usize = 64;

/// An account, without anything that signs in to it.
#[derive(Clone, Serialize, Deserialize)]
struct Place {
    id: String,
    service: String,
    name: String,
    account: String,
    #[serde(default)]
    root: String,
    #[serde(default)]
    options: BTreeMap<String, String>,
}

/// A version of an item as the app last saw it.
#[derive(Deserialize)]
pub struct Seen {
    path: String,
    #[serde(default)]
    folder: bool,
    size: u64,
    modified: i64,
}

impl Seen {
    fn stat(&self) -> Stat {
        let path = plain(&self.path);
        Stat {
            name: names::name_of(&path).to_owned(),
            folder: self.folder,
            size: self.size,
            modified: self.modified,
            path,
            ..Stat::default()
        }
    }
}

#[derive(Deserialize)]
#[serde(tag = "ask", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Storage {
    Places,
    Clients,
    SetClients {
        clients: ClientsChange,
    },
    /// Answers with the service's own page. `signedIn` then waits for what the person does there.
    SignIn {
        service: String,
    },
    /// Whether the service has answered, so its page can go without giving the sign-in up.
    Heard,
    /// Adds the account that was signed in to, or gives `place` its new sign-in.
    SignedIn {
        place: Option<String>,
        name: String,
    },
    /// Adds an account with an address, or changes `place`. A secret left out stays as it is.
    Keep {
        place: Option<String>,
        service: String,
        name: String,
        #[serde(default)]
        root: String,
        #[serde(default)]
        options: BTreeMap<String, String>,
        #[serde(default)]
        secrets: Secrets,
    },
    Name {
        place: String,
        name: String,
    },
    Remove {
        place: String,
    },
    ServerKey {
        endpoint: String,
    },
    Trust {
        host: String,
        port: u16,
        key: String,
    },
    List {
        place: String,
        path: String,
    },
    Look {
        place: String,
        path: String,
    },
    MakeFolder {
        place: String,
        into: String,
        name: String,
    },
    Rename {
        place: String,
        path: String,
        name: String,
        folder: bool,
    },
    Delete {
        place: String,
        path: String,
        folder: bool,
    },
    /// Writes a file's contents to `to` on this phone.
    Fetch {
        place: String,
        path: String,
        to: String,
        transfer: String,
    },
    /// Sends a file from this phone. It takes the place of `over` while that is still what is there.
    Send {
        place: String,
        from: String,
        path: String,
        over: Option<Seen>,
        transfer: String,
    },
    /// Moves an item to a free name, or to the one of `over`, which goes to a trash there.
    Move {
        place: String,
        from: String,
        to: String,
        over: Option<Seen>,
    },
    /// Removes the originals of a move, while each is still what was copied.
    RemoveCopied {
        place: String,
        copied: Vec<Seen>,
    },
    /// What is in the storage's trash, or nothing where only its own page shows that.
    Trashed {
        place: String,
    },
    /// Brings an item back from there to `to`. A drive knows itself where that is.
    Untrash {
        place: String,
        id: String,
        #[serde(default)]
        to: String,
    },
    /// Deletes an item in the trash for good.
    DeleteTrashed {
        place: String,
        id: String,
        folder: bool,
    },
    Progress {
        transfer: String,
    },
}

pub(crate) struct Problem {
    code: &'static str,
    detail: String,
}

impl Problem {
    pub(crate) fn told(self) -> Value {
        json!({ "error": "refused", "code": self.code, "detail": self.detail })
    }
}

impl From<SourceError> for Problem {
    fn from(error: SourceError) -> Self {
        let code = match &error {
            SourceError::NotFound | SourceError::Missing => "gone",
            SourceError::Taken(_) => "taken",
            SourceError::Changed => "changed",
            SourceError::Offline(_) => "offline",
            SourceError::Refused => "closed",
            SourceError::SignedOut => "signed_out",
            SourceError::Full => "full",
            _ => "failed",
        };
        Self {
            code,
            detail: error.to_string(),
        }
    }
}

impl From<String> for Problem {
    fn from(detail: String) -> Self {
        Self {
            code: "failed",
            detail,
        }
    }
}

impl From<&str> for Problem {
    fn from(detail: &str) -> Self {
        detail.to_owned().into()
    }
}

impl From<std::io::Error> for Problem {
    fn from(error: std::io::Error) -> Self {
        if error.kind() == std::io::ErrorKind::StorageFull {
            return Self {
                code: "full",
                detail: "There isn\u{2019}t enough room on this phone.".into(),
            };
        }
        "The file couldn\u{2019}t be read or written on this phone. Try again.".into()
    }
}

pub(crate) type Told<T> = Result<T, Problem>;

fn lock<T>(held: &Mutex<T>) -> MutexGuard<'_, T> {
    held.lock().unwrap_or_else(|held| held.into_inner())
}

/// The app writes paths from `/`, and the storages without it.
fn plain(path: &str) -> String {
    path.trim_matches('/').to_owned()
}

fn secrets_name(id: &str) -> String {
    format!("storage-{id}")
}

fn kept<T: serde::de::DeserializeOwned + Default>(name: &str) -> Result<T, String> {
    Ok(keychain::read(name)?
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default())
}

fn keep(name: &str, value: &impl Serialize) -> Result<(), String> {
    keychain::write(
        name,
        &serde_json::to_string(value).map_err(|error| error.to_string())?,
    )
}

/// Held while accounts or what signs in to them change, so two changes never lose one another.
fn turn() -> MutexGuard<'static, ()> {
    static TURN: Mutex<()> = Mutex::new(());
    lock(&TURN)
}

fn places() -> Result<Vec<Place>, String> {
    kept(PLACES)
}

fn place_of(id: &str) -> Told<Place> {
    places()?
        .into_iter()
        .find(|place| place.id == id)
        .ok_or_else(|| Problem {
            code: "folder",
            detail: "That account isn\u{2019}t on this phone any more.".into(),
        })
}

fn saved_secrets(id: &str) -> Result<Secrets, String> {
    let text = keychain::read(&secrets_name(id))?.ok_or("Sign in to that storage again.")?;
    serde_json::from_str(&text).map_err(|_| "Sign in to that storage again.".to_owned())
}

/// What signs in to a place, its token still good for a while and never the one just `refused`.
fn secrets_of(id: &str, refused: Option<&str>) -> Result<Secrets, String> {
    let secrets = saved_secrets(id)?;
    if sign_in::is_usable(&secrets, refused) {
        return Ok(secrets);
    }
    let _turn = turn();
    let mut secrets = saved_secrets(id)?;
    if !sign_in::is_usable(&secrets, refused) {
        let (clients, google) = (kept::<ClientIds>(CLIENTS)?, keychain::read(GOOGLE_SECRET)?);
        let fresh = sign_in::refresh(&mut secrets, &clients, google);
        tokio::task::block_in_place(|| tokio::runtime::Handle::current().block_on(fresh))?;
        keep(&secrets_name(id), &secrets)?;
    }
    Ok(secrets)
}

/// Where the keys of SFTP servers the person trusted are kept. They aren't secret.
pub fn set_folder(folder: &Path) {
    sftp::set_known_hosts(folder.join("known_hosts"));
}

fn prepare() {
    transport::prepare_tls();
    cloud::set_credentials(|id, refused| secrets_of(&id.0, refused));
}

/// The keychain outlives an app that was deleted, so a new install forgets every account.
pub fn forget() {
    for place in places().unwrap_or_default() {
        let _ = keychain::delete(&secrets_name(&place.id));
    }
    for name in [PLACES, CLIENTS, GOOGLE_SECRET] {
        let _ = keychain::delete(name);
    }
}

type Open = HashMap<String, Arc<CloudProvider>>;

/// The places in use, so an SFTP server keeps its one connection.
fn open() -> MutexGuard<'static, Open> {
    static OPEN: OnceLock<Mutex<Open>> = OnceLock::new();
    lock(OPEN.get_or_init(Default::default))
}

fn storage(id: &str) -> Told<Arc<CloudProvider>> {
    if let Some(storage) = open().get(id) {
        return Ok(storage.clone());
    }
    let place = place_of(id)?;
    let made = Arc::new(CloudProvider::for_source(&Source {
        id: SourceId(place.id),
        kind: SourceKind::CloudDrive,
        name: place.name,
        origin: Origin::Cloud {
            service: place.service,
            account: place.account,
            root: place.root,
            options: place.options,
        },
        contents: false,
        versions: false,
        availability: Availability::Live,
        created_at: 0,
        indexed_at: None,
        records: 0,
        bytes: 0,
    })?);
    open().insert(id.to_owned(), made.clone());
    Ok(made)
}

fn clients() -> Told<CloudClients> {
    Ok(CloudClients {
        ids: kept(CLIENTS)?,
        gdrive_secret_saved: keychain::read(GOOGLE_SECRET)?.is_some(),
    })
}

fn set_clients(change: &ClientsChange) -> Told<CloudClients> {
    let _turn = turn();
    match change.gdrive_client_secret.as_deref().map(str::trim) {
        None => {}
        Some("") => keychain::delete(GOOGLE_SECRET)?,
        Some(secret) => keychain::write(GOOGLE_SECRET, secret)?,
    }
    let mut ids: ClientIds = kept(CLIENTS)?;
    ids.change(change);
    keep(CLIENTS, &ids)?;
    clients()
}

static WAITING: Mutex<Option<SignIn>> = Mutex::new(None);
static HEARD: Mutex<Option<Arc<AtomicBool>>> = Mutex::new(None);

async fn start_sign_in(service: &str) -> Told<String> {
    // Another sign-in may hold the one port that Dropbox answers to.
    drop(lock(&WAITING).take());
    let sign_in = SignIn::open(service, &kept(CLIENTS)?).await?;
    let page = sign_in.page()?;
    *lock(&HEARD) = Some(sign_in.heard());
    *lock(&WAITING) = Some(sign_in);
    Ok(page)
}

/// Signs in with these details, and answers with what tells the account from another at its address.
async fn account_of(
    service: &str,
    root: &str,
    options: &BTreeMap<String, String>,
    secrets: &Secrets,
) -> Told<String> {
    let storage = CloudProvider::from_parts(service, root, options, secrets)?;
    storage.check().await?;
    Ok(match storage.account().await? {
        Some(account) => account,
        None => options
            .get("bucket")
            .or_else(|| secrets.get("username"))
            .or_else(|| options.get("endpoint"))
            .cloned()
            .unwrap_or_default(),
    })
}

fn save(place: Place, secrets: &Secrets) -> Told<Place> {
    let _turn = turn();
    let mut all = places()?;
    let known = all.iter_mut().find(|known| known.id == place.id);
    let is_new = known.is_none();
    match known {
        Some(known) => *known = place.clone(),
        None => all.push(place.clone()),
    }
    keep(&secrets_name(&place.id), secrets)?;
    if let Err(error) = keep(PLACES, &all) {
        if is_new {
            let _ = keychain::delete(&secrets_name(&place.id));
        }
        return Err(error.into());
    }
    open().remove(&place.id);
    Ok(place)
}

fn named(name: &str, service: &str) -> String {
    let title = match service {
        "gdrive" => "Google Drive",
        "onedrive" => "OneDrive",
        "dropbox" => "Dropbox",
        "s3" => "S3",
        "webdav" => "WebDAV",
        _ => "SFTP",
    };
    Some(name.trim())
        .filter(|name| !name.is_empty())
        .unwrap_or(title)
        .to_owned()
}

async fn signed_in(id: Option<String>, name: String) -> Told<Place> {
    let waiting = lock(&WAITING).take().ok_or("Start the sign-in again.")?;
    let secrets = waiting.finish(keychain::read(GOOGLE_SECRET)?).await?;
    let service = secrets.get("service").cloned().unwrap_or_default();
    let account = account_of(&service, "", &BTreeMap::new(), &secrets).await?;
    let all = places()?;
    let known = all.into_iter().find(|place| match &id {
        Some(id) => place.id == *id,
        // Signing in to an account that is here already only renews it.
        None => place.service == service && place.account == account,
    });
    let place = match (known, id) {
        (Some(known), _) if known.service != service || known.account != account => {
            return Err(
                "That is another account. Sign in with the one that was here, or add this one."
                    .into(),
            );
        }
        (Some(known), _) => known,
        (None, Some(_)) => return Err("That account isn\u{2019}t on this phone any more.".into()),
        (None, None) => Place {
            id: uuid::Uuid::new_v4().to_string(),
            name: named(&name, &service),
            service,
            account,
            root: String::new(),
            options: BTreeMap::new(),
        },
    };
    save(place, &secrets)
}

/// The secrets a changed account signs in with. A saved one is never sent to another address.
fn merged(
    was: &Place,
    saved: Secrets,
    options: &BTreeMap<String, String>,
    mut secrets: Secrets,
) -> Told<Secrets> {
    let address = |options: &BTreeMap<String, String>| {
        let endpoint = options.get("endpoint").map(String::as_str).unwrap_or("");
        endpoint.trim().trim_end_matches('/').to_owned()
    };
    let moved = address(&was.options) != address(options);
    // Only one of the two signs in to SFTP, and the other has no reason to stay.
    let unused: &[&str] = if was.service != "sftp" {
        &[]
    } else if secrets.contains_key("private_key") {
        &["password"]
    } else if secrets.contains_key("password") {
        &["private_key", "passphrase"]
    } else {
        &[]
    };
    for (key, secret) in saved {
        if unused.contains(&key.as_str()) || secrets.contains_key(&key) {
            continue;
        }
        if moved {
            return Err(
                "The address is another one now, so write its password or keys again.".into(),
            );
        }
        secrets.insert(key, secret);
    }
    Ok(secrets)
}

async fn keep_account(
    id: Option<String>,
    service: String,
    name: String,
    root: String,
    options: BTreeMap<String, String>,
    mut secrets: Secrets,
) -> Told<Place> {
    if sign_in::is_known(&service) || !cloud::SERVICES.contains(&service.as_str()) {
        return Err("Misty doesn\u{2019}t add that storage this way.".into());
    }
    let options = cloud::plain_options(options)?;
    secrets.retain(|_, secret| !secret.trim().is_empty());
    let was = id.as_deref().map(place_of).transpose()?;
    if let Some(was) = &was {
        if was.service != service {
            return Err("That is another kind of storage.".into());
        }
        secrets = merged(was, saved_secrets(&was.id)?, &options, secrets)?;
    }
    if service == "sftp"
        && !secrets.contains_key("password")
        && !secrets.contains_key("private_key")
    {
        return Err("Write a password or paste a private key.".into());
    }
    let account = account_of(&service, &root, &options, &secrets).await?;
    let id = was.map_or_else(|| uuid::Uuid::new_v4().to_string(), |was| was.id);
    save(
        Place {
            id,
            name: named(&name, &service),
            service,
            account,
            root,
            options,
        },
        &secrets,
    )
}

fn rename_place(id: &str, name: &str) -> Told<Place> {
    let _turn = turn();
    let mut all = places()?;
    let place = all
        .iter_mut()
        .find(|place| place.id == id)
        .ok_or("That account isn\u{2019}t on this phone any more.")?;
    place.name = named(name, &place.service);
    let place = place.clone();
    keep(PLACES, &all)?;
    Ok(place)
}

/// Forgets an account. What signs in goes first, so a failure never leaves it behind unseen.
fn remove_place(id: &str) -> Told<()> {
    let _turn = turn();
    keychain::delete(&secrets_name(id))?;
    let mut all = places()?;
    all.retain(|place| place.id != id);
    keep(PLACES, &all)?;
    open().remove(id);
    Ok(())
}

type Running = HashMap<String, (u64, u64)>;

/// How far each transfer is, for the app to ask about.
fn running() -> MutexGuard<'static, Running> {
    static RUNNING: OnceLock<Mutex<Running>> = OnceLock::new();
    lock(RUNNING.get_or_init(Default::default))
}

/// Takes a transfer off the list however it ends, also when the app gives up on it.
pub(crate) struct Transfer(String);

impl Transfer {
    pub(crate) fn new(name: String, total: u64) -> Self {
        running().insert(name.clone(), (0, total));
        Self(name)
    }

    /// Says how much there is, once that is known.
    pub(crate) fn of(&self, total: u64) {
        if let Some(held) = running().get_mut(&self.0) {
            held.1 = total;
        }
    }

    pub(crate) fn at(&self, done: u64) {
        if let Some(held) = running().get_mut(&self.0) {
            held.0 = done;
        }
    }
}

impl Drop for Transfer {
    fn drop(&mut self) {
        running().remove(&self.0);
    }
}

/// Says that the app gave up, once this is dropped.
struct Waiting(Arc<AtomicBool>);

impl Drop for Waiting {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
    }
}

/// Goes on to its end when the app gives up, so a change there never stops half way. `work` is told
/// when that happened, to take back what isn't in its place yet.
pub(crate) async fn to_the_end<T, Work>(work: impl FnOnce(Arc<AtomicBool>) -> Work) -> Told<T>
where
    T: Send + 'static,
    Work: std::future::Future<Output = Told<T>> + Send + 'static,
{
    let stopped = Arc::new(AtomicBool::new(false));
    let _waiting = Waiting(stopped.clone());
    tokio::spawn(work(stopped))
        .await
        .map_err(|_| Problem::from("Something went wrong. Try again."))?
}

pub(crate) fn going_on(stopped: &AtomicBool) -> Told<()> {
    if stopped.load(Ordering::Acquire) {
        return Err(Problem {
            code: "stopped",
            detail: "Stopped.".into(),
        });
    }
    Ok(())
}

/// A file on this phone that goes again unless it became whole.
struct Part(Option<PathBuf>);

impl Drop for Part {
    fn drop(&mut self) {
        if let Some(path) = &self.0 {
            let _ = std::fs::remove_file(path);
        }
    }
}

async fn fetch(id: &str, path: &str, to: &str, transfer: String) -> Told<Stat> {
    let storage = storage(id)?;
    let path = plain(path);
    let was = storage.stat(&path).await?;
    if was.folder || was.online_only {
        return Err(
            "This has no file to bring to this phone. Open it in the storage\u{2019}s own app."
                .into(),
        );
    }
    let transfer = Transfer::new(transfer, was.size);
    let mut part = Part(Some(PathBuf::from(to)));
    let mut file = tokio::fs::File::create(to).await?;
    let mut sums = Summed::of([storage.sum_kind()]);
    let mut at = 0;
    while at < was.size {
        let bytes = storage
            .read_range(&path, at, PIECE.min(was.size - at))
            .await?;
        if bytes.is_empty() {
            return Err(SourceError::Changed.into());
        }
        file.write_all(&bytes).await?;
        sums.update(&bytes);
        at += bytes.len() as u64;
        transfer.at(at);
    }
    file.flush().await?;
    // It may have been changed while it was on its way, and half of each is neither.
    let now = storage.confirm(&path, was.size, &sums.finish()).await?;
    if !now.same_version(&was) {
        return Err(SourceError::Changed.into());
    }
    part.0 = None;
    Ok(now)
}

/// Whether what is there is this file already, as after a save whose answer was lost.
async fn is_same(storage: &CloudProvider, there: &Stat, from: &str, size: u64) -> Told<bool> {
    if there.folder || there.size != size {
        return Ok(false);
    }
    let mut file = tokio::fs::File::open(from).await?;
    let mut at = 0;
    while at < size {
        let theirs = storage
            .read_range(&there.path, at, PIECE.min(size - at))
            .await?;
        let mut ours = vec![0; theirs.len()];
        file.read_exact(&mut ours).await?;
        if theirs.is_empty() || ours != theirs {
            return Ok(false);
        }
        at += theirs.len() as u64;
    }
    Ok(true)
}

/// Sends the bytes, and makes sure that what arrived is what was sent.
async fn upload(
    storage: &CloudProvider,
    from: &str,
    size: u64,
    mut to: cloud::Upload,
    transfer: &Transfer,
    stopped: &AtomicBool,
) -> Told<Sums> {
    let mut sums = Summed::of([storage.sum_kind()]);
    let sent = async {
        let mut file = tokio::fs::File::open(from).await?;
        let mut at = 0;
        while at < size {
            let mut bytes = Vec::new();
            going_on(stopped)?;
            (&mut file)
                .take(PIECE.min(size - at))
                .read_to_end(&mut bytes)
                .await?;
            if bytes.is_empty() {
                return Err(Problem::from(SourceError::Changed));
            }
            sums.update(&bytes);
            at += bytes.len() as u64;
            to.put(bytes).await?;
            transfer.at(at);
        }
        going_on(stopped)
    }
    .await;
    if let Err(problem) = sent {
        to.abandon().await;
        return Err(problem);
    }
    to.finish().await?;
    Ok(sums.finish())
}

async fn send(
    storage: Arc<CloudProvider>,
    from: &str,
    path: &str,
    over: Option<Seen>,
    transfer: String,
    stopped: &AtomicBool,
) -> Told<Stat> {
    let path = plain(path);
    let size = tokio::fs::metadata(from).await?.len();
    let transfer = Transfer::new(transfer, size);
    let Some(over) = over else {
        let to = storage.upload(&path, size).await?;
        let sums = upload(&storage, from, size, to, &transfer, stopped).await?;
        return match storage.confirm(&path, size, &sums).await {
            Ok(stat) => Ok(stat),
            Err(error) => {
                if !error.offline() {
                    let _ = storage.delete_as(&path, Some(false)).await;
                }
                Err(error.into())
            }
        };
    };
    let was = storage.look(&path).await?.ok_or(SourceError::Missing)?;
    if !was.same_version(&over.stat()) {
        return if is_same(&storage, &was, from, size).await? {
            Ok(was)
        } else {
            Err(SourceError::Changed.into())
        };
    }
    storage.can_take_place(&path, size)?;
    let (part, to) = storage.upload_beside(&path, size).await?;
    let sums = upload(&storage, from, size, to, &transfer, stopped).await?;
    if let Err(error) = storage.confirm(&part, size, &sums).await {
        let _ = storage.delete_as(&part, Some(false)).await;
        return Err(error.into());
    }
    storage.replace(&path, &part, &was).await?;
    Ok(storage.stat(&path).await?)
}

async fn carry(
    storage: Arc<CloudProvider>,
    from: &str,
    to: &str,
    over: Option<Seen>,
) -> Told<Stat> {
    let (from, to) = (plain(from), plain(to));
    storage.only_one(&from).await?;
    let Some(over) = over else {
        storage.carry(&from, &to).await?;
        return Ok(storage.stat(&to).await?);
    };
    // An answer can get lost after the work was done, so trying again looks first.
    let Some(there) = storage.look(&from).await? else {
        return storage
            .look(&to)
            .await?
            .ok_or_else(|| SourceError::Missing.into());
    };
    if let Some(was) = storage.look(&to).await? {
        // A folder has no size and date that say whether it changed.
        if was.folder != over.folder || (!was.folder && !was.same_version(&over.stat())) {
            return Err(SourceError::Changed.into());
        }
        storage.can_take_place(&to, there.size)?;
        let mut swap = storage.swap_of(&to, &from, &was);
        storage.swap(&mut swap, None, &mut |_| Ok(())).await?;
    } else {
        storage.carry(&from, &to).await?;
    }
    Ok(storage.stat(&to).await?)
}

async fn list(id: &str, path: &str) -> Told<Vec<Stat>> {
    let path = plain(path);
    if path.split('/').count() > MOST_DEPTH {
        return Err("That folder is too deep to open here.".into());
    }
    let mut found = storage(id)?.list(&path).await?;
    // Where the service has no trash, what was replaced waits in this folder of Misty's.
    found.retain(|stat| stat.path != ".trash");
    Ok(found)
}

async fn answer(ask: Storage) -> Told<Value> {
    prepare();
    Ok(match ask {
        Storage::Places => json!(places()?),
        Storage::Clients => json!(clients()?),
        Storage::SetClients { clients } => json!(set_clients(&clients)?),
        Storage::SignIn { service } => json!(start_sign_in(&service).await?),
        Storage::Heard => json!(lock(&HEARD)
            .as_ref()
            .is_some_and(|heard| heard.load(Ordering::Acquire))),
        Storage::SignedIn { place, name } => json!(signed_in(place, name).await?),
        Storage::Keep {
            place,
            service,
            name,
            root,
            options,
            secrets,
        } => {
            json!(keep_account(place, service, name, root, options, secrets).await?)
        }
        Storage::Name { place, name } => json!(rename_place(&place, &name)?),
        Storage::Remove { place } => json!(remove_place(&place)?),
        Storage::ServerKey { endpoint } => json!(sftp::server_key(&endpoint).await?),
        Storage::Trust { host, port, key } => json!(sftp::trust(&host, port, &key)?),
        Storage::List { place, path } => json!(list(&place, &path).await?),
        Storage::Look { place, path } => json!(storage(&place)?.stat(&plain(&path)).await?),
        Storage::MakeFolder { place, into, name } => {
            json!(storage(&place)?.create(&plain(&into), &name, true).await?)
        }
        Storage::Rename {
            place,
            path,
            name,
            folder,
        } => {
            let storage = storage(&place)?;
            let renamed = to_the_end(|_| async move {
                let to = storage
                    .rename_as(&plain(&path), &name, Some(folder))
                    .await?;
                Ok(storage.stat(&to).await?)
            });
            json!(renamed.await?)
        }
        Storage::Delete {
            place,
            path,
            folder,
        } => {
            let storage = storage(&place)?;
            json!(
                to_the_end(
                    |_| async move { Ok(storage.delete_as(&plain(&path), Some(folder)).await?) }
                )
                .await?
            )
        }
        Storage::Fetch {
            place,
            path,
            to,
            transfer,
        } => json!(fetch(&place, &path, &to, transfer).await?),
        Storage::Send {
            place,
            from,
            path,
            over,
            transfer,
        } => {
            let storage = storage(&place)?;
            json!(
                to_the_end(|stopped| async move {
                    send(storage, &from, &path, over, transfer, &stopped).await
                })
                .await?
            )
        }
        Storage::Move {
            place,
            from,
            to,
            over,
        } => {
            let storage = storage(&place)?;
            json!(to_the_end(|_| async move { carry(storage, &from, &to, over).await }).await?)
        }
        Storage::RemoveCopied { place, copied } => {
            let copied: Vec<Stat> = copied.iter().map(Seen::stat).collect();
            let storage = storage(&place)?;
            json!(to_the_end(|_| async move { Ok(storage.remove_copied(&copied).await?) }).await?)
        }
        Storage::Trashed { place } => json!(storage(&place)?.trashed().await?),
        Storage::Untrash { place, id, to } => {
            let storage = storage(&place)?;
            json!(
                to_the_end(|_| async move { Ok(storage.untrash(&id, &plain(&to)).await?) }).await?
            )
        }
        Storage::DeleteTrashed { place, id, folder } => {
            let storage = storage(&place)?;
            json!(
                to_the_end(|_| async move { Ok(storage.delete_trashed(&id, folder).await?) })
                    .await?
            )
        }
        Storage::Progress { transfer } => json!(running()
            .get(&transfer)
            .map(|(done, total)| [*done, *total])),
    })
}

pub async fn told(ask: Storage) -> Value {
    match answer(ask).await {
        Ok(result) => json!({ "result": result }),
        Err(problem) => problem.told(),
    }
}

#[cfg(test)]
#[path = "storage_tests.rs"]
mod tests;
