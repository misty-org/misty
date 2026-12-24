//! What another device may ask of a computer that only that computer can do well: look at sizes, find
//! duplicates, compare folders, pack and unpack archives, sort a folder out and bring back an
//! earlier version of a file. The work is the same as for the person's own windows, but an answer
//! has to fit in one message, and the device names its work so that it can stop it. Nothing here
//! deletes for good: that stays with the person at this computer.
use std::path::{Path, PathBuf};

use ::files::{
    ops::{Callers, Kind, Op, OpContext},
    register_op,
};
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::{
    ops::{peer_op, whose, MOST_LIST_BYTES},
    work,
};
use crate::files::{
    archive_look::{self, ArchiveItem},
    arrange::{self, MergePolicy, Move, OrganizeBy, Period, Plan},
    asked_path, asked_paths, compress, display_name, failed, files_gate,
    info::{self, FileHead, SizePart},
    listing::io_text,
    power::{self, CompareRow, DuplicateGroup},
    progress,
    registered_ops::tracked,
    transfer::TransferJob,
    trash::{self, TrashedItem},
    versions::{self, Version},
};

const MOST_HEAD: u64 = 256 * 1024;
/// How many moves of a plan are sent to be looked at. All of them are counted.
const MOST_MOVES: usize = 200;

/// The start of a list that fits in one answer, and whether there was more.
pub(super) fn fit<T: Serialize>(mut items: Vec<T>, bytes: usize) -> (Vec<T>, bool) {
    let mut total = 0;
    let fits = items
        .iter()
        .take_while(|item| {
            total += serde_json::to_string(item).map_or(0, |text| text.len() + 1);
            total <= bytes
        })
        .count();
    let is_cut = fits < items.len();
    items.truncate(fits);
    (items, is_cut)
}

/// A device can name only its own work, whatever it calls it.
fn work_id(cx: &OpContext, work: &str) -> String {
    format!("{}:{work}", cx.caller.window())
}

fn named(cx: &OpContext, work: &str) -> OpContext {
    cx.clone().tracked(Some(work_id(cx, work)))
}

#[derive(Deserialize)]
struct WorkInput {
    work: String,
}

peer_op!(
    StopWork,
    "files.work_stop",
    Action,
    WorkInput,
    serde_json::Value,
    |input, cx| {
        progress::cancel(work_id(cx, &input.work));
        Ok(json!({}))
    }
);

#[derive(Deserialize)]
struct Nothing {}

/// A list that says when it was too long to be sent whole.
#[derive(Serialize)]
struct Cut<T> {
    items: Vec<T>,
    cut: bool,
}

impl<T: Serialize> From<Vec<T>> for Cut<T> {
    fn from(items: Vec<T>) -> Self {
        let (items, cut) = fit(items, MOST_LIST_BYTES);
        Self { items, cut }
    }
}

peer_op!(
    Trashed,
    "files.trashed",
    Query,
    Nothing,
    Cut<TrashedItem>,
    |_, _| {
        let items = trash::trashed_now();
        #[cfg(target_os = "macos")]
        let items = crate::files::finder_trash::with_found(items);
        Ok(items.into())
    }
);

#[derive(Deserialize)]
struct FolderWork {
    dir: String,
    work: String,
}

peer_op!(
    Duplicates,
    "files.duplicates",
    Query,
    FolderWork,
    Cut<DuplicateGroup>,
    |input, cx| {
        let dir = asked_path(&input.dir)?;
        tracked(&named(cx, &input.work), "Finding duplicates", move |op| {
            power::find_duplicates(&dir, op)
        })
        .map(Cut::from)
    }
);

#[derive(Deserialize)]
struct CompareWork {
    left: String,
    right: String,
    work: String,
}

peer_op!(
    Compare,
    "files.compare",
    Query,
    CompareWork,
    Cut<CompareRow>,
    |input, cx| {
        let left = asked_path(&input.left)?;
        let right = asked_path(&input.right)?;
        tracked(&named(cx, &input.work), "Comparing", move |op| {
            power::compare_folders(&left, &right, op)
        })
        .map(Cut::from)
    }
);

#[derive(Deserialize)]
struct PathWork {
    path: String,
    work: String,
}

peer_op!(
    SizeTree,
    "files.size_tree",
    Query,
    PathWork,
    Cut<SizePart>,
    |input, cx| {
        let path = asked_path(&input.path)?;
        tracked(&named(cx, &input.work), "Measuring sizes", move |op| {
            info::size_parts(&path, op)
        })
        .map(Cut::from)
    }
);

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PeerLook {
    items: Vec<ArchiveItem>,
    left_out: u64,
    cut: bool,
}

peer_op!(
    LookInside,
    "files.look_inside",
    Query,
    PathWork,
    PeerLook,
    |input, cx| {
        let archive = asked_path(&input.path)?;
        let look = tracked(&named(cx, &input.work), "Looking inside", move |op| {
            archive_look::look(&archive, &op.stop())
        })?;
        let (items, cut) = fit(look.items, MOST_LIST_BYTES);
        Ok(PeerLook {
            items,
            left_out: look.left_out,
            cut: cut || look.cut,
        })
    }
);

#[derive(Deserialize)]
struct HeadInsideInput {
    path: String,
    item: String,
    limit: u64,
}

peer_op!(
    HeadInside,
    "files.head_inside",
    Query,
    HeadInsideInput,
    FileHead,
    |input, _| {
        archive_look::head(
            &asked_path(&input.path)?,
            &input.item,
            input.limit.min(MOST_HEAD),
        )
    }
);

#[derive(Deserialize)]
struct ExtractInput {
    path: String,
    /// Some of what is in it, or everything.
    #[serde(default)]
    items: Option<Vec<String>>,
    work: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Extracted {
    created: String,
    left_out: u64,
}

peer_op!(
    Extract,
    "files.extract",
    Action,
    ExtractInput,
    Extracted,
    |input, cx| {
        let archive = asked_path(&input.path)?;
        tracked(&named(cx, &input.work), "Extracting", move |op| {
            let device = op.window().to_owned();
            let (folder, left_out) = match &input.items {
                Some(items) => compress::extract_some(&device, &archive, items, op)?,
                None => compress::extract(&device, &archive, op)?,
            };
            if input.items.is_none() {
                crate::sources_app::archives::restore_manifest(&folder);
            }
            Ok(Extracted {
                created: folder.display().to_string(),
                left_out,
            })
        })
    }
);

#[derive(Deserialize)]
struct CompressInput {
    paths: Vec<String>,
    work: String,
}

peer_op!(
    Compress,
    "files.compress",
    Action,
    CompressInput,
    String,
    |input, cx| {
        let sources = asked_paths(&input.paths)?;
        tracked(&named(cx, &input.work), "Compressing", move |op| {
            let device = op.window().to_owned();
            compress::compress(&device, &sources, op).map(|target| target.display().to_string())
        })
    }
);

#[derive(Clone, Deserialize)]
#[serde(tag = "how", rename_all = "lowercase")]
enum Arrange {
    Organize {
        dir: String,
        by: OrganizeBy,
        period: Period,
    },
    Flatten {
        dir: String,
    },
    Merge {
        path: String,
        into: String,
        policy: MergePolicy,
    },
}

impl Arrange {
    /// The plan, the folder it is about and what the job is called.
    fn plan(&self) -> Result<(Plan, PathBuf, String), String> {
        let told = |dir: &Path, plan: std::io::Result<Plan>| {
            plan.map_err(|error| failed(dir, io_text(&error)))
        };
        match self {
            Self::Organize { dir, by, period } => {
                let dir = asked_path(dir)?;
                let plan = told(&dir, arrange::organize_plan(&dir, *by, *period))?;
                let title = format!("Organize {}", display_name(&dir));
                Ok((plan, dir, title))
            }
            Self::Flatten { dir } => {
                let dir = asked_path(dir)?;
                let plan = told(&dir, arrange::flatten_plan(&dir))?;
                let title = format!("Flatten {}", display_name(&dir));
                Ok((plan, dir, title))
            }
            Self::Merge { path, into, policy } => {
                let (from, into) = (asked_path(path)?, asked_path(into)?);
                let plan = told(&from, arrange::merge_plan(&from, &into, *policy))?;
                let title = format!("Merge {}", display_name(&from));
                Ok((plan, into, title))
            }
        }
    }
}

/// The whole plan in a few letters, so that what is done is what the person looked at.
fn mark_of(plan: &Plan) -> String {
    let text = serde_json::to_string(plan).unwrap_or_default();
    blake3::hash(text.as_bytes()).to_hex().to_string()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PlanView {
    moves: Vec<Move>,
    /// How many there are, with those that aren't listed.
    count: usize,
    skipped: usize,
    trash_after: Vec<String>,
    mark: String,
}

peer_op!(
    ArrangePlan,
    "files.arrange_plan",
    Query,
    Arrange,
    PlanView,
    |input, _| {
        let (mut plan, _, _) = input.plan()?;
        let (mark, count) = (mark_of(&plan), plan.moves.len());
        plan.moves.truncate(MOST_MOVES);
        plan.trash_after.truncate(MOST_MOVES);
        Ok(PlanView {
            moves: plan.moves,
            count,
            skipped: plan.skipped.len(),
            trash_after: plan.trash_after,
            mark,
        })
    }
);

#[derive(Deserialize)]
struct ArrangeInput {
    #[serde(flatten)]
    arrange: Arrange,
    mark: String,
}

#[derive(Serialize)]
struct Started {
    job: String,
}

peer_op!(
    DoArrange,
    "files.arrange",
    Action,
    ArrangeInput,
    Started,
    |input, cx| {
        let (plan, dir, title) = input.arrange.plan()?;
        if mark_of(&plan) != input.mark {
            return Err("The folder changed since you looked. Look at the list again.".into());
        }
        let steps = arrange::steps_of(&plan)?;
        let trash_after = asked_paths(&plan.trash_after)?;
        let mut places = trash_after.clone();
        places.push(dir.clone());
        let job = TransferJob::planned(cx.caller.window(), title, dir, steps, trash_after);
        let ids = work::begin(whose(cx, places), vec![job])?;
        Ok(Started {
            job: ids.first().map(ToString::to_string).unwrap_or_default(),
        })
    }
);

#[derive(Deserialize)]
struct PathInput {
    path: String,
}

peer_op!(
    Versions,
    "files.versions",
    Query,
    PathInput,
    Vec<Version>,
    |input, _| {
        let path = asked_path(&input.path)?;
        files_gate::stat(&path).map_err(|error| failed(&path, io_text(&error)))?;
        Ok(versions::list(&path))
    }
);

#[derive(Deserialize)]
struct RestoreInput {
    path: String,
    id: i64,
}

peer_op!(
    RestoreVersion,
    "files.version_restore",
    Action,
    RestoreInput,
    serde_json::Value,
    |input, _| {
        // What is there now is kept as a version first, so this can be taken back the same way.
        versions::restore_for_files(&asked_path(&input.path)?, input.id, "person")?;
        Ok(json!({}))
    }
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_list_ends_before_it_is_too_large_and_says_so() {
        let names = vec!["aa".to_owned(), "bb".to_owned(), "cc".to_owned()];
        // Each takes four letters with its quotes, and one more for the comma.
        assert_eq!(fit(names.clone(), 15), (names.clone(), false));
        assert_eq!(fit(names.clone(), 14), (names[..2].to_vec(), true));
        assert_eq!(fit(names, 0), (Vec::new(), true));
    }

    #[test]
    fn a_device_names_only_its_own_work() {
        let (one, other) = (OpContext::peer("phone"), OpContext::peer("tablet"));
        assert_ne!(work_id(&one, "sizes-1"), work_id(&other, "sizes-1"));
        assert_eq!(named(&one, "sizes-1").op_id.unwrap(), "phone:sizes-1");
    }

    #[test]
    fn a_plan_that_changed_has_another_mark() {
        let mut plan = Plan::default();
        let was = mark_of(&plan);
        assert_eq!(mark_of(&plan), was);
        plan.skipped.push("/a".into());
        assert_ne!(mark_of(&plan), was);
    }

    #[test]
    fn an_arrangement_is_read_with_its_mark() {
        let read: ArrangeInput = serde_json::from_value(json!({
            "how": "merge", "path": "/a", "into": "/b", "policy": "keep-both", "mark": "m",
        }))
        .unwrap();
        assert!(matches!(read.arrange, Arrange::Merge { .. }));
        assert_eq!(read.mark, "m");
    }
}
