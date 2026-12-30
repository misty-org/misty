//! The promises `transfer.rs` makes about never losing a file, each held to in a temporary folder.
use std::collections::HashMap;
use std::os::unix::fs::{symlink, MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::time::{Duration, UNIX_EPOCH};

use misty_core::jobs::{JobId, Jobs, Kinds, Outcome, Status};

use super::*;

const NAME: &str = "Cafe\u{301} \u{1f389}.app";

struct Scratch {
    _dir: tempfile::TempDir,
    root: PathBuf,
}

fn scratch() -> Scratch {
    let dir = tempfile::Builder::new()
        .prefix("misty-safety-")
        .tempdir()
        .unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    std::fs::create_dir_all(root.join("into")).unwrap();
    Scratch { _dir: dir, root }
}

fn write(path: &Path, body: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, body).unwrap();
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap()
}

fn mode(path: &Path, mode: u32) {
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}

/// Every name in a folder, so anything half made shows.
fn names(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

fn queue() -> Jobs {
    let mut kinds = Kinds::new();
    super::super::jobs::register(&mut kinds);
    let jobs = Jobs::in_memory(kinds, tokio::runtime::Handle::current(), 2).unwrap();
    jobs.start().unwrap();
    jobs
}

async fn run(job: TransferJob) -> TransferResult {
    let jobs = queue();
    let id = jobs.dispatch(job).unwrap();
    match jobs.wait(id).await {
        Outcome::Completed(value) => serde_json::from_value(value).unwrap(),
        other => panic!("the transfer ended {other:?}"),
    }
}

fn replacing(op: TransferOp, source: &Path, dir: &Path) -> TransferJob {
    let answers = HashMap::from([(source.display().to_string(), Resolution::Replace)]);
    TransferJob::new(
        op,
        "safety",
        vec![source.to_path_buf()],
        dir.to_path_buf(),
        answers,
    )
}

/// A move to another drive, carried out on the one there is.
fn across(source: &Path, dir: &Path) -> TransferJob {
    let step = Step {
        source: source.to_path_buf(),
        name: source.file_name().unwrap().to_owned(),
        how: How::CopyThenRemove,
        replace: false,
        size: 0,
        dir: None,
        identity: None,
    };
    TransferJob::planned(
        "safety",
        "Moving".into(),
        dir.to_path_buf(),
        vec![step],
        Vec::new(),
    )
}

#[cfg(target_os = "macos")]
fn xattr(path: &Path, name: &str) -> String {
    let read = Command::new("/usr/bin/xattr")
        .args(["-px", "-s", name])
        .arg(path)
        .output()
        .unwrap();
    assert!(read.status.success(), "{name} on {}", path.display());
    String::from_utf8(read.stdout).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
#[allow(clippy::await_holding_lock)]
async fn replace_keeps_the_old_item_until_the_new_one_is_whole() {
    let _serial = super::super::versions::tests::serial();
    let scratch = scratch();
    let (file, there) = (
        scratch.root.join("from/plan.md"),
        scratch.root.join("into/plan.md"),
    );
    write(&file, "new");
    write(&there, "old");
    let mut job = replacing(TransferOp::Copy, &file, &scratch.root.join("into"));
    job.before_landing = Some(|source, held| {
        assert_eq!(read(&held.with_file_name("plan.md")), "old");
        assert_eq!(read(held), read(source));
    });
    let result = run(job).await;
    assert!(result.failed.is_empty(), "{:?}", result.failed);
    assert_eq!(read(&there), "new");
    assert_eq!(names(&scratch.root.join("into")), ["plan.md"]);
    let old: Vec<_> = super::super::trash::trashed_now()
        .into_iter()
        .filter(|item| item.original_path == there.display().to_string())
        .collect();
    assert_eq!(old.len(), 1);
    assert_eq!(read(Path::new(&old[0].trashed_path)), "old");
}

#[tokio::test(flavor = "multi_thread")]
#[allow(clippy::await_holding_lock)]
async fn a_replace_that_cannot_finish_leaves_the_old_item() {
    let _serial = super::super::versions::tests::serial();
    let scratch = scratch();
    let into = scratch.root.join("into");
    let folder = scratch.root.join("from/Trip");
    write(&folder.join("a.txt"), "new");
    write(&folder.join("shut.txt"), "secret");
    mode(&folder.join("shut.txt"), 0o000);
    write(&into.join("Trip/a.txt"), "old");
    let result = run(replacing(TransferOp::Copy, &folder, &into)).await;
    assert!(result.created.is_empty() && !result.failed.is_empty());
    assert_eq!(read(&into.join("Trip/a.txt")), "old");
    assert_eq!(names(&into), ["Trip"]);

    // The new one is lost at the last moment, when the old one is already in the Trash.
    let file = scratch.root.join("from/plan.md");
    write(&file, "new");
    write(&into.join("plan.md"), "old");
    let mut job = replacing(TransferOp::Copy, &file, &into);
    job.before_landing = Some(|_, held| std::fs::remove_file(held).unwrap());
    let result = run(job).await;
    assert_eq!(result.failed.len(), 1);
    assert_eq!(read(&into.join("plan.md")), "old");
    assert_eq!(read(&file), "new");
}

#[cfg(target_os = "macos")]
#[tokio::test(flavor = "multi_thread")]
async fn a_copy_keeps_mode_dates_attributes_and_tags() {
    let scratch = scratch();
    let folder = scratch.root.join("from").join(NAME);
    let file = folder.join("Contents/run.sh");
    write(&file, "echo");
    write(&folder.join(".env"), "KEY=1");
    symlink("Contents/run.sh", folder.join("inside")).unwrap();
    symlink("nowhere/at all", folder.join("dangling")).unwrap();
    for path in [&file, &folder] {
        let set = Command::new("/usr/bin/xattr")
            .args(["-w", "com.example.note", "kept"])
            .arg(path)
            .status()
            .unwrap();
        assert!(set.success());
    }
    let tag = super::super::entry::FinderTag {
        name: "Red".into(),
        color: 6,
    };
    super::super::tags::set_tags(&[file.clone(), folder.clone()], &[tag]).unwrap();
    let long_ago = UNIX_EPOCH + Duration::from_secs(1_000_000_000);
    for path in [&file, &folder] {
        std::fs::File::open(path)
            .unwrap()
            .set_modified(long_ago)
            .unwrap();
    }
    mode(&file, 0o551);
    mode(&folder, 0o750);

    let into = scratch.root.join("into");
    let result = run(TransferJob::new(
        TransferOp::Copy,
        "safety",
        vec![folder.clone()],
        into.clone(),
        HashMap::new(),
    ))
    .await;
    assert!(result.failed.is_empty(), "{:?}", result.failed);
    assert_eq!(names(&into), [NAME], "the name keeps its own spelling");
    let made = into.join(NAME);
    for inside in ["", "Contents/run.sh"] {
        let (from, to) = (folder.join(inside), made.join(inside));
        let (was, now) = (from.metadata().unwrap(), to.metadata().unwrap());
        assert_eq!(was.mode(), now.mode(), "{inside}");
        assert_eq!(was.modified().unwrap(), now.modified().unwrap(), "{inside}");
        assert_eq!(was.created().unwrap(), now.created().unwrap(), "{inside}");
        for name in ["com.example.note", "com.apple.metadata:_kMDItemUserTags"] {
            assert_eq!(xattr(&from, name), xattr(&to, name), "{inside} {name}");
        }
    }
    assert_eq!(read(&made.join(".env")), "KEY=1");
    let points = |name| std::fs::read_link(made.join(name)).unwrap();
    assert_eq!(points("inside"), Path::new("Contents/run.sh"));
    assert_eq!(points("dangling"), Path::new("nowhere/at all"));
    assert_eq!(read(&file), "echo");
}

#[test]
fn a_stopped_or_failed_copy_leaves_nothing() {
    let scratch = scratch();
    let into = scratch.root.join("into");
    let folder = scratch.root.join("from/Trip");
    for n in 0..5 {
        write(&folder.join(format!("{n}.txt")), "some words");
    }
    let mut seen = 0;
    let names_for = || std::iter::once(OsString::from("Trip"));
    let stopped = copy_whole(&folder, &into, names_for(), &mut |_, _| {
        seen += 1;
        seen < 3
    });
    assert!(files_gate::is_cancel(&stopped.unwrap_err()));
    assert!(names(&into).is_empty());

    mode(&folder.join("3.txt"), 0o000);
    assert!(copy_whole(&folder, &into, names_for(), &mut |_, _| true).is_err());
    assert!(names(&into).is_empty());
}

static PAUSES: Mutex<Option<(Jobs, JobId)>> = Mutex::new(None);

#[tokio::test(flavor = "multi_thread")]
#[allow(clippy::await_holding_lock)]
async fn cancelling_a_paused_copy_clears_what_it_had_made() {
    let scratch = scratch();
    let into = scratch.root.join("into");
    let (one, two) = (scratch.root.join("one.txt"), scratch.root.join("two.txt"));
    write(&one, "1");
    write(&two, "2");
    let jobs = queue();
    let mut job = TransferJob::new(
        TransferOp::Copy,
        "safety-pause",
        vec![one, two.clone()],
        into.clone(),
        HashMap::new(),
    );
    job.before_landing = Some(|_, _| {
        if let Some((jobs, id)) = PAUSES.lock().unwrap().take() {
            jobs.pause(id).unwrap();
        }
    });
    let part = into.join(format!(".misty-{}-1.part", job.mark));
    let id = JobId::new();
    *PAUSES.lock().unwrap() = Some((jobs.clone(), id));
    jobs.dispatch_as(id, job).unwrap();
    let status = || {
        let rows = jobs.list(5).unwrap();
        rows.iter().find(|row| row.id == id).unwrap().status
    };
    for _ in 0..500 {
        if status() == Status::Paused {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(status(), Status::Paused);
    write(&part, "half of tw");
    jobs.cancel(id).unwrap();
    assert!(matches!(jobs.wait(id).await, Outcome::Cancelled));
    assert_eq!(names(&into), ["one.txt"], "what was whole stays");
    assert_eq!(read(&two), "2");
    let undo = undo::state_of("safety-pause").undo;
    assert_eq!(undo.as_deref(), Some("Undo Copy"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_move_across_drives_takes_everything_and_then_the_original_goes() {
    let scratch = scratch();
    let into = scratch.root.join("into");
    let folder = scratch.root.join("from").join(NAME);
    write(&folder.join("Contents/a.txt"), "a");
    symlink("Contents/a.txt", folder.join("link")).unwrap();
    write(&folder.join("locked.txt"), "read only");
    mode(&folder.join("locked.txt"), 0o444);
    let mut job = across(&folder, &into);
    job.before_landing = Some(|source, held| {
        assert_eq!(read(&source.join("Contents/a.txt")), "a");
        assert_eq!(read(&held.join("Contents/a.txt")), "a");
    });
    let result = run(job).await;
    assert!(result.failed.is_empty(), "{:?}", result.failed);
    assert!(folder.symlink_metadata().is_err());
    let made = into.join(NAME);
    assert_eq!(read(&made.join("link")), "a");
    assert_eq!(
        std::fs::read_link(made.join("link")).unwrap(),
        Path::new("Contents/a.txt")
    );
    let locked = made.join("locked.txt").metadata().unwrap();
    assert_eq!(locked.mode() & 0o777, 0o444);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_move_across_drives_never_removes_what_was_not_copied() {
    let scratch = scratch();
    let into = scratch.root.join("into");

    let shut = scratch.root.join("from/Shut");
    write(&shut.join("a.txt"), "a");
    write(&shut.join("shut.txt"), "s");
    mode(&shut.join("shut.txt"), 0o000);
    let result = run(across(&shut, &into)).await;
    assert!(!result.failed.is_empty());
    assert_eq!(names(&shut), ["a.txt", "shut.txt"], "all of it stays");

    // Written to while it was being moved: the newer words and the new file are nowhere else.
    let busy = scratch.root.join("from/Busy");
    write(&busy.join("a.txt"), "a");
    write(&busy.join("b.txt"), "b");
    let mut job = across(&busy, &into);
    job.before_landing = Some(|source, _| {
        std::fs::write(source.join("a.txt"), "newer words").unwrap();
        std::fs::write(source.join("c.txt"), "c").unwrap();
    });
    let result = run(job).await;
    assert!(!result.failed.is_empty());
    assert_eq!(read(&busy.join("a.txt")), "newer words");
    assert_eq!(read(&busy.join("c.txt")), "c");
    assert_eq!(read(&into.join("Busy/b.txt")), "b");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_folder_never_goes_into_itself_however_it_is_spelled() {
    let scratch = scratch();
    let folder = scratch.root.join("Projects");
    write(&folder.join("Inner/a.txt"), "a");
    let mut into = vec![folder.join("Inner"), folder.clone()];
    if scratch.root.join("PROJECTS").exists() {
        into.push(scratch.root.join("PROJECTS/inner"));
    }
    symlink(&folder, scratch.root.join("way-in")).unwrap();
    into.push(scratch.root.join("way-in/Inner"));
    for dir in into {
        for op in [TransferOp::Copy, TransferOp::Move] {
            let sources = vec![folder.clone()];
            let job = TransferJob::new(op, "safety", sources, dir.clone(), HashMap::new());
            let jobs = queue();
            let id = jobs.dispatch(job).unwrap();
            if let Outcome::Completed(value) = jobs.wait(id).await {
                let result: TransferResult = serde_json::from_value(value).unwrap();
                assert!(result.created.is_empty(), "{}", dir.display());
                assert_eq!(result.failed.len(), 1);
            }
            assert_eq!(names(&folder), ["Inner"]);
            assert_eq!(names(&folder.join("Inner")), ["a.txt"]);
        }
    }
}

fn trashed_from(path: &Path) -> Vec<String> {
    let path = path.display().to_string();
    super::super::trash::trashed_now()
        .into_iter()
        .filter(|item| item.original_path == path)
        .map(|item| read(Path::new(&item.trashed_path)))
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
#[allow(clippy::await_holding_lock)]
async fn a_replacing_move_done_twice_after_a_crash_keeps_what_it_moved() {
    let _serial = super::super::versions::tests::serial();
    let scratch = scratch();
    let into = scratch.root.join("into");
    let mut steps = Vec::new();
    for name in ["one.txt", "two.txt"] {
        let source = scratch.root.join("from").join(name);
        write(&source, "moved");
        write(&into.join(name), "old");
        steps.push(Step {
            identity: settle::identity(&source, WalkFor::Files).unwrap(),
            source,
            name: name.into(),
            how: How::Rename,
            replace: true,
            size: 0,
            dir: None,
        });
    }
    // The first was moved, but Misty stopped before it could note that.
    std::fs::remove_file(into.join("one.txt")).unwrap();
    std::fs::rename(&steps[0].source, into.join("one.txt")).unwrap();
    let job = TransferJob::planned("safety", "Moving".into(), into.clone(), steps, Vec::new());
    let result = run(job).await;
    assert!(result.failed.is_empty(), "{:?}", result.failed);
    assert_eq!(result.created.len(), 2);
    assert_eq!(names(&into), ["one.txt", "two.txt"]);
    assert_eq!(read(&into.join("one.txt")), "moved");
    assert_eq!(read(&into.join("two.txt")), "moved");
    assert!(trashed_from(&into.join("one.txt")).is_empty());
    assert_eq!(trashed_from(&into.join("two.txt")), ["old"]);
}

#[tokio::test(flavor = "multi_thread")]
#[allow(clippy::await_holding_lock)]
async fn a_replacing_move_whose_original_is_gone_leaves_what_is_there() {
    let _serial = super::super::versions::tests::serial();
    let scratch = scratch();
    let into = scratch.root.join("into");
    write(&into.join("plan.md"), "someone else's");
    let mut step = across(&scratch.root.join("plan.md"), &into).steps.remove(0);
    step.how = How::Rename;
    step.replace = true;
    let steps = vec![step];
    let job = TransferJob::planned("safety", "Moving".into(), into.clone(), steps, Vec::new());
    let result = run(job).await;
    assert_eq!(result.failed.len(), 1);
    assert_eq!(names(&into), ["plan.md"]);
    assert_eq!(read(&into.join("plan.md")), "someone else's");
    assert!(trashed_from(&into.join("plan.md")).is_empty());
}

#[tokio::test(flavor = "multi_thread")]
#[allow(clippy::await_holding_lock)]
async fn two_items_replacing_one_name_both_stay() {
    let _serial = super::super::versions::tests::serial();
    let scratch = scratch();
    let into = scratch.root.join("into");
    let sources = [
        scratch.root.join("a/Notes.txt"),
        scratch.root.join("b/notes.txt"),
    ];
    write(&sources[0], "a");
    write(&sources[1], "b");
    write(&into.join("notes.txt"), "old");
    let answers = sources
        .iter()
        .map(|source| (source.display().to_string(), Resolution::Replace))
        .collect();
    let job = TransferJob::new(
        TransferOp::Copy,
        "safety",
        sources.to_vec(),
        into.clone(),
        answers,
    );
    let result = run(job).await;
    assert!(result.failed.is_empty(), "{:?}", result.failed);
    let mut now: Vec<String> = names(&into)
        .iter()
        .map(|name| read(&into.join(name)))
        .collect();
    now.sort();
    assert_eq!(now, ["a", "b"]);
}

/// Work of another part of Misty that goes on until it is stopped.
#[derive(serde::Serialize, serde::Deserialize)]
struct Other;

impl misty_core::jobs::Job for Other {
    const KIND: &'static str = "tests.other";

    fn label(&self) -> String {
        "Other".into()
    }

    fn run<'a>(
        &'a mut self,
        cx: &'a misty_core::jobs::JobContext,
    ) -> misty_core::jobs::JobFuture<'a> {
        Box::pin(async move {
            loop {
                cx.check()?;
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn closing_the_computer_to_files_stops_its_work() {
    let scratch = scratch();
    let file = scratch.root.join("a.txt");
    write(&file, "a");
    let mut kinds = Kinds::new();
    super::super::jobs::register(&mut kinds);
    kinds.add::<Other>();
    let jobs = Jobs::in_memory(kinds, tokio::runtime::Handle::current(), 1).unwrap();
    // It has the only place, so the copy can't be done before it is stopped.
    let other = jobs.dispatch(Other).unwrap();
    let into = scratch.root.join("into");
    let job = TransferJob::new(
        TransferOp::Copy,
        "safety",
        vec![file],
        into.clone(),
        HashMap::new(),
    );
    let id = jobs.dispatch(job).unwrap();
    super::super::jobs::stop_all(&jobs);
    assert!(matches!(jobs.wait(id).await, Outcome::Cancelled));
    assert!(names(&into).is_empty());
    // Work that isn't Files' goes on.
    let status = jobs.get(other).unwrap().unwrap().status;
    assert!(!status.finished(), "{status:?}");
    jobs.cancel(other).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
#[allow(clippy::await_holding_lock)]
async fn undo_brings_back_what_a_copy_replaced() {
    let _serial = super::super::versions::tests::serial();
    let scratch = scratch();
    let into = scratch.root.join("into");
    let source = scratch.root.join("from/plan.md");
    write(&source, "new");
    write(&into.join("plan.md"), "old");
    let mut job = replacing(TransferOp::Copy, &source, &into);
    job.window = format!("safety-{}", uuid::Uuid::new_v4());
    let window = job.window.clone();
    assert!(run(job).await.failed.is_empty());
    assert_eq!(read(&into.join("plan.md")), "new");
    undo::step(&window, true).unwrap();
    assert_eq!(names(&into), ["plan.md"]);
    assert_eq!(read(&into.join("plan.md")), "old");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_move_isnt_called_done_while_its_drive_is_away() {
    let scratch = scratch();
    let into = scratch.root.join("into");
    write(&into.join("plan.md"), "landed");
    for (folder_there, failures) in [(false, 1), (true, 0)] {
        if folder_there {
            std::fs::create_dir_all(scratch.root.join("drive")).unwrap();
        }
        let mut job = across(&scratch.root.join("drive/plan.md"), &into);
        job.phase = Phase::Landed {
            path: into.join("plan.md"),
        };
        let result = run(job).await;
        assert_eq!(result.failed.len(), failures, "{:?}", result.failed);
        assert_eq!(read(&into.join("plan.md")), "landed");
    }
}
