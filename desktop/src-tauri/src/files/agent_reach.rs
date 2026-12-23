//! What an agent may do at a path: its own chat folder, the folders the person gave it, the ones
//! they closed to it, and the ones they let one run use. The answer nearest to the item counts.
use std::{
    cell::OnceCell,
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
};

use ::files::{
    disk::{settle, walk, CheckedDir, ItemKind},
    Access,
};
use rusqlite::Connection;

use super::agent_access::{self, identity_of, Refusal};
use super::agent_authorize::inside;
use crate::agents::file_grants::{self, Grant};

/// How many items are looked at for a closed folder that was renamed inside another one.
const LOOKED_AT_MOST: usize = 200_000;

/// A folder one run may use, until it ends. Never written down.
struct Once {
    run: String,
    agent: String,
    root: PathBuf,
    access: Access,
}

static ONCE: Mutex<Vec<Once>> = Mutex::new(Vec::new());

fn once() -> std::sync::MutexGuard<'static, Vec<Once>> {
    ONCE.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn allow_once(run: &str, agent: &str, root: &Path, access: Access) {
    once().push(Once {
        run: run.to_owned(),
        agent: agent.to_owned(),
        root: root.to_path_buf(),
        access,
    });
}

pub(crate) fn end_once(run: &str) {
    once().retain(|kept| kept.run != run);
}

/// Takes back what an agent's runs may still use of a folder, when the person takes back its answer.
pub(crate) fn forget_once(agent: &str, root: &Path) {
    once().retain(|kept| kept.agent != agent || !inside(&kept.root, root));
}

pub(crate) enum Standing {
    Open {
        grant: Option<String>,
    },
    /// `folder` is where the closed folder is now.
    Closed {
        refusal: Refusal,
        folder: PathBuf,
    },
    Outside,
}

pub(crate) struct Reach {
    chat: Option<PathBuf>,
    grants: Vec<Grant>,
    refusals: Vec<Refusal>,
    once: Vec<(PathBuf, Access)>,
    /// The closed folders that aren't where they were closed. Only these have to be looked for.
    moved: OnceCell<Vec<String>>,
}

fn depth(path: &Path) -> usize {
    path.components().count()
}

/// The folder at or above `path` that a no is about, when there is one.
fn closed_at(refusal: &Refusal, path: &Path, above: &[(PathBuf, String)]) -> Option<PathBuf> {
    if inside(path, &refusal.root) {
        return Some(refusal.root.clone());
    }
    let identity = refusal.identity.as_deref()?;
    above
        .iter()
        .find(|(_, held)| held == identity)
        .map(|(folder, _)| folder.clone())
}

impl Reach {
    pub(crate) fn load(
        connection: &Connection,
        agent: &str,
        run: &str,
        chat: Option<PathBuf>,
    ) -> Result<Self, String> {
        Ok(Self {
            chat,
            grants: file_grants::live_on(connection, agent)?,
            refusals: agent_access::refusals(connection, agent, None)?,
            once: once()
                .iter()
                .filter(|kept| kept.run == run && kept.agent == agent)
                .map(|kept| (kept.root.clone(), kept.access))
                .collect(),
            moved: OnceCell::new(),
        })
    }

    /// `path` is a real path, with every link followed.
    pub(crate) fn standing(&self, path: &Path, access: Access) -> Standing {
        let chat = self
            .chat
            .iter()
            .filter(|folder| inside(path, folder))
            .map(|folder| (depth(folder), None));
        let given = self
            .grants
            .iter()
            .filter(|grant| grant.holds(path))
            .filter(|grant| access == Access::Read || grant.caps.writes())
            .map(|grant| (depth(&grant.root), Some(grant.id.clone())));
        let once = self
            .once
            .iter()
            .filter(|(root, _)| inside(path, root))
            .filter(|(_, held)| access == Access::Read || *held == Access::Write)
            .map(|(root, _)| (depth(root), None));
        let open = chat
            .chain(given)
            .chain(once)
            .max_by_key(|(depth, _)| *depth);
        let closed = self.nearest_closed(path, access);
        match (open, closed) {
            (Some((open, _)), Some((refusal, folder))) if depth(&folder) >= open => {
                Standing::Closed { refusal, folder }
            }
            (Some((_, grant)), _) => Standing::Open { grant },
            (None, Some((refusal, folder))) => Standing::Closed { refusal, folder },
            (None, None) => Standing::Outside,
        }
    }

    fn nearest_closed(&self, path: &Path, access: Access) -> Option<(Refusal, PathBuf)> {
        let closing: Vec<&Refusal> = self
            .refusals
            .iter()
            .filter(|refusal| refusal.closes(access))
            .collect();
        if closing.is_empty() {
            return None;
        }
        let above: Vec<(PathBuf, String)> = if self.moved().is_empty() {
            Vec::new()
        } else {
            path.ancestors()
                .filter_map(|folder| Some((folder.to_path_buf(), identity_of(folder)?)))
                .collect()
        };
        closing
            .into_iter()
            .filter_map(|refusal| Some((refusal.clone(), closed_at(refusal, path, &above)?)))
            .max_by_key(|(_, folder)| depth(folder))
    }

    fn moved(&self) -> &[String] {
        self.moved.get_or_init(|| {
            self.refusals
                .iter()
                .filter_map(|refusal| {
                    let identity = refusal.identity.clone()?;
                    (identity_of(&refusal.root).as_ref() != Some(&identity)).then_some(identity)
                })
                .collect()
        })
    }

    /// A closed folder somewhere inside `path`, for a change or a copy that takes all of it.
    pub(crate) fn closed_within(
        &self,
        path: &Path,
        access: Access,
    ) -> Result<Option<PathBuf>, String> {
        let mut moved = Vec::new();
        for refusal in self.refusals.iter().filter(|held| held.closes(access)) {
            let gone = matches!(::files::disk::agent_finds_folder(&refusal.root), Ok(None));
            if refusal.root != path && inside(&refusal.root, path) && !gone {
                return Ok(Some(refusal.root.clone()));
            }
            if let Some(identity) = &refusal.identity {
                if identity_of(&refusal.root).as_ref() != Some(identity) {
                    moved.push(identity.clone());
                }
            }
        }
        if moved.is_empty() || ::files::disk::agent_finds_folder(path).ok().flatten() != Some(true)
        {
            return Ok(None);
        }
        let (mut seen, mut found) = (0, None);
        let mut look = |step: walk::WalkStep<'_>| {
            seen += 1;
            if step.item.kind != ItemKind::Dir {
                return Ok(walk::WalkFlow::Continue);
            }
            let here = settle::identity_at(step.dir, &step.item.name)?;
            if here.is_some_and(|here| moved.contains(&here)) {
                found = Some(step.dir.path().join(&step.item.name));
            }
            Ok(if found.is_some() || seen > LOOKED_AT_MOST {
                walk::WalkFlow::Stop
            } else {
                walk::WalkFlow::Continue
            })
        };
        ::files::disk::without_agent_shut(|| {
            walk::walk(path, Access::Read, walk::WalkFor::Agent, &mut look)
        })
        .map_err(|error| super::failed(path, error))?;
        if found.is_none() && seen > LOOKED_AT_MOST {
            return Err(format!(
                "{} holds too much to look through for folders the person closed to you. Take a \
smaller folder. Nothing was done.",
                super::display_name(path)
            ));
        }
        Ok(found)
    }

    pub(crate) fn closed_folders(&self) -> ClosedFolders {
        ClosedFolders(
            self.refusals
                .iter()
                .filter(|refusal| refusal.closes(Access::Read))
                .cloned()
                .collect(),
        )
    }
}

/// The folders a search or a listing goes past.
#[derive(Default)]
pub(crate) struct ClosedFolders(Vec<Refusal>);

impl ClosedFolders {
    pub(crate) fn hold(&self, dir: &CheckedDir, name: &std::ffi::OsStr) -> bool {
        if self.0.is_empty() {
            return false;
        }
        let path = dir.path().join(name);
        let identity = settle::identity_at(dir, name).ok().flatten();
        self.0.iter().any(|refusal| {
            refusal.root == path || (identity.is_some() && refusal.identity == identity)
        })
    }
}

#[cfg(all(test, unix))]
#[path = "agent_reach_tests.rs"]
mod tests;
