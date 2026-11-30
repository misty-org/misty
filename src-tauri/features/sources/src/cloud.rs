// Adapted from Spacedrive (Apache-2.0, Copyright 2026 Spacedrive Technology Inc.). See NOTICE.
//! Cloud storage and network shares reached without mounting them, through Apache OpenDAL: S3 and
//! every S3-compatible store (R2, B2, Wasabi, MinIO by their endpoint), Google Cloud Storage, Azure
//! Blob, Google Drive, OneDrive, Dropbox and WebDAV; SFTP through Misty's own client (`sftp`). A
//! source's origin keeps only what isn't
//! secret (the service, the bucket or container, the region, the endpoint, the folder); keys and
//! sign-in tokens come from the app's keychain through `set_credentials` each time an operator is
//! built, and never reach this crate's files. Writes from agents are conditional: a change names the
//! ETag it read (`If-Match`), a new file must not exist yet (`If-None-Match`), and a service that
//! can't promise either refuses rather than overwriting. A delete copies to `.trash/` first.
use std::{
    collections::BTreeMap,
    sync::{Arc, OnceLock},
};

use jobs::{Job, JobContext, JobError, JobFuture, Priority, Unit};
use opendal::{services, EntryMode, Operator};
use serde::{Deserialize, Serialize};

use crate::{
    bytes::{Boxed, ByteProvider, Stat},
    sftp::{Sftp, SftpUpload},
    store::{self, Seen, Sweep},
    Availability, Origin, Source, SourceError, SourceId, SourceResult, Sources,
};

pub const SERVICES: &[&str] = &[
    "s3", "gcs", "azblob", "gdrive", "onedrive", "dropbox", "webdav", "sftp",
];

type Lookup = dyn Fn(&SourceId) -> Result<BTreeMap<String, String>, String> + Send + Sync;

static CREDENTIALS: OnceLock<Box<Lookup>> = OnceLock::new();

pub fn set_credentials(
    lookup: impl Fn(&SourceId) -> Result<BTreeMap<String, String>, String> + Send + Sync + 'static,
) {
    let _ = CREDENTIALS.set(Box::new(lookup));
}

fn secrets(id: &SourceId) -> SourceResult<BTreeMap<String, String>> {
    let lookup = CREDENTIALS
        .get()
        .ok_or_else(|| SourceError::Cloud("Misty can't read its keychain yet.".into()))?;
    lookup(id).map_err(SourceError::Cloud)
}

fn cloud_error(error: opendal::Error) -> SourceError {
    let text = match error.kind() {
        opendal::ErrorKind::NotFound => "It isn't there any more.".to_owned(),
        opendal::ErrorKind::PermissionDenied => {
            "The storage refused: check the account's access.".to_owned()
        }
        opendal::ErrorKind::ConditionNotMatch => {
            "stale: it changed since it was read. Read it again, then decide.".to_owned()
        }
        opendal::ErrorKind::RateLimited => "The storage is busy. Try again shortly.".to_owned(),
        _ => error.to_string(),
    };
    SourceError::Cloud(text)
}

fn need<'a>(map: &'a BTreeMap<String, String>, key: &str) -> SourceResult<&'a str> {
    map.get(key)
        .map(String::as_str)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| SourceError::Invalid(format!("The storage needs {key}.")))
}

fn operator(
    service: &str,
    root: &str,
    options: &BTreeMap<String, String>,
    secrets: &BTreeMap<String, String>,
) -> SourceResult<Operator> {
    let root = if root.is_empty() { "/" } else { root };
    let get = |key: &str| options.get(key).map(String::as_str).unwrap_or("");
    let built = match service {
        "s3" => {
            let mut builder = services::S3::default()
                .root(root)
                .bucket(need(options, "bucket")?)
                .access_key_id(need(secrets, "access_key_id")?)
                .secret_access_key(need(secrets, "secret_access_key")?);
            if !get("region").is_empty() {
                builder = builder.region(get("region"));
            } else {
                builder = builder.region("auto");
            }
            if !get("endpoint").is_empty() {
                builder = builder.endpoint(get("endpoint"));
            }
            Operator::new(builder).map(|op| op.finish())
        }
        "gcs" => Operator::new(
            services::Gcs::default()
                .root(root)
                .bucket(need(options, "bucket")?)
                .credential(need(secrets, "credential")?),
        )
        .map(|op| op.finish()),
        "azblob" => Operator::new(
            services::Azblob::default()
                .root(root)
                .container(need(options, "container")?)
                .endpoint(need(options, "endpoint")?)
                .account_name(need(options, "account_name")?)
                .account_key(need(secrets, "account_key")?),
        )
        .map(|op| op.finish()),
        "gdrive" => Operator::new(
            services::Gdrive::default()
                .root(root)
                .access_token(need(secrets, "access_token")?),
        )
        .map(|op| op.finish()),
        "onedrive" => Operator::new(
            services::Onedrive::default()
                .root(root)
                .access_token(need(secrets, "access_token")?),
        )
        .map(|op| op.finish()),
        "dropbox" => Operator::new(
            services::Dropbox::default()
                .root(root)
                .access_token(need(secrets, "access_token")?),
        )
        .map(|op| op.finish()),
        "webdav" => {
            let mut builder = services::Webdav::default()
                .root(root)
                .endpoint(need(options, "endpoint")?);
            if let Some(user) = secrets.get("username").filter(|user| !user.is_empty()) {
                builder = builder.username(user);
            }
            if let Some(password) = secrets
                .get("password")
                .filter(|password| !password.is_empty())
            {
                builder = builder.password(password);
            }
            Operator::new(builder).map(|op| op.finish())
        }
        other => {
            return Err(SourceError::Invalid(format!(
                "Misty doesn't reach {other} storage."
            )))
        }
    };
    built.map_err(cloud_error)
}

fn plain_name(name: &str) -> SourceResult<&str> {
    let name = name.trim();
    if name.is_empty() || name == "." || name == ".." || name.contains('/') || name.contains('\\') {
        return Err(SourceError::Invalid(
            "A name can't be empty or hold a slash.".into(),
        ));
    }
    if name == ".trash" {
        return Err(SourceError::Invalid(
            "That name belongs to the storage's trash.".into(),
        ));
    }
    Ok(name)
}

const UPLOAD_CHUNK: usize = 8 * 1024 * 1024;

pub enum Upload {
    Dal(opendal::Writer),
    Sftp(SftpUpload),
}

impl Upload {
    pub async fn put(&mut self, bytes: Vec<u8>) -> SourceResult<()> {
        match self {
            Self::Dal(writer) => writer.write(bytes).await.map_err(cloud_error),
            Self::Sftp(upload) => upload.put(bytes).await,
        }
    }

    pub async fn finish(self) -> SourceResult<()> {
        match self {
            Self::Dal(mut writer) => writer.close().await.map(drop).map_err(cloud_error),
            Self::Sftp(upload) => upload.finish().await,
        }
    }

    pub async fn abandon(self) {
        match self {
            Self::Dal(mut writer) => {
                let _ = writer.abort().await;
            }
            Self::Sftp(upload) => upload.abandon().await,
        }
    }
}

enum Backend {
    Dal(Operator),
    Sftp(Sftp),
}

pub struct CloudProvider {
    backend: Backend,
}

fn backend(
    service: &str,
    root: &str,
    options: &BTreeMap<String, String>,
    secrets: &BTreeMap<String, String>,
) -> SourceResult<Backend> {
    if service == "sftp" {
        return Sftp::new(root, options, secrets).map(Backend::Sftp);
    }
    operator(service, root, options, secrets).map(Backend::Dal)
}

fn slash_less(path: &str) -> String {
    path.trim_matches('/').to_owned()
}

fn stat_of(path: &str, meta: &opendal::Metadata) -> Stat {
    let clean = slash_less(path);
    Stat {
        name: store::name_of(&clean).to_owned(),
        folder: meta.mode() == EntryMode::DIR,
        size: meta.content_length(),
        modified: 0,
        etag: meta.etag().map(str::to_owned),
        path: clean,
    }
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
        Ok(Self {
            backend: backend(service, root, options, &secrets(&source.id)?)?,
        })
    }

    pub fn from_parts(
        service: &str,
        root: &str,
        options: &BTreeMap<String, String>,
        secrets: &BTreeMap<String, String>,
    ) -> SourceResult<Self> {
        Ok(Self {
            backend: backend(service, root, options, secrets)?,
        })
    }

    fn op(&self) -> Option<&Operator> {
        match &self.backend {
            Backend::Dal(op) => Some(op),
            Backend::Sftp(_) => None,
        }
    }

    pub async fn check(&self) -> SourceResult<()> {
        match &self.backend {
            Backend::Dal(op) => op.list("/").await.map(drop).map_err(cloud_error),
            Backend::Sftp(sftp) => sftp.check().await,
        }
    }

    pub fn conditional(&self) -> bool {
        self.op().is_some_and(|op| {
            let capability = op.info().full_capability();
            capability.write_with_if_match && capability.write_with_if_not_exists
        })
    }

    pub async fn write_if(
        &self,
        path: &str,
        bytes: Vec<u8>,
        etag: Option<&str>,
    ) -> SourceResult<Stat> {
        if !self.conditional() {
            return Err(SourceError::Cloud(
                "This storage can't promise a write won't overwrite someone else's, so agents don't write there."
                    .into(),
            ));
        }
        let Some(op) = self.op() else {
            return Err(SourceError::Cloud(
                "This storage can't promise a safe write.".into(),
            ));
        };
        let writing = op.write_with(path, bytes);
        let written = match etag {
            Some(etag) => writing.if_match(etag).await,
            None => writing.if_not_exists(true).await,
        };
        written.map_err(cloud_error)?;
        let meta = op.stat(path).await.map_err(cloud_error)?;
        Ok(stat_of(path, &meta))
    }

    pub async fn trash(&self, path: &str) -> SourceResult<String> {
        let clean = slash_less(path);
        if clean.is_empty() || clean == ".trash" || clean.starts_with(".trash/") {
            return Err(SourceError::Invalid(
                "That's already the storage's trash.".into(),
            ));
        }
        let held = format!(".trash/{}-{}", crate::now_ms(), clean.replace('/', "%2F"));
        self.carry(&clean, &held).await?;
        Ok(held)
    }

    pub async fn taken(&self, path: &str) -> SourceResult<bool> {
        let op = match &self.backend {
            Backend::Dal(op) => op,
            Backend::Sftp(sftp) => return sftp.exists(path).await,
        };
        let file = op.exists(path).await.map_err(cloud_error)?;
        let folder = op.exists(&format!("{path}/")).await.map_err(cloud_error)?;
        Ok(file || folder)
    }

    async fn folder(op: &Operator, path: &str) -> SourceResult<bool> {
        match op.stat(&format!("{path}/")).await {
            Ok(meta) => Ok(meta.mode() == EntryMode::DIR),
            Err(error) if error.kind() == opendal::ErrorKind::NotFound => Ok(false),
            Err(error) => Err(cloud_error(error)),
        }
    }

    async fn carry(&self, from: &str, to: &str) -> SourceResult<()> {
        let op = match &self.backend {
            Backend::Dal(op) => op,
            Backend::Sftp(sftp) => return sftp.rename(from, to).await,
        };
        if !Self::folder(op, from).await? {
            let capability = op.info().full_capability();
            if capability.rename {
                return op.rename(from, to).await.map_err(cloud_error);
            }
            op.copy(from, to).await.map_err(cloud_error)?;
            return op.delete(from).await.map_err(cloud_error);
        }
        let under = format!("{from}/");
        let entries = op
            .list_with(&under)
            .recursive(true)
            .await
            .map_err(cloud_error)?;
        op.create_dir(&format!("{to}/"))
            .await
            .map_err(cloud_error)?;
        for entry in &entries {
            let Some(rest) = entry.path().strip_prefix(&under) else {
                continue;
            };
            if rest.is_empty() {
                continue;
            }
            let target = format!("{to}/{rest}");
            if entry.metadata().mode() == EntryMode::DIR {
                op.create_dir(&target).await.map_err(cloud_error)?;
            } else {
                op.copy(entry.path(), &target).await.map_err(cloud_error)?;
            }
        }
        op.remove_all(&under).await.map_err(cloud_error)
    }

    pub async fn create(&self, folder: &str, name: &str, make_folder: bool) -> SourceResult<Stat> {
        let name = plain_name(name)?;
        let parent = slash_less(folder);
        let path = if parent.is_empty() {
            name.to_owned()
        } else {
            format!("{parent}/{name}")
        };
        if self.taken(&path).await? {
            return Err(SourceError::Invalid(format!(
                "Something named {} is already there.",
                store::name_of(&path)
            )));
        }
        if make_folder {
            self.make_folder(&path).await?;
            return Ok(Stat {
                name: name.to_owned(),
                folder: true,
                size: 0,
                modified: crate::now_ms(),
                etag: None,
                path,
            });
        }
        let op = match &self.backend {
            Backend::Dal(op) => op,
            Backend::Sftp(sftp) => return sftp.create_file(&path).await,
        };
        let capability = op.info().full_capability();
        let writing = op.write_with(&path, Vec::<u8>::new());
        let written = if capability.write_with_if_not_exists {
            writing.if_not_exists(true).await
        } else {
            writing.await
        };
        written.map_err(cloud_error)?;
        let meta = op.stat(&path).await.map_err(cloud_error)?;
        Ok(stat_of(&path, &meta))
    }

    pub async fn make_folder(&self, path: &str) -> SourceResult<()> {
        match &self.backend {
            Backend::Dal(op) => op
                .create_dir(&format!("{}/", slash_less(path)))
                .await
                .map_err(cloud_error),
            Backend::Sftp(sftp) => sftp.make_folder(path).await,
        }
    }

    pub async fn upload(&self, path: &str) -> SourceResult<Upload> {
        let op = match &self.backend {
            Backend::Dal(op) => op,
            Backend::Sftp(sftp) => return sftp.upload(&slash_less(path)).await.map(Upload::Sftp),
        };
        let capability = op.info().full_capability();
        let writing = op.writer_with(&slash_less(path)).chunk(UPLOAD_CHUNK);
        let writer = if capability.write_with_if_not_exists {
            writing.if_not_exists(true).await
        } else {
            writing.await
        };
        Ok(Upload::Dal(writer.map_err(cloud_error)?))
    }

    pub async fn rename(&self, path: &str, name: &str) -> SourceResult<String> {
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
        if self.taken(&to).await? {
            return Err(SourceError::Invalid(format!(
                "Something named {} is already there.",
                store::name_of(&to)
            )));
        }
        self.carry(&from, &to).await?;
        Ok(to)
    }

    pub async fn walk(&self) -> SourceResult<Vec<Stat>> {
        let op = match &self.backend {
            Backend::Dal(op) => op,
            Backend::Sftp(sftp) => return sftp.walk().await,
        };
        let entries = op
            .list_with("/")
            .recursive(true)
            .await
            .map_err(cloud_error)?;
        Ok(entries
            .iter()
            .filter(|entry| !entry.path().starts_with(".trash/"))
            .map(|entry| stat_of(entry.path(), entry.metadata()))
            .collect())
    }
}

impl ByteProvider for CloudProvider {
    fn stat<'a>(&'a self, path: &'a str) -> Boxed<'a, Stat> {
        Box::pin(async move {
            let op = match &self.backend {
                Backend::Dal(op) => op,
                Backend::Sftp(sftp) => return sftp.stat(path).await,
            };
            let meta = op.stat(path).await.map_err(cloud_error)?;
            Ok(stat_of(path, &meta))
        })
    }

    fn list<'a>(&'a self, path: &'a str) -> Boxed<'a, Vec<Stat>> {
        Box::pin(async move {
            let op = match &self.backend {
                Backend::Dal(op) => op,
                Backend::Sftp(sftp) => return sftp.list(path).await,
            };
            let folder = if path.is_empty() {
                "/".to_owned()
            } else {
                format!("{}/", slash_less(path))
            };
            let entries = op.list(&folder).await.map_err(cloud_error)?;
            Ok(entries
                .iter()
                .filter(|entry| slash_less(entry.path()) != slash_less(&folder))
                .map(|entry| stat_of(entry.path(), entry.metadata()))
                .collect())
        })
    }

    fn read_range<'a>(&'a self, path: &'a str, offset: u64, len: u64) -> Boxed<'a, Vec<u8>> {
        Box::pin(async move {
            let op = match &self.backend {
                Backend::Dal(op) => op,
                Backend::Sftp(sftp) => return sftp.read_range(path, offset, len).await,
            };
            let size = op.stat(path).await.map_err(cloud_error)?.content_length();
            let end = offset
                .saturating_add(len.min(crate::bytes::READ_MOST))
                .min(size);
            if offset >= end {
                return Ok(Vec::new());
            }
            let buffer = op
                .read_with(path)
                .range(offset..end)
                .await
                .map_err(cloud_error)?;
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
        let entries = match &source.origin {
            Origin::Cloud { .. } => {
                CloudProvider::for_source(&source)
                    .map_err(fail)?
                    .walk()
                    .await
            }
            Origin::Computer { .. } => {
                crate::peer::PeerProvider::for_source(&source)
                    .map_err(fail)?
                    .walk()
                    .await
            }
            Origin::Local { .. } => return Ok(serde_json::json!({ "skipped": true })),
        };
        let entries = match entries {
            Ok(entries) => entries,
            Err(error) => {
                sources
                    .set_availability(&id, Availability::Degraded)
                    .map_err(fail)?;
                return Err(fail(error));
            }
        };
        cx.check()?;
        let store = sources.store(&id).map_err(fail)?;
        let walk = store.begin_walk().map_err(fail)?;
        let mut seen: Vec<Seen> = vec![Seen {
            path: String::new(),
            kind: store::FOLDER,
            size: 0,
            modified: 0,
            inode: None,
        }];
        seen.extend(
            entries
                .into_iter()
                .filter(|entry| !entry.path.is_empty())
                .map(|entry| Seen {
                    path: entry.path,
                    kind: if entry.folder {
                        store::FOLDER
                    } else {
                        store::FILE
                    },
                    size: entry.size,
                    modified: entry.modified,
                    inode: None,
                }),
        );
        cx.set_total(seen.len() as u64, Unit::Items);
        for chunk in seen.chunks(512) {
            store.put(walk, chunk).map_err(fail)?;
            cx.advance(chunk.len() as u64, None);
        }
        match store.sweep(walk).map_err(fail)? {
            Sweep::Swept(gone) => {
                for path in gone {
                    sources.content().remove(&self.source, &path);
                }
                sources
                    .set_availability(&id, Availability::Live)
                    .map_err(fail)?;
            }
            Sweep::Refused { .. } => {
                sources
                    .set_availability(&id, Availability::Degraded)
                    .map_err(fail)?;
            }
        }
        sources.content().commit().map_err(fail)?;
        sources.set_indexed(&id).map_err(fail)?;
        if let Ok(jobs) = crate::index::queue() {
            let _ = jobs.dispatch(crate::index::ContentJob {
                source: self.source.clone(),
                name: self.name.clone(),
            });
        }
        Ok(serde_json::json!({ "listed": seen.len() }))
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
        Box::pin(async move { self.list(cx).await })
    }
}

pub fn provider(source: &Source) -> SourceResult<Arc<CloudProvider>> {
    CloudProvider::for_source(source).map(Arc::new)
}
