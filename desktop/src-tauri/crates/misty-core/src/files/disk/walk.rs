use std::{
    collections::HashSet,
    ffi::{OsStr, OsString},
    io,
    path::{Component, Path, PathBuf},
    time::SystemTime,
};

use super::checked::{CheckedDir, DirItem, Gate, ItemKind, Verdict};
use super::place::{
    cancelled, copy_file, inside_itself, is_cancelled, sits_in, starts_the_same, stream_file,
};
use super::{closed, closed_places, extras, sys};
use crate::files::Access;

const MAX_DEPTH: usize = 512;
const LINK_OUTSIDE: &str = "Links that point outside the folder aren't copied.";
const SECRET: &str = "Secrets and keys aren't copied.";
const ODD_KIND: &str = "Only files, folders and links are copied.";
const SAME_NAME: &str = "This disk can't tell its name from another one in the same folder.";
const DRIVE_INSIDE: &str = "Another drive is open inside that folder. Eject it first.";
const AGENT_SECRETS_INSIDE: &str = "Agents can't remove a folder that holds secrets or keys.";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WalkFor {
    Person,
    Files,
    Agent,
    /// What Misty's own Trash ledger names.
    Trash,
}

impl WalkFor {
    pub(crate) fn gate(self) -> Gate {
        match self {
            WalkFor::Person => Gate::Person,
            WalkFor::Files => Gate::Files,
            WalkFor::Agent => Gate::Agent,
            WalkFor::Trash => Gate::Trash,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WalkFlow {
    Continue,
    SkipDir,
    Stop,
}

pub struct WalkStep<'a> {
    pub dir: &'a CheckedDir,
    pub item: &'a DirItem,
    pub depth: usize,
    pub relative: &'a Path,
}

#[derive(Debug, Default)]
pub struct CopyOutcome {
    pub bytes: u64,
    pub items: u64,
    pub skipped: Vec<(PathBuf, String)>,
    pub cancelled: bool,
}

fn too_deep() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidInput,
        "That folder is nested too deeply.",
    )
}

fn skippable(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::NotFound | io::ErrorKind::PermissionDenied
    )
}

fn unreadable(error: &io::Error) -> bool {
    !is_cancelled(error) && error.kind() != io::ErrorKind::Interrupted
}

fn items_of(dir: &CheckedDir, depth: usize) -> io::Result<Option<Vec<DirItem>>> {
    match dir.read_dir() {
        Ok(items) => Ok(Some(items)),
        Err(error) if depth > 0 && unreadable(&error) => Ok(None),
        Err(error) => Err(error),
    }
}

fn shut(dir: &CheckedDir, item: &DirItem, access: Access) -> Option<&'static str> {
    match dir.gate().verdict(&dir.path().join(&item.name), access) {
        Verdict::Open => None,
        Verdict::Closed(why) => Some(why),
    }
}

pub fn walk(
    root: &Path,
    access: Access,
    who: WalkFor,
    visit: &mut dyn FnMut(WalkStep<'_>) -> io::Result<WalkFlow>,
) -> io::Result<()> {
    let dir = CheckedDir::open_with(root, access, who.gate())?;
    let mut relative = PathBuf::new();
    walk_dir(&dir, access, 0, &mut relative, visit).map(drop)
}

fn walk_dir(
    dir: &CheckedDir,
    access: Access,
    depth: usize,
    relative: &mut PathBuf,
    visit: &mut dyn FnMut(WalkStep<'_>) -> io::Result<WalkFlow>,
) -> io::Result<bool> {
    if depth > MAX_DEPTH {
        return Err(too_deep());
    }
    let Some(items) = items_of(dir, depth)? else {
        return Ok(false);
    };
    for item in items {
        if shut(dir, &item, access).is_some() {
            continue;
        }
        relative.push(&item.name);
        let flow = visit(WalkStep {
            dir,
            item: &item,
            depth,
            relative: relative.as_path(),
        });
        let flow = match flow {
            Ok(flow) => flow,
            Err(error) => {
                relative.pop();
                return Err(error);
            }
        };
        let mut stopped = flow == WalkFlow::Stop;
        if flow == WalkFlow::Continue && item.kind == ItemKind::Dir {
            match dir.child(&item.name, access) {
                Ok(child) => match walk_dir(&child, access, depth + 1, relative, visit) {
                    Ok(stop) => stopped = stop,
                    Err(error) => {
                        relative.pop();
                        return Err(error);
                    }
                },
                Err(error) if unreadable(&error) => {}
                Err(error) => {
                    relative.pop();
                    return Err(error);
                }
            }
        }
        relative.pop();
        if stopped {
            return Ok(true);
        }
    }
    Ok(false)
}

fn link_stays_inside(depth: usize, target: &Path) -> bool {
    let mut level = depth;
    for part in target.components() {
        match part {
            Component::Normal(_) => level += 1,
            Component::CurDir => {}
            Component::ParentDir => {
                if level == 0 {
                    return false;
                }
                level -= 1;
            }
            Component::RootDir | Component::Prefix(_) => return false,
        }
    }
    true
}

struct Shape {
    mode: u32,
    modified: Option<SystemTime>,
    created: Option<SystemTime>,
    flags: u32,
}

fn finish_dir(from: &CheckedDir, dir: &CheckedDir, shape: &Shape) {
    let files = from.gate() == Gate::Files;
    if files {
        sys::copy_dir_extended(from.sys(), dir.sys());
        sys::copy_dir_flags(dir.sys(), shape.flags);
    }
    let _ = dir.sys().set_mode(shape.mode & 0o1777);
    if let Some(modified) = shape.modified {
        let _ = dir.sys().set_modified(modified);
    }
    if files && shape.created.is_some() {
        let _ = dir.sys().set_dates(None, shape.created);
    }
}

fn shape_of(item: &DirItem) -> Shape {
    Shape {
        mode: item.mode,
        modified: item.modified,
        created: item.created,
        flags: item.flags,
    }
}

/// Lets a copy go on inside a folder an earlier try already finished, read-only and with the
/// original's access rules.
fn reopen_dir(dir: &CheckedDir) -> io::Result<()> {
    extras::clear_rules(dir);
    dir.sys().set_mode(0o700)
}

/// Takes out what an earlier try copied and the original no longer has. Answers with the names
/// that try made, spelled just as the original spells them.
fn drop_strays(dir: &CheckedDir, wanted: &[DirItem]) -> io::Result<HashSet<OsString>> {
    let wanted: HashSet<&OsStr> = wanted.iter().map(|item| item.name.as_os_str()).collect();
    let mut kept = HashSet::new();
    for item in dir.read_dir()? {
        if wanted.contains(item.name.as_os_str()) {
            kept.insert(item.name);
        } else {
            super::settle::discard_named(dir, &item.name)?;
        }
    }
    Ok(kept)
}

struct Copier<'a> {
    gate: Gate,
    /// Whether a stopped copy keeps the part it made.
    keep: bool,
    outcome: CopyOutcome,
    progress: &'a mut dyn FnMut(u64, &Path) -> bool,
}

impl Copier<'_> {
    fn skip(&mut self, path: PathBuf, why: &str) {
        self.outcome.skipped.push((path, why.to_owned()));
    }

    /// An item whose name the target disk takes for that of one already copied, as a disk that
    /// ignores case does with README and readme. The first one is never touched for it.
    fn clash(&mut self, path: PathBuf) -> io::Result<()> {
        if self.gate != Gate::Files {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            return Err(io::Error::other(format!("{name}: {SAME_NAME}")));
        }
        self.skip(path, SAME_NAME);
        Ok(())
    }

    /// `began` says an earlier try made `target`; otherwise this one just did, and whatever is in it
    /// is from this try.
    fn dir(
        &mut self,
        source: &CheckedDir,
        target: &CheckedDir,
        depth: usize,
        began: bool,
    ) -> io::Result<()> {
        if depth > MAX_DEPTH {
            return Err(too_deep());
        }
        let items = match source.read_dir() {
            Ok(items) => items,
            Err(error) if depth > 0 && unreadable(&error) => {
                self.skip(source.path().to_path_buf(), &error.to_string());
                return Ok(());
            }
            Err(error) => return Err(error),
        };
        let made = if began {
            reopen_dir(target)?;
            drop_strays(target, &items)?
        } else {
            HashSet::new()
        };
        for item in items {
            let began = made.contains(&item.name);
            let from = source.path().join(&item.name);
            if let Some(why) = shut(source, &item, Access::Read) {
                self.skip(from, why);
                continue;
            }
            if self.gate.skips_secret(&item.name) {
                self.skip(from, SECRET);
                continue;
            }
            if let Some(why) = shut(target, &item, Access::Write) {
                self.skip(from, why);
                continue;
            }
            if !(self.progress)(0, &from) {
                return Err(cancelled());
            }
            match item.kind {
                ItemKind::Dir => {
                    let inner = match source.child(&item.name, Access::Read) {
                        Ok(inner) => inner,
                        Err(error) if unreadable(&error) => {
                            self.skip(from, &error.to_string());
                            continue;
                        }
                        Err(error) => return Err(error),
                    };
                    let began = match make_dir(target, &item.name, began) {
                        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                            self.clash(from)?;
                            continue;
                        }
                        began => began?,
                    };
                    let made = target.child(&item.name, Access::Write)?;
                    self.dir(&inner, &made, depth + 1, began)?;
                    finish_dir(&inner, &made, &shape_of(&item));
                    self.outcome.items += 1;
                }
                ItemKind::File => {
                    let progress = &mut *self.progress;
                    let copied = copy_or_continue(
                        source,
                        &item.name,
                        target,
                        &item.name,
                        Try {
                            began,
                            keep: self.keep,
                        },
                        &mut |bytes| progress(bytes, &from),
                    );
                    match copied {
                        Ok(bytes) => {
                            self.outcome.bytes += bytes;
                            self.outcome.items += 1;
                        }
                        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                            self.clash(from)?;
                        }
                        Err(error) if !is_cancelled(&error) && skippable(&error) => {
                            self.skip(from, &error.to_string());
                        }
                        Err(error) => return Err(error),
                    }
                }
                ItemKind::Link => {
                    let points = source.read_link(&item.name)?;
                    if began {
                        if target.read_link(&item.name).is_ok_and(|now| now == points) {
                            self.outcome.items += 1;
                            continue;
                        }
                        super::settle::discard_named(target, &item.name)?;
                    }
                    if matches!(self.gate, Gate::App | Gate::Files)
                        || link_stays_inside(depth, &points)
                    {
                        match target.sys().symlink(&points, &item.name, &from) {
                            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                                self.clash(from)?;
                            }
                            made => {
                                made?;
                                self.outcome.items += 1;
                            }
                        }
                    } else {
                        self.skip(from, LINK_OUTSIDE);
                    }
                }
                ItemKind::Other => self.skip(from, ODD_KIND),
            }
        }
        Ok(())
    }
}

/// Makes a folder, or takes the one an earlier try made. Answers whether that try did.
fn make_dir(target: &CheckedDir, name: &OsStr, began: bool) -> io::Result<bool> {
    if began {
        if target.stat_at(name)?.kind == ItemKind::Dir {
            return Ok(true);
        }
        super::settle::discard_named(target, name)?;
    }
    target.create_dir(name).map(|()| false)
}

#[derive(Clone, Copy)]
struct Try {
    /// An earlier try left something under this name.
    began: bool,
    /// Whether a stopped copy keeps the part it made.
    keep: bool,
}

/// Copies one file, or goes on with what an earlier try left. A file is taken as finished only when
/// its length and date are the original's; a part is kept only when it holds the same bytes as the
/// original does now, so a file that changed in between never ends up half old and half new.
fn copy_or_continue(
    from_dir: &CheckedDir,
    from: &OsStr,
    to_dir: &CheckedDir,
    to: &OsStr,
    this: Try,
    progress: &mut dyn FnMut(u64) -> bool,
) -> io::Result<u64> {
    if this.began {
        if let Ok(there) = to_dir.stat_at(to) {
            let wanted = from_dir.stat_at(from)?;
            let file = there.kind == ItemKind::File;
            if file && there.len == wanted.len && there.modified == wanted.modified {
                return if progress(there.len) {
                    Ok(there.len)
                } else {
                    Err(cancelled())
                };
            }
            let goes_on = file
                && there.len > 0
                && there.len <= wanted.len
                && match starts_the_same(from_dir, from, to_dir, to, &mut || progress(0)) {
                    Err(error) if is_cancelled(&error) => return Err(error),
                    same => same.unwrap_or(false),
                };
            if goes_on && to_dir.open_write(to).is_ok() {
                if !progress(there.len) {
                    return Err(cancelled());
                }
                let copied = stream_file(from_dir, from, to_dir, to, there.len, progress);
                if copied.as_ref().is_err_and(|error| !is_cancelled(error)) {
                    let _ = super::settle::discard_named(to_dir, to);
                }
                return copied;
            }
            super::settle::discard_named(to_dir, to)?;
        }
    }
    copy_file(from_dir, from, to_dir, to, this.keep, progress)
}

pub fn copy_tree_checked(
    from: &Path,
    to_dir: &Path,
    to_name: &OsStr,
    who: WalkFor,
    progress: &mut dyn FnMut(u64, &Path) -> bool,
) -> io::Result<CopyOutcome> {
    copy_tree_with(from, to_dir, to_name, who.gate(), false, progress)
}

/// As `copy_tree_checked`, but a stopped copy keeps what it made, and `to_name` may hold what an
/// earlier try left. The caller gives it a name nobody else uses, and takes it away in the end.
pub fn copy_tree_resumable(
    from: &Path,
    to_dir: &Path,
    to_name: &OsStr,
    who: WalkFor,
    resume: bool,
    progress: &mut dyn FnMut(u64, &Path) -> bool,
) -> io::Result<CopyOutcome> {
    copy_tree_with(from, to_dir, to_name, who.gate(), resume, progress)
}

pub(crate) fn copy_tree_with(
    from: &Path,
    to_dir: &Path,
    to_name: &OsStr,
    gate: Gate,
    resume: bool,
    progress: &mut dyn FnMut(u64, &Path) -> bool,
) -> io::Result<CopyOutcome> {
    let (source_parent, name) = CheckedDir::open_parent(from, Access::Read, gate)?;
    let (target_parent, to_name) =
        CheckedDir::open_parent(&to_dir.join(to_name), Access::Write, gate)?;
    let stat = source_parent.stat_at(&name)?;
    let from_real = source_parent.path().join(&name);
    let began = resume && target_parent.stat_at(&to_name).is_ok();
    let mut copy = Copier {
        gate,
        keep: resume,
        outcome: CopyOutcome::default(),
        progress,
    };
    let mut created = false;
    let result = match stat.kind {
        ItemKind::Dir => (|| -> io::Result<()> {
            let source = source_parent.child(&name, Access::Read)?;
            let into = target_parent.path().join(&to_name);
            if into.starts_with(source.path()) || sits_in(&target_parent, &source_parent, &name) {
                return Err(inside_itself(&name));
            }
            let began = make_dir(&target_parent, &to_name, began)?;
            created = !resume;
            let target = target_parent.child(&to_name, Access::Write)?;
            copy.dir(&source, &target, 0, began)?;
            finish_dir(
                &source,
                &target,
                &Shape {
                    mode: stat.mode,
                    modified: stat.modified,
                    created: stat.created,
                    flags: stat.flags,
                },
            );
            copy.outcome.items += 1;
            Ok(())
        })(),
        ItemKind::File => {
            let progress = &mut *copy.progress;
            copy_or_continue(
                &source_parent,
                &name,
                &target_parent,
                &to_name,
                Try {
                    began,
                    keep: resume,
                },
                &mut |bytes| progress(bytes, &from_real),
            )
            .map(|bytes| {
                copy.outcome.bytes += bytes;
                copy.outcome.items += 1;
            })
        }
        ItemKind::Link => source_parent.read_link(&name).and_then(|points| {
            if began {
                super::settle::discard_named(&target_parent, &to_name)?;
            }
            target_parent
                .sys()
                .symlink(&points, &to_name, &from_real)
                .map(|()| copy.outcome.items += 1)
        }),
        ItemKind::Other => Err(io::Error::new(io::ErrorKind::InvalidInput, ODD_KIND)),
    };
    match result {
        Ok(()) => {
            // macOS keeps folders such as Documents from being moved or deleted. A copy of one still
            // has to take its final name, and the person may want to throw it away.
            if gate == Gate::Files {
                extras::let_go(&target_parent, &to_name);
            }
            Ok(copy.outcome)
        }
        Err(error) => {
            if created {
                let _ = super::settle::discard_named(&target_parent, &to_name);
            }
            if is_cancelled(&error) {
                copy.outcome.cancelled = true;
                Ok(copy.outcome)
            } else {
                Err(error)
            }
        }
    }
}

pub fn remove_tree_checked(
    path: &Path,
    who: WalkFor,
    progress: &mut dyn FnMut(&Path) -> bool,
) -> io::Result<()> {
    remove_tree_with(path, who.gate(), progress)
}

pub(crate) fn remove_tree_with(
    path: &Path,
    gate: Gate,
    progress: &mut dyn FnMut(&Path) -> bool,
) -> io::Result<()> {
    let (parent, name) = CheckedDir::open_parent(path, Access::Write, gate)?;
    remove_named(&parent, &name, progress)
}

fn remove_named(
    parent: &CheckedDir,
    name: &OsStr,
    progress: &mut dyn FnMut(&Path) -> bool,
) -> io::Result<()> {
    let real = parent.admit_child(name, Access::Write)?;
    let stat = parent.stat_at(name)?;
    if stat.kind != ItemKind::Dir {
        parent.sys().unlink(name)?;
        progress(&real);
        return Ok(());
    }
    if parent.gate() != Gate::App {
        if let Some(why) = closed_places().inside(&real) {
            return Err(closed(&real, why));
        }
    }
    let dir = parent.child(name, Access::Write)?;
    if parent.gate() == Gate::Agent {
        holds_nothing_closed(&dir, 0)?;
    }
    on_one_drive(&dir, stat.dev, 0)?;
    remove_contents(&dir, stat.dev, progress, 0)?;
    parent.remove_dir(name)?;
    progress(&real);
    Ok(())
}

fn holds_nothing_closed(dir: &CheckedDir, depth: usize) -> io::Result<()> {
    if depth > MAX_DEPTH {
        return Err(too_deep());
    }
    for item in dir.read_dir()? {
        let real = dir.path().join(&item.name);
        if shut(dir, &item, Access::Write).is_some() || dir.gate().skips_secret(&item.name) {
            return Err(closed(&real, AGENT_SECRETS_INSIDE));
        }
        if item.kind == ItemKind::Dir {
            let child = dir.child(&item.name, Access::Write)?;
            holds_nothing_closed(&child, depth + 1)?;
        }
    }
    Ok(())
}

/// Looks through a whole folder before anything in it is deleted. A drive that is mounted inside
/// isn't part of what the person chose.
fn on_one_drive(dir: &CheckedDir, drive: u64, depth: usize) -> io::Result<()> {
    if depth > MAX_DEPTH {
        return Err(too_deep());
    }
    for item in dir.read_dir()? {
        if item.kind != ItemKind::Dir {
            continue;
        }
        if item.dev != drive {
            return Err(another_drive(&item.name));
        }
        match dir.child(&item.name, Access::Write) {
            Ok(child) => on_one_drive(&child, drive, depth + 1)?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

pub(super) fn another_drive(name: &OsStr) -> io::Error {
    io::Error::other(format!("{}: {DRIVE_INSIDE}", name.to_string_lossy()))
}

fn gone(result: io::Result<()>) -> io::Result<()> {
    match result {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}

fn remove_contents(
    dir: &CheckedDir,
    drive: u64,
    progress: &mut dyn FnMut(&Path) -> bool,
    depth: usize,
) -> io::Result<()> {
    if depth > MAX_DEPTH {
        return Err(too_deep());
    }
    for item in dir.read_dir()? {
        let real = dir.path().join(&item.name);
        if let Some(why) = shut(dir, &item, Access::Write) {
            return Err(closed(&real, why));
        }
        if item.kind == ItemKind::Dir {
            let child = match dir.child(&item.name, Access::Write) {
                Ok(child) => child,
                Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                Err(error) => return Err(error),
            };
            #[cfg(unix)]
            if child.sys().stat()?.dev != drive {
                return Err(another_drive(&item.name));
            }
            remove_contents(&child, drive, progress, depth + 1)?;
            gone(dir.sys().rmdir(&item.name))?;
        } else {
            gone(dir.sys().unlink(&item.name))?;
        }
        if !progress(&real) {
            return Err(cancelled());
        }
    }
    Ok(())
}

pub fn tree_size_checked(
    path: &Path,
    who: WalkFor,
    cancel: &dyn Fn() -> bool,
) -> io::Result<(u64, u64)> {
    let (parent, name) = CheckedDir::open_parent(path, Access::Read, who.gate())?;
    let stat = parent.stat_at(&name)?;
    match stat.kind {
        ItemKind::File => Ok((stat.len, 1)),
        ItemKind::Dir => {
            let dir = parent.child(&name, Access::Read)?;
            let mut total = (0, 1);
            size_of(&dir, cancel, 0, &mut total)?;
            Ok(total)
        }
        ItemKind::Link | ItemKind::Other => Ok((0, 1)),
    }
}

fn size_of(
    dir: &CheckedDir,
    cancel: &dyn Fn() -> bool,
    depth: usize,
    total: &mut (u64, u64),
) -> io::Result<()> {
    if depth > MAX_DEPTH {
        return Err(too_deep());
    }
    let Some(items) = items_of(dir, depth)? else {
        return Ok(());
    };
    for item in items {
        if cancel() {
            return Err(cancelled());
        }
        if shut(dir, &item, Access::Read).is_some() {
            continue;
        }
        total.1 += 1;
        match item.kind {
            ItemKind::File => total.0 += item.len,
            ItemKind::Dir => match dir.child(&item.name, Access::Read) {
                Ok(child) => size_of(&child, cancel, depth + 1, total)?,
                Err(error) if unreadable(&error) => {}
                Err(error) => return Err(error),
            },
            ItemKind::Link | ItemKind::Other => {}
        }
    }
    Ok(())
}
