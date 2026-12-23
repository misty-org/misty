// Adapted from Spacedrive (Apache-2.0, Copyright 2026 Spacedrive Technology Inc.). See NOTICE.
//! Keeping one place copied into another: a rule names a folder in one source and a folder in another, and the second is kept holding everything the first holds. It
//! goes one way and only adds or brings up to date: nothing is deleted from where copies land
//! because it went from where they came from. A file that changed lands over the old copy only after
//! that copy is moved to the Trash (this computer's, or one of the storage's). Two files are the
//! same when their sizes match and, where both places know them, their content ids; a copy that
//! lands on this computer is checked against the content id it should have and removed if it isn't
//! that. A rule runs as a `sources.sync` job whenever the place it copies from has been read again
//! (its content ids are up to date then), and when the person asks. A place that isn't there, such as
//! an unplugged drive, stops the rule until it is back: a copy never lands anywhere else.
use std::{
    ffi::{OsStr, OsString},
    io::{Seek, SeekFrom, Write},
    path::Path,
    sync::OnceLock,
};

use files::{
    disk::{place, settle, CheckedDir},
    Access,
};
use jobs::{Job, JobContext, JobError, JobFuture, Priority, Unit};
use serde::{Deserialize, Serialize};

use crate::{
    bytes::{self, ByteProvider, Stat},
    cloud::CloudProvider,
    content_id, now_ms, store, Origin, Source, SourceError, SourceId, Sources,
};

const CHUNK: u64 = 4 * 1024 * 1024;
const MOST_FAILURES: usize = 5;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Rule {
    pub id: String,
    pub from_source: String,
    pub from_path: String,
    pub to_source: String,
    pub to_path: String,
    pub created_at: i64,
    pub last_run: Option<i64>,
    pub last_copied: u64,
    pub last_error: Option<String>,
}

type Trasher = dyn Fn(&Path) -> Result<(), String> + Send + Sync;

static LOCAL_TRASH: OnceLock<Box<Trasher>> = OnceLock::new();

pub fn set_local_trash(trash: impl Fn(&Path) -> Result<(), String> + Send + Sync + 'static) {
    let _ = LOCAL_TRASH.set(Box::new(trash));
}

pub(crate) fn trash_here(path: &Path) -> Result<(), String> {
    let trash = LOCAL_TRASH
        .get()
        .ok_or("Misty can't reach this computer's Trash yet.")?;
    trash(path)
}

fn clean(path: &str) -> String {
    path.trim_matches('/').to_owned()
}

fn joined(base: &str, rest: &str) -> String {
    match (base.is_empty(), rest.is_empty()) {
        (true, _) => rest.to_owned(),
        (_, true) => base.to_owned(),
        _ => format!("{base}/{rest}"),
    }
}

fn text(error: impl std::fmt::Display) -> String {
    error.to_string()
}

pub fn add(from: &SourceId, from_path: &str, to: &SourceId, to_path: &str) -> Result<Rule, String> {
    let sources = Sources::get().map_err(text)?;
    let from_source = sources.source(from).map_err(text)?;
    let to_source = sources.source(to).map_err(text)?;
    let (from_path, to_path) = (clean(from_path), clean(to_path));
    if !store::plain_path(&from_path) || !store::plain_path(&to_path) {
        return Err("That folder's path can't be used.".into());
    }
    if from.0 == to.0
        && (from_path == to_path
            || to_path.starts_with(&format!("{from_path}/"))
            || from_path.is_empty())
    {
        return Err("A place can't be copied into itself.".into());
    }
    let rule = Rule {
        id: format!("sync_{}", uuid::Uuid::new_v4().simple()),
        from_source: from_source.id.0,
        from_path,
        to_source: to_source.id.0,
        to_path,
        created_at: now_ms(),
        last_run: None,
        last_copied: 0,
        last_error: None,
    };
    sources.add_rule(&rule).map_err(text)?;
    run(&rule.id)?;
    Ok(rule)
}

pub fn run(rule: &str) -> Result<(), String> {
    let sources = Sources::get().map_err(text)?;
    let rule = sources
        .rule(rule)
        .map_err(text)?
        .ok_or("That copy rule isn't there any more.")?;
    let name = sources
        .source(&SourceId(rule.from_source.clone()))
        .map(|source| source.name)
        .unwrap_or_default();
    crate::index::queue()?
        .dispatch(SyncJob::new(&rule, &name))
        .map(drop)
        .map_err(text)
}

pub fn after_reading(source: &SourceId) {
    let Ok(sources) = Sources::get() else {
        return;
    };
    let Ok(rules) = sources.rules() else {
        return;
    };
    for rule in rules
        .into_iter()
        .filter(|rule| rule.from_source == source.0)
    {
        let _ = run(&rule.id);
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Step {
    relative: String,
    folder: bool,
    size: u64,
    modified: i64,
    /// The copy already there, when this step replaces it.
    replaces: Option<Stat>,
    content_id: Option<String>,
}

#[derive(Serialize, Deserialize)]
pub struct SyncJob {
    rule: String,
    label: String,
    planned: bool,
    steps: Vec<Step>,
    next: usize,
    done_before: u64,
    copied: u64,
    failed: Vec<String>,
    /// A half-written file a paused run left, to go on with or to clear away.
    #[serde(default)]
    part: Option<std::path::PathBuf>,
}

enum Target {
    Here(std::path::PathBuf),
    Cloud(Box<CloudProvider>, String),
}

fn fail(error: impl std::fmt::Display) -> JobError {
    JobError::failed(error)
}

/// What is at `path`, if anything. Only an answer that nothing is there counts as nothing.
async fn there(provider: &dyn ByteProvider, path: &str) -> Result<Option<Stat>, String> {
    match provider.stat(path).await {
        Ok(stat) => Ok(Some(stat)),
        Err(SourceError::Missing) => Ok(None),
        Err(error) => Err(text(error)),
    }
}

impl SyncJob {
    fn new(rule: &Rule, name: &str) -> Self {
        Self {
            rule: rule.id.clone(),
            label: format!("Keeping a copy of {name}"),
            planned: false,
            steps: Vec::new(),
            next: 0,
            done_before: 0,
            copied: 0,
            failed: Vec::new(),
            part: None,
        }
    }

    fn parts(&self) -> Result<(Rule, Source, Source), String> {
        let sources = Sources::get().map_err(text)?;
        let rule = sources
            .rule(&self.rule)
            .map_err(text)?
            .ok_or("That copy rule isn't there any more.")?;
        let from = sources
            .source(&SourceId(rule.from_source.clone()))
            .map_err(text)?;
        let to = sources
            .source(&SourceId(rule.to_source.clone()))
            .map_err(text)?;
        for place in [&from, &to] {
            if place.local_root().is_some() && !crate::volumes::still_there(place) {
                return Err(format!("{} isn't connected.", place.name));
            }
        }
        Ok((rule, from, to))
    }

    fn target(rule: &Rule, to: &Source) -> Result<Target, String> {
        match &to.origin {
            Origin::Local { path, .. } => Ok(Target::Here(
                store::absolute(path, &rule.to_path).map_err(text)?,
            )),
            Origin::Cloud { .. } => Ok(Target::Cloud(
                Box::new(CloudProvider::for_source(to).map_err(text)?),
                rule.to_path.clone(),
            )),
        }
    }

    async fn plan(&mut self, cx: &JobContext) -> Result<(), String> {
        let (rule, from, to) = self.parts()?;
        let sources = Sources::get().map_err(text)?;
        let reading = bytes::direct_provider_for(&from).map_err(text)?;
        let from_store = sources.store(&from.id).map_err(text)?;
        let to_store = sources.store(&to.id).map_err(text)?;
        let target_reader = bytes::direct_provider_for(&to).map_err(text)?;
        let mut folders = vec![rule.from_path.clone()];
        let mut steps = Vec::new();
        while let Some(folder) = folders.pop() {
            cx.check().map_err(text)?;
            for item in reading.list(&folder).await.map_err(text)? {
                let relative = item
                    .path
                    .strip_prefix(&rule.from_path)
                    .unwrap_or(&item.path)
                    .trim_start_matches('/')
                    .to_owned();
                if relative.is_empty()
                    || item.online_only
                    || item.name.starts_with(".misty-")
                    || relative.split('/').next() == Some(".trash")
                {
                    continue;
                }
                let landing = joined(&rule.to_path, &relative);
                let existing = there(&*target_reader, &landing).await?;
                let step = Step {
                    relative,
                    folder: item.folder,
                    size: item.size,
                    modified: item.modified,
                    replaces: None,
                    content_id: None,
                };
                if item.folder {
                    folders.push(item.path.clone());
                    match existing {
                        Some(existing) if !existing.folder => {
                            self.failed
                                .push(format!("{}: a file has this name there.", step.relative));
                            folders.pop();
                        }
                        Some(_) => {}
                        None => steps.push(Step { size: 0, ..step }),
                    }
                    continue;
                }
                let content = from_store
                    .get(&item.path)
                    .ok()
                    .flatten()
                    .and_then(|record| record.content_id);
                let differs = match &existing {
                    None => true,
                    Some(existing) if existing.folder => {
                        self.failed
                            .push(format!("{}: a folder has this name there.", step.relative));
                        false
                    }
                    Some(existing) if existing.size != item.size => true,
                    Some(_) => {
                        let theirs = to_store
                            .get(&landing)
                            .ok()
                            .flatten()
                            .and_then(|record| record.content_id);
                        matches!((&content, &theirs), (Some(ours), Some(theirs)) if ours != theirs)
                    }
                };
                if differs {
                    steps.push(Step {
                        replaces: existing,
                        content_id: content,
                        ..step
                    });
                }
            }
        }
        steps.sort_by(|a, b| b.folder.cmp(&a.folder).then(a.relative.cmp(&b.relative)));
        cx.set_total(steps.iter().map(|step| step.size).sum(), Unit::Bytes);
        self.steps = steps;
        self.planned = true;
        cx.checkpoint(&*self).map_err(text)
    }

    async fn carry(&mut self, cx: &JobContext, step: &Step) -> Result<(), JobError> {
        let (rule, from, to) = self.parts().map_err(fail)?;
        let reading = bytes::direct_provider_for(&from).map_err(fail)?;
        let source_path = joined(&rule.from_path, &step.relative);
        match Self::target(&rule, &to).map_err(fail)? {
            Target::Here(root) => {
                self.carry_here(cx, step, &*reading, &from, &source_path, &root)
                    .await
            }
            Target::Cloud(cloud, base) => {
                let landing = joined(&base, &step.relative);
                if step.folder {
                    return cloud.make_folder(&landing).await.map_err(fail);
                }
                cx.set_done(self.done_before, Some(store::name_of(&step.relative)));
                let (part, mut upload) = match &step.replaces {
                    Some(_) => {
                        let (part, upload) = cloud
                            .upload_beside(&landing, step.size)
                            .await
                            .map_err(fail)?;
                        (Some(part), upload)
                    }
                    None => (None, cloud.upload(&landing, step.size).await.map_err(fail)?),
                };
                if let Err(error) = send(cx, step, &*reading, &source_path, &mut upload).await {
                    upload.abandon().await;
                    return Err(error);
                }
                upload.finish().await.map_err(fail)?;
                match (&part, &step.replaces) {
                    (Some(part), Some(was)) => {
                        cloud.replace(&landing, part, was).await.map_err(fail)
                    }
                    _ => Ok(()),
                }
            }
        }
    }

    async fn carry_here(
        &mut self,
        cx: &JobContext,
        step: &Step,
        reading: &dyn ByteProvider,
        from: &Source,
        source_path: &str,
        root: &Path,
    ) -> Result<(), JobError> {
        let target = store::absolute(root, &step.relative).map_err(fail)?;
        if step.folder {
            return make_dirs(&target).map_err(fail);
        }
        let (Some(parent), Some(name)) = (target.parent(), target.file_name()) else {
            return Err(fail("That has no name."));
        };
        make_dirs(parent).map_err(fail)?;
        let dir = CheckedDir::open_for_files(parent, Access::Write).map_err(fail)?;
        let part: OsString = format!(".misty-{}-{}.part", cx.id(), self.next).into();
        self.part = Some(parent.join(&part));
        let done = self
            .fill_and_place(cx, step, reading, from, source_path, (&dir, &part, name))
            .await;
        // Only a pause goes on with what is there.
        if !matches!(&done, Err(JobError::Interrupted(why)) if *why != jobs::Interrupt::Cancel) {
            self.clear_part();
        }
        done
    }

    /// Writes the copy under its hidden name, checks it, and gives it its own.
    async fn fill_and_place(
        &self,
        cx: &JobContext,
        step: &Step,
        reading: &dyn ByteProvider,
        from: &Source,
        source_path: &str,
        (dir, part, name): (&CheckedDir, &OsStr, &OsStr),
    ) -> Result<(), JobError> {
        let mut file = match dir.metadata(part) {
            Ok(_) => dir.open_write(part),
            Err(_) => dir.create_file(part),
        }
        .map_err(fail)?;
        let mut at = file.seek(SeekFrom::End(0)).map_err(fail)?;
        if at > step.size {
            file.set_len(0).map_err(fail)?;
            at = file.seek(SeekFrom::Start(0)).map_err(fail)?;
        }
        let shown = store::name_of(&step.relative);
        cx.set_done(self.done_before + at, Some(shown));
        while at < step.size {
            cx.check()?;
            let chunk = reading
                .read_range(source_path, at, CHUNK.min(step.size - at))
                .await
                .map_err(fail)?;
            if chunk.is_empty() {
                break;
            }
            file.write_all(&chunk).map_err(fail)?;
            at += chunk.len() as u64;
            cx.advance(chunk.len() as u64, Some(shown));
        }
        if let Ok(modified) = u64::try_from(step.modified) {
            if modified > 0 {
                let when = std::time::UNIX_EPOCH + std::time::Duration::from_millis(modified);
                let _ = file.set_modified(when);
            }
        }
        file.sync_all().map_err(fail)?;
        drop(file);
        let whole = |dir: &CheckedDir, name: &OsStr| -> Option<String> {
            content_id::full(&mut dir.open_file(name).ok()?).ok()
        };
        let right =
            at == step.size
                && match &from.origin {
                    Origin::Local { path: root, .. } => {
                        let original = store::absolute(root, source_path).map_err(fail)?;
                        let same = original.parent().zip(original.file_name()).and_then(
                            |(folder, name)| {
                                let from_dir =
                                    CheckedDir::open_for_files(folder, Access::Read).ok()?;
                                whole(&from_dir, name)
                            },
                        );
                        same.is_some() && same == whole(dir, part)
                    }
                    Origin::Cloud { .. } => {
                        let now = reading.stat(source_path).await.map_err(fail)?;
                        let sampled = match &step.content_id {
                            Some(expected) => dir
                                .open_file(part)
                                .and_then(|mut file| content_id::sampled(&mut file, step.size))
                                .is_ok_and(|seen| &seen == expected),
                            None => true,
                        };
                        sampled && now.size == step.size && now.modified == step.modified
                    }
                };
        if !right {
            return Err(fail(format!(
                "{shown} changed while it was being copied. It's copied next time."
            )));
        }
        if let Some(was) = &step.replaces {
            match dir.metadata(name) {
                Ok(now)
                    if now.len() != was.size
                        || crate::millis(now.modified().ok()) != was.modified =>
                {
                    return Err(fail(format!(
                        "The copy of {shown} changed, so it was left alone."
                    )));
                }
                Ok(_) => trash_here(&dir.path().join(name)).map_err(fail)?,
                Err(_) => {}
            }
        }
        place::rename_new(dir, part, dir, name).map_err(fail)?;
        settle::flush_folder(dir).map_err(fail)
    }

    /// Takes a half-written file away, also once the person has closed Files to Misty.
    fn clear_part(&mut self) {
        if let Some(part) = self.part.take() {
            let _ = settle::discard_tree(&part, files::disk::walk::WalkFor::Files);
        }
    }

    async fn work(&mut self, cx: &JobContext) -> Result<serde_json::Value, JobError> {
        if !self.planned {
            if let Err(error) = self.plan(cx).await {
                if let Some(stop) = cx.interrupted() {
                    return Err(JobError::Interrupted(stop));
                }
                if let Ok(sources) = Sources::get() {
                    let _ = sources.set_rule_result(&self.rule, 0, Some(&error));
                }
                return Err(JobError::failed(error));
            }
        }
        let mut in_a_row = 0;
        while self.next < self.steps.len() {
            let step = self.steps[self.next].clone();
            match self.carry(cx, &step).await {
                Ok(()) => {
                    in_a_row = 0;
                    if !step.folder {
                        self.copied += 1;
                    }
                }
                Err(stop @ JobError::Interrupted(_)) => {
                    cx.checkpoint(&*self)?;
                    return Err(stop);
                }
                Err(error) => {
                    in_a_row += 1;
                    self.failed.push(format!("{}: {error}", step.relative));
                }
            }
            // The place went away, and the rest would only wait to fail the same way.
            if in_a_row >= MOST_FAILURES {
                break;
            }
            self.done_before += step.size;
            self.next += 1;
            cx.set_done(self.done_before, None);
            cx.checkpoint(&*self)?;
        }
        let sources = Sources::get().map_err(JobError::failed)?;
        let error = self.failed.first().cloned();
        let _ = sources.set_rule_result(&self.rule, self.copied, error.as_deref());
        if let Ok((_, _, to)) = self.parts() {
            if self.copied > 0 {
                let _ = crate::index::changed(&to);
            }
        }
        Ok(serde_json::json!({ "copied": self.copied, "failed": self.failed }))
    }
}

async fn send(
    cx: &JobContext,
    step: &Step,
    reading: &dyn ByteProvider,
    source_path: &str,
    upload: &mut crate::cloud::Upload,
) -> Result<(), JobError> {
    let mut at = 0u64;
    while at < step.size {
        cx.check()?;
        let chunk = reading
            .read_range(source_path, at, CHUNK.min(step.size - at))
            .await
            .map_err(fail)?;
        if chunk.is_empty() {
            break;
        }
        let len = chunk.len() as u64;
        at += len;
        upload.put(chunk).await.map_err(fail)?;
        cx.advance(len, Some(store::name_of(&step.relative)));
    }
    let now = reading.stat(source_path).await.map_err(fail)?;
    if now.size != step.size || now.modified != step.modified {
        return Err(fail(format!(
            "{} changed while it was being copied. It's copied next time.",
            store::name_of(&step.relative)
        )));
    }
    Ok(())
}

fn make_dirs(path: &Path) -> Result<(), String> {
    let mut missing = Vec::new();
    let mut at = path.to_path_buf();
    loop {
        match files::disk::fs_files::metadata(&at) {
            Ok(_) => break,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(text(error)),
        }
        let Some(name) = at.file_name().map(|name| name.to_owned()) else {
            break;
        };
        missing.push(name);
        if !at.pop() {
            break;
        }
    }
    while let Some(name) = missing.pop() {
        let dir = CheckedDir::open_for_files(&at, Access::Write).map_err(text)?;
        match dir.create_dir(&name) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(text(error)),
        }
        at.push(name);
    }
    Ok(())
}

impl Job for SyncJob {
    const KIND: &'static str = "sources.sync";
    const MAX_RUNNING: usize = 1;

    fn label(&self) -> String {
        self.label.clone()
    }

    fn priority(&self) -> Priority {
        Priority::Low
    }

    fn dedup_key(&self) -> Option<String> {
        Some(self.rule.clone())
    }

    fn run<'a>(&'a mut self, cx: &'a JobContext) -> JobFuture<'a> {
        Box::pin(self.work(cx))
    }

    fn abandon(&mut self) {
        self.clear_part();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_join_without_doubled_slashes() {
        assert_eq!(joined("", "a/b"), "a/b");
        assert_eq!(joined("Backup", ""), "Backup");
        assert_eq!(joined("Backup", "a/b"), "Backup/a/b");
        assert_eq!(clean("/Photos/"), "Photos");
    }
}
