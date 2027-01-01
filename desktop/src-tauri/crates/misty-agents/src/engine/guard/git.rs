//! What a Git command would lose. Everything is read through the library, so no program a repository names in its
//! settings is ever started here.

use std::path::{Path, PathBuf};

use git2::{BranchType, Oid, Repository, Status, StatusOptions};

pub struct Repo(Repository);

/// The work that changed since the last commit, as far as a command would throw it away.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Unsaved {
    /// What isn't added for the next commit. A plain checkout of a file loses only this.
    InFiles,
    /// That, and what is added already.
    All,
}

impl Repo {
    pub fn at(folder: &Path) -> Option<Self> {
        Repository::discover(folder).ok().map(Self)
    }

    /// A folder that is a repository itself, and not one inside another.
    pub fn of(folder: &Path) -> Option<Self> {
        Repository::open(folder).ok().map(Self)
    }

    pub fn root(&self) -> Option<&Path> {
        self.0.workdir()
    }

    pub fn alias(&self, name: &str) -> Option<String> {
        alias(&self.0.config().ok()?, name)
    }

    fn inside(&self, path: &Path) -> Option<String> {
        let root = std::path::absolute(self.0.workdir()?).ok()?;
        let real = crate::engine::providers::acp::client_policy::real_path;
        let (root, path) = (real(&root)?, real(path)?);
        let inside = path.strip_prefix(root).ok()?;
        Some(inside.to_string_lossy().into_owned())
    }

    fn statuses(
        &self,
        paths: &[PathBuf],
        options: &mut StatusOptions,
        wanted: impl Fn(Status) -> bool,
    ) -> Result<Vec<String>, git2::Error> {
        let only: Vec<String> = paths.iter().filter_map(|path| self.inside(path)).collect();
        if !paths.is_empty() && only.is_empty() {
            return Ok(Vec::new());
        }
        // Matched here and not by the library, which would read a name such as `[id].ts` as a pattern.
        let within = |path: &str| {
            only.is_empty()
                || only
                    .iter()
                    .any(|only| only.is_empty() || Path::new(path).starts_with(only))
        };
        options.update_index(false).exclude_submodules(true);
        let found = self.0.statuses(Some(options))?;
        Ok(found
            .iter()
            .filter(|entry| wanted(entry.status()))
            .filter_map(|entry| Some(entry.path()?.to_owned()))
            .filter(|path| within(path))
            .collect())
    }

    /// Files Git follows, with changes no commit has.
    pub fn unsaved(&self, paths: &[PathBuf], which: Unsaved) -> Result<Vec<String>, git2::Error> {
        let mut lost = Status::WT_MODIFIED | Status::WT_TYPECHANGE | Status::CONFLICTED;
        if which == Unsaved::All {
            lost |= Status::INDEX_NEW | Status::INDEX_MODIFIED | Status::INDEX_TYPECHANGE;
            lost |= Status::INDEX_RENAMED;
        }
        let mut options = StatusOptions::new();
        options.include_untracked(false).include_ignored(false);
        self.statuses(paths, &mut options, |status| status.intersects(lost))
    }

    /// Files Git doesn't follow, which nothing brings back.
    pub fn unfollowed(
        &self,
        paths: &[PathBuf],
        new: bool,
        ignored: bool,
    ) -> Result<Vec<String>, git2::Error> {
        let mut options = StatusOptions::new();
        options
            .include_untracked(new)
            .recurse_untracked_dirs(false)
            .include_ignored(ignored)
            .recurse_ignored_dirs(false);
        self.statuses(paths, &mut options, |status| {
            status.intersects(Status::WT_NEW | Status::IGNORED)
        })
    }

    fn commit(&self, name: &str) -> Option<Oid> {
        let found = self.0.revparse_single(name).ok()?;
        Some(found.peel_to_commit().ok()?.id())
    }

    pub fn names_commit(&self, name: &str) -> bool {
        self.commit(name).is_some()
    }

    pub fn has(&self, reference: &str) -> bool {
        self.0.find_reference(reference).is_ok()
    }

    /// The branch that is checked out.
    pub fn branch(&self) -> Option<String> {
        let head = self.0.head().ok()?;
        head.is_branch()
            .then(|| head.shorthand().map(str::to_owned))?
    }

    /// How many commits only `name` leads to, when it goes away or moves to `to`.
    pub fn only_on(&self, name: &str, to: Option<&str>) -> Result<usize, git2::Error> {
        let tip = match self.0.find_reference(name) {
            Ok(found) => found.peel_to_commit()?.id(),
            Err(_) => return Ok(0),
        };
        let gone = self.0.find_reference(name)?.name().map(str::to_owned);
        let head_is_gone = self
            .0
            .head()
            .ok()
            .and_then(|head| Some(head.name()? == gone.as_deref()?));
        let mut walk = self.0.revwalk()?;
        walk.push(tip)?;
        for other in self.0.references()?.flatten() {
            if other.name() == gone.as_deref() || other.name() == Some("refs/stash") {
                continue;
            }
            if let Ok(commit) = other.peel_to_commit() {
                walk.hide(commit.id())?;
            }
        }
        if head_is_gone != Some(true) {
            if let Ok(commit) = self.0.head().and_then(|head| head.peel_to_commit()) {
                walk.hide(commit.id())?;
            }
        }
        if let Some(to) = to.and_then(|to| self.commit(to)) {
            walk.hide(to)?;
        }
        Ok(walk.take(1_000).count())
    }

    /// The same for the checked-out branch.
    pub fn only_here(&self, to: Option<&str>) -> Result<usize, git2::Error> {
        match self
            .0
            .head()
            .ok()
            .and_then(|head| Some(head.name()?.to_owned()))
        {
            Some(head) if head != "HEAD" => self.only_on(&head, to),
            _ => Ok(0),
        }
    }

    /// Commits that are on no other computer's branch this repository knows.
    pub fn never_sent(&self) -> Result<usize, git2::Error> {
        let mut walk = self.0.revwalk()?;
        walk.push_glob("refs/heads/*")?;
        for branch in self.0.branches(Some(BranchType::Remote))?.flatten() {
            if let Ok(commit) = branch.0.get().peel_to_commit() {
                walk.hide(commit.id())?;
            }
        }
        Ok(walk.take(1_000).count())
    }
}

fn alias(config: &git2::Config, name: &str) -> Option<String> {
    config
        .get_string(&format!("alias.{name}"))
        .ok()
        .filter(|text| !text.trim().is_empty())
}

/// An alias of the person's own settings, for a folder that is no repository.
pub fn own_alias(name: &str) -> Option<String> {
    alias(&git2::Config::open_default().ok()?, name)
}
