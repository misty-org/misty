// Adapted from Spacedrive (Apache-2.0, Copyright 2026 Spacedrive Technology Inc.). See NOTICE.
//! Keeping one place copied into another: a rule names a folder in one source and a folder in
//! another, and the second is kept holding everything the first holds. It goes one way and only
//! adds or brings up to date: nothing is deleted from where copies land because it went from where
//! they came from. A file that changed lands over the old copy only after that copy is moved to the
//! Trash (this computer's, or one of the storage's). A file is copied again when it isn't the size
//! or doesn't have the modified time it had when it was last copied, or when the copy differs from
//! it in size or content id; a copy that lands on this computer is checked against the content id
//! it should have and removed if it isn't that. What can't be copied is left out and said, and only
//! a place that is offline, signed out or full stops the rest. A rule runs as a `sources.sync` job
//! whenever the place it copies from has been read again (its content ids are up to date then), and
//! when the person asks. A place that isn't there, such as an unplugged drive, stops the rule until
//! it is back: a copy never lands anywhere else.
use std::{
    collections::{HashMap, HashSet},
    ffi::{OsStr, OsString},
    io::{Seek, SeekFrom, Write},
    path::Path,
    sync::OnceLock,
};

use crate::files::{
    disk::{place, settle, CheckedDir},
    Access,
};
use crate::jobs::{Job, JobContext, JobError, JobFuture, Priority, Unit};
use serde::{Deserialize, Serialize};

use crate::sources::{
    bytes::{self, ByteProvider, Stat},
    cloud::CloudProvider,
    content_id, now_ms, store, Origin, Source, SourceError, SourceId, Sources,
};

const CHUNK: u64 = 4 * 1024 * 1024;
const SAME_NAME: &str =
    "Another item in that folder has this name there. Rename one of them, and it's copied next time.";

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
    crate::sources::index::queue()?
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
    /// Another item in its folder has a name that some places take for the same one.
    #[serde(default)]
    twin: bool,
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
    /// Items the place only shows, with no bytes to copy.
    #[serde(default)]
    online: usize,
    /// Folders that couldn't be made, so nothing goes into them.
    #[serde(default)]
    shut: Vec<String>,
    /// A half-written file a paused run left, to go on with or to clear away.
    #[serde(default)]
    part: Option<std::path::PathBuf>,
}

enum Target {
    Here(std::path::PathBuf),
    Cloud(Box<CloudProvider>, String),
}

/// Why an item wasn't copied.
enum Trouble {
    /// The run was paused or stopped.
    Stop(JobError),
    /// This item can't be. The rest may.
    Item(String),
    /// One of the two places can't go on, so nothing more can be.
    Place(String),
}

impl From<SourceError> for Trouble {
    fn from(error: SourceError) -> Self {
        if error.stops_all() {
            Self::Place(text(error))
        } else {
            Self::Item(text(error))
        }
    }
}

impl From<std::io::Error> for Trouble {
    fn from(error: std::io::Error) -> Self {
        match error.kind() {
            std::io::ErrorKind::StorageFull | std::io::ErrorKind::QuotaExceeded => {
                Self::Place("The disk is full.".into())
            }
            _ => Self::Item(text(error)),
        }
    }
}

impl From<JobError> for Trouble {
    fn from(error: JobError) -> Self {
        match error {
            JobError::Interrupted(_) => Self::Stop(error),
            error => Self::Item(text(error)),
        }
    }
}

/// What is at `path`, if anything. Only an answer that nothing is there counts as nothing.
async fn there(provider: &dyn ByteProvider, path: &str) -> Result<Option<Stat>, SourceError> {
    match provider.stat(path).await {
        Ok(stat) => Ok(Some(stat)),
        Err(SourceError::Missing) => Ok(None),
        Err(error) => Err(error),
    }
}

/// Whether what a place has at `path` is spelled so there. A disk that takes no note of capitals or
/// accents answers with one item to several names.
async fn spelled_so(provider: &dyn ByteProvider, path: &str) -> Result<bool, SourceError> {
    let beside = provider.list(store::parent_of(path)).await?;
    Ok(beside.iter().any(|item| item.name == store::name_of(path)))
}

/// The items of one folder whose names some disks and services take for another's in it.
fn twins(items: &[Stat]) -> HashSet<String> {
    let mut named: HashMap<String, Vec<&str>> = HashMap::new();
    for item in items {
        named
            .entry(store::folded(&item.name))
            .or_default()
            .push(&item.name);
    }
    named
        .into_values()
        .filter(|names| names.len() > 1)
        .flatten()
        .map(str::to_owned)
        .collect()
}

/// Whether an original isn't the one its copy was made from. `was` is its size and modified time
/// back then, and `ids` are both content ids, where they are known.
fn outdated(
    original: &Stat,
    copy: &Stat,
    was: Option<(u64, i64)>,
    ids: (Option<String>, Option<String>),
) -> bool {
    if original.size != copy.size {
        return true;
    }
    if let (Some(ours), Some(theirs)) = ids {
        if ours != theirs {
            return true;
        }
        if content_id::covers_all(original.size) {
            return false;
        }
    }
    match was {
        Some(was) => was != (original.size, original.modified),
        // Copied before Misty kept these. A copy has its original's time or the later one it was
        // made at, give or take the two seconds some disks count in.
        None => copy.modified > 0 && original.modified > copy.modified + 2000,
    }
}

fn counted(count: usize, one: &str, many: &str) -> String {
    match count {
        1 => format!("1 {one}"),
        count => format!("{count} {many}"),
    }
}

/// What the rule says about a run that didn't copy everything. `stopped` is why it ended early and
/// how many files it hadn't come to.
fn left_out(failed: &[String], online: usize, stopped: Option<(&str, usize)>) -> Option<String> {
    let mut said = Vec::new();
    match (stopped, failed) {
        (Some((why, left)), _) => {
            let count = failed.len() + left;
            said.push(why.to_owned());
            if count > 0 {
                said.push(counted(
                    count,
                    "item wasn't copied.",
                    "items weren't copied.",
                ));
            }
        }
        (None, []) => {}
        (None, [only]) => said.push(only.clone()),
        (None, [first, ..]) => said.push(format!(
            "{} items couldn't be copied. The first is {first}",
            failed.len()
        )),
    }
    if online > 0 {
        said.push(counted(
            online,
            "item was left out, because its file is only online.",
            "items were left out, because their files are only online.",
        ));
    }
    (!said.is_empty()).then(|| said.join(" "))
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
            online: 0,
            shut: Vec::new(),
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
            if place.local_root().is_some() && !crate::sources::volumes::still_there(place) {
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
        let server = match &from.origin {
            Origin::Cloud { .. } => Some(CloudProvider::for_source(&from).map_err(text)?),
            Origin::Local { .. } => None,
        };
        let copied = sources.copied(&rule.id).map_err(text)?;
        let mut unchanged = Vec::new();
        let mut folders = vec![rule.from_path.clone()];
        let mut steps = Vec::new();
        self.failed.clear();
        self.online = 0;
        while let Some(folder) = folders.pop() {
            cx.check().map_err(text)?;
            let looked = async {
                let links = match &server {
                    Some(server) => server.links(&folder).await?,
                    None => Vec::new(),
                };
                Ok::<_, SourceError>((links, reading.list(&folder).await?))
            }
            .await;
            let (links, items) = match looked {
                Ok(found) => found,
                Err(error) => {
                    // A place that went away answers like a folder that can't be read.
                    self.parts()?;
                    if error.stops_all() || folder == rule.from_path {
                        return Err(text(error));
                    }
                    let shown = folder
                        .strip_prefix(&rule.from_path)
                        .unwrap_or(&folder)
                        .trim_start_matches('/');
                    self.failed.push(format!("{shown}: {error}"));
                    continue;
                }
            };
            let twins = twins(&items);
            for item in items {
                let relative = item
                    .path
                    .strip_prefix(&rule.from_path)
                    .unwrap_or(&item.path)
                    .trim_start_matches('/')
                    .to_owned();
                if relative.is_empty()
                    || item.name.starts_with(".misty-")
                    || relative.split('/').next() == Some(".trash")
                {
                    continue;
                }
                if item.online_only {
                    self.online += 1;
                    continue;
                }
                if links.contains(&item.name) {
                    self.failed
                        .push(format!("{relative}: it only leads to another place."));
                    continue;
                }
                let landing = joined(&rule.to_path, &relative);
                let twin = twins.contains(&item.name);
                let looked = async {
                    let existing = there(&*target_reader, &landing).await?;
                    let ours = match &existing {
                        Some(_) if twin => spelled_so(&*target_reader, &landing).await?,
                        _ => true,
                    };
                    Ok::<_, SourceError>((existing, ours))
                }
                .await;
                let existing = match looked {
                    Ok((existing, true)) => existing,
                    // What is there is a copy of the other one, and must not be taken for this one's.
                    Ok((_, false)) => {
                        self.failed.push(format!("{relative}: {SAME_NAME}"));
                        continue;
                    }
                    Err(error) => {
                        self.parts()?;
                        if error.stops_all() {
                            return Err(text(error));
                        }
                        self.failed.push(format!("{relative}: {error}"));
                        continue;
                    }
                };
                let step = Step {
                    relative,
                    folder: item.folder,
                    size: item.size,
                    modified: item.modified,
                    replaces: None,
                    content_id: None,
                    twin,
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
                // An id counts only for the file it was read from.
                let id_of = |store: &store::Store, now: &Stat| {
                    let record = store.get(&now.path).ok().flatten()?;
                    (record.size == now.size && record.modified / 1000 == now.modified / 1000)
                        .then_some(record.content_id)?
                };
                let content = id_of(&from_store, &item);
                let differs = match &existing {
                    None => true,
                    Some(existing) if existing.folder => {
                        self.failed
                            .push(format!("{}: a folder has this name there.", step.relative));
                        false
                    }
                    Some(existing) => {
                        let was = copied.get(&step.relative).copied();
                        let ids = (content.clone(), id_of(&to_store, existing));
                        let outdated = outdated(&item, existing, was, ids);
                        if !outdated && was != Some((item.size, item.modified)) {
                            unchanged.push((step.relative.clone(), item.size, item.modified));
                        }
                        outdated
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
        sources.note_copied(&rule.id, &unchanged).map_err(text)?;
        steps.sort_by(|a, b| b.folder.cmp(&a.folder).then(a.relative.cmp(&b.relative)));
        cx.set_total(steps.iter().map(|step| step.size).sum(), Unit::Bytes);
        self.steps = steps;
        self.planned = true;
        cx.checkpoint(&*self).map_err(text)
    }

    async fn carry(&mut self, cx: &JobContext, step: &Step) -> Result<(), Trouble> {
        let (rule, from, to) = self.parts().map_err(Trouble::Place)?;
        let within = |folder: &String| {
            let rest = step.relative.strip_prefix(folder.as_str());
            rest.is_some_and(|rest| rest.starts_with('/'))
        };
        if self.shut.iter().any(within) {
            return Err(Trouble::Item(
                "The folder it goes into couldn't be made.".into(),
            ));
        }
        let reading = bytes::direct_provider_for(&from)?;
        let source_path = joined(&rule.from_path, &step.relative);
        if step.folder && step.twin {
            // The other one of the two may have been made since this was planned.
            let target = bytes::direct_provider_for(&to)?;
            let landing = joined(&rule.to_path, &step.relative);
            if there(&*target, &landing).await?.is_some() && !spelled_so(&*target, &landing).await?
            {
                return Err(Trouble::Item(SAME_NAME.into()));
            }
        }
        match Self::target(&rule, &to).map_err(Trouble::Item)? {
            Target::Here(root) => {
                self.carry_here(cx, step, &*reading, &from, &source_path, &root)
                    .await
            }
            Target::Cloud(cloud, base) => {
                let landing = joined(&base, &step.relative);
                if step.folder {
                    return Ok(cloud.make_folder(&landing).await?);
                }
                cx.set_done(self.done_before, Some(store::name_of(&step.relative)));
                let (part, mut upload) = match &step.replaces {
                    Some(was) => {
                        cloud.can_take_place(&landing, step.size.max(was.size))?;
                        let (part, upload) = cloud.upload_beside(&landing, step.size).await?;
                        (Some(part), upload)
                    }
                    None => (None, cloud.upload(&landing, step.size).await?),
                };
                if let Err(error) = send(cx, step, &*reading, &source_path, &mut upload).await {
                    upload.abandon().await;
                    return Err(error);
                }
                upload.finish().await?;
                if let (Some(part), Some(was)) = (&part, &step.replaces) {
                    cloud.replace(&landing, part, was).await?;
                }
                Ok(())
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
    ) -> Result<(), Trouble> {
        let target = store::absolute(root, &step.relative)?;
        if step.folder {
            return Ok(make_dirs(&target)?);
        }
        let (Some(parent), Some(name)) = (target.parent(), target.file_name()) else {
            return Err(Trouble::Item("That has no name.".into()));
        };
        make_dirs(parent)?;
        let dir = CheckedDir::open_for_files(parent, Access::Write)?;
        let part: OsString = format!(".misty-{}-{}.part", cx.id(), self.next).into();
        self.part = Some(parent.join(&part));
        let done = self
            .fill_and_place(cx, step, reading, from, source_path, (&dir, &part, name))
            .await;
        // Only a pause goes on with what is there.
        if !matches!(
            &done,
            Err(Trouble::Stop(JobError::Interrupted(why))) if *why != crate::jobs::Interrupt::Cancel
        ) {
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
    ) -> Result<(), Trouble> {
        let mut file = match dir.metadata(part) {
            Ok(_) => dir.open_write(part),
            Err(_) => dir.create_file(part),
        }?;
        let mut at = file.seek(SeekFrom::End(0))?;
        if at > step.size {
            file.set_len(0)?;
            at = file.seek(SeekFrom::Start(0))?;
        }
        let shown = store::name_of(&step.relative);
        cx.set_done(self.done_before + at, Some(shown));
        while at < step.size {
            cx.check()?;
            let chunk = reading
                .read_range(source_path, at, CHUNK.min(step.size - at))
                .await?;
            if chunk.is_empty() {
                break;
            }
            file.write_all(&chunk)?;
            at += chunk.len() as u64;
            cx.advance(chunk.len() as u64, Some(shown));
        }
        if let Ok(modified) = u64::try_from(step.modified) {
            if modified > 0 {
                let when = std::time::UNIX_EPOCH + std::time::Duration::from_millis(modified);
                let _ = file.set_modified(when);
            }
        }
        file.sync_all()?;
        drop(file);
        let whole = |dir: &CheckedDir, name: &OsStr| -> Option<String> {
            content_id::full(&mut dir.open_file(name).ok()?).ok()
        };
        let right =
            at == step.size
                && match &from.origin {
                    Origin::Local { path: root, .. } => {
                        let original = store::absolute(root, source_path)?;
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
                        let now = reading.stat(source_path).await?;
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
            return Err(Trouble::Item(format!(
                "{shown} changed while it was being copied. It's copied next time."
            )));
        }
        if let Some(was) = &step.replaces {
            match dir.metadata(name) {
                Ok(now)
                    if now.len() != was.size
                        || crate::sources::millis(now.modified().ok()) != was.modified =>
                {
                    return Err(Trouble::Item(format!(
                        "The copy of {shown} changed, so it was left alone."
                    )));
                }
                Ok(_) => trash_here(&dir.path().join(name)).map_err(Trouble::Item)?,
                Err(_) => {}
            }
        }
        place::rename_new(dir, part, dir, name).map_err(|error| match error.kind() {
            std::io::ErrorKind::AlreadyExists if step.twin => Trouble::Item(SAME_NAME.into()),
            std::io::ErrorKind::AlreadyExists => {
                Trouble::Item(format!("Something named {shown} is already there."))
            }
            _ => error.into(),
        })?;
        Ok(settle::flush_folder(dir)?)
    }

    /// Takes a half-written file away, also once the person has closed Files to Misty.
    fn clear_part(&mut self) {
        if let Some(part) = self.part.take() {
            let _ = settle::discard_tree(&part, crate::files::disk::walk::WalkFor::Files);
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
        let sources = Sources::get().map_err(JobError::failed)?;
        let mut stopped = None;
        while self.next < self.steps.len() {
            let step = self.steps[self.next].clone();
            match self.carry(cx, &step).await {
                Ok(()) if step.folder => {}
                Ok(()) => {
                    self.copied += 1;
                    // Without this note it is only copied once more next time.
                    let original = (step.relative.clone(), step.size, step.modified);
                    let _ = sources.note_copied(&self.rule, &[original]);
                }
                Err(Trouble::Stop(stop)) => {
                    cx.checkpoint(&*self)?;
                    return Err(stop);
                }
                Err(Trouble::Item(error)) => {
                    if step.folder {
                        self.shut.push(step.relative.clone());
                    }
                    self.failed.push(format!("{}: {error}", step.relative));
                }
                // The rest would only fail the same way.
                Err(Trouble::Place(error)) => {
                    let left = &self.steps[self.next..];
                    stopped = Some((error, left.iter().filter(|step| !step.folder).count()));
                    break;
                }
            }
            self.done_before += step.size;
            self.next += 1;
            cx.set_done(self.done_before, None);
            cx.checkpoint(&*self)?;
        }
        let why = stopped.as_ref().map(|(why, left)| (why.as_str(), *left));
        let error = left_out(&self.failed, self.online, why);
        let _ = sources.set_rule_result(&self.rule, self.copied, error.as_deref());
        if let Ok((_, _, to)) = self.parts() {
            if self.copied > 0 {
                let _ = crate::sources::index::changed(&to);
            }
        }
        Ok(serde_json::json!({
            "copied": self.copied,
            "failed": self.failed,
            "stopped": stopped.map(|(why, _)| why),
        }))
    }
}

async fn send(
    cx: &JobContext,
    step: &Step,
    reading: &dyn ByteProvider,
    source_path: &str,
    upload: &mut crate::sources::cloud::Upload,
) -> Result<(), Trouble> {
    let mut at = 0u64;
    while at < step.size {
        cx.check()?;
        let chunk = reading
            .read_range(source_path, at, CHUNK.min(step.size - at))
            .await?;
        if chunk.is_empty() {
            break;
        }
        let len = chunk.len() as u64;
        at += len;
        upload.put(chunk).await?;
        cx.advance(len, Some(store::name_of(&step.relative)));
    }
    let now = reading.stat(source_path).await?;
    if now.size != step.size || now.modified != step.modified {
        return Err(Trouble::Item(format!(
            "{} changed while it was being copied. It's copied next time.",
            store::name_of(&step.relative)
        )));
    }
    Ok(())
}

fn make_dirs(path: &Path) -> std::io::Result<()> {
    let mut missing = Vec::new();
    let mut at = path.to_path_buf();
    loop {
        match crate::files::disk::fs_files::metadata(&at) {
            Ok(_) => break,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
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
        let dir = CheckedDir::open_for_files(&at, Access::Write)?;
        match dir.create_dir(&name) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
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
