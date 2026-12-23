//! Takes one item another device sends and puts it in a folder here. It is made under a hidden
//! name, checked against the sender's hash and written out to the drive before it gets its own
//! name, so whatever goes wrong leaves the folder as it was.
use std::{
    ffi::OsStr,
    fs::FileTimes,
    io::{self, Read, Write},
    path::PathBuf,
    time::{Duration, UNIX_EPOCH},
};

use ::files::{
    disk::{
        place,
        settle::{flush_folder, flush_tree},
        walk::WalkFor,
        CheckedDir,
    },
    Access,
};
use jobs::{Job, JobContext, JobError, JobFuture, Unit};
use serde::{Deserialize, Serialize};

use super::agents::Admits;
use super::expected::{code_of, Expected};
use super::link::{Ended, Link, PartReader};
use super::pack::CHANGED;
use super::unpack::Unpacker;
use super::work::{job_error, said, Busy, QUIET, QUIT};
use crate::files::{
    display_name, files_gate, search,
    swap::{aside_name, Swap},
    transfer::{Resolution, TransferResult},
    unfinished::Unfinished,
    versions,
};
use crate::server_api::{Parts, Server};

const BUFFER: usize = 256 * 1024;

#[derive(Serialize, Deserialize)]
pub(crate) struct ReceiveJob {
    pub(super) transfer: String,
    pub(super) into: PathBuf,
    pub(super) name: String,
    pub(super) folder: bool,
    pub(super) size: u64,
    pub(super) modified_ms: i64,
    pub(super) conflict: Resolution,
    /// What the file it replaces should still be. Only with `Replace`, and only for a file.
    #[serde(default)]
    pub(super) expected: Option<Expected>,
    pub(super) for_agent: bool,
    #[serde(skip)]
    pub(super) server: Option<Server>,
    #[serde(skip)]
    pub(super) quiet: Option<Duration>,
    /// What says whether the agent it is for may still put it there.
    #[serde(skip)]
    pub(super) admits: Option<Admits>,
    /// How many bytes the disk takes before it is full.
    #[cfg(test)]
    #[serde(skip)]
    pub(super) room: Option<u64>,
    #[cfg(test)]
    #[serde(skip)]
    pub(super) before_landing: Option<Box<dyn Fn(&std::path::Path) + Send + Sync>>,
}

impl ReceiveJob {
    fn heard(
        &self,
        link: &Link<'_>,
        written: &std::cell::Cell<u64>,
        bytes: u64,
        item: &str,
    ) -> io::Result<()> {
        if link.stopped() {
            return Err(io::Error::other("Stopped."));
        }
        written.set(written.get().saturating_add(bytes));
        #[cfg(test)]
        if self.room.is_some_and(|room| written.get() > room) {
            return Err(io::ErrorKind::StorageFull.into());
        }
        link.cx().advance(bytes, Some(item));
        Ok(())
    }

    fn take(&self, link: &Link<'_>, target: &CheckedDir, held: &OsStr) -> io::Result<()> {
        let written = std::cell::Cell::new(0);
        let moved = |bytes: u64, item: &str| self.heard(link, &written, bytes, item);
        let mut reader = PartReader::new(link);
        if self.folder {
            let unpacker = Unpacker {
                target,
                held,
                for_agent: self.for_agent,
                moved: &moved,
            };
            return unpacker.run(reader)?.finish();
        }
        let mut file = target.create_file(held)?;
        let mut buffer = vec![0u8; BUFFER];
        loop {
            let read = reader.read(&mut buffer)?;
            if read == 0 {
                break;
            }
            if written.get() + read as u64 > self.size {
                return Err(io::Error::other(CHANGED));
            }
            file.write_all(&buffer[..read])?;
            moved(read as u64, &self.name)?;
        }
        reader.finish()?;
        if written.get() != self.size {
            return Err(io::Error::other(CHANGED));
        }
        if let Ok(since) = u64::try_from(self.modified_ms) {
            if since > 0 {
                let modified = UNIX_EPOCH + Duration::from_millis(since);
                let _ = file.set_times(FileTimes::new().set_modified(modified));
            }
        }
        Ok(())
    }

    /// Gives what is whole now its name. None when something has the name and stays.
    fn land(&self, target: &CheckedDir, held: &OsStr) -> io::Result<Option<PathBuf>> {
        let name = OsStr::new(&self.name);
        let path = target.path().join(name);
        if let Some(expected) = &self.expected {
            // Looked at before the file is touched at all, and again once it has stepped aside.
            expected.check(target, name, &self.name)?;
            self.replace(target, held, &|aside| expected.check_aside(aside, name))?;
            return Ok(Some(path));
        }
        if self.conflict == Resolution::KeepBoth {
            let landed = files_gate::land(target, held, name)?;
            return Ok(Some(target.path().join(landed)));
        }
        match place::rename_new(target, held, target, name) {
            Ok(()) => {
                flush_folder(target)?;
                Ok(Some(path))
            }
            Err(error) if error.kind() != io::ErrorKind::AlreadyExists => Err(error),
            Err(_) if self.conflict == Resolution::Skip => Ok(None),
            Err(_) => {
                self.replace(target, held, &|_| Ok(()))?;
                Ok(Some(path))
            }
        }
    }

    fn replace(
        &self,
        target: &CheckedDir,
        held: &OsStr,
        still: &dyn Fn(&CheckedDir) -> io::Result<()>,
    ) -> io::Result<()> {
        let name = OsStr::new(&self.name);
        let path = target.path().join(name);
        let _ = versions::keep_for_files(&path, "files");
        Swap {
            existing: &path,
            target,
            name,
            from: target,
            held,
            aside: aside_name(&uuid::Uuid::new_v4().simple().to_string()),
            who: WalkFor::Files,
        }
        .run_if(still)
    }

    /// Whether the agent this is for may change the folder that was really opened.
    fn admitted(&self, target: &CheckedDir) -> io::Result<()> {
        if !self.for_agent {
            return Ok(());
        }
        let admits = self.admits.as_ref().ok_or_else(|| io::Error::other(QUIT))?;
        for path in [
            target.path().to_path_buf(),
            target.path().join(OsStr::new(&self.name)),
        ] {
            admits(&path, Access::Write).map_err(io::Error::other)?;
        }
        Ok(())
    }

    /// An agent's shell may have put another folder or a link in its place meanwhile, so the folder
    /// is opened and checked again before anything gets its name.
    fn still(&self, target: CheckedDir, held: &OsStr) -> io::Result<CheckedDir> {
        if !self.for_agent {
            return Ok(target);
        }
        let now = files_gate::dir(&self.into, Access::Write)?;
        if !files_gate::holds(&now, held)? {
            let _ = target.remove_file(held);
            return Err(io::Error::other(
                "The folder it was going to was moved or replaced, so nothing was put there.",
            ));
        }
        self.admitted(&now)?;
        Ok(now)
    }

    fn carry_out(&self, link: &Link<'_>) -> io::Result<Option<PathBuf>> {
        let target = files_gate::dir(&self.into, Access::Write)?;
        self.admitted(&target)?;
        if self.conflict == Resolution::Skip && files_gate::holds(&target, OsStr::new(&self.name))?
        {
            return Ok(None);
        }
        let made = Unfinished::new(target.path());
        self.take(link, &target, made.name())?;
        flush_tree(made.path(), WalkFor::Files, &mut || !link.stopped())?;
        #[cfg(test)]
        if let Some(hook) = &self.before_landing {
            hook(made.path());
        }
        if link.stopped() {
            return Err(io::Error::other("Stopped."));
        }
        let target = self.still(target, made.name())?;
        self.land(&target, made.name()).map_err(|error| {
            let words = error.to_string();
            // These say which file it is about themselves.
            match code_of(&words) {
                Some(_) => link.fail(words),
                None => error,
            }
        })
    }

    /// Takes it, and ends the transfer either way: that also tells the other end that all of it is
    /// here, or that no more is wanted.
    pub(super) fn carry(&self, link: &Link<'_>) -> Result<Option<PathBuf>, Ended> {
        let done = self
            .carry_out(link)
            .map_err(|error| link.why(&self.name, &error));
        link.close();
        if let Ok(Some(path)) = &done {
            search::note_added(path);
        }
        done
    }

    fn work(&self, cx: &JobContext) -> Result<serde_json::Value, JobError> {
        let _busy = Busy::begin();
        let server = self.server.clone().ok_or_else(|| JobError::failed(QUIT))?;
        let parts = Parts::new(server, &self.transfer).map_err(JobError::Failed)?;
        cx.set_total(self.size, Unit::Bytes);
        let link = Link::new(parts, cx, self.quiet.unwrap_or(QUIET));
        let created = self.carry(&link).map_err(job_error)?;
        serde_json::to_value(TransferResult {
            created: created
                .iter()
                .map(|path| path.display().to_string())
                .collect(),
            ..TransferResult::default()
        })
        .map_err(JobError::failed)
    }
}

impl Job for ReceiveJob {
    const KIND: &'static str = "files.receive";
    const RESUMABLE: bool = false;
    const MAX_RUNNING: usize = 4;

    fn label(&self) -> String {
        format!(
            "Receiving \u{201c}{}\u{201d} into {}",
            self.name,
            display_name(&self.into)
        )
    }

    fn run<'a>(&'a mut self, cx: &'a JobContext) -> JobFuture<'a> {
        Box::pin(async move { tokio::task::block_in_place(|| self.work(cx)) })
    }
}

/// Refuses before anything is made when the disk can't hold it.
pub(super) fn check_room(target: &CheckedDir, name: &str, size: u64) -> Result<(), String> {
    match crate::files::volume::capacity(target.path()) {
        Ok((free, _)) if free < size => Err(said(name, &io::ErrorKind::StorageFull.into())),
        _ => Ok(()),
    }
}
