//! Moving and deleting in a bucket, which has neither a move nor folders: a move copies every
//! object, makes sure of each copy, and only then deletes the originals, so one that stops part way
//! leaves them all. Nothing here can ask a bucket to refuse a copy onto an object that is there,
//! so each name is looked for just before.
use std::collections::HashMap;

use opendal::{EntryMode, Operator};
use sha2::{Digest, Sha256};

use super::{dal_error, dal_stat, exact, stat_of};
use crate::sources::{names, reach::Stat, sums::plain_md5, SourceError, SourceResult};

const PIECE: u64 = 8 * 1024 * 1024;
/// S3 copies nothing bigger in one request, and OpenDAL asks for no other kind.
const MOST_COPY: u64 = 5 * 1024 * 1024 * 1024;

struct Copied {
    from: Stat,
    to: Stat,
    made: bool,
}

async fn look(op: &Operator, path: &str) -> SourceResult<Option<Stat>> {
    match dal_stat(op, path).await {
        Ok(stat) => Ok(Some(stat)),
        Err(SourceError::Missing) => Ok(None),
        Err(error) => Err(error),
    }
}

fn two_there(path: &str) -> SourceError {
    SourceError::Invalid(format!(
        "A file and a folder there are both named {}. Rename or delete one of them by itself first.",
        names::name_of(path)
    ))
}

async fn found(op: &Operator, path: &str) -> SourceResult<Option<Stat>> {
    match op.stat(path).await.map_err(dal_error) {
        Ok(meta) => Ok(Some(stat_of(path, &meta))),
        Err(SourceError::Missing) => Ok(None),
        Err(error) => Err(error),
    }
}

/// What is at a path. A bucket can hold a file `a` beside a folder `a`, so `folder` says which of
/// them is meant. Without it, a path that names both is refused.
async fn picked(op: &Operator, path: &str, folder: Option<bool>) -> SourceResult<Option<Stat>> {
    exact(path)?;
    let file = match folder {
        Some(true) => None,
        _ => found(op, path).await?,
    };
    if folder == Some(false) {
        return Ok(file);
    }
    let folder = found(op, &format!("{path}/")).await?;
    match (file, folder) {
        (Some(_), Some(_)) => Err(two_there(path)),
        (file, folder) => Ok(file.or(folder)),
    }
}

/// Refuses a path that names a file and a folder at once.
pub(super) async fn only_one(op: &Operator, path: &str) -> SourceResult<()> {
    picked(op, path, None).await.map(drop)
}

/// Refuses a file a bucket can't give another name.
pub(super) fn movable(path: &str, size: u64) -> SourceResult<()> {
    if size <= MOST_COPY {
        return Ok(());
    }
    Err(SourceError::Invalid(format!(
        "{} is over 5 GB, and Misty can't rename, move or replace a file that big there. Copy it under the name you want, then delete the old one.",
        names::name_of(path)
    )))
}

async fn read_hash(op: &Operator, stat: &Stat) -> SourceResult<[u8; 32]> {
    let mut hasher = Sha256::new();
    let mut at = 0;
    while at < stat.size {
        let end = (at + PIECE).min(stat.size);
        let bytes = op
            .read_with(&stat.path)
            .range(at..end)
            .await
            .map_err(dal_error)?;
        hasher.update(&bytes.to_vec());
        at = end;
    }
    Ok(hasher.finalize().into())
}

/// Whether two objects hold the same bytes. Their versions say so when both are plain checksums;
/// otherwise both are read.
async fn same_bytes(op: &Operator, one: &Stat, other: &Stat) -> SourceResult<bool> {
    if one.folder != other.folder || one.size != other.size {
        return Ok(false);
    }
    let md5 = |stat: &Stat| stat.etag.as_deref().and_then(plain_md5);
    if let (Some(one), Some(other)) = (md5(one), md5(other)) {
        if one == other {
            return Ok(true);
        }
    }
    Ok(read_hash(op, one).await? == read_hash(op, other).await?)
}

/// Copies one object to a free name. `again` takes a copy an earlier try made for its own.
async fn copy(op: &Operator, from: &Stat, to: &str, again: bool) -> SourceResult<Copied> {
    if let Some(there) = look(op, to).await? {
        if again && same_bytes(op, from, &there).await? {
            return Ok(Copied {
                from: from.clone(),
                to: there,
                made: false,
            });
        }
        return Err(SourceError::Taken(names::name_of(to).to_owned()));
    }
    op.copy(&from.path, to).await.map_err(dal_error)?;
    let copied = dal_stat(op, to).await?;
    let now = dal_stat(op, &from.path).await?;
    if copied.size != from.size || !now.same_version(from) {
        let _ = op.delete(to).await;
        return Err(SourceError::Changed);
    }
    Ok(Copied {
        from: from.clone(),
        to: copied,
        made: true,
    })
}

/// Takes back what a move that failed had copied.
async fn take_back(op: &Operator, copies: &[Copied], folders: &[String]) {
    for copy in copies.iter().filter(|copy| copy.made) {
        let ours = look(op, &copy.to.path).await;
        if ours.is_ok_and(|now| now.is_some_and(|now| now.same_version(&copy.to))) {
            let _ = op.delete(&copy.to.path).await;
        }
    }
    for folder in folders.iter().rev() {
        let _ = op.delete(folder).await;
    }
}

async fn drop_original(op: &Operator, was: &Stat) -> SourceResult<()> {
    match look(op, &was.path).await? {
        None => Ok(()),
        Some(now) if now.same_version(was) => op.delete(&was.path).await.map_err(dal_error),
        Some(_) => Err(SourceError::Changed),
    }
}

/// Everything under a folder, as (its files, its folders), each folder with a slash at its end.
async fn under(op: &Operator, folder: &str) -> SourceResult<(Vec<Stat>, Vec<String>)> {
    let entries = op
        .list_with(folder)
        .recursive(true)
        .await
        .map_err(dal_error)?;
    // Every name first, so nothing is touched when not all of it can be.
    entries.iter().try_for_each(|entry| exact(entry.path()))?;
    let mut files = Vec::new();
    let mut folders = vec![folder.to_owned()];
    for entry in entries.iter().filter(|entry| entry.path() != folder) {
        if entry.metadata().mode() == EntryMode::DIR {
            folders.push(entry.path().to_owned());
        } else {
            files.push(stat_of(entry.path(), entry.metadata()));
        }
    }
    Ok((files, folders))
}

/// Moves an object, or everything under a folder, to a name nothing has. `folder` is as in
/// `picked`. `again` goes on with a move that was cut off: what it copied is known by its bytes, and
/// nothing else is written over.
pub(super) async fn carry(
    op: &Operator,
    from: &str,
    to: &str,
    folder: Option<bool>,
    again: bool,
) -> SourceResult<()> {
    let top = match picked(op, from, folder).await? {
        Some(top) => top,
        None if again && look(op, to).await?.is_some() => return Ok(()),
        None => return Err(SourceError::Missing),
    };
    if !top.folder {
        movable(&top.path, top.size)?;
        let copied = copy(op, &top, to, again).await?;
        return drop_original(op, &copied.from).await;
    }
    let (from, to) = (format!("{from}/"), format!("{to}/"));
    let (files, folders) = under(op, &from).await?;
    // All of them first, so nothing is copied when not all of it can be.
    files
        .iter()
        .try_for_each(|file| movable(&file.path, file.size))?;
    let mut copies = Vec::new();
    let mut made = Vec::new();
    let done = copy_all(
        op,
        (&from, &to),
        &files,
        &folders,
        again,
        &mut copies,
        &mut made,
    )
    .await;
    if let Err(error) = done {
        take_back(op, &copies, &made).await;
        return Err(error);
    }
    let mut left = None;
    for copied in &copies {
        if let Err(error) = drop_original(op, &copied.from).await {
            left.get_or_insert(error);
        }
    }
    // Folders are empty marks here. Deleting only them leaves alone a file that came in meanwhile.
    for folder in folders.iter().rev() {
        if let Err(error) = op.delete(folder).await {
            left.get_or_insert(dal_error(error));
        }
    }
    left.map_or(Ok(()), Err)
}

async fn copy_all(
    op: &Operator,
    (from, to): (&str, &str),
    files: &[Stat],
    folders: &[String],
    again: bool,
    copies: &mut Vec<Copied>,
    made: &mut Vec<String>,
) -> SourceResult<()> {
    let there = |path: &str| format!("{to}{}", path.strip_prefix(from).unwrap_or(path));
    for folder in folders {
        let folder = there(folder);
        op.create_dir(&folder).await.map_err(dal_error)?;
        made.push(folder);
    }
    for file in files {
        copies.push(copy(op, file, &there(&file.path), again).await?);
    }
    // Looked through once more while every original is still there.
    let (now, _) = under(op, from).await?;
    let known: HashMap<&str, &Stat> = files
        .iter()
        .map(|file| (file.path.as_str(), file))
        .collect();
    let same = |now: &Stat| {
        known
            .get(now.path.as_str())
            .is_some_and(|file| file.same_version(now))
    };
    if now.len() == files.len() && now.iter().all(same) {
        Ok(())
    } else {
        Err(SourceError::Changed)
    }
}

/// Deletes what `picked` finds. A folder goes object by object, so a file that comes in meanwhile is
/// left alone.
pub(super) async fn delete(op: &Operator, path: &str, folder: Option<bool>) -> SourceResult<()> {
    let top = picked(op, path, folder).await?;
    if !top.ok_or(SourceError::Missing)?.folder {
        return op.delete(path).await.map_err(dal_error);
    }
    let (files, folders) = under(op, &format!("{path}/")).await?;
    for file in &files {
        op.delete(&file.path).await.map_err(dal_error)?;
    }
    for folder in folders.iter().rev() {
        op.delete(folder).await.map_err(dal_error)?;
    }
    Ok(())
}
