//! Copies between this computer's folders and the places that aren't (cloud storage, the person's
//! other computers), as `sources.transfer` jobs on Misty's background queue beside `files.transfer`,
//! so they show in the same Transfers list and pause, resume and stop the same way. A copy here
//! lands bytes in a `.misty-<job>-<n>.part` file beside where it goes and continues from that
//! file's last byte after a pause or a quit; it is put in place only once whole, never over
//! anything, keeping both names when one is taken. A copy into cloud storage goes up one file at a
//! time, in parts, and a file cut off part way starts again. Nothing goes onto another computer
//! from here unless that place lets the person's other computers change it, and a send to another of
//! the person's computers lands in its Downloads; nothing is moved: what was copied stays where it was.
use std::{
    ffi::{OsStr, OsString},
    io::{self, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
};

use file_access::{
    disk::{place, walk::WalkFor, CheckedDir, ItemKind},
    Access,
};
use jobs::{Interrupt, Job, JobContext, JobError, JobFuture, Unit};
use serde::{Deserialize, Serialize};
use sources::{
    bytes::{self, ByteProvider as _},
    cloud::CloudProvider,
    store, Origin, Source, SourceId, Sources,
};

use crate::files::transfer::{Failure, TransferResult};

const CHUNK: u64 = 4 * 1024 * 1024;
const UPLOAD_PART: usize = 8 * 1024 * 1024;
const SAVE_EVERY: u64 = 64 * 1024 * 1024;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "direction")]
pub enum Direction {
    Download {
        source: String,
        paths: Vec<String>,
        dir: String,
    },
    Upload {
        source: String,
        folder: String,
        paths: Vec<String>,
    },
    Send {
        device: String,
        computer: String,
        paths: Vec<String>,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Step {
    from: String,
    to: String,
    folder: bool,
    size: u64,
    top: bool,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct SourceTransferJob {
    direction: Direction,
    label: String,
    planned: bool,
    steps: Vec<Step>,
    next: usize,
    done_before: u64,
    result: TransferResult,
}

fn text(error: impl std::fmt::Display) -> String {
    error.to_string()
}

fn source_of(id: &str) -> Result<Source, String> {
    Sources::get()
        .map_err(text)?
        .source(&SourceId(id.to_owned()))
        .map_err(text)
}

fn local_at(dir: &Path, relative: &str) -> PathBuf {
    relative
        .split('/')
        .filter(|part| !part.is_empty())
        .fold(dir.to_path_buf(), |path, part| path.join(part))
}

fn remote_at(folder: &str, name: &str) -> String {
    let folder = folder.trim_matches('/');
    if folder.is_empty() {
        name.to_owned()
    } else {
        format!("{folder}/{name}")
    }
}

fn free_here(dir: &CheckedDir, name: &str) -> io::Result<String> {
    let taken = |candidate: &str| match dir.metadata(OsStr::new(candidate)) {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    };
    if !taken(name)? {
        return Ok(name.to_owned());
    }
    for candidate in place::keep_both_names(name) {
        if !taken(&candidate)? {
            return Ok(candidate);
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "Every name for that is taken.",
    ))
}

async fn free_there(cloud: &CloudProvider, folder: &str, name: &str) -> Result<String, String> {
    if !cloud.taken(&remote_at(folder, name)).await.map_err(text)? {
        return Ok(name.to_owned());
    }
    for candidate in place::keep_both_names(name) {
        if !cloud
            .taken(&remote_at(folder, &candidate))
            .await
            .map_err(text)?
        {
            return Ok(candidate);
        }
    }
    Err("Every name for that is taken there.".into())
}

async fn free_name(writer: &super::Writer, folder: &str, name: &str) -> Result<String, String> {
    match writer {
        super::Writer::Cloud(cloud) => free_there(cloud, folder, name).await,
        super::Writer::Computer(computer) => {
            let taken = |found: &Result<bytes::Stat, sources::SourceError>| found.is_ok();
            if !taken(&computer.stat(&remote_at(folder, name)).await) {
                return Ok(name.to_owned());
            }
            for candidate in place::keep_both_names(name) {
                if !taken(&computer.stat(&remote_at(folder, &candidate)).await) {
                    return Ok(candidate);
                }
            }
            Err("Every name for that is taken there.".into())
        }
    }
}

async fn plan_up(
    cx: &JobContext,
    paths: &[String],
    folder: &str,
    writer: Option<&super::Writer>,
    steps: &mut Vec<Step>,
) -> Result<(), String> {
    for path in paths {
        let path = PathBuf::from(path);
        let (parent, name) = crate::files::gated::parent(&path, Access::Read).map_err(text)?;
        let meta = parent.metadata(&name).map_err(text)?;
        let shown = name.to_string_lossy().into_owned();
        let free = match writer {
            Some(writer) => free_name(writer, folder, &shown).await?,
            None => shown.clone(),
        };
        let remote = remote_at(folder, &free);
        steps.push(Step {
            from: path.display().to_string(),
            to: remote.clone(),
            folder: meta.is_dir(),
            size: if meta.is_dir() { 0 } else { meta.len() },
            top: true,
        });
        let mut folders = if meta.is_dir() {
            vec![(path.clone(), remote)]
        } else {
            Vec::new()
        };
        while let Some((local, remote)) = folders.pop() {
            if let Some(error) = interrupted(cx) {
                return Err(error.to_string());
            }
            let dir =
                crate::files::gated::dir(&local, Access::Read, WalkFor::Person).map_err(text)?;
            for item in dir.read_dir().map_err(text)? {
                let name = item.name.to_string_lossy().into_owned();
                let from = local.join(&item.name);
                let to = format!("{remote}/{name}");
                match item.kind {
                    ItemKind::Dir => {
                        folders.push((from.clone(), to.clone()));
                        steps.push(Step {
                            from: from.display().to_string(),
                            to,
                            folder: true,
                            size: 0,
                            top: false,
                        });
                    }
                    ItemKind::File => steps.push(Step {
                        from: from.display().to_string(),
                        to,
                        folder: false,
                        size: item.len,
                        top: false,
                    }),
                    _ => {}
                }
            }
        }
    }
    Ok(())
}

fn interrupted(cx: &JobContext) -> Option<JobError> {
    cx.interrupted().map(JobError::Interrupted)
}

impl SourceTransferJob {
    pub(crate) fn new(direction: Direction) -> Result<Self, String> {
        let (count, verb, place) = match &direction {
            Direction::Download { paths, source, .. } => {
                (paths.len(), "Copying", source_of(source)?.name)
            }
            Direction::Upload { paths, source, .. } => {
                (paths.len(), "Copying", source_of(source)?.name)
            }
            Direction::Send {
                paths, computer, ..
            } => (paths.len(), "Sending", computer.clone()),
        };
        let what = match &direction {
            Direction::Download { paths, .. } if count == 1 => {
                format!("\u{201c}{}\u{201d}", store::name_of(&paths[0]))
            }
            Direction::Upload { paths, .. } | Direction::Send { paths, .. } if count == 1 => {
                format!(
                    "\u{201c}{}\u{201d}",
                    Path::new(&paths[0])
                        .file_name()
                        .map(|name| name.to_string_lossy().into_owned())
                        .unwrap_or_default()
                )
            }
            _ => format!("{count} items"),
        };
        let label = match &direction {
            Direction::Download { .. } => format!("{verb} {what} from {place}"),
            Direction::Upload { .. } | Direction::Send { .. } => {
                format!("{verb} {what} to {place}")
            }
        };
        Ok(Self {
            direction,
            label,
            planned: false,
            steps: Vec::new(),
            next: 0,
            done_before: 0,
            result: TransferResult::default(),
        })
    }

    async fn plan(&mut self, cx: &JobContext) -> Result<(), String> {
        let mut steps = Vec::new();
        match &self.direction {
            Direction::Download { source, paths, dir } => {
                let source = source_of(source)?;
                let provider = bytes::direct_provider_for(&source).map_err(text)?;
                let target = CheckedDir::open(Path::new(dir), Access::Write).map_err(text)?;
                for path in paths {
                    let stat = provider.stat(path).await.map_err(text)?;
                    let name = free_here(&target, &stat.name).map_err(text)?;
                    steps.push(Step {
                        from: stat.path.clone(),
                        to: name.clone(),
                        folder: stat.folder,
                        size: if stat.folder { 0 } else { stat.size },
                        top: true,
                    });
                    let mut folders = if stat.folder {
                        vec![(stat.path.clone(), name)]
                    } else {
                        Vec::new()
                    };
                    while let Some((remote, local)) = folders.pop() {
                        if let Some(error) = interrupted(cx) {
                            return Err(error.to_string());
                        }
                        for item in provider.list(&remote).await.map_err(text)? {
                            let to = format!("{local}/{}", item.name);
                            if item.folder {
                                folders.push((item.path.clone(), to.clone()));
                            }
                            steps.push(Step {
                                from: item.path,
                                to,
                                folder: item.folder,
                                size: if item.folder { 0 } else { item.size },
                                top: false,
                            });
                        }
                    }
                }
            }
            Direction::Upload {
                source,
                folder,
                paths,
            } => {
                let (_, writer) = super::writer_of(source)?;
                plan_up(cx, paths, folder, Some(&writer), &mut steps).await?;
            }
            Direction::Send { paths, .. } => {
                plan_up(cx, paths, "", None, &mut steps).await?;
            }
        }
        cx.set_total(steps.iter().map(|step| step.size).sum(), Unit::Bytes);
        self.steps = steps;
        self.planned = true;
        cx.checkpoint(&*self).map_err(text)
    }

    async fn download(
        &mut self,
        cx: &JobContext,
        step: &Step,
    ) -> Result<Option<PathBuf>, JobError> {
        let Direction::Download { source, dir, .. } = &self.direction else {
            return Err(JobError::failed("That isn't a copy to this computer."));
        };
        let fail = |error: String| JobError::failed(error);
        let target = local_at(Path::new(dir), &step.to);
        let (parent, name) = crate::files::gated::parent(&target, Access::Write)
            .map_err(|error| fail(text(error)))?;
        if step.folder {
            return match parent.create_dir(&name) {
                Ok(()) => Ok(step.top.then_some(target)),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                    Ok(step.top.then_some(target))
                }
                Err(error) => Err(fail(text(error))),
            };
        }
        let source = source_of(source).map_err(fail)?;
        let provider = bytes::direct_provider_for(&source).map_err(|error| fail(text(error)))?;
        let part: OsString = format!(".misty-{}-{}.part", cx.id(), self.next).into();
        let mut file = match parent.metadata(&part) {
            Ok(_) => parent.open_write(&part),
            Err(_) => parent.create_file(&part),
        }
        .map_err(|error| fail(text(error)))?;
        let mut at = file
            .seek(SeekFrom::End(0))
            .map_err(|error| fail(text(error)))?;
        if at > step.size {
            file.set_len(0).map_err(|error| fail(text(error)))?;
            at = file
                .seek(SeekFrom::Start(0))
                .map_err(|error| fail(text(error)))?;
        }
        cx.set_done(self.done_before + at, Some(store::name_of(&step.from)));
        let mut since_saved = 0u64;
        while at < step.size {
            if let Some(error) = interrupted(cx) {
                file.flush().map_err(|error| fail(text(error)))?;
                return Err(error);
            }
            let chunk = provider
                .read_range(&step.from, at, CHUNK.min(step.size - at))
                .await
                .map_err(|error| fail(text(error)))?;
            if chunk.is_empty() {
                break;
            }
            file.write_all(&chunk).map_err(|error| fail(text(error)))?;
            at += chunk.len() as u64;
            since_saved += chunk.len() as u64;
            cx.advance(chunk.len() as u64, Some(store::name_of(&step.from)));
            if since_saved >= SAVE_EVERY {
                file.flush().map_err(|error| fail(text(error)))?;
                since_saved = 0;
                cx.checkpoint(&*self)?;
            }
        }
        file.sync_all().map_err(|error| fail(text(error)))?;
        drop(file);
        if at != step.size {
            let _ = parent.remove_file(&part);
            return Err(fail(format!(
                "{} changed while it was being copied. Try again.",
                store::name_of(&step.from)
            )));
        }
        let landed = place::rename_keep_both(&parent, &part, &parent, &name)
            .map_err(|error| fail(text(error)))?;
        let landed = target.with_file_name(landed);
        Ok(step.top.then_some(landed))
    }

    async fn send(&mut self, cx: &JobContext, step: &Step) -> Result<Option<String>, JobError> {
        let Direction::Send { device, .. } = &self.direction else {
            return Err(JobError::failed("That isn't a send to another computer."));
        };
        if step.folder {
            return Ok(step.top.then(|| step.to.clone()));
        }
        if let Some(error) = interrupted(cx) {
            return Err(error);
        }
        cx.set_done(self.done_before, Some(store::name_of(&step.to)));
        let landed = sources::peer::send_to_computer(
            device,
            &super::me(),
            store::parent_of(&step.to),
            Path::new(&step.from),
        )
        .await
        .map_err(|error| JobError::failed(text(error)))?;
        cx.advance(step.size, Some(store::name_of(&step.to)));
        Ok(step.top.then_some(landed))
    }

    async fn upload(&mut self, cx: &JobContext, step: &Step) -> Result<Option<String>, JobError> {
        let Direction::Upload { source, .. } = &self.direction else {
            return Err(JobError::failed("That isn't a copy into storage."));
        };
        let fail = |error: String| JobError::failed(error);
        let (_, writer) = super::writer_of(source).map_err(fail)?;
        let cloud = match writer {
            super::Writer::Cloud(cloud) => cloud,
            super::Writer::Computer(computer) => {
                if step.folder {
                    computer
                        .make_folder(store::parent_of(&step.to), store::name_of(&step.to))
                        .await
                        .map_err(|error| fail(text(error)))?;
                    return Ok(step.top.then(|| step.to.clone()));
                }
                if let Some(error) = interrupted(cx) {
                    return Err(error);
                }
                cx.set_done(self.done_before, Some(store::name_of(&step.to)));
                let landed = computer
                    .put_file(store::parent_of(&step.to), Path::new(&step.from))
                    .await
                    .map_err(|error| fail(text(error)))?;
                cx.advance(step.size, Some(store::name_of(&step.to)));
                return Ok(step.top.then_some(landed));
            }
        };
        if step.folder {
            cloud
                .make_folder(&step.to)
                .await
                .map_err(|error| fail(text(error)))?;
            return Ok(step.top.then(|| step.to.clone()));
        }
        let mut file = crate::files::gated::open_read(Path::new(&step.from))
            .map_err(|error| fail(text(error)))?;
        cx.set_done(self.done_before, Some(store::name_of(&step.to)));
        let mut upload = cloud
            .upload(&step.to)
            .await
            .map_err(|error| fail(text(error)))?;
        let mut buffer = vec![0u8; UPLOAD_PART];
        loop {
            if let Some(error) = interrupted(cx) {
                upload.abandon().await;
                return Err(error);
            }
            let read = match file.read(&mut buffer) {
                Ok(0) => break,
                Ok(read) => read,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) => {
                    upload.abandon().await;
                    return Err(fail(text(error)));
                }
            };
            if let Err(error) = upload.put(buffer[..read].to_vec()).await {
                upload.abandon().await;
                return Err(fail(text(error)));
            }
            cx.advance(read as u64, Some(store::name_of(&step.to)));
        }
        upload.finish().await.map_err(|error| fail(text(error)))?;
        Ok(step.top.then(|| step.to.clone()))
    }

    async fn work(&mut self, cx: &JobContext) -> Result<serde_json::Value, JobError> {
        if !self.planned {
            if let Err(error) = self.plan(cx).await {
                if let Some(stop) = interrupted(cx) {
                    return Err(stop);
                }
                return Err(JobError::failed(error));
            }
        }
        while self.next < self.steps.len() {
            let step = self.steps[self.next].clone();
            let outcome = match self.direction {
                Direction::Download { .. } => self
                    .download(cx, &step)
                    .await
                    .map(|landed| landed.map(|path| path.display().to_string())),
                Direction::Upload { .. } => self.upload(cx, &step).await,
                Direction::Send { .. } => self.send(cx, &step).await,
            };
            match outcome {
                Ok(created) => {
                    if let Some(created) = created {
                        self.result.created.push(created);
                    }
                }
                Err(JobError::Interrupted(Interrupt::Cancel)) => {
                    self.result.cancelled = true;
                    return Ok(serde_json::to_value(&self.result).unwrap_or_default());
                }
                Err(stop @ JobError::Interrupted(_)) => {
                    cx.checkpoint(&*self)?;
                    return Err(stop);
                }
                Err(error) => self.result.failed.push(Failure {
                    path: step.from.clone(),
                    error: error.to_string(),
                }),
            }
            self.done_before += step.size;
            self.next += 1;
            cx.set_done(self.done_before, None);
            cx.checkpoint(&*self)?;
        }
        if let Direction::Upload { source, .. } = &self.direction {
            if let Ok(source) = source_of(source) {
                if matches!(
                    source.origin,
                    Origin::Cloud { .. } | Origin::Computer { .. }
                ) {
                    let _ = sources::index::index_now(&source);
                }
            }
            super::changed();
        }
        serde_json::to_value(&self.result).map_err(JobError::failed)
    }
}

impl Job for SourceTransferJob {
    const KIND: &'static str = "sources.transfer";
    const MAX_RUNNING: usize = 2;

    fn label(&self) -> String {
        self.label.clone()
    }

    fn run<'a>(&'a mut self, cx: &'a JobContext) -> JobFuture<'a> {
        Box::pin(self.work(cx))
    }
}

#[tauri::command]
pub async fn sources_transfer(
    webview: tauri::Webview,
    direction: Direction,
    op_id: String,
) -> Result<TransferResult, String> {
    crate::project::person_window(&webview)?;
    let direction = match direction {
        Direction::Download { source, paths, dir } => Direction::Download {
            source,
            paths,
            dir: crate::files::asked_path(&dir)?.display().to_string(),
        },
        Direction::Upload {
            source,
            folder,
            paths,
        } => {
            super::writer_of(&source)?;
            Direction::Upload {
                source,
                folder,
                paths: crate::files::asked_paths(&paths)?
                    .into_iter()
                    .map(|path| path.display().to_string())
                    .collect(),
            }
        }
        Direction::Send {
            device,
            computer,
            paths,
        } => Direction::Send {
            computer: sources::peer::peers()
                .into_iter()
                .find(|peer| peer.device == device)
                .map(|peer| peer.name)
                .unwrap_or(computer),
            device,
            paths: crate::files::asked_paths(&paths)?
                .into_iter()
                .map(|path| path.display().to_string())
                .collect(),
        },
    };
    let job = SourceTransferJob::new(direction)?;
    crate::files::jobs::run_transfer(&op_id, job).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_join_by_their_names() {
        assert_eq!(remote_at("", "a.txt"), "a.txt");
        assert_eq!(remote_at("/Photos/", "a.txt"), "Photos/a.txt");
        assert_eq!(
            local_at(Path::new("/tmp/x"), "Trip/day 1/a.jpg"),
            Path::new("/tmp/x").join("Trip").join("day 1").join("a.jpg")
        );
    }

    #[test]
    fn a_saved_job_comes_back_where_it_stopped() {
        let job = SourceTransferJob {
            direction: Direction::Download {
                source: "src_1".into(),
                paths: vec!["a.jpg".into()],
                dir: "/tmp".into(),
            },
            label: "Copying".into(),
            planned: true,
            steps: vec![Step {
                from: "a.jpg".into(),
                to: "a.jpg".into(),
                folder: false,
                size: 9,
                top: true,
            }],
            next: 0,
            done_before: 0,
            result: TransferResult::default(),
        };
        let saved = jobs::encode(&job).unwrap();
        let back: SourceTransferJob = jobs::decode(&saved).unwrap();
        assert!(back.planned);
        assert_eq!(back.steps.len(), 1);
    }
}

#[cfg(test)]
#[path = "transfer_tests.rs"]
mod job_tests;
