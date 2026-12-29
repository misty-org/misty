//! Carrying one file or folder, and making sure of what arrived before it counts.
use std::{
    ffi::OsString,
    io::{self, Read, Seek, SeekFrom, Write},
    path::Path,
    time::UNIX_EPOCH,
};

use misty_core::files::{disk::CheckedDir, Access};
use misty_core::sources::{
    sums::{Summed, Sums},
    SourceError,
};

use super::plan::seen_here;
use super::*;

const CHUNK: u64 = 4 * 1024 * 1024;
const UPLOAD_PART: usize = 8 * 1024 * 1024;
const SAVE_EVERY: u64 = 64 * 1024 * 1024;
const SAME_NAME: &str =
    "Another item in its folder has the same name there. Rename one of them, then try again.";

fn changed_since(name: &str) -> JobError {
    fail(format!(
        "{name} changed while it was being copied. Try again."
    ))
}

/// What a whole file holds.
async fn whole(
    cx: &JobContext,
    reader: &dyn ByteProvider,
    path: &str,
    size: u64,
) -> Result<blake3::Hash, JobError> {
    let mut hasher = blake3::Hasher::new();
    let mut at = 0;
    while at < size {
        cx.check()?;
        let chunk = reader
            .read_range(path, at, CHUNK.min(size - at))
            .await
            .map_err(fail)?;
        if chunk.is_empty() {
            break;
        }
        at += chunk.len() as u64;
        hasher.update(&chunk);
    }
    Ok(hasher.finalize())
}

/// What has a new file's name already, if it holds the same bytes: Misty may have stopped after the
/// file went up and before it noted that. Anything else keeps its name, and the step fails.
async fn sent_before(
    cx: &JobContext,
    to: &CloudProvider,
    step: &Step,
    size: u64,
    ours: blake3::Hash,
) -> Result<Stat, JobError> {
    let there = to.stat(&step.to).await.map_err(fail)?;
    if step.twins > 0
        || there.folder
        || there.size != size
        || whole(cx, to, &step.to, size).await? != ours
    {
        let name = store::name_of(&step.to).to_owned();
        return Err(fail(SourceError::Taken(name)));
    }
    Ok(there)
}

/// Whether one of these names is a step's own, made on an earlier try. A place that takes no note of
/// capitals or accents answers to a step's name with a twin that went before it, and then there
/// are no more of them than those.
fn holds_own<'a>(step: &Step, names: impl Iterator<Item = &'a str>) -> bool {
    let own = store::folded(store::name_of(&step.to));
    names.filter(|name| store::folded(name) == own).count() > step.twins
}

/// Refuses a step whose name leads to a twin of it in a storage.
async fn not_a_twin(to: &CloudProvider, step: &Step) -> Result<(), JobError> {
    if step.twins == 0 {
        return Ok(());
    }
    let beside = to.list(store::parent_of(&step.to)).await.map_err(fail)?;
    match holds_own(step, beside.iter().map(|item| item.name.as_str())) {
        true => Ok(()),
        false => Err(fail(SAME_NAME)),
    }
}

impl SourceTransferJob {
    pub(super) async fn copy_step(
        &mut self,
        cx: &JobContext,
        ends: &Ends,
        step: &Step,
    ) -> Result<(), JobError> {
        if let Direction::Download { dir, .. } = &self.direction {
            let dir = dir.clone();
            return self.download(cx, ends, step, &dir).await;
        }
        let to = ends.to()?;
        if step.folder {
            if step.twins > 0 && to.taken(&step.to).await.map_err(fail)? {
                not_a_twin(to, step).await?;
            }
            to.make_folder(&step.to).await.map_err(fail)?;
            self.steps[self.next].made = Some(Stat {
                path: step.to.clone(),
                folder: true,
                ..Stat::default()
            });
            return Ok(());
        }
        let made = if matches!(self.direction, Direction::Upload { .. }) {
            let (was, made) = self.upload(cx, to, step).await?;
            self.steps[self.next].was = was;
            made
        } else {
            self.stream(cx, ends, to, step).await?
        };
        self.steps[self.next].made = Some(made);
        Ok(())
    }

    async fn download(
        &mut self,
        cx: &JobContext,
        ends: &Ends,
        step: &Step,
        dir: &str,
    ) -> Result<(), JobError> {
        let target = store::absolute(Path::new(dir), &step.to).map_err(fail)?;
        let (parent, name) = files_gate::parent(&target, Access::Write).map_err(fail)?;
        // Everything here is under a name of this job's own, and only gets there once it is whole.
        // So what has a step's name is its own from an earlier try, or the twin that went before it.
        let there = || -> Result<(), JobError> {
            if step.twins == 0 {
                return Ok(());
            }
            let items = parent.read_dir().map_err(fail)?;
            let names: Vec<_> = items
                .iter()
                .map(|item| item.name.to_string_lossy())
                .collect();
            match holds_own(step, names.iter().map(AsRef::as_ref)) {
                true => Ok(()),
                false => Err(fail(SAME_NAME)),
            }
        };
        if step.folder {
            return match parent.create_dir(&name) {
                Ok(()) => Ok(()),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => there(),
                Err(error) => Err(fail(error)),
            };
        }
        if files_gate::holds(&parent, &name).map_err(fail)? {
            return there();
        }
        let part: OsString = format!(".misty-{}-{}.part", self.mark, self.next).into();
        self.part = Some(target.with_file_name(&part));
        let landed = match self.fetch(cx, ends, step, (&parent, &part)).await {
            Ok(()) => files_gate::rename(&parent, &part, &name).map_err(fail),
            error => error,
        };
        match &landed {
            Ok(()) => self.part = None,
            Err(error) if stopped(error).is_some_and(|why| why != Interrupt::Cancel) => {}
            Err(_) => {
                if let Some(part) = self.part.take() {
                    files_gate::clear_part(&part);
                }
            }
        }
        landed
    }

    /// Adds the rest of a file to what is here already, and compares it with the one there.
    async fn fetch(
        &self,
        cx: &JobContext,
        ends: &Ends,
        step: &Step,
        (parent, part): (&CheckedDir, &OsString),
    ) -> Result<(), JobError> {
        let shown = store::name_of(&step.from);
        let reader = ends.reader()?;
        let mut file = if files_gate::holds(parent, part).map_err(fail)? {
            parent.open_write(part)
        } else {
            parent.create_file(part)
        }
        .map_err(fail)?;
        let mut at = file.seek(SeekFrom::End(0)).map_err(fail)?;
        if at > step.size {
            file.set_len(0).map_err(fail)?;
            at = file.seek(SeekFrom::Start(0)).map_err(fail)?;
        }
        cx.set_done(self.done_before + at, Some(shown));
        let mut since_saved = 0u64;
        while at < step.size {
            cx.check()?;
            let chunk = reader
                .read_range(&step.from, at, CHUNK.min(step.size - at))
                .await
                .map_err(fail)?;
            if chunk.is_empty() {
                break;
            }
            file.write_all(&chunk).map_err(fail)?;
            let len = chunk.len() as u64;
            at += len;
            since_saved += len;
            cx.advance(len, Some(shown));
            if since_saved >= SAVE_EVERY {
                since_saved = 0;
                self.save(cx)?;
            }
        }
        if at != step.size {
            return Err(changed_since(shown));
        }
        file.sync_all().map_err(fail)?;
        let now = match &ends.from {
            Some(from) => {
                let mut sums = Summed::of([from.sum_kind()]);
                if from.sum_kind().is_some() {
                    let mut whole = parent.open_file(part).map_err(fail)?;
                    let mut buffer = vec![0u8; UPLOAD_PART];
                    loop {
                        cx.check()?;
                        match whole.read(&mut buffer) {
                            Ok(0) => break,
                            Ok(read) => sums.update(&buffer[..read]),
                            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                            Err(error) => return Err(fail(error)),
                        }
                    }
                }
                from.confirm(&step.from, step.size, &sums.finish()).await
            }
            None => reader.stat(&step.from).await,
        }
        .map_err(fail)?;
        if !step.was.same_version(&now) {
            return Err(changed_since(shown));
        }
        if let Some(modified) = u64::try_from(now.modified).ok().filter(|ms| *ms > 0) {
            let _ = file.set_modified(UNIX_EPOCH + Duration::from_millis(modified));
        }
        Ok(())
    }

    /// Starts a file in a storage. One an earlier try left under this job's own hidden name makes
    /// way for it, but never a twin that went before it. None when something has the final name a
    /// file goes straight to.
    async fn begin(
        &self,
        to: &CloudProvider,
        step: &Step,
        size: u64,
    ) -> Result<Option<misty_core::sources::cloud::Upload>, JobError> {
        let group = &self.groups[self.group];
        let path = &step.to;
        match to.upload(path, size).await {
            Err(SourceError::Taken(_)) if group.build != group.to => {
                not_a_twin(to, step).await?;
                to.delete(path).await.map_err(fail)?;
                to.upload(path, size).await.map(Some).map_err(fail)
            }
            Err(SourceError::Taken(_)) => Ok(None),
            other => other.map(Some).map_err(fail),
        }
    }

    /// Makes sure of a file that has just gone up. One that isn't right doesn't stay.
    async fn arrived(
        &self,
        to: &CloudProvider,
        path: &str,
        size: u64,
        sums: &Sums,
    ) -> Result<Stat, JobError> {
        match to.confirm(path, size, sums).await {
            Ok(made) => Ok(made),
            Err(error) => {
                if !error.offline() {
                    let _ = to.delete(path).await;
                }
                Err(fail(error))
            }
        }
    }

    /// Sends a file from this computer. Answers with the version it sent and what became of it.
    async fn upload(
        &self,
        cx: &JobContext,
        to: &CloudProvider,
        step: &Step,
    ) -> Result<(Stat, Stat), JobError> {
        let from = Path::new(&step.from);
        let shown = &crate::files::display_name(from);
        let mut file = files_gate::open_read(from).map_err(fail)?;
        let was = file.metadata().map_err(fail)?;
        cx.set_done(self.done_before, Some(shown));
        let mut sums = Summed::of([to.sum_kind()]);
        let Some(mut upload) = self.begin(to, step, was.len()).await? else {
            let mut ours = blake3::Hasher::new();
            let mut buffer = vec![0u8; UPLOAD_PART];
            loop {
                cx.check()?;
                match file.read(&mut buffer) {
                    Ok(0) => break,
                    Ok(read) => ours.update(&buffer[..read]),
                    Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                    Err(error) => return Err(fail(error)),
                };
            }
            let made = sent_before(cx, to, step, was.len(), ours.finalize()).await?;
            let now = file.metadata().map_err(fail)?;
            if now.len() != was.len() || now.modified().ok() != was.modified().ok() {
                return Err(changed_since(shown));
            }
            return Ok((seen_here(from, &was), made));
        };
        let sent: Result<(), JobError> = async {
            let mut buffer = vec![0u8; UPLOAD_PART];
            loop {
                cx.check()?;
                let read = match file.read(&mut buffer) {
                    Ok(0) => break,
                    Ok(read) => read,
                    Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                    Err(error) => return Err(fail(error)),
                };
                sums.update(&buffer[..read]);
                upload.put(buffer[..read].to_vec()).await.map_err(fail)?;
                cx.advance(read as u64, Some(shown));
            }
            let now = file.metadata().map_err(fail)?;
            if now.len() != was.len() || now.modified().ok() != was.modified().ok() {
                return Err(changed_since(shown));
            }
            Ok(())
        }
        .await;
        if let Err(error) = sent {
            upload.abandon().await;
            return Err(error);
        }
        upload.finish().await.map_err(fail)?;
        let made = self
            .arrived(to, &step.to, was.len(), &sums.finish())
            .await?;
        Ok((seen_here(from, &was), made))
    }

    /// Carries a file from one storage to another through this computer, without keeping it here.
    async fn stream(
        &self,
        cx: &JobContext,
        ends: &Ends,
        to: &CloudProvider,
        step: &Step,
    ) -> Result<Stat, JobError> {
        let shown = store::name_of(&step.from);
        let reader = ends.reader()?;
        let from = ends.from.as_deref();
        cx.set_done(self.done_before, Some(shown));
        let mut sums = Summed::of([from.and_then(CloudProvider::sum_kind), to.sum_kind()]);
        let Some(mut upload) = self.begin(to, step, step.size).await? else {
            let ours = whole(cx, reader, &step.from, step.size).await?;
            let made = sent_before(cx, to, step, step.size, ours).await?;
            let now = reader.stat(&step.from).await.map_err(fail)?;
            if !now.same_version(&step.was) {
                return Err(changed_since(shown));
            }
            return Ok(made);
        };
        let carried: Result<(), JobError> = async {
            let mut at = 0;
            while at < step.size {
                cx.check()?;
                let chunk = reader
                    .read_range(&step.from, at, CHUNK.min(step.size - at))
                    .await
                    .map_err(fail)?;
                if chunk.is_empty() {
                    return Err(changed_since(shown));
                }
                let len = chunk.len() as u64;
                at += len;
                sums.update(&chunk);
                upload.put(chunk).await.map_err(fail)?;
                cx.advance(len, Some(shown));
            }
            Ok(())
        }
        .await;
        let sums = sums.finish();
        let whole = match (carried, from) {
            (Ok(()), Some(from)) => match from.confirm(&step.from, step.size, &sums).await {
                Ok(now) if now.same_version(&step.was) => Ok(()),
                Ok(_) => Err(changed_since(shown)),
                Err(error) => Err(fail(error)),
            },
            (carried, _) => carried,
        };
        if let Err(error) = whole {
            upload.abandon().await;
            return Err(error);
        }
        upload.finish().await.map_err(fail)?;
        self.arrived(to, &step.to, step.size, &sums).await
    }
}
