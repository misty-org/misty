// Adapted from Spacedrive (Apache-2.0, Copyright 2026 Spacedrive Technology Inc.). See NOTICE.
//! Keeping one place copied into another, after Spacedrive's file sync: a rule names a folder in one
//! source and a folder in another, and the second is kept holding everything the first holds. It
//! goes one way and only adds or brings up to date: nothing is deleted from where copies land
//! because it went from where they came from. A file that changed lands over the old copy only after
//! that copy is moved to the Trash (this computer's, or the storage's `.trash/`). Two files are the
//! same when their sizes match and, where both places know them, their content ids; a copy that
//! lands on this computer is checked against the content id it should have and removed if it isn't
//! that. A rule runs as a `sources.sync` job whenever the place it copies from has been read again
//! (its content ids are up to date then), and when the person asks. Another computer's files are
//! copied from, never into.
use std::{
    ffi::OsString,
    io::{Seek, SeekFrom, Write},
    path::Path,
    sync::OnceLock,
};

use file_access::{
    disk::{place, CheckedDir},
    Access,
};
use jobs::{Job, JobContext, JobError, JobFuture, Priority, Unit};
use serde::{Deserialize, Serialize};

use crate::{
    bytes, cloud::CloudProvider, content_id, now_ms, store, Origin, Source, SourceId, Sources,
};

const CHUNK: u64 = 4 * 1024 * 1024;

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
    if matches!(to_source.origin, Origin::Computer { .. }) {
        return Err(
            "Copies go onto this computer or into cloud storage, not onto another computer.".into(),
        );
    }
    let (from_path, to_path) = (clean(from_path), clean(to_path));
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
    replace: bool,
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
}

enum Target {
    Here(std::path::PathBuf),
    Cloud(CloudProvider, String),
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
        Ok((rule, from, to))
    }

    fn target(rule: &Rule, to: &Source) -> Result<Target, String> {
        match &to.origin {
            Origin::Local { path, .. } => Ok(Target::Here(store::absolute(path, &rule.to_path))),
            Origin::Cloud { .. } => Ok(Target::Cloud(
                CloudProvider::for_source(to).map_err(text)?,
                rule.to_path.clone(),
            )),
            Origin::Computer { .. } => Err(
                "Copies go onto this computer or into cloud storage, not onto another computer."
                    .into(),
            ),
        }
    }

    async fn plan(&mut self, cx: &JobContext) -> Result<(), String> {
        let (rule, from, to) = self.parts()?;
        let sources = Sources::get().map_err(text)?;
        let reading = bytes::direct_provider_for(&from).map_err(text)?;
        let from_store = sources.store(&from.id).map_err(text)?;
        let to_store = sources.store(&to.id).map_err(text)?;
        Self::target(&rule, &to)?;
        let target_reader = bytes::direct_provider_for(&to).map_err(text)?;
        let target_root = rule.to_path.clone();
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
                    || item.name.starts_with(".misty-")
                    || relative.starts_with(".trash")
                {
                    continue;
                }
                let there = joined(&target_root, &relative);
                if item.folder {
                    folders.push(item.path.clone());
                    if target_reader.stat(&there).await.is_err() {
                        steps.push(Step {
                            relative,
                            folder: true,
                            size: 0,
                            replace: false,
                            content_id: None,
                        });
                    }
                    continue;
                }
                let content = from_store
                    .get(&item.path)
                    .ok()
                    .flatten()
                    .and_then(|record| record.content_id);
                let replace = match target_reader.stat(&there).await {
                    Err(_) => None,
                    Ok(existing) if existing.size != item.size => Some(true),
                    Ok(_) => {
                        let theirs = to_store
                            .get(&there)
                            .ok()
                            .flatten()
                            .and_then(|record| record.content_id);
                        match (&content, &theirs) {
                            (Some(ours), Some(theirs)) if ours != theirs => Some(true),
                            _ => Some(false),
                        }
                    }
                };
                match replace {
                    Some(false) => {}
                    replace => steps.push(Step {
                        relative,
                        folder: false,
                        size: item.size,
                        replace: replace.unwrap_or(false),
                        content_id: content,
                    }),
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
        let fail = |error: String| JobError::failed(error);
        let (rule, from, to) = self.parts().map_err(fail)?;
        let reading = bytes::direct_provider_for(&from).map_err(|error| fail(text(error)))?;
        let source_path = joined(&rule.from_path, &step.relative);
        match Self::target(&rule, &to).map_err(fail)? {
            Target::Here(root) => {
                let target = local_at(&root, &step.relative);
                if step.folder {
                    return make_dirs(&target).map_err(fail);
                }
                if let Some(parent) = target.parent() {
                    make_dirs(parent).map_err(fail)?;
                }
                let parent = target
                    .parent()
                    .ok_or_else(|| fail("That has no folder.".into()))?;
                let name = target
                    .file_name()
                    .ok_or_else(|| fail("That has no name.".into()))?
                    .to_owned();
                let dir =
                    CheckedDir::open(parent, Access::Write).map_err(|error| fail(text(error)))?;
                let part: OsString = format!(".misty-{}-{}.part", cx.id(), self.next).into();
                let mut file = match dir.metadata(&part) {
                    Ok(_) => dir.open_write(&part),
                    Err(_) => dir.create_file(&part),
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
                cx.set_done(self.done_before + at, Some(store::name_of(&step.relative)));
                while at < step.size {
                    if let Some(stop) = cx.interrupted() {
                        let _ = file.flush();
                        return Err(JobError::Interrupted(stop));
                    }
                    let chunk = reading
                        .read_range(&source_path, at, CHUNK.min(step.size - at))
                        .await
                        .map_err(|error| fail(text(error)))?;
                    if chunk.is_empty() {
                        break;
                    }
                    file.write_all(&chunk).map_err(|error| fail(text(error)))?;
                    at += chunk.len() as u64;
                    cx.advance(chunk.len() as u64, Some(store::name_of(&step.relative)));
                }
                file.sync_all().map_err(|error| fail(text(error)))?;
                drop(file);
                let landed_right = at == step.size
                    && match &step.content_id {
                        Some(expected) => {
                            let mut written =
                                dir.open_file(&part).map_err(|error| fail(text(error)))?;
                            content_id::sampled(&mut written, step.size)
                                .map(|seen| &seen == expected)
                                .unwrap_or(false)
                        }
                        None => true,
                    };
                let landed_right = landed_right
                    && match (&from.origin, step.replace) {
                        (Origin::Local { path: root, .. }, true) => {
                            let original = store::absolute(root, &source_path);
                            let whole = |path: &Path| -> Option<String> {
                                let (folder, name) = (path.parent()?, path.file_name()?);
                                let dir = CheckedDir::open(folder, Access::Read).ok()?;
                                let mut file = dir.open_file(name).ok()?;
                                content_id::full(&mut file).ok()
                            };
                            let part_path = parent.join(&part);
                            matches!((whole(&original), whole(&part_path)), (Some(a), Some(b)) if a == b)
                        }
                        _ => true,
                    };
                if !landed_right {
                    let _ = dir.remove_file(&part);
                    return Err(fail(format!(
                        "{} changed while it was being copied. It's copied next time.",
                        store::name_of(&step.relative)
                    )));
                }
                if step.replace && dir.metadata(&name).is_ok() {
                    trash_here(&target).map_err(fail)?;
                }
                place::rename_new(&dir, &part, &dir, &name).map_err(|error| fail(text(error)))?;
                Ok(())
            }
            Target::Cloud(cloud, base) => {
                let there = joined(&base, &step.relative);
                if step.folder {
                    return cloud
                        .make_folder(&there)
                        .await
                        .map_err(|error| fail(text(error)));
                }
                if step.replace && cloud.taken(&there).await.unwrap_or(false) {
                    cloud
                        .trash(&there)
                        .await
                        .map_err(|error| fail(text(error)))?;
                }
                cx.set_done(self.done_before, Some(store::name_of(&step.relative)));
                let mut upload = cloud
                    .upload(&there)
                    .await
                    .map_err(|error| fail(text(error)))?;
                let mut at = 0u64;
                while at < step.size {
                    if let Some(stop) = cx.interrupted() {
                        upload.abandon().await;
                        return Err(JobError::Interrupted(stop));
                    }
                    let chunk = match reading
                        .read_range(&source_path, at, CHUNK.min(step.size - at))
                        .await
                    {
                        Ok(chunk) if !chunk.is_empty() => chunk,
                        Ok(_) => break,
                        Err(error) => {
                            upload.abandon().await;
                            return Err(fail(text(error)));
                        }
                    };
                    at += chunk.len() as u64;
                    let len = chunk.len() as u64;
                    if let Err(error) = upload.put(chunk).await {
                        upload.abandon().await;
                        return Err(fail(text(error)));
                    }
                    cx.advance(len, Some(store::name_of(&step.relative)));
                }
                upload.finish().await.map_err(|error| fail(text(error)))
            }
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
        while self.next < self.steps.len() {
            let step = self.steps[self.next].clone();
            match self.carry(cx, &step).await {
                Ok(()) => {
                    if !step.folder {
                        self.copied += 1;
                    }
                }
                Err(stop @ JobError::Interrupted(_)) => {
                    cx.checkpoint(&*self)?;
                    return Err(stop);
                }
                Err(error) => self.failed.push(format!("{}: {error}", step.relative)),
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
                let _ = crate::index::index_now(&to);
            }
        }
        Ok(serde_json::json!({ "copied": self.copied, "failed": self.failed }))
    }
}

fn local_at(root: &Path, relative: &str) -> std::path::PathBuf {
    relative
        .split('/')
        .filter(|part| !part.is_empty())
        .fold(root.to_path_buf(), |path, part| path.join(part))
}

fn make_dirs(path: &Path) -> Result<(), String> {
    let mut missing = Vec::new();
    let mut at = path.to_path_buf();
    while file_access::disk::fs_disk::metadata(&at).is_err() {
        let Some(name) = at.file_name().map(|name| name.to_owned()) else {
            break;
        };
        missing.push(name);
        if !at.pop() {
            break;
        }
    }
    while let Some(name) = missing.pop() {
        let dir = CheckedDir::open(&at, Access::Write).map_err(text)?;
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
