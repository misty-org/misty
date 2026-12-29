//! The end of each item: what was made of it takes its name, and the original of a move goes, in
//! that order. Also the way back, when a transfer is stopped before that.
use std::{
    collections::HashMap,
    ffi::{OsStr, OsString},
    io,
    path::Path,
};

use misty_core::files::{
    disk::{settle, walk::WalkFor, CheckedDir},
    Access,
};
use misty_core::sources::SourceError;

use super::plan::{free_there, seen_here};
use super::*;
use crate::files::swap::{aside_name, Swap};

const NAME_TAKEN: &str = "Something with that name is there now, so it was left where it is.";
const MOST_NAMES: usize = 5;

fn left_there(what: &str, why: impl std::fmt::Display) -> String {
    format!("{what} was copied, but the original stays where it was. {why}")
}

impl SourceTransferJob {
    pub(super) async fn land(&mut self, cx: &JobContext, ends: &Ends) -> Result<(), JobError> {
        let at = self.group;
        let again = self.groups[at].stage == Stage::Landing;
        self.groups[at].stage = Stage::Landing;
        self.save(cx)?;
        let made = if let Direction::Download { dir, .. } = &self.direction {
            let dir = PathBuf::from(dir);
            let landed = tokio::task::block_in_place(|| {
                self.land_here(cx, ends, &dir, again).map_err(fail)
            })?;
            crate::files::search::note_added(&landed);
            landed.display().to_string()
        } else {
            self.land_there(cx, ends, again).await?;
            self.carry_tags();
            self.groups[at].to.clone()
        };
        self.groups[at].stage = Stage::Landed;
        self.result.created.push(made);
        self.save(cx)
    }

    async fn land_there(
        &mut self,
        cx: &JobContext,
        ends: &Ends,
        mut again: bool,
    ) -> Result<(), JobError> {
        let at = self.group;
        let to = ends.to()?;
        if let Some(was) = self.groups[at].replaces.clone() {
            let group = &self.groups[at];
            let original = group.was.clone();
            let mut swap = match &group.swap {
                Some(swap) => swap.clone(),
                None => to.swap_of(&group.to, &group.build, &was),
            };
            self.groups[at].swap = Some(swap.clone());
            self.save(cx)?;
            let original = ends
                .from
                .as_deref()
                .filter(|_| self.op == TransferOp::Move)
                .map(|from| (from, &original));
            return to
                .swap(&mut swap, original, &mut |swap| {
                    self.groups[at].swap = Some(swap.clone());
                    self.save(cx)
                        .map_err(|error| SourceError::Cloud(error.to_string()))
                })
                .await
                .map_err(fail);
        }
        if self.groups[at].build == self.groups[at].to {
            return Ok(());
        }
        for _ in 0..MOST_NAMES {
            let group = self.groups[at].clone();
            let done = if again {
                to.carry_on(&group.build, &group.to).await
            } else {
                to.carry(&group.build, &group.to).await
            };
            match done {
                Err(SourceError::Taken(_)) if group.any_name => {
                    let name = store::name_of(&group.to).to_owned();
                    let names = misty_core::files::disk::place::keep_both_names(&name);
                    let folder = store::parent_of(&group.to);
                    let free = free_there(to, folder, names, &[]).await.map_err(fail)?;
                    self.groups[at].to = remote_at(folder, &free);
                    again = false;
                    self.save(cx)?;
                }
                Err(SourceError::Taken(_)) => return Err(fail(NAME_TAKEN)),
                other => return other.map_err(fail),
            }
        }
        Err(fail("Every name for that is taken there."))
    }

    fn swap_here<'a>(
        &self,
        group: &'a Group,
        existing: &'a Path,
        target: &'a CheckedDir,
    ) -> Swap<'a> {
        Swap {
            existing,
            target,
            name: OsStr::new(&group.to),
            from: target,
            held: OsStr::new(&group.build),
            aside: aside_name(&format!("{}-{}", self.mark, self.group)),
            who: WalkFor::Files,
        }
    }

    fn land_here(
        &mut self,
        cx: &JobContext,
        ends: &Ends,
        dir: &Path,
        again: bool,
    ) -> io::Result<PathBuf> {
        let target = files_gate::dir(dir, Access::Write)?;
        let at = self.group;
        let group = self.groups[at].clone();
        let existing = dir.join(&group.to);
        if group.replaces.is_some() {
            let swap = self.swap_here(&group, &existing, &target);
            let begun = swap.begun()?;
            if begun || files_gate::holds(&target, OsStr::new(&group.to))? {
                if !begun {
                    let _ = crate::files::versions::keep_for_files(&existing, "files");
                }
                swap.run_if(&|_| self.original_stays(ends, &group))?;
                return Ok(existing);
            }
        }
        let build = OsStr::new(&group.build);
        if again
            && !files_gate::holds(&target, build)?
            && files_gate::holds(&target, OsStr::new(&group.to))?
        {
            return Ok(existing);
        }
        for name in files_gate::names_like(&group.to) {
            if files_gate::holds(&target, OsStr::new(&name))? {
                if group.any_name {
                    continue;
                }
                break;
            }
            self.groups[at].to.clone_from(&name);
            let _ = self.save(cx);
            match files_gate::rename(&target, build, OsStr::new(&name)) {
                Ok(()) => {
                    settle::flush_folder(&target)?;
                    return Ok(dir.join(name));
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists && group.any_name => {}
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => break,
                Err(error) => return Err(error),
            }
        }
        Err(io::Error::other(NAME_TAKEN))
    }

    /// Asked when the item being replaced has stepped aside: a place may reach this very folder, and
    /// then the two could be one item, which a move would leave nowhere.
    fn original_stays(&self, ends: &Ends, group: &Group) -> io::Result<()> {
        let Some(from) = ends.from.as_deref().filter(|_| self.op == TransferOp::Move) else {
            return Ok(());
        };
        match tokio::runtime::Handle::current().block_on(from.look(&group.was.path)) {
            Ok(Some(now)) if now.same_version(&group.was) => Ok(()),
            Ok(_) => Err(io::Error::other(
                "The original isn't there any more, so nothing was replaced.",
            )),
            Err(error) => Err(io::Error::other(error.to_string())),
        }
    }

    /// Removes the original of a move, once its copy has its name. Whatever stands in the way, both
    /// are there then, and the person is told.
    pub(super) async fn finish_group(&mut self, ends: &Ends) {
        if self.op == TransferOp::Copy || self.moves_inside() {
            return;
        }
        let group = self.groups[self.group].clone();
        let first = self.first_step();
        let what = store::name_of(&group.from).to_owned();
        let gone = if !group.whole {
            Err("Some of it couldn't be copied.".to_owned())
        } else if let Some(from) = &ends.from {
            let copied: Vec<Stat> = self.steps[first..group.end]
                .iter()
                .map(|step| step.was.clone())
                .collect();
            from.remove_copied(&copied).await.map_err(text)
        } else {
            tokio::task::block_in_place(|| self.trash_original(first, &group))
        };
        if let Err(why) = gone {
            self.leave_out(&group.from, left_there(&what, why));
        }
    }

    pub(super) fn first_step(&self) -> usize {
        self.group
            .checked_sub(1)
            .map_or(0, |before| self.groups[before].end)
    }

    /// Moves an original on this computer to the Trash, if it is still exactly what was copied.
    fn trash_original(&mut self, first: usize, group: &Group) -> Result<(), String> {
        let known: HashMap<&str, &Stat> = self.steps[first..group.end]
            .iter()
            .map(|step| (step.from.as_str(), &step.was))
            .collect();
        let top = PathBuf::from(&group.from);
        let mut open = vec![top.clone()];
        while let Some(path) = open.pop() {
            let meta = match files_gate::stat(&path) {
                // It went just before Misty stopped.
                Err(error) if path == top && error.kind() == io::ErrorKind::NotFound => {
                    return Ok(())
                }
                other => other.map_err(text)?,
            };
            let now = seen_here(&path, &meta);
            let same = known.get(now.path.as_str()).is_some_and(|was| {
                was.folder == now.folder && (now.folder || was.same_version(&now))
            });
            if !same || !(meta.is_dir() || meta.is_file()) {
                return Err("It changed since.".into());
            }
            if meta.is_dir() {
                let dir = files_gate::dir(&path, Access::Read).map_err(text)?;
                let items = dir.read_dir().map_err(text)?;
                open.extend(items.into_iter().map(|item| path.join(item.name)));
            }
        }
        drop(known);
        let (trashed, failures) =
            crate::files::trash::trash_for(std::slice::from_ref(&top), WalkFor::Files);
        self.trashed.extend(trashed.into_iter().map(|item| item.id));
        match failures.into_iter().next() {
            Some(failure) => Err(failure.error),
            None => {
                crate::files::search::note_removed(&top);
                Ok(())
            }
        }
    }

    /// The tags Misty keeps for a storage's items follow them to where they are now.
    fn carry_tags(&self) {
        let Direction::Between { source, to, .. } = &self.direction else {
            return;
        };
        let store =
            |id: &String| sources().and_then(|all| all.store(&SourceId(id.clone())).map_err(text));
        let (Ok(from), Ok(there)) = (store(source), store(to)) else {
            return;
        };
        let group = &self.groups[self.group];
        if self.moves_inside() {
            let _ = from.move_tags(group.from.trim_matches('/'), &group.to);
            return;
        }
        for step in &self.steps[self.first_step()..group.end] {
            let tags = from.tags_of(&step.from).unwrap_or_default();
            if let (false, Some(rest)) = (tags.is_empty(), step.to.strip_prefix(&group.build)) {
                let _ = there.set_tags(&format!("{}{rest}", group.to), &tags);
            }
        }
    }

    /// Takes back what the item in hand had made so far. What has its name already stays, since it
    /// is whole.
    pub(super) async fn clear(&mut self, ends: &Ends) {
        self.clear_here();
        let Some(group) = self.groups.get(self.group).cloned() else {
            return;
        };
        let Some(to) = ends.to.as_deref().filter(|_| group.stage != Stage::Landed) else {
            return;
        };
        if let Some(swap) = &group.swap {
            if let Some(said) = to.give_up_swap(swap).await {
                self.leave_out(&group.from, said);
            }
        }
        if self.moves_inside() {
            return;
        }
        if group.build == group.to {
            let made: Vec<Stat> = self.steps[self.first_step()..group.end]
                .iter()
                .filter_map(|step| step.made.clone())
                .collect();
            to.clear_made(&made).await;
        } else {
            let _ = to.delete(&group.build).await;
        }
    }

    pub(super) fn clear_here(&mut self) {
        if let Some(part) = self.part.take() {
            // Works for Misty's own part files also once the person has turned Files off.
            files_gate::clear_part(&part);
        }
        let (Direction::Download { dir, .. }, Some(group)) =
            (&self.direction, self.groups.get(self.group))
        else {
            return;
        };
        if group.stage == Stage::Landed {
            return;
        }
        let dir = Path::new(dir);
        if group.replaces.is_some() {
            if let Ok(target) = files_gate::dir(dir, Access::Write) {
                let existing = dir.join(&group.to);
                self.swap_here(group, &existing, &target).abandon();
            }
        }
        files_gate::clear_part(&dir.join(OsString::from(&group.build)));
    }
}
