//! The person's Files operations, each named once in Misty's one registry (`misty_core::files::ops`): listing,
//! info, making, renaming, copying, arranging and undoing. The Files page reaches all of them
//! through the one `files_op` command, by name. They serve the person's own windows, and a few
//! the person's other devices too, after the checks in `remote/mod.rs`; agents have their own
//! versions in `agent_tools.rs`, behind their own gate.
use std::path::PathBuf;

use misty_core::files::{
    disk::walk::{tree_size_checked, WalkFor},
    ops::{Callers, Kind, Op, OpContext},
    register_op,
};
use serde::{Deserialize, Serialize};

use super::arrange::{MergePolicy, OrganizeBy, Period, Plan};
use super::entry::{FileEntry, FinderTag};
use super::info::{FileHead, FileInfo, FolderSize, SizePart};
use super::listing::{io_text, list_folder, Listing};
use super::places::{FreeSpace, Speed};
use super::power::{CompareRow, DuplicateGroup, RenamePreview, RenameRule};
use super::transfer::{Conflict, Failure, TransferResult};
use super::trash::TrashedItem;
use super::undo::UndoState;
use super::{asked_path, asked_paths, blocking, failed, person_window};

#[derive(Deserialize, ts_rs::TS)]
pub struct ListInput {
    path: String,
    #[serde(default)]
    hidden: bool,
}

pub struct List;

impl Op for List {
    const NAME: &'static str = "files.list";
    const KIND: Kind = Kind::Query;
    const CALLERS: Callers = Callers::PERSON;
    type Input = ListInput;
    type Output = Listing;

    fn call(input: ListInput, _: &OpContext) -> Result<Listing, String> {
        let dir = asked_path(&input.path)?;
        let entries =
            list_folder(&dir, input.hidden).map_err(|error| failed(&dir, io_text(&error)))?;
        Ok(Listing {
            path: input.path,
            entries,
        })
    }
}

register_op!(List);

#[derive(Deserialize, ts_rs::TS)]
pub struct PathInput {
    path: String,
}

pub struct Info;

impl Op for Info {
    const NAME: &'static str = "files.info";
    const KIND: Kind = Kind::Query;
    const CALLERS: Callers = Callers::PERSON_AND_PEER;
    type Input = PathInput;
    type Output = FileInfo;

    fn call(input: PathInput, _: &OpContext) -> Result<FileInfo, String> {
        super::info::info(&asked_path(&input.path)?)
    }
}

register_op!(Info);

#[derive(Deserialize, ts_rs::TS)]
pub struct HeadInput {
    path: String,
    #[ts(type = "number")]
    limit: u64,
}

pub struct ReadHead;

impl Op for ReadHead {
    const NAME: &'static str = "files.read_head";
    const KIND: Kind = Kind::Query;
    const CALLERS: Callers = Callers::PERSON;
    type Input = HeadInput;
    type Output = FileHead;

    fn call(input: HeadInput, _: &OpContext) -> Result<FileHead, String> {
        super::info::read_head(&asked_path(&input.path)?, input.limit)
    }
}

register_op!(ReadHead);

#[derive(Deserialize, ts_rs::TS)]
pub struct MakeInput {
    dir: String,
    name: String,
}

pub struct CreateFolder;

impl Op for CreateFolder {
    const NAME: &'static str = "files.create_folder";
    const KIND: Kind = Kind::Action;
    const CALLERS: Callers = Callers::PERSON_AND_PEER;
    type Input = MakeInput;
    type Output = FileEntry;

    fn call(input: MakeInput, cx: &OpContext) -> Result<FileEntry, String> {
        let dir = asked_path(&input.dir)?;
        super::ops::create(cx.caller.window(), &dir, &input.name, true)
    }
}

register_op!(CreateFolder);

pub struct CreateFile;

impl Op for CreateFile {
    const NAME: &'static str = "files.create_file";
    const KIND: Kind = Kind::Action;
    const CALLERS: Callers = Callers::PERSON;
    type Input = MakeInput;
    type Output = FileEntry;

    fn call(input: MakeInput, cx: &OpContext) -> Result<FileEntry, String> {
        let dir = asked_path(&input.dir)?;
        super::ops::create(cx.caller.window(), &dir, &input.name, false)
    }
}

register_op!(CreateFile);

#[derive(Deserialize, ts_rs::TS)]
pub struct RenameInput {
    path: String,
    name: String,
}

pub struct Rename;

impl Op for Rename {
    const NAME: &'static str = "files.rename";
    const KIND: Kind = Kind::Action;
    const CALLERS: Callers = Callers::PERSON_AND_PEER;
    type Input = RenameInput;
    type Output = FileEntry;

    fn call(input: RenameInput, cx: &OpContext) -> Result<FileEntry, String> {
        let path = asked_path(&input.path)?;
        super::ops::rename(cx.caller.window(), &path, &input.name)
    }
}

register_op!(Rename);

#[derive(Deserialize, ts_rs::TS)]
pub struct PathsInput {
    paths: Vec<String>,
}

pub struct Duplicate;

impl Op for Duplicate {
    const NAME: &'static str = "files.duplicate";
    const KIND: Kind = Kind::Action;
    const CALLERS: Callers = Callers::PERSON;
    type Input = PathsInput;
    type Output = Vec<String>;

    fn call(input: PathsInput, cx: &OpContext) -> Result<Vec<String>, String> {
        let paths: Vec<PathBuf> = asked_paths(&input.paths)?;
        super::ops::duplicate(cx.caller.window(), &paths)
    }
}

register_op!(Duplicate);

#[derive(Deserialize, ts_rs::TS)]
pub struct NoInput {}

#[derive(Deserialize, ts_rs::TS)]
pub struct IdsInput {
    ids: Vec<String>,
}

#[derive(Deserialize, ts_rs::TS)]
pub struct ConflictsInput {
    sources: Vec<String>,
    dir: String,
}

#[derive(Deserialize, ts_rs::TS)]
pub struct RenameManyInput {
    paths: Vec<String>,
    rule: RenameRule,
}

#[derive(Deserialize, ts_rs::TS)]
pub struct TagsInput {
    paths: Vec<String>,
    tags: Vec<FinderTag>,
}

#[derive(Deserialize, ts_rs::TS)]
pub struct NameInput {
    name: String,
}

#[derive(Deserialize, ts_rs::TS)]
pub struct StarInput {
    paths: Vec<String>,
    on: bool,
}

macro_rules! op {
    ($ty:ident, $name:literal, $kind:ident, $input:ty, $output:ty, |$i:ident, $cx:ident| $body:expr) => {
        op!(PERSON, $ty, $name, $kind, $input, $output, |$i, $cx| $body);
    };
    ($callers:ident, $ty:ident, $name:literal, $kind:ident, $input:ty, $output:ty, |$i:ident, $cx:ident| $body:expr) => {
        pub struct $ty;

        impl Op for $ty {
            const NAME: &'static str = $name;
            const KIND: Kind = Kind::$kind;
            const CALLERS: Callers = Callers::$callers;
            type Input = $input;
            type Output = $output;

            #[allow(unused_variables)]
            fn call($i: $input, $cx: &OpContext) -> Result<$output, String> {
                $body
            }
        }

        register_op!($ty);
    };
}

op!(
    PERSON_AND_PEER,
    Conflicts,
    "files.conflicts",
    Query,
    ConflictsInput,
    Vec<Conflict>,
    |input, cx| {
        super::transfer::conflicts(&asked_paths(&input.sources)?, &asked_path(&input.dir)?)
    }
);

op!(
    PERSON_AND_PEER,
    Checksum,
    "files.checksum",
    Query,
    PathInput,
    String,
    |input, cx| super::power::checksum(&asked_path(&input.path)?)
);

op!(
    PERSON_AND_PEER,
    MediaOp,
    "files.media",
    Query,
    PathInput,
    Option<misty_core::sources::media::Media>,
    |input, cx| {
        let path = asked_path(&input.path)?;
        super::arrange::media_of(&path).map_err(|error| failed(&path, io_text(&error)))
    }
);

op!(
    MakeLink,
    "files.make_link",
    Action,
    PathInput,
    String,
    |input, cx| super::power::make_link(cx.caller.window(), &asked_path(&input.path)?)
);

op!(
    PERSON_AND_PEER,
    RenamePreviewOp,
    "files.rename_preview",
    Query,
    RenameManyInput,
    Vec<RenamePreview>,
    |input, cx| super::power::rename_preview(&asked_paths(&input.paths)?, &input.rule)
);

op!(
    PERSON_AND_PEER,
    RenameMany,
    "files.rename_many",
    Action,
    RenameManyInput,
    TransferResult,
    |input, cx| {
        super::power::rename_many(cx.caller.window(), &asked_paths(&input.paths)?, &input.rule)
    }
);

op!(
    SetTags,
    "files.set_tags",
    Action,
    TagsInput,
    (),
    |input, cx| super::tags::set_tags(&asked_paths(&input.paths)?, &input.tags)
);

op!(
    Tagged,
    "files.tagged",
    Query,
    NameInput,
    Vec<FileEntry>,
    |input, cx| super::tags::tagged(&input.name)
);

op!(
    Trash,
    "files.trash",
    Action,
    PathsInput,
    Vec<TrashedItem>,
    |input, cx| super::trash::trash_now(cx.caller.window(), &asked_paths(&input.paths)?)
);

op!(
    Trashed,
    "files.trashed",
    Query,
    NoInput,
    Vec<TrashedItem>,
    |input, cx| {
        let noted = super::trash::trashed_now();
        #[cfg(target_os = "macos")]
        let noted = super::finder_trash::with_found(noted);
        Ok(noted)
    }
);

op!(
    PutBack,
    "files.put_back",
    Action,
    IdsInput,
    TransferResult,
    |input, cx| Ok(super::trash::put_back_for(&input.ids, WalkFor::Files).0)
);

op!(
    DeleteTrashed,
    "files.delete_trashed",
    Action,
    IdsInput,
    Vec<Failure>,
    |input, cx| Ok(super::trash::delete_trashed_now(&input.ids))
);

op!(
    Starred,
    "files.starred",
    Query,
    NoInput,
    Vec<FileEntry>,
    |input, cx| super::starred::starred()
);

op!(Star, "files.star", Action, StarInput, (), |input, cx| {
    super::starred::star(&asked_paths(&input.paths)?, input.on)
});

op!(
    Recent,
    "files.recent",
    Query,
    NoInput,
    Vec<FileEntry>,
    |input, cx| super::starred::recent()
);

op!(
    NoteRecent,
    "files.note_recent",
    Action,
    PathInput,
    (),
    |input, cx| super::starred::note_recent_now(&asked_path(&input.path)?)
);

pub(super) fn tracked<T: Send + 'static>(
    cx: &OpContext,
    label: &'static str,
    work: impl FnOnce(&mut super::progress::Op) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let app = super::app()?;
    let op_id = cx.op_id.clone().unwrap_or_else(super::runtime::new_op_id);
    let mut op = super::progress::Op::start(app, cx.caller.window(), &op_id, label, 0);
    let queue = crate::background::jobs()?;
    tauri::async_runtime::block_on(queue.run_now(
        "files.op",
        label,
        misty_core::jobs::Priority::High,
        move |_| work(&mut op),
    ))
}

#[derive(Deserialize, ts_rs::TS)]
pub struct DirInput {
    dir: String,
}

#[derive(Deserialize, ts_rs::TS)]
pub struct CompareInput {
    left: String,
    right: String,
}

op!(
    FolderSizeOp,
    "files.folder_size",
    Query,
    PathInput,
    FolderSize,
    |input, cx| {
        let path = asked_path(&input.path)?;
        tracked(cx, "Calculating size", move |op| {
            let stop = op.stop();
            tree_size_checked(&path, WalkFor::Files, &|| stop.stopped())
                .map(|(bytes, items)| FolderSize {
                    bytes,
                    items: items.saturating_sub(1),
                })
                .map_err(|error| failed(&path, io_text(&error)))
        })
    }
);

op!(
    Duplicates,
    "files.duplicates",
    Query,
    DirInput,
    Vec<DuplicateGroup>,
    |input, cx| {
        let dir = asked_path(&input.dir)?;
        tracked(cx, "Finding duplicates", move |op| {
            super::power::find_duplicates(&dir, op)
        })
    }
);

op!(
    Compare,
    "files.compare",
    Query,
    CompareInput,
    Vec<CompareRow>,
    |input, cx| {
        let left = asked_path(&input.left)?;
        let right = asked_path(&input.right)?;
        tracked(cx, "Comparing", move |op| {
            super::power::compare_folders(&left, &right, op)
        })
    }
);

/// What deleting for good left behind. `cancelled` says it stopped part way.
#[derive(Debug, Serialize, ts_rs::TS)]
pub struct Deleted {
    failed: Vec<Failure>,
    cancelled: bool,
}

op!(
    DeleteNow,
    "files.delete_now",
    Action,
    PathsInput,
    Deleted,
    |input, cx| {
        let paths = asked_paths(&input.paths)?;
        tracked(cx, "Deleting", move |op| {
            let stop = op.stop();
            let (failed, cancelled) = super::trash::delete_now(&paths, &|| stop.stopped());
            Ok(Deleted { failed, cancelled })
        })
    }
);

op!(
    Extract,
    "files.extract",
    Action,
    PathInput,
    String,
    |input, cx| {
        let archive = asked_path(&input.path)?;
        tracked(cx, "Extracting", move |op| {
            let window = op.window().to_owned();
            let (folder, left_out) = super::compress::extract(&window, &archive, op)?;
            crate::sources_app::archives::restore_manifest(&folder);
            unpacked(&folder, left_out)
        })
    }
);

pub(super) fn unpacked(folder: &std::path::Path, left_out: u64) -> Result<String, String> {
    match left_out {
        0 => Ok(folder.display().to_string()),
        1 => Err("1 item in it couldn't be unpacked. The rest is there.".into()),
        many => Err(format!(
            "{many} items in it couldn't be unpacked. The rest is there."
        )),
    }
}

op!(
    Compress,
    "files.compress",
    Action,
    PathsInput,
    String,
    |input, cx| {
        let sources = asked_paths(&input.paths)?;
        tracked(cx, "Compressing", move |op| {
            let window = op.window().to_owned();
            super::compress::compress(&window, &sources, op)
                .map(|target| target.display().to_string())
        })
    }
);

op!(
    PERSON_AND_PEER,
    FreeSpaceOp,
    "files.free_space",
    Query,
    PathInput,
    FreeSpace,
    |input, cx| {
        let path = asked_path(&input.path)?;
        super::places::free_space(&path).map_err(|error| failed(&path, io_text(&error)))
    }
);

op!(
    UndoStateOp,
    "files.undo_state",
    Query,
    NoInput,
    UndoState,
    |input, cx| Ok(super::undo::state_of(cx.caller.window()))
);

op!(
    Undo,
    "files.undo",
    Action,
    NoInput,
    UndoState,
    |input, cx| super::undo::step(cx.caller.window(), true)
);

op!(
    Redo,
    "files.redo",
    Action,
    NoInput,
    UndoState,
    |input, cx| super::undo::step(cx.caller.window(), false)
);

#[derive(Deserialize, ts_rs::TS)]
pub struct OrganizeInput {
    dir: String,
    by: OrganizeBy,
    period: Period,
}

#[derive(Deserialize, ts_rs::TS)]
pub struct MergeInput {
    from: String,
    into: String,
    policy: MergePolicy,
}

#[derive(Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct AttributesInput {
    path: String,
    #[ts(optional)]
    mode: Option<u32>,
    #[ts(optional, type = "number")]
    modified_ms: Option<i64>,
    #[ts(optional)]
    hidden: Option<bool>,
}

op!(
    OrganizePlan,
    "files.organize_plan",
    Query,
    OrganizeInput,
    Plan,
    |input, cx| {
        let dir = asked_path(&input.dir)?;
        super::arrange::organize_plan(&dir, input.by, input.period)
            .map_err(|error| failed(&dir, io_text(&error)))
    }
);

op!(
    FlattenPlan,
    "files.flatten_plan",
    Query,
    DirInput,
    Plan,
    |input, cx| {
        let dir = asked_path(&input.dir)?;
        super::arrange::flatten_plan(&dir).map_err(|error| failed(&dir, io_text(&error)))
    }
);

op!(
    MergePlan,
    "files.merge_plan",
    Query,
    MergeInput,
    Plan,
    |input, cx| {
        let from = asked_path(&input.from)?;
        let into = asked_path(&input.into)?;
        super::arrange::merge_plan(&from, &into, input.policy)
            .map_err(|error| failed(&from, io_text(&error)))
    }
);

op!(
    SetAttributes,
    "files.set_attributes",
    Action,
    AttributesInput,
    FileEntry,
    |input, cx| {
        let path = asked_path(&input.path)?;
        super::arrange::set_attributes(
            cx.caller.window(),
            &path,
            input.mode,
            input.modified_ms,
            input.hidden,
        )
    }
);

op!(
    SizeTree,
    "files.size_tree",
    Query,
    PathInput,
    Vec<SizePart>,
    |input, cx| {
        let path = asked_path(&input.path)?;
        tracked(cx, "Measuring sizes", move |op| {
            super::info::size_parts(&path, op)
        })
    }
);

#[derive(Deserialize, ts_rs::TS)]
pub struct CollectionInput {
    kind: String,
}

op!(
    Collection,
    "files.collection",
    Query,
    CollectionInput,
    Vec<FileEntry>,
    |input, cx| super::places::collection(&input.kind)
);

op!(
    SpeedTest,
    "files.speed_test",
    Query,
    PathInput,
    Speed,
    |input, cx| {
        let path = asked_path(&input.path)?;
        tracked(cx, "Testing speed", move |op| {
            super::places::speed_test(&path, op)
        })
    }
);

#[path = "registered_ops_more.rs"]
mod more;

#[tauri::command]
pub async fn files_op<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    name: String,
    input: serde_json::Value,
    op_id: Option<String>,
) -> Result<serde_json::Value, String> {
    person_window(&webview)?;
    let window = webview.label().to_owned();
    blocking(move || {
        misty_core::files::ops::call(&name, input, &OpContext::person(&window).tracked(op_id))
    })
    .await
}

#[cfg(test)]
#[path = "registered_ops_types.rs"]
mod types;

#[cfg(test)]
#[path = "registered_ops_tests.rs"]
mod call_tests;
