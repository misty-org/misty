// Adapted from Spacedrive (Apache-2.0, Copyright 2026 Spacedrive Technology Inc.). See NOTICE.
//! Cloud storage and servers reached without mounting them: S3 and every S3-compatible store (R2,
//! B2, Wasabi, MinIO by their endpoint) and WebDAV through Apache OpenDAL, Google Drive, OneDrive
//! and Dropbox through their own web interfaces (`drives`), SFTP through Misty's own client
//! (`sftp`). A source's origin keeps only what isn't secret (the service, the bucket, the region,
//! the endpoint, the folder); keys and sign-in tokens come from the app's keychain through
//! `set_credentials` and never reach this crate's files. Nothing here writes over an item: a new
//! file is refused when its name is in use, by the service itself where it can promise that, and
//! what a sync replaces is kept: in the service's own trash, or in a `.trash/` folder where the
//! service has none. A delete goes to the service's own trash; a bucket, a share or a server has
//! none (`keeps_trash`), so there it is for good. `moves` has how things change places here.
mod bucket;
mod moves;

pub use moves::CloudSwap;

use std::{collections::BTreeMap, sync::OnceLock};

use jobs::{Job, JobContext, JobError, JobFuture, Priority, Unit};
use opendal::{layers::HttpClientLayer, raw::HttpClient, services, EntryMode, Operator};
use serde::{Deserialize, Serialize};

use crate::{
    bytes::{Boxed, ByteProvider, Stat},
    drives::{self, Drive, DriveUpload},
    sftp::{Sftp, SftpUpload},
    store::{self, Seen, Sweep},
    web::{self, dal_error},
    webdav::{Webdav, WebdavUpload},
    Availability, Origin, Source, SourceError, SourceId, SourceResult, Sources,
};

pub const SERVICES: &[&str] = &["s3", "gdrive", "onedrive", "dropbox", "webdav", "sftp"];
const TRASH: &str = ".trash";
const MOST_DEPTH: usize = 128;

const OPTIONS: [&str; 5] = ["bucket", "endpoint", "key", "region", "user"];

/// The details Misty's database may hold about a storage: only those it needs, and nothing secret
/// that was typed in the wrong field.
pub fn plain_options(
    mut options: BTreeMap<String, String>,
) -> SourceResult<BTreeMap<String, String>> {
    options.retain(|key, _| OPTIONS.contains(&key.as_str()));
    let get = |key: &str| options.get(key).map(String::as_str).unwrap_or("");
    let endpoint = get("endpoint");
    let host = endpoint
        .split_once("://")
        .map_or(endpoint, |(_, rest)| rest);
    let host = host.split(['/', '?', '#']).next().unwrap_or("");
    if host
        .rsplit_once('@')
        .is_some_and(|(user, _)| user.contains(':'))
    {
        return Err(SourceError::Invalid(
            "Leave the password out of the address.".into(),
        ));
    }
    if get("key").contains("PRIVATE KEY") {
        return Err(SourceError::Invalid(
            "Write where the key file is, not the key itself.".into(),
        ));
    }
    Ok(options)
}

type Kept = Result<BTreeMap<String, String>, String>;
type Lookup = dyn Fn(&SourceId, Option<&str>) -> Kept + Send + Sync;

static CREDENTIALS: OnceLock<Box<Lookup>> = OnceLock::new();

/// `lookup` answers with a place's keys and tokens. It is told of a token the service has just
/// refused, so it can get another rather than answer with that one again.
pub fn set_credentials(lookup: impl Fn(&SourceId, Option<&str>) -> Kept + Send + Sync + 'static) {
    let _ = CREDENTIALS.set(Box::new(lookup));
}

pub(crate) fn secrets(
    id: &SourceId,
    refused: Option<&str>,
) -> SourceResult<BTreeMap<String, String>> {
    let lookup = CREDENTIALS
        .get()
        .ok_or_else(|| SourceError::Cloud("Misty can't read its keychain yet.".into()))?;
    lookup(id, refused).map_err(SourceError::Cloud)
}

pub(crate) fn need<'a>(map: &'a BTreeMap<String, String>, key: &str) -> SourceResult<&'a str> {
    map.get(key)
        .map(String::as_str)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| SourceError::Invalid(format!("The storage needs {key}.")))
}

fn over_misty(operator: Operator) -> SourceResult<Operator> {
    Ok(operator.layer(HttpClientLayer::new(HttpClient::with(web::Fetcher::new()?))))
}

fn s3(
    root: &str,
    options: &BTreeMap<String, String>,
    secrets: &BTreeMap<String, String>,
) -> SourceResult<Operator> {
    let get = |key: &str| options.get(key).map(|value| value.trim()).unwrap_or("");
    let mut builder = services::S3::default()
        .root(root)
        .bucket(need(options, "bucket")?)
        .access_key_id(need(secrets, "access_key_id")?)
        .secret_access_key(need(secrets, "secret_access_key")?)
        // Only this place's own keys, never ones lying about on the computer.
        .disable_config_load()
        .disable_ec2_metadata();
    builder = match (get("region"), get("endpoint")) {
        ("", "") => return Err(SourceError::Invalid("The storage needs region.".into())),
        ("", _) => builder.region("auto"),
        (region, _) => builder.region(region),
    };
    if !get("endpoint").is_empty() {
        web::encrypted_or_nearby(get("endpoint"))?;
        builder = builder.endpoint(get("endpoint"));
    }
    over_misty(Operator::new(builder).map_err(dal_error)?.finish())
}

fn webdav(
    root: &str,
    options: &BTreeMap<String, String>,
    secrets: &BTreeMap<String, String>,
) -> SourceResult<Operator> {
    let mut builder = services::Webdav::default()
        .root(root)
        .endpoint(need(options, "endpoint")?);
    if let Some(user) = secrets.get("username").filter(|user| !user.is_empty()) {
        builder = builder.username(user);
    }
    if let Some(password) = secrets.get("password").filter(|text| !text.is_empty()) {
        builder = builder.password(password);
    }
    over_misty(Operator::new(builder).map_err(dal_error)?.finish())
}

fn plain_name(name: &str) -> SourceResult<&str> {
    let name = name.trim();
    if !store::nameable(name) || name.contains('\\') {
        return Err(SourceError::Invalid(
            "A name can't be empty or hold a slash.".into(),
        ));
    }
    if name == TRASH {
        return Err(SourceError::Invalid(
            "That name belongs to the storage's trash.".into(),
        ));
    }
    Ok(name)
}

/// The hidden name a file has beside `path` until it is whole.
pub(crate) fn beside(path: &str) -> String {
    let part = format!(".misty-{}.part", uuid::Uuid::new_v4().simple());
    match path.rsplit_once('/') {
        Some((parent, _)) => format!("{parent}/{part}"),
        None => part,
    }
}

fn hidden(name: &str) -> bool {
    name.starts_with(".misty-") && name.ends_with(".part")
}

/// What of a place's own listing is shown: nothing whose name could lead out of a folder here, and
/// no upload still under way.
fn shown(stat: &Stat) -> bool {
    !stat.path.is_empty() && store::plain_path(&stat.path) && !hidden(&stat.name)
}

/// S3 takes at most 10,000 pieces of one file, each at least 5 MB.
fn piece_of(size: u64) -> usize {
    (size / 9_000 + 1).max(8 * 1024 * 1024) as usize
}

pub struct Upload(Uploading);

enum Uploading {
    S3(opendal::Writer, String, u64),
    Webdav(WebdavUpload),
    Sftp(Box<SftpUpload>),
    Drive(DriveUpload),
}

impl Upload {
    pub async fn put(&mut self, bytes: Vec<u8>) -> SourceResult<()> {
        match &mut self.0 {
            Uploading::S3(writer, _, left) => {
                *left = left
                    .checked_sub(bytes.len() as u64)
                    .ok_or(SourceError::Changed)?;
                writer.write(bytes).await.map_err(dal_error)
            }
            Uploading::Webdav(upload) => upload.put(bytes).await,
            Uploading::Sftp(upload) => upload.put(bytes).await,
            Uploading::Drive(upload) => upload.put(bytes).await,
        }
    }

    /// Makes the file appear under its name, unless something took the name meanwhile or fewer
    /// bytes came than the file was said to have.
    pub async fn finish(self) -> SourceResult<()> {
        match self.0 {
            Uploading::S3(mut writer, name, left) => {
                if left > 0 {
                    let _ = writer.abort().await;
                    return Err(SourceError::Changed);
                }
                match writer.close().await.map_err(dal_error) {
                    Ok(_) => Ok(()),
                    Err(error) => {
                        let _ = writer.abort().await;
                        Err(match error {
                            SourceError::Changed => SourceError::Taken(name),
                            other => other,
                        })
                    }
                }
            }
            Uploading::Webdav(upload) => upload.finish().await,
            Uploading::Sftp(upload) => upload.finish().await,
            Uploading::Drive(upload) => upload.finish().await,
        }
    }

    pub async fn abandon(self) {
        match self.0 {
            Uploading::S3(mut writer, ..) => {
                let _ = writer.abort().await;
            }
            Uploading::Webdav(upload) => upload.abandon().await,
            Uploading::Sftp(upload) => upload.abandon().await,
            Uploading::Drive(upload) => upload.abandon().await,
        }
    }
}

enum Backend {
    S3(Operator),
    Webdav(Operator, Webdav),
    Sftp(Box<Sftp>),
    Drive(Box<dyn Drive>),
}

pub struct CloudProvider {
    backend: Backend,
}

fn slash_less(path: &str) -> String {
    path.trim_matches('/').to_owned()
}

/// OpenDAL trims the spaces around a path and drops a doubled slash, so either would have it read
/// or delete another item.
fn exact(path: &str) -> SourceResult<()> {
    let clean = path.strip_suffix('/').unwrap_or(path);
    if path.trim() == path && (clean.is_empty() || !clean.split('/').any(str::is_empty)) {
        return Ok(());
    }
    Err(SourceError::Invalid(format!(
        "Misty can't tell \u{201c}{}\u{201d} from another name there, because of its spaces or slashes. Rename it in the storage itself first.",
        store::name_of(clean)
    )))
}

fn stat_of(path: &str, meta: &opendal::Metadata) -> Stat {
    let clean = slash_less(path);
    Stat {
        name: store::name_of(&clean).to_owned(),
        folder: meta.mode() == EntryMode::DIR,
        size: meta.content_length(),
        modified: meta
            .last_modified()
            .map_or(0, |time| time.timestamp_millis()),
        etag: meta.etag().map(str::to_owned),
        online_only: false,
        path: clean,
    }
}

async fn dal_stat(op: &Operator, path: &str) -> SourceResult<Stat> {
    let clean = slash_less(path);
    exact(&clean)?;
    if !clean.is_empty() {
        match op.stat(&clean).await.map_err(dal_error) {
            Err(SourceError::Missing) => {}
            Err(error) => return Err(error),
            Ok(meta) => return Ok(stat_of(&clean, &meta)),
        }
    }
    let meta = op.stat(&format!("{clean}/")).await.map_err(dal_error)?;
    Ok(stat_of(&clean, &meta))
}

impl CloudProvider {
    pub fn for_source(source: &Source) -> SourceResult<Self> {
        let Origin::Cloud {
            service,
            root,
            options,
            ..
        } = &source.origin
        else {
            return Err(SourceError::Invalid("That isn't cloud storage.".into()));
        };
        Self::build(
            service,
            root,
            options,
            &secrets(&source.id, None)?,
            Some(&source.id),
        )
    }

    pub fn from_parts(
        service: &str,
        root: &str,
        options: &BTreeMap<String, String>,
        secrets: &BTreeMap<String, String>,
    ) -> SourceResult<Self> {
        Self::build(service, root, options, secrets, None)
    }

    fn build(
        service: &str,
        root: &str,
        options: &BTreeMap<String, String>,
        secrets: &BTreeMap<String, String>,
        source: Option<&SourceId>,
    ) -> SourceResult<Self> {
        let top = if root.is_empty() { "/" } else { root };
        let backend = match service {
            "s3" => Backend::S3(s3(top, options, secrets)?),
            "webdav" => Backend::Webdav(
                webdav(top, options, secrets)?,
                Webdav::new(need(options, "endpoint")?, root, secrets)?,
            ),
            "sftp" => Backend::Sftp(Box::new(Sftp::new(root, options, secrets)?)),
            "gdrive" | "onedrive" | "dropbox" => {
                Backend::Drive(drives::drive(service, root, options, secrets, source)?)
            }
            other => {
                return Err(SourceError::Invalid(format!(
                    "Misty doesn't reach {other} storage."
                )))
            }
        };
        Ok(Self { backend })
    }

    /// Asks the storage for its top folder, to say whether it can be reached and lets this account in.
    pub async fn check(&self) -> SourceResult<()> {
        match &self.backend {
            Backend::S3(op) | Backend::Webdav(op, _) => {
                op.list("/").await.map(drop).map_err(dal_error)
            }
            Backend::Sftp(sftp) => sftp.check().await,
            Backend::Drive(drive) => drive.list("").await.map(drop),
        }
    }

    /// Which account this is signed in to, for a service whose address doesn't say.
    pub async fn account(&self) -> SourceResult<Option<String>> {
        match &self.backend {
            Backend::Drive(drive) => drive.account().await.map(Some),
            _ => Ok(None),
        }
    }

    /// Whether what is deleted here can be got back from a trash the service itself keeps.
    pub fn keeps_trash(&self) -> bool {
        matches!(self.backend, Backend::Drive(_))
    }

    /// Deletes an item: into the service's own trash where it `keeps_trash`, for good elsewhere.
    pub async fn delete(&self, path: &str) -> SourceResult<()> {
        self.delete_as(path, None).await
    }

    /// The same for an item the person picked. A bucket can hold a file and a folder of one name, so
    /// `folder` says which of them it is; without it, two of one name are both left alone.
    pub async fn delete_as(&self, path: &str, folder: Option<bool>) -> SourceResult<()> {
        let clean = slash_less(path);
        if clean.is_empty() || !store::plain_path(&clean) {
            return Err(SourceError::Invalid(
                "That's the top of the storage.".into(),
            ));
        }
        match &self.backend {
            Backend::S3(op) => bucket::delete(op, &clean, folder).await,
            Backend::Webdav(op, share) => {
                let folder = dal_stat(op, &clean).await?.folder;
                share.delete(&clean, folder).await
            }
            Backend::Sftp(sftp) => sftp.delete(&clean).await,
            Backend::Drive(drive) => drive.trash(&clean).await,
        }
    }

    /// What a folder holds, with what `list` doesn't show.
    async fn everything_in(&self, path: &str) -> SourceResult<Vec<Stat>> {
        match &self.backend {
            Backend::S3(op) | Backend::Webdav(op, _) => {
                let folder = format!("{}/", slash_less(path));
                exact(&folder)?;
                let entries = op.list(&folder).await.map_err(dal_error)?;
                Ok(entries
                    .iter()
                    .filter(|entry| slash_less(entry.path()) != slash_less(&folder))
                    .map(|entry| stat_of(entry.path(), entry.metadata()))
                    .collect())
            }
            Backend::Sftp(sftp) => sftp.list(path).await,
            Backend::Drive(drive) => drive.list(path).await,
        }
    }

    pub async fn taken(&self, path: &str) -> SourceResult<bool> {
        match self.stat(path).await {
            Ok(_) => Ok(true),
            Err(SourceError::Missing) => Ok(false),
            Err(error) => Err(error),
        }
    }

    async fn free(&self, path: &str) -> SourceResult<()> {
        if self.taken(path).await? {
            return Err(SourceError::Taken(store::name_of(path).to_owned()));
        }
        Ok(())
    }

    pub async fn create(&self, folder: &str, name: &str, make_folder: bool) -> SourceResult<Stat> {
        let name = plain_name(name)?;
        let parent = slash_less(folder);
        let path = if parent.is_empty() {
            name.to_owned()
        } else {
            format!("{parent}/{name}")
        };
        self.free(&path).await?;
        if make_folder {
            self.make_folder(&path).await?;
            return Ok(Stat {
                name: name.to_owned(),
                folder: true,
                modified: crate::now_ms(),
                path,
                ..Stat::default()
            });
        }
        self.upload(&path, 0).await?.finish().await?;
        self.stat(&path).await
    }

    /// Makes a folder and every folder above it that isn't there yet.
    pub async fn make_folder(&self, path: &str) -> SourceResult<()> {
        let path = slash_less(path);
        if path.is_empty() {
            return Ok(());
        }
        match &self.backend {
            Backend::S3(op) | Backend::Webdav(op, _) => {
                let folder = format!("{path}/");
                exact(&folder)?;
                op.create_dir(&folder).await.map_err(dal_error)
            }
            Backend::Sftp(sftp) => sftp.make_folder(&path).await,
            Backend::Drive(drive) => {
                let mut walked = String::new();
                for part in path.split('/').filter(|part| !part.is_empty()) {
                    if !walked.is_empty() {
                        walked.push('/');
                    }
                    walked.push_str(part);
                    match drive.stat(&walked).await {
                        Ok(there) if there.folder => {}
                        Ok(_) => return Err(SourceError::Taken(part.to_owned())),
                        Err(SourceError::Missing) => drive.make_folder(&walked).await?,
                        Err(error) => return Err(error),
                    }
                }
                Ok(())
            }
        }
    }

    /// Starts a new file of `size` bytes. It is refused now, or when it finishes, if anything has
    /// that name.
    pub async fn upload(&self, path: &str, size: u64) -> SourceResult<Upload> {
        let path = slash_less(path);
        self.free(&path).await?;
        if !matches!(self.backend, Backend::S3(_)) {
            self.make_folder(store::parent_of(&path)).await?;
        }
        Ok(Upload(match &self.backend {
            Backend::S3(op) => Uploading::S3(
                op.writer_with(&path)
                    .chunk(piece_of(size))
                    .if_not_exists(true)
                    .await
                    .map_err(dal_error)?,
                store::name_of(&path).to_owned(),
                size,
            ),
            Backend::Webdav(_, share) => Uploading::Webdav(share.upload(&path, size)?),
            Backend::Sftp(sftp) => Uploading::Sftp(Box::new(sftp.upload(&path, size).await?)),
            Backend::Drive(drive) => {
                Uploading::Drive(DriveUpload::new(drive.begin(&path, size).await?, size))
            }
        }))
    }

    /// The first half of replacing `path` (`replace` is the second): the new file goes up beside
    /// it, under the hidden name this answers with, and the old one stays where it is.
    pub async fn upload_beside(&self, path: &str, size: u64) -> SourceResult<(String, Upload)> {
        let part = beside(&slash_less(path));
        let upload = self.upload(&part, size).await?;
        Ok((part, upload))
    }

    pub async fn rename(&self, path: &str, name: &str) -> SourceResult<String> {
        self.rename_as(path, name, None).await
    }

    /// The same for an item the person picked, with `folder` as in `delete_as`.
    pub async fn rename_as(
        &self,
        path: &str,
        name: &str,
        folder: Option<bool>,
    ) -> SourceResult<String> {
        let name = plain_name(name)?;
        let from = slash_less(path);
        if from.is_empty() {
            return Err(SourceError::Invalid(
                "That's the top of the storage.".into(),
            ));
        }
        let to = match from.rsplit_once('/') {
            Some((parent, _)) => format!("{parent}/{name}"),
            None => name.to_owned(),
        };
        if to == from {
            return Ok(to);
        }
        if store::same_name(store::name_of(&from), name) && self.taken(&to).await? {
            self.respell(&from, &to).await?;
            return Ok(to);
        }
        self.free(&to).await?;
        self.carried(&from, &to, folder, false).await?;
        Ok(to)
    }

    /// Everything in the storage but its trash.
    pub async fn walk(&self) -> SourceResult<Vec<Stat>> {
        Ok(self.walk_while(&|| true).await?.found)
    }

    async fn walk_while(&self, goes_on: &(dyn Fn() -> bool + Sync)) -> SourceResult<Walked> {
        let kept = |stat: &Stat| shown(stat) && stat.path.split('/').next() != Some(TRASH);
        match &self.backend {
            Backend::S3(op) => {
                let entries = op.list_with("/").recursive(true).await.map_err(dal_error)?;
                Ok(Walked {
                    found: entries
                        .iter()
                        .map(|entry| stat_of(entry.path(), entry.metadata()))
                        .filter(kept)
                        .collect(),
                    left_out: Vec::new(),
                })
            }
            Backend::Sftp(_) | Backend::Webdav(..) | Backend::Drive(_) => {
                let mut found = Vec::new();
                let mut left_out = Vec::new();
                let mut folders = vec![(String::new(), 0)];
                while let Some((folder, depth)) = folders.pop() {
                    if !goes_on() {
                        break;
                    }
                    let items = match &self.backend {
                        // A link there may lead back up, so a walk doesn't follow it.
                        Backend::Sftp(sftp) => sftp.entries(&folder).await,
                        _ => self.list(&folder).await,
                    };
                    let items = match items {
                        Err(SourceError::Missing) if depth > 0 => continue,
                        Err(SourceError::Refused) if depth > 0 => {
                            left_out.push(LeftOut {
                                path: folder,
                                why: WhyLeftOut::Closed,
                            });
                            continue;
                        }
                        Err(SourceError::SharedName(_)) if depth > 0 => {
                            left_out.push(LeftOut {
                                path: folder,
                                why: WhyLeftOut::SameName,
                            });
                            continue;
                        }
                        other => other?,
                    };
                    for item in items.into_iter().filter(kept) {
                        if item.folder && depth < MOST_DEPTH {
                            folders.push((item.path.clone(), depth + 1));
                        }
                        found.push(item);
                    }
                }
                Ok(Walked { found, left_out })
            }
        }
    }
}

struct Walked {
    found: Vec<Stat>,
    /// Folders that are there but couldn't be read.
    left_out: Vec<LeftOut>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
struct LeftOut {
    path: String,
    why: WhyLeftOut,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
enum WhyLeftOut {
    /// This account can't open it.
    Closed,
    /// Two items there share a name, so a path can't tell them apart.
    SameName,
}

impl ByteProvider for CloudProvider {
    fn stat<'a>(&'a self, path: &'a str) -> Boxed<'a, Stat> {
        Box::pin(async move {
            match &self.backend {
                Backend::S3(op) | Backend::Webdav(op, _) => dal_stat(op, path).await,
                Backend::Sftp(sftp) => sftp.stat(path).await,
                Backend::Drive(drive) => drive.stat(path).await,
            }
        })
    }

    fn list<'a>(&'a self, path: &'a str) -> Boxed<'a, Vec<Stat>> {
        Box::pin(async move {
            let mut found = self.everything_in(path).await?;
            found.retain(shown);
            Ok(found)
        })
    }

    fn read_range<'a>(&'a self, path: &'a str, offset: u64, len: u64) -> Boxed<'a, Vec<u8>> {
        Box::pin(async move {
            let len = len.min(crate::bytes::READ_MOST);
            let op = match &self.backend {
                Backend::S3(op) | Backend::Webdav(op, _) => op,
                Backend::Sftp(sftp) => return sftp.read_range(path, offset, len).await,
                Backend::Drive(drive) => return drive.read_range(path, offset, len).await,
            };
            exact(path)?;
            let size = op.stat(path).await.map_err(dal_error)?.content_length();
            let end = offset.saturating_add(len).min(size);
            if offset >= end {
                return Ok(Vec::new());
            }
            let buffer = op
                .read_with(path)
                .range(offset..end)
                .await
                .map_err(dal_error)?;
            Ok(buffer.to_vec())
        })
    }
}

#[derive(Serialize, Deserialize)]
pub struct ListJob {
    pub source: String,
    pub name: String,
}

impl ListJob {
    async fn list(&self, cx: &JobContext) -> Result<serde_json::Value, JobError> {
        let fail = |error: SourceError| JobError::failed(error);
        let sources = Sources::get().map_err(fail)?;
        let id = SourceId(self.source.clone());
        let source = sources.source(&id).map_err(fail)?;
        if source.local_root().is_some() {
            return Ok(serde_json::json!({ "skipped": true }));
        }
        let entries = match CloudProvider::for_source(&source) {
            Ok(provider) => provider.walk_while(&|| !cx.cancelled()).await,
            Err(error) => Err(error),
        };
        let Walked { found, left_out } = match entries {
            Ok(walked) => walked,
            Err(error) => {
                sources
                    .set_availability(&id, Availability::Degraded)
                    .map_err(fail)?;
                return Err(fail(error));
            }
        };
        cx.check()?;
        if !sources.has(&id).map_err(fail)? {
            return Ok(serde_json::json!({ "removed": true }));
        }
        let store = sources.store(&id).map_err(fail)?;
        let walk = store.begin_walk().map_err(fail)?;
        store.retry_unreadable().map_err(fail)?;
        let mut seen: Vec<Seen> = vec![Seen {
            path: String::new(),
            kind: store::FOLDER,
            size: 0,
            modified: 0,
            inode: None,
        }];
        let away: Vec<(String, bool)> = found
            .iter()
            .map(|entry| (entry.path.clone(), entry.online_only))
            .collect();
        seen.extend(found.into_iter().map(|entry| Seen {
            path: entry.path,
            kind: if entry.folder {
                store::FOLDER
            } else {
                store::FILE
            },
            size: entry.size,
            modified: entry.modified,
            inode: None,
        }));
        cx.set_total(seen.len() as u64, Unit::Items);
        let mut changed = false;
        for chunk in seen.chunks(512) {
            changed |= !store.put(walk, chunk).map_err(fail)?.is_empty();
            cx.advance(chunk.len() as u64, None);
        }
        store.set_placeholders(&away).map_err(fail)?;
        for folder in &left_out {
            store.keep_under(walk, &folder.path).map_err(fail)?;
        }
        let now = match store.sweep(walk).map_err(fail)? {
            Sweep::Swept(gone) => {
                changed |= !gone.is_empty();
                for path in gone {
                    sources.content().remove(&self.source, &path);
                }
                Availability::Live
            }
            Sweep::Refused { .. } => Availability::Degraded,
        };
        sources.set_availability(&id, now).map_err(fail)?;
        sources.content().commit().map_err(fail)?;
        sources.set_indexed(&id).map_err(fail)?;
        if let Ok(jobs) = crate::index::queue() {
            let _ = jobs.dispatch(crate::index::ContentJob {
                source: self.source.clone(),
                name: self.name.clone(),
            });
        }
        if changed || now != source.availability {
            crate::index::announce();
        }
        Ok(serde_json::json!({
            "source": self.source,
            "listed": seen.len(),
            "leftOut": left_out,
        }))
    }
}

impl Job for ListJob {
    const KIND: &'static str = "sources.list";
    const MAX_RUNNING: usize = 2;

    fn label(&self) -> String {
        format!("Listing {}", self.name)
    }

    fn priority(&self) -> Priority {
        Priority::Low
    }

    fn dedup_key(&self) -> Option<String> {
        Some(self.source.clone())
    }

    fn run<'a>(&'a mut self, cx: &'a JobContext) -> JobFuture<'a> {
        Box::pin(async move {
            loop {
                let listed = {
                    crate::index::changes_heard(&self.source);
                    self.list(cx).await?
                };
                // What changed while this was read may lie in a folder already passed.
                if !crate::index::changes_heard(&self.source) {
                    return Ok(listed);
                }
            }
        })
    }
}
