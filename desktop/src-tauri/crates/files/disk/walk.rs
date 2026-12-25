use std::{
    ffi::OsStr,
    io,
    path::{Component, Path, PathBuf},
    time::SystemTime,
};

use super::checked::{CheckedDir, DirItem, Gate, ItemKind, Verdict};
use super::place::{copy_file, inside_itself, sits_in};
use crate::Access;

const MAX_DEPTH: usize = 512;
const LINK_OUTSIDE: &str = "Links that point outside the folder aren't copied.";
const SECRET: &str = "Secrets and keys aren't copied.";
const ODD_KIND: &str = "Only files, folders and links are copied.";
const SAME_NAME: &str = "This disk can't tell its name from another one in the same folder.";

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

/// What a copy left out, and why.
pub type Skipped = Vec<(PathBuf, String)>;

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
    error.kind() != io::ErrorKind::Interrupted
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

fn finish_dir(dir: &CheckedDir, mode: u32, modified: Option<SystemTime>) {
    let _ = dir.sys().set_mode(mode & 0o1777);
    if let Some(modified) = modified {
        let _ = dir.sys().set_modified(modified);
    }
}

struct Copier {
    gate: Gate,
    skipped: Skipped,
}

/// An item whose name the target disk takes for that of one already copied, as a disk that ignores
/// case does with README and readme. The first one is never touched for it.
fn clash(error: io::Error, name: &OsStr) -> io::Error {
    if error.kind() == io::ErrorKind::AlreadyExists {
        io::Error::other(format!("{}: {SAME_NAME}", name.to_string_lossy()))
    } else {
        error
    }
}

impl Copier {
    fn skip(&mut self, path: PathBuf, why: &str) {
        self.skipped.push((path, why.to_owned()));
    }

    fn dir(&mut self, source: &CheckedDir, target: &CheckedDir, depth: usize) -> io::Result<()> {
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
        for item in items {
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
                    target
                        .create_dir(&item.name)
                        .map_err(|error| clash(error, &item.name))?;
                    let made = target.child(&item.name, Access::Write)?;
                    self.dir(&inner, &made, depth + 1)?;
                    finish_dir(&made, item.mode, item.modified);
                }
                ItemKind::File => match copy_file(source, &item.name, target, &item.name) {
                    Ok(_) => {}
                    Err(error) if skippable(&error) => self.skip(from, &error.to_string()),
                    Err(error) => return Err(clash(error, &item.name)),
                },
                ItemKind::Link => {
                    let points = source.read_link(&item.name)?;
                    if self.gate == Gate::App || link_stays_inside(depth, &points) {
                        target
                            .sys()
                            .symlink(&points, &item.name, &from)
                            .map_err(|error| clash(error, &item.name))?;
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

pub fn copy_tree_checked(
    from: &Path,
    to_dir: &Path,
    to_name: &OsStr,
    who: WalkFor,
) -> io::Result<Skipped> {
    copy_tree_with(from, to_dir, to_name, who.gate())
}

pub(crate) fn copy_tree_with(
    from: &Path,
    to_dir: &Path,
    to_name: &OsStr,
    gate: Gate,
) -> io::Result<Skipped> {
    let (source_parent, name) = CheckedDir::open_parent(from, Access::Read, gate)?;
    let (target_parent, to_name) =
        CheckedDir::open_parent(&to_dir.join(to_name), Access::Write, gate)?;
    let stat = source_parent.stat_at(&name)?;
    let mut copy = Copier {
        gate,
        skipped: Skipped::new(),
    };
    match stat.kind {
        ItemKind::Dir => {
            let source = source_parent.child(&name, Access::Read)?;
            let into = target_parent.path().join(&to_name);
            if into.starts_with(source.path()) || sits_in(&target_parent, &source_parent, &name) {
                return Err(inside_itself(&name));
            }
            target_parent.create_dir(&to_name)?;
            let copied = target_parent
                .child(&to_name, Access::Write)
                .and_then(|target| {
                    copy.dir(&source, &target, 0)?;
                    finish_dir(&target, stat.mode, stat.modified);
                    Ok(())
                });
            if let Err(error) = copied {
                let _ = super::settle::discard_named(&target_parent, &to_name);
                return Err(error);
            }
        }
        ItemKind::File => {
            copy_file(&source_parent, &name, &target_parent, &to_name)?;
        }
        ItemKind::Link => {
            let points = source_parent.read_link(&name)?;
            let from_real = source_parent.path().join(&name);
            target_parent.sys().symlink(&points, &to_name, &from_real)?;
        }
        ItemKind::Other => return Err(io::Error::new(io::ErrorKind::InvalidInput, ODD_KIND)),
    }
    Ok(copy.skipped)
}
