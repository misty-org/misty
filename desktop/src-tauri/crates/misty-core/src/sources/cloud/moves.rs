//! How items change places in a storage without anything being lost. A move takes a free name and
//! never covers one in use. A replace sets the old item aside first, gives its name to the new one,
//! and puts the old one back when that fails; each step can be done again, so one cut off part way
//! is finished by the next try. The originals of a move between places go only when they are still
//! exactly what was copied, and `confirm` is what says a copy is whole.
use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use super::{bucket, dal_stat, slash_less, Backend, CloudProvider, TRASH};
use crate::sources::{
    names,
    reach::{ByteProvider, Stat, READ_MOST},
    sums::{plain_md5, Sum, SumKind, Sums},
    SourceError, SourceResult,
};

const NOT_WHOLE: &str = "What arrived isn't what was sent. Try again.";

/// One item of a storage taking the name of another. The names are settled before anything moves
/// and saved by whoever asks for it, so a try after a restart knows what the last one did.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CloudSwap {
    /// The name both items want.
    path: String,
    /// Where the new item is until it has that name.
    part: String,
    /// Where the old item goes.
    held: String,
    was: Stat,
    /// The old item is there, so whatever has its name now is the new one.
    #[serde(default)]
    aside: bool,
}

fn not_whole() -> SourceError {
    SourceError::Cloud(NOT_WHOLE.into())
}

fn inside(path: &str, folder: &str) -> bool {
    path.strip_prefix(folder)
        .is_some_and(|rest| rest.starts_with('/'))
}

impl CloudProvider {
    /// What is at a path, or nothing.
    pub async fn look(&self, path: &str) -> SourceResult<Option<Stat>> {
        match self.stat(path).await {
            Ok(stat) => Ok(Some(stat)),
            Err(SourceError::Missing) => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// Whether giving an item another name leaves its bytes where they are. A bucket copies them.
    pub fn can_rename(&self) -> bool {
        !matches!(self.backend, Backend::S3(_))
    }

    /// The checksum this storage gives for its files, if it gives one.
    pub fn sum_kind(&self) -> Option<SumKind> {
        match &self.backend {
            Backend::S3(_) => Some(SumKind::Md5),
            Backend::Webdav(..) | Backend::Sftp(_) => None,
            Backend::Drive(drive) => Some(drive.sum_kind()),
        }
    }

    async fn sum(&self, path: &str, stat: &Stat) -> SourceResult<Option<String>> {
        match &self.backend {
            Backend::S3(_) => Ok(stat.etag.as_deref().and_then(plain_md5)),
            Backend::Webdav(..) | Backend::Sftp(_) => Ok(None),
            Backend::Drive(drive) => drive.sum(path).await,
        }
    }

    async fn read_sum(&self, path: &str, size: u64, kind: SumKind) -> SourceResult<String> {
        let mut sum = Sum::new(kind);
        let mut at = 0;
        while at < size {
            let bytes = self.read_range(path, at, READ_MOST.min(size - at)).await?;
            if bytes.is_empty() {
                return Err(not_whole());
            }
            at += bytes.len() as u64;
            sum.update(&bytes);
        }
        Ok(sum.finish())
    }

    /// Makes sure the file at `path` holds exactly the bytes behind `sums`: by its size, and by its
    /// checksum where the storage gives one. What some buckets call one isn't, so a file whose
    /// checksum differs is read before it is said to be wrong.
    pub async fn confirm(&self, path: &str, size: u64, sums: &Sums) -> SourceResult<Stat> {
        let path = &slash_less(path);
        let stat = self.stat(path).await?;
        if stat.folder || stat.size != size {
            return Err(not_whole());
        }
        let Some((kind, ours)) = self
            .sum_kind()
            .and_then(|kind| sums.get(kind).map(|sum| (kind, sum)))
        else {
            return Ok(stat);
        };
        match self.sum(path, &stat).await? {
            Some(theirs) if theirs != ours && self.read_sum(path, size, kind).await? != ours => {
                Err(not_whole())
            }
            _ => Ok(stat),
        }
    }

    /// Moves an item to a free name, making the folder it goes into.
    pub async fn carry(&self, from: &str, to: &str) -> SourceResult<()> {
        self.free(to).await?;
        self.carried(from, to, None, false).await
    }

    /// Changes only the capitals or accents of a name, in a storage where the new one leads to
    /// something already: to the item itself, unless the storage tells the two names apart.
    pub(super) async fn respell(&self, from: &str, to: &str) -> SourceResult<()> {
        let beside = self.everything_in(names::parent_of(from)).await?;
        if beside.iter().any(|item| item.path == to) {
            return Err(SourceError::Taken(names::name_of(to).to_owned()));
        }
        match &self.backend {
            Backend::Drive(drive) if drive.respells() => drive.rename(from, to).await,
            _ => Err(SourceError::Invalid(format!(
                "{} and {} are the same name there. Give it another name first, then this one.",
                names::name_of(from),
                names::name_of(to)
            ))),
        }
    }

    /// Refuses a path that names both a file and a folder, which only a bucket can hold.
    pub async fn only_one(&self, path: &str) -> SourceResult<()> {
        match &self.backend {
            Backend::S3(op) => bucket::only_one(op, &slash_less(path)).await,
            _ => Ok(()),
        }
    }

    /// Refuses to give a file of `size` bytes the name of another here, where that means copying it
    /// and it is too big for that.
    pub fn can_take_place(&self, path: &str, size: u64) -> SourceResult<()> {
        match &self.backend {
            Backend::S3(_) => bucket::movable(path, size),
            _ => Ok(()),
        }
    }

    /// Goes on with a `carry` that may have been cut off part way, or have done its work already.
    pub async fn carry_on(&self, from: &str, to: &str) -> SourceResult<()> {
        if !matches!(self.backend, Backend::S3(_)) && self.taken(to).await? {
            return if self.taken(from).await? {
                Err(SourceError::Taken(names::name_of(to).to_owned()))
            } else {
                Ok(())
            };
        }
        self.carried(from, to, None, true).await
    }

    pub(super) async fn carried(
        &self,
        from: &str,
        to: &str,
        folder: Option<bool>,
        again: bool,
    ) -> SourceResult<()> {
        if to == from || inside(to, from) {
            return Err(SourceError::Invalid(format!(
                "{} can't go inside itself.",
                names::name_of(from)
            )));
        }
        if !matches!(self.backend, Backend::S3(_)) {
            self.make_folder(names::parent_of(to)).await?;
        }
        match &self.backend {
            Backend::S3(op) => bucket::carry(op, from, to, folder, again).await,
            Backend::Webdav(op, share) => {
                let folder = dal_stat(op, from).await?.folder;
                share.rename(from, to, folder).await
            }
            Backend::Sftp(sftp) => sftp.rename(from, to).await,
            Backend::Drive(drive) => drive.rename(from, to).await,
        }
    }

    /// Where an item waits that another replaces: beside itself in a drive, whose own trash takes
    /// it once the new one is in place, and in `.trash/` elsewhere.
    fn held_name(&self, path: &str) -> String {
        let stamp = crate::sources::now_ms();
        match (&self.backend, path.rsplit_once('/')) {
            (Backend::Drive(_), Some((parent, name))) => format!("{parent}/{stamp}-{name}"),
            (Backend::Drive(_), None) => format!("{stamp}-{path}"),
            _ => format!("{TRASH}/{stamp}-{}", path.replace('/', "%2F")),
        }
    }

    /// Settles how `part` will replace what is at `path`, while that is still the version `was`.
    pub fn swap_of(&self, path: &str, part: &str, was: &Stat) -> CloudSwap {
        let path = slash_less(path);
        CloudSwap {
            held: self.held_name(&path),
            part: slash_less(part),
            was: was.clone(),
            aside: false,
            path,
        }
    }

    /// Replaces one item with another: the old one ends up in a trash, the storage's own or its
    /// `.trash` folder. `original` is what the new item is a copy of, when that is to be removed
    /// afterwards. It is looked at once the old item has stepped aside, since two places may reach
    /// one storage and the two be the same item. `save` keeps how far this got before the new item
    /// moves. When this fails, the old item has its name back and the new one is under `part`.
    pub async fn swap(
        &self,
        swap: &mut CloudSwap,
        original: Option<(&CloudProvider, &Stat)>,
        save: &mut (dyn FnMut(&CloudSwap) -> SourceResult<()> + Send),
    ) -> SourceResult<()> {
        if !swap.aside {
            let now = self.look(&swap.path).await?;
            let still = now.as_ref().is_some_and(|now| now.same_version(&swap.was));
            let begun = self.taken(&swap.held).await?;
            if !begun && !self.taken(&swap.part).await? {
                return Err(SourceError::Missing);
            }
            if !begun && !still {
                return Err(SourceError::Changed);
            }
            if now.is_some() {
                // Where moving is copying, an earlier try may have been cut off between the two.
                if let Err(error) = self.carry_on(&swap.path, &swap.held).await {
                    let there = self.taken(&swap.held).await.unwrap_or(false);
                    return Err(if there {
                        self.put_back(swap, error).await
                    } else {
                        error
                    });
                }
            }
            swap.aside = true;
            if let Err(error) = save(swap) {
                return Err(self.put_back(swap, error).await);
            }
        }
        if let Err(error) = self.take_place(swap, original).await {
            return Err(self.put_back(swap, error).await);
        }
        if self.keeps_trash() {
            // If this fails, the old item stays beside the new one under its longer name.
            let _ = self.delete(&swap.held).await;
        }
        Ok(())
    }

    async fn take_place(
        &self,
        swap: &CloudSwap,
        original: Option<(&CloudProvider, &Stat)>,
    ) -> SourceResult<()> {
        let there = self.taken(&swap.part).await?;
        if !there && self.taken(&swap.path).await? {
            return Ok(());
        }
        if let Some((place, was)) = original {
            match place.look(&was.path).await? {
                Some(now) if now.same_version(was) => {}
                Some(_) => return Err(SourceError::Changed),
                None => {
                    return Err(SourceError::Invalid(
                        "An item can't replace itself or the folder it is in.".into(),
                    ))
                }
            }
        }
        self.carry_on(&swap.part, &swap.path).await
    }

    /// Gives the old item its name back, or the next free one like it, and answers with the error
    /// that says why.
    async fn put_back(&self, swap: &CloudSwap, why: SourceError) -> SourceError {
        if self.carry_on(&swap.held, &swap.path).await.is_ok() {
            return why;
        }
        let parent = names::parent_of(&swap.path);
        for name in names::numbered(names::name_of(&swap.path)).take(9) {
            let free = if parent.is_empty() {
                name.clone()
            } else {
                format!("{parent}/{name}")
            };
            if self.carry(&swap.held, &free).await.is_ok() {
                return SourceError::Cloud(format!("{why} The item that was there is now {name}."));
            }
        }
        SourceError::Cloud(format!(
            "{why} The item that was there is now {}.",
            swap.held
        ))
    }

    /// The second half of `upload_beside`: gives `path` to the new file and the old one to a trash,
    /// unless the old one isn't the version `was` any more. The new file goes when this fails.
    pub async fn replace(&self, path: &str, part: &str, was: &Stat) -> SourceResult<()> {
        let mut swap = self.swap_of(path, part, was);
        let done = self.swap(&mut swap, None, &mut |_| Ok(())).await;
        if done.is_err() {
            let _ = self.delete(part).await;
        }
        done
    }

    /// Ends a swap that won't be tried again. If the old item has stepped aside and nothing has its
    /// name, it goes back. A bucket moves a folder file by file, so there both names can hold a part
    /// of it: one that was stepping aside goes back, and one whose place was being taken is replaced
    /// all the way, since nothing else leaves both whole. Answers with what the person should know.
    pub async fn give_up_swap(&self, swap: &CloudSwap) -> Option<String> {
        if !self.taken(&swap.held).await.unwrap_or(false) {
            return None;
        }
        let old_is = || format!("The item that was there is in {} now.", swap.held);
        let back = match self.taken(&swap.path).await {
            Ok(false) => self.carry(&swap.held, &swap.path).await,
            Ok(true) if !swap.aside && !self.can_rename() => {
                self.carry_on(&swap.held, &swap.path).await
            }
            Ok(true) => {
                let replaced = match self.taken(&swap.part).await {
                    Ok(true) if self.can_rename() => {
                        Err(SourceError::Taken(names::name_of(&swap.path).to_owned()))
                    }
                    Ok(true) => self.carry_on(&swap.part, &swap.path).await,
                    other => other.map(drop),
                };
                return Some(match replaced {
                    Ok(()) => format!("It had been replaced before it stopped. {}", old_is()),
                    Err(error) => format!("{error} {}", old_is()),
                });
            }
            Err(error) => Err(error),
        };
        back.err().map(|error| format!("{error} {}", old_is()))
    }

    /// The names in a folder that only lead somewhere else, which only a server has.
    pub async fn links(&self, folder: &str) -> SourceResult<Vec<String>> {
        match &self.backend {
            Backend::Sftp(sftp) => sftp.links(folder.trim_matches('/')).await,
            _ => Ok(Vec::new()),
        }
    }

    pub async fn is_link(&self, path: &str) -> SourceResult<bool> {
        match &self.backend {
            Backend::Sftp(sftp) => sftp.is_link(path).await,
            _ => Ok(false),
        }
    }

    /// Removes the originals of a move, once each was copied and its copy confirmed: into the
    /// storage's own trash where it has one, for good elsewhere. `copied` is every item that was
    /// copied, the one that was picked first. If anything there changed or came in since, all of it
    /// stays. What an earlier try removed already isn't missed.
    pub async fn remove_copied(&self, copied: &[Stat]) -> SourceResult<()> {
        let Some(top) = copied.first() else {
            return Ok(());
        };
        let known: HashMap<&str, &Stat> = copied
            .iter()
            .map(|stat| (stat.path.as_str(), stat))
            .collect();
        let Some(now) = self.look(&top.path).await? else {
            return Ok(());
        };
        if self.is_link(&top.path).await? {
            return Err(SourceError::Changed);
        }
        let mut files = Vec::new();
        let mut folders = Vec::new();
        let mut open = vec![now];
        while let Some(item) = open.pop() {
            let same = known.get(item.path.as_str()).is_some_and(|was| {
                was.folder == item.folder && (item.folder || was.same_version(&item))
            });
            if !same || item.online_only {
                return Err(SourceError::Changed);
            }
            if item.folder {
                if !self.links(&item.path).await?.is_empty() {
                    return Err(SourceError::Changed);
                }
                open.extend(self.everything_in(&item.path).await?);
                folders.push(item);
            } else {
                files.push(item);
            }
        }
        if self.keeps_trash() {
            return self.delete(&top.path).await;
        }
        for file in &files {
            self.remove_file(file).await?;
        }
        // Each folder comes after the one it is in, so the innermost go first.
        for folder in folders.iter().rev() {
            self.remove_empty(&folder.path).await?;
        }
        Ok(())
    }

    /// Clears what a copy that was stopped had made, as far as it is still as it was made.
    pub async fn clear_made(&self, made: &[Stat]) {
        for item in made.iter().rev() {
            let _ = if item.folder {
                self.remove_empty(&item.path).await
            } else {
                self.remove_file(item).await
            };
        }
    }

    async fn remove_file(&self, was: &Stat) -> SourceResult<()> {
        match self.look(&was.path).await? {
            None => Ok(()),
            Some(now) if !now.folder && now.same_version(was) => {
                self.delete_as(&was.path, Some(false)).await
            }
            Some(_) => Err(SourceError::Changed),
        }
    }

    async fn remove_empty(&self, folder: &str) -> SourceResult<()> {
        match &self.backend {
            // Only the mark goes, so a file that came in meanwhile keeps its folder.
            Backend::S3(op) => op
                .delete(&format!("{folder}/"))
                .await
                .map_err(super::dal_error),
            Backend::Sftp(sftp) => sftp.remove_empty(folder).await,
            Backend::Webdav(..) | Backend::Drive(_) => {
                if self.everything_in(folder).await?.is_empty() {
                    self.delete(folder).await
                } else {
                    Err(SourceError::Changed)
                }
            }
        }
    }
}
