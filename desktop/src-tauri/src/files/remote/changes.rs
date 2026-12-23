//! Changes another device asks for that may go only partly right. The person's own windows hear the
//! first thing that went wrong (`registered_ops.rs`), but another device keeps its own Undo list, so
//! it is told what was done and what failed, each by itself.
use std::path::Path;

use ::files::{
    disk::{settle::stamp, walk::WalkFor},
    ops::{Callers, Kind, Op, OpContext},
    register_op,
};
use serde::{Deserialize, Deserializer, Serialize};

use super::ops::peer_op;
use crate::files::{
    asked_path, asked_paths,
    ops::duplicate_each,
    transfer::Failure,
    trash::{self, TrashedItem},
};

const CHANGED: &str = "It changed since, so it was left where it is.";
const UNKNOWN: &str = "Misty can't tell whether it changed since, so it was left where it is.";

/// What an item is now, with every name, size, date and link in it, in a few letters. Two that are
/// the same mean that nothing in it changed. None when that can't be told.
pub(super) fn mark_of(path: &Path) -> Option<String> {
    let stamp = stamp(path, WalkFor::Files, true).ok()?;
    let mark = blake3::hash(format!("{stamp:?}").as_bytes());
    Some(mark.to_hex().to_string())
}

/// Puts an item in the Trash only while it still has its mark.
pub(super) fn trash_if_same(path: &Path, mark: Option<&str>) -> (Vec<TrashedItem>, Vec<Failure>) {
    if mark.is_none() || mark_of(path).as_deref() != mark {
        let why = if mark.is_some() { CHANGED } else { UNKNOWN };
        let failure = Failure {
            code: Some("changed".to_owned()),
            ..Failure::new(path, why)
        };
        return (Vec::new(), vec![failure]);
    }
    trash::trash_for(&[path.to_path_buf()], WalkFor::Files)
}

#[derive(Deserialize)]
struct PathsInput {
    paths: Vec<String>,
}

#[derive(Serialize)]
struct Marked {
    path: String,
    mark: Option<String>,
}

peer_op!(
    Marks,
    "files.marks",
    Query,
    PathsInput,
    Vec<Marked>,
    |input, _| {
        input
            .paths
            .into_iter()
            .map(|path| {
                let mark = mark_of(&asked_path(&path)?);
                Ok(Marked { path, mark })
            })
            .collect()
    }
);

/// A mark that is null is not the same as none: nothing is that.
fn given<'de, D: Deserializer<'de>>(from: D) -> Result<Option<Option<String>>, D::Error> {
    Option::deserialize(from).map(Some)
}

#[derive(Deserialize)]
struct TrashInput {
    paths: Vec<String>,
    #[serde(default, deserialize_with = "given")]
    mark: Option<Option<String>>,
}

#[derive(Serialize)]
struct Trashing {
    trashed: Vec<TrashedItem>,
    failed: Vec<Failure>,
}

peer_op!(
    Trash,
    "files.trash",
    Action,
    TrashInput,
    Trashing,
    |input, _| {
        let paths = asked_paths(&input.paths)?;
        let (trashed, failed) = match (&input.mark, paths.as_slice()) {
            (None, paths) => trash::trash_for(paths, WalkFor::Files),
            (Some(mark), [path]) => trash_if_same(path, mark.as_deref()),
            (Some(_), _) => {
                return Err("Only one item at a time can be expected to be the same.".into())
            }
        };
        Ok(Trashing { trashed, failed })
    }
);

#[derive(Serialize)]
struct Duplicated {
    created: Vec<String>,
    failed: Vec<Failure>,
}

peer_op!(
    Duplicate,
    "files.duplicate",
    Action,
    PathsInput,
    Duplicated,
    |input, _| {
        let (made, failed) = duplicate_each(&asked_paths(&input.paths)?);
        Ok(Duplicated {
            created: made.iter().map(|path| path.display().to_string()).collect(),
            failed,
        })
    }
);

/// What came of putting items back. An id that is neither `back` nor `gone` can be tried again.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct PuttingBack {
    /// Where those that are back are now.
    pub(super) created: Vec<String>,
    pub(super) back: Vec<String>,
    /// These aren't in the Trash any more, or are something else by now.
    pub(super) gone: Vec<String>,
    pub(super) failed: Vec<Failure>,
}

pub(super) fn put_back(ids: &[String]) -> PuttingBack {
    let mut all = PuttingBack::default();
    for id in trash::parents_first(ids) {
        let (result, left) = trash::put_back_for(std::slice::from_ref(id), WalkFor::Files);
        if !result.created.is_empty() {
            all.back.push(id.clone());
        } else if left.is_empty() || !trash::can_put_back(id) {
            all.gone.push(id.clone());
        }
        all.created.extend(result.created);
        all.failed.extend(result.failed);
    }
    all
}

#[derive(Deserialize)]
struct PutBackInput {
    ids: Vec<String>,
}

peer_op!(
    PutBack,
    "files.put_back",
    Action,
    PutBackInput,
    PuttingBack,
    |input, _| Ok(put_back(&input.ids))
);
