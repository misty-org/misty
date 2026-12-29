//! What a transfer will do, settled before it does any of it: which name each picked item gets, and
//! every file and folder in it. A link is never followed out of a folder, and a move leaves the
//! whole item where it is when part of it can't be carried.
use std::{
    ffi::OsStr,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

use misty_core::files::Access;

use super::*;
use crate::files::ops::copy_names;

const NAME_TAKEN: &str = "Something with that name is there now, so it was left where it is.";
const ONLINE_ONLY: &str = "It's only online, so there's no file to copy.";
const NOT_HERE: &str = "It isn't downloaded to this computer. Download it first.";
pub(super) const NOT_REPLACED: &str =
    "Some of it couldn't be copied, so the item there wasn't replaced.";
const NO_LINKS: &str = "Misty doesn't follow links there.";

/// The name an item gets, and whether that takes the place of something.
struct Named {
    name: String,
    any_name: bool,
    replaces: Option<Stat>,
}

/// An item that was looked through.
struct Found {
    top: Stat,
    /// Nothing in it has to stay behind.
    whole: bool,
}

/// A file or folder on this computer, as far as telling its versions apart goes.
pub(super) fn seen_here(path: &Path, meta: &std::fs::Metadata) -> Stat {
    Stat {
        path: path.display().to_string(),
        name: crate::files::display_name(path),
        folder: meta.is_dir(),
        size: if meta.is_dir() { 0 } else { meta.len() },
        modified: meta
            .modified()
            .ok()
            .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |time| time.as_millis() as i64),
        ..Stat::default()
    }
}

/// The first of some names that nothing there has.
pub(super) async fn free_there(
    cloud: &CloudProvider,
    folder: &str,
    names: impl Iterator<Item = String>,
    spoken_for: &[String],
) -> Result<String, String> {
    for name in names {
        if !spoken_for.contains(&name)
            && !cloud.taken(&remote_at(folder, &name)).await.map_err(text)?
        {
            return Ok(name);
        }
    }
    Err("Every name for that is taken there.".into())
}

impl SourceTransferJob {
    pub(super) async fn plan(&mut self, cx: &JobContext, ends: &Ends) -> Result<(), String> {
        self.steps.clear();
        self.groups.clear();
        self.result = TransferResult::default();
        match self.direction.clone() {
            Direction::Download { paths, dir, .. } => {
                self.plan_down(cx, ends, &paths, &dir).await?;
            }
            Direction::Upload { folder, paths, .. } => {
                self.plan_up(cx, ends, &paths, &folder).await?;
            }
            Direction::Between { paths, folder, .. } => {
                self.plan_between(cx, ends, &paths, &folder).await?;
            }
        }
        cx.set_total(self.steps.iter().map(|step| step.size).sum(), Unit::Bytes);
        self.planned = true;
        self.save(cx).map_err(text)
    }

    /// What becomes of an item whose name may be in use, by `there` or by another picked item.
    /// Nothing, when the person said to skip it or was never asked.
    fn settle(
        &mut self,
        from: &str,
        name: &str,
        there: Option<Stat>,
        spoken_for: &[String],
    ) -> Option<Named> {
        let twice = spoken_for.iter().any(|other| other == name);
        let named = |any_name, replaces| {
            Some(Named {
                name: name.to_owned(),
                any_name,
                replaces,
            })
        };
        let Some(answers) = &self.resolutions else {
            return named(true, None);
        };
        if twice {
            return named(true, None);
        }
        if there.is_none() {
            return named(false, None);
        }
        match answers.get(from) {
            Some(Resolution::Replace) => named(false, there),
            Some(Resolution::KeepBoth) => named(true, None),
            Some(Resolution::Skip) => None,
            None => {
                self.leave_out(from, NAME_TAKEN);
                None
            }
        }
    }

    /// The hidden name the next item is made under.
    fn held(&self) -> String {
        format!(".misty-{}-g{}.part", self.mark, self.groups.len())
    }

    /// Adds an item whose steps are the last ones added. One that lacks a part replaces nothing.
    fn group(&mut self, found: Found, from: &str, to: String, build: String, named: Named) {
        if !found.whole && named.replaces.is_some() {
            let first = self.groups.last().map_or(0, |group| group.end);
            self.steps.truncate(first);
            self.leave_out(from, NOT_REPLACED);
            return;
        }
        self.count_twins();
        self.groups.push(Group {
            from: from.to_owned(),
            was: found.top,
            to,
            build,
            end: self.steps.len(),
            replaces: named.replaces,
            any_name: named.any_name,
            whole: found.whole,
            stage: Stage::Copying,
            swap: None,
        });
    }

    /// Counts, for each step of the item in hand, the steps before it that some disks and storages
    /// would take for the same one.
    fn count_twins(&mut self) {
        let first = self.groups.last().map_or(0, |group| group.end);
        let mut named: HashMap<(String, String), usize> = HashMap::new();
        for step in &mut self.steps[first..] {
            let folder = store::parent_of(&step.to).to_owned();
            let name = store::folded(store::name_of(&step.to));
            let before = named.entry((folder, name)).or_default();
            step.twins = *before;
            *before += 1;
        }
    }

    async fn plan_down(
        &mut self,
        cx: &JobContext,
        ends: &Ends,
        paths: &[String],
        dir: &str,
    ) -> Result<(), String> {
        let reader = ends.reader().map_err(text)?;
        let target = files_gate::dir(Path::new(dir), Access::Write).map_err(text)?;
        let mut names = Vec::new();
        for path in paths {
            if let Some(from) = &ends.from {
                from.only_one(path).await.map_err(text)?;
            }
            let stat = reader.stat(path).await.map_err(text)?;
            let there = files_gate::holds(&target, OsStr::new(&stat.name)).map_err(text)?;
            let there = there.then(Stat::default);
            let Some(named) = self.settle(path, &stat.name, there, &names) else {
                continue;
            };
            names.push(named.name.clone());
            let build = self.held();
            if let Some(found) = self.steps_from_storage(cx, ends, stat, &build).await? {
                self.group(found, path, named.name.clone(), build, named);
            }
        }
        Ok(())
    }

    async fn plan_between(
        &mut self,
        cx: &JobContext,
        ends: &Ends,
        paths: &[String],
        folder: &str,
    ) -> Result<(), String> {
        let from = ends.reader().map_err(text)?;
        let to = ends.to().map_err(text)?;
        let same = matches!(&self.direction, Direction::Between { source, to, .. } if source == to);
        let folder = folder.trim_matches('/');
        let mut names = Vec::new();
        for path in paths {
            let clean = path.trim_matches('/');
            let beside = same && store::parent_of(clean) == folder;
            if beside && self.moves_inside() {
                continue;
            }
            if let Some(from) = &ends.from {
                from.only_one(clean).await.map_err(text)?;
            }
            let stat = from.stat(clean).await.map_err(text)?;
            if same && (folder == clean || folder.starts_with(&format!("{clean}/"))) {
                self.leave_out(path, format!("{} can't go inside itself.", stat.name));
                continue;
            }
            let mut named = if beside {
                Named {
                    name: stat.name.clone(),
                    any_name: true,
                    replaces: None,
                }
            } else {
                let there = to
                    .look(&remote_at(folder, &stat.name))
                    .await
                    .map_err(text)?;
                match self.settle(path, &stat.name, there, &names) {
                    Some(named) => named,
                    None => continue,
                }
            };
            if named.any_name {
                named.name = if beside {
                    let copies = copy_names(stat.name.clone(), stat.folder)
                        .map(|name| name.to_string_lossy().into_owned());
                    free_there(to, folder, copies, &names).await?
                } else {
                    free_there(to, folder, files_gate::names_like(&stat.name), &names).await?
                };
            }
            names.push(named.name.clone());
            let target = remote_at(folder, &named.name);
            if self.moves_inside() {
                let found = Found {
                    top: stat,
                    whole: true,
                };
                self.group(found, path, target, clean.to_owned(), named);
                continue;
            }
            let build = self.build_there(to, folder, &target, &named);
            if let Some(found) = self.steps_from_storage(cx, ends, stat, &build).await? {
                self.group(found, path, target, build, named);
            }
        }
        Ok(())
    }

    /// Where an item is made in a storage. One that can't rename has it land at once, unless
    /// something has to make way first.
    fn build_there(&self, to: &CloudProvider, folder: &str, target: &str, named: &Named) -> String {
        if to.can_rename() || named.replaces.is_some() {
            remote_at(folder, &self.held())
        } else {
            target.to_owned()
        }
    }

    /// Adds a step for an item in a storage and for all that is in it, unless the item itself can't
    /// be carried.
    async fn steps_from_storage(
        &mut self,
        cx: &JobContext,
        ends: &Ends,
        top: Stat,
        build: &str,
    ) -> Result<Option<Found>, String> {
        let reader = ends.reader().map_err(text)?;
        let moving = self.op == TransferOp::Move;
        let first = self.steps.len();
        let mut found = vec![(top.clone(), build.to_owned())];
        let mut whole = true;
        while let Some((stat, to)) = found.pop() {
            cx.check().map_err(text)?;
            let is_top = self.steps.len() == first;
            let link = match &ends.from {
                Some(from) if is_top && moving => from.is_link(&stat.path).await.map_err(text)?,
                _ => false,
            };
            if stat.online_only || link {
                whole = false;
                self.leave_out(&stat.path, if link { NO_LINKS } else { ONLINE_ONLY });
                if is_top {
                    return Ok(None);
                }
                continue;
            }
            if stat.folder {
                let links = match &ends.from {
                    Some(from) => from.links(&stat.path).await.map_err(text)?,
                    None => Vec::new(),
                };
                for item in reader.list(&stat.path).await.map_err(text)? {
                    // A folder link may lead back up, and a move would delete what it leads to.
                    if links.contains(&item.name) && (item.folder || moving) {
                        whole = false;
                        self.leave_out(&item.path, NO_LINKS);
                        continue;
                    }
                    let to = format!("{to}/{}", item.name);
                    found.push((item, to));
                }
            }
            self.steps.push(Step {
                from: stat.path.clone(),
                to,
                size: if stat.folder { 0 } else { stat.size },
                folder: stat.folder,
                was: stat,
                made: None,
                twins: 0,
            });
        }
        Ok(Some(Found { top, whole }))
    }

    async fn plan_up(
        &mut self,
        cx: &JobContext,
        ends: &Ends,
        paths: &[String],
        folder: &str,
    ) -> Result<(), String> {
        let to = ends.to().map_err(text)?;
        let mut names = Vec::new();
        for path in paths {
            let top = PathBuf::from(path);
            let shown = crate::files::display_name(&top);
            let there = to.look(&remote_at(folder, &shown)).await.map_err(text)?;
            let Some(mut named) = self.settle(path, &shown, there, &names) else {
                continue;
            };
            if named.any_name {
                named.name = free_there(to, folder, files_gate::names_like(&shown), &names).await?;
            }
            names.push(named.name.clone());
            let target = remote_at(folder, &named.name);
            let build = self.build_there(to, folder, &target, &named);
            if let Some(found) = self.steps_from_here(cx, top, &build)? {
                self.group(found, path, target, build, named);
            }
        }
        Ok(())
    }

    fn steps_from_here(
        &mut self,
        cx: &JobContext,
        top: PathBuf,
        build: &str,
    ) -> Result<Option<Found>, String> {
        let first = self.steps.len();
        let mut found = vec![(top, build.to_owned())];
        let mut whole = true;
        while let Some((from, to)) = found.pop() {
            cx.check().map_err(text)?;
            let meta = files_gate::stat(&from).map_err(text)?;
            let why = if files_gate::online_only(&meta) {
                Some(NOT_HERE)
            } else if !meta.is_dir() && !meta.is_file() {
                Some("Storage can't keep a link.")
            } else {
                None
            };
            if let Some(why) = why {
                whole = false;
                self.leave_out(from.display(), why);
                continue;
            }
            if meta.is_dir() {
                let dir = files_gate::dir(&from, Access::Read).map_err(text)?;
                for item in dir.read_dir().map_err(text)? {
                    let to = format!("{to}/{}", item.name.to_string_lossy());
                    found.push((from.join(&item.name), to));
                }
            }
            let was = seen_here(&from, &meta);
            self.steps.push(Step {
                from: was.path.clone(),
                to,
                size: was.size,
                folder: was.folder,
                was,
                made: None,
                twins: 0,
            });
        }
        Ok(self.steps.get(first).map(|step| Found {
            top: step.was.clone(),
            whole,
        }))
    }
}
