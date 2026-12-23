//! Sends one item of this computer to another device, part by part through the server. A file goes
//! as it is and a folder as a tar stream. Nothing here is changed by it.
use std::{
    io::{self, Read, Write},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use ::files::{
    disk::{
        settle::{stamp, Stamp},
        walk::{walk, WalkFor},
        ItemKind, WalkFlow,
    },
    Access,
};
use jobs::{Job, JobContext, JobError, JobFuture, Unit};
use serde::{Deserialize, Serialize};

use super::agents::Admits;
use super::link::{Ended, Link, PartWriter};
use super::pack::{Packer, Whole, CHANGED};
use super::work::{job_error, Busy, QUIET, QUIT};
use crate::files::{
    display_name, entry::millis, failed, files_gate, listing::io_text, transfer::TransferResult,
};
use crate::server_api::{Parts, Server};

/// Counting a very large folder may not keep the other device waiting for its answer.
const LONGEST_COUNT: Duration = Duration::from_secs(20);
const BUFFER: usize = 256 * 1024;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct Item {
    pub(super) name: String,
    pub(super) folder: bool,
    /// The bytes in its files. For a folder that takes too long to count, those counted so far.
    pub(super) size: u64,
    pub(super) modified_ms: i64,
}

fn folder_bytes(path: &Path) -> io::Result<u64> {
    let started = Instant::now();
    let mut bytes = 0u64;
    walk(path, Access::Read, WalkFor::Files, &mut |step| {
        if step.item.kind == ItemKind::File {
            bytes = bytes.saturating_add(step.item.len);
        }
        Ok(if started.elapsed() > LONGEST_COUNT {
            WalkFlow::Stop
        } else {
            WalkFlow::Continue
        })
    })?;
    Ok(bytes)
}

/// What will be sent for `path`, and where it really is. A link is followed, since only what it
/// points at is of any use on another device.
pub(super) fn item_at(path: &Path) -> Result<(Item, PathBuf), String> {
    let trouble = |error: io::Error| failed(path, io_text(&error));
    let mut meta = files_gate::stat(path).map_err(trouble)?;
    let mut real = path.to_path_buf();
    if meta.file_type().is_symlink() {
        real = files_gate::real_path(path).map_err(trouble)?;
        meta = files_gate::stat(&real).map_err(trouble)?;
    }
    if !meta.is_dir() && !meta.is_file() {
        return Err(failed(path, "Only files and folders can be sent."));
    }
    let size = if meta.is_dir() {
        folder_bytes(&real).map_err(trouble)?
    } else {
        meta.len()
    };
    let item = Item {
        name: display_name(path),
        folder: meta.is_dir(),
        size,
        modified_ms: millis(meta.modified()),
    };
    Ok((item, real))
}

#[derive(Serialize, Deserialize)]
pub(crate) struct SendJob {
    pub(super) path: PathBuf,
    pub(super) name: String,
    pub(super) folder: bool,
    pub(super) size: u64,
    pub(super) transfer: String,
    pub(super) for_agent: bool,
    /// Gone after a restart, and so is the transfer.
    #[serde(skip)]
    pub(super) server: Option<Server>,
    #[serde(skip)]
    pub(super) quiet: Option<Duration>,
    /// What says whether the agent it is for may still read this.
    #[serde(skip)]
    pub(super) admits: Option<Admits>,
    #[cfg(test)]
    #[serde(skip)]
    pub(super) before_last: Option<Box<dyn Fn(&Path) + Send + Sync>>,
}

impl SendJob {
    pub(super) fn new(
        server: Server,
        transfer: &str,
        path: PathBuf,
        item: &Item,
        agent: Option<Admits>,
    ) -> Self {
        Self {
            path,
            name: item.name.clone(),
            folder: item.folder,
            size: item.size,
            transfer: transfer.to_owned(),
            for_agent: agent.is_some(),
            server: Some(server),
            quiet: None,
            admits: agent,
            #[cfg(test)]
            before_last: None,
        }
    }

    fn write(&self, link: &Link<'_>) -> io::Result<()> {
        let writer = PartWriter::new(link);
        let moved = |bytes: u64, item: &str| {
            link.cx().advance(bytes, Some(item));
            !link.stopped()
        };
        let (parent, name) = files_gate::parent(&self.path, Access::Read)?;
        if self.for_agent {
            let admits = self.admits.as_ref().ok_or_else(|| io::Error::other(QUIT))?;
            admits(&parent.path().join(&name), Access::Read).map_err(io::Error::other)?;
        }
        let before = self.now()?;
        let writer = if self.folder {
            Packer::new(writer, self.for_agent, &moved).folder(&parent, &name)?
        } else {
            self.write_file(parent.open_file(&name)?, writer, &moved)?
        };
        #[cfg(test)]
        if let Some(hook) = &self.before_last {
            hook(&self.path);
        }
        // The other device keeps nothing until the last part, so it never keeps half of a change.
        if self.now().ok().as_ref() != Some(&before) {
            return Err(io::Error::other(CHANGED));
        }
        writer.finish()
    }

    /// The item as it is now, with all that is in it.
    fn now(&self) -> io::Result<Stamp> {
        stamp(&self.path, WalkFor::Files, true)
    }

    fn write_file<'a>(
        &self,
        mut file: ::files::disk::CheckedFile,
        mut writer: PartWriter<'a>,
        moved: &dyn Fn(u64, &str) -> bool,
    ) -> io::Result<PartWriter<'a>> {
        let before = file.metadata()?;
        // The other device was told this size and checks it.
        if before.len() != self.size {
            return Err(io::Error::other(CHANGED));
        }
        let mut whole = Whole {
            from: &mut file,
            left: self.size,
        };
        let mut buffer = vec![0u8; BUFFER];
        loop {
            let read = whole.read(&mut buffer)?;
            if read == 0 {
                break;
            }
            writer.write_all(&buffer[..read])?;
            if !moved(read as u64, &self.name) {
                return Err(io::Error::other("Stopped."));
            }
        }
        let after = file.metadata()?;
        if after.len() != before.len() || after.modified().ok() != before.modified().ok() {
            return Err(io::Error::other(CHANGED));
        }
        Ok(writer)
    }

    /// Sends it, and ends the transfer if that goes wrong.
    pub(super) fn carry(&self, link: &Link<'_>) -> Result<(), Ended> {
        self.write(link).map_err(|error| {
            let why = link.why(&self.name, &error);
            link.close();
            why
        })
    }

    fn work(&self, cx: &JobContext) -> Result<serde_json::Value, JobError> {
        let _busy = Busy::begin();
        let server = self.server.clone().ok_or_else(|| JobError::failed(QUIT))?;
        let parts = Parts::new(server, &self.transfer).map_err(JobError::Failed)?;
        cx.set_total(self.size, Unit::Bytes);
        let link = Link::new(parts, cx, self.quiet.unwrap_or(QUIET));
        self.carry(&link).map_err(job_error)?;
        serde_json::to_value(TransferResult::default()).map_err(JobError::failed)
    }
}

impl Job for SendJob {
    const KIND: &'static str = "files.send";
    const RESUMABLE: bool = false;
    const MAX_RUNNING: usize = 4;

    fn label(&self) -> String {
        format!("Sending \u{201c}{}\u{201d} to another device", self.name)
    }

    fn run<'a>(&'a mut self, cx: &'a JobContext) -> JobFuture<'a> {
        Box::pin(async move { tokio::task::block_in_place(|| self.work(cx)) })
    }
}
