use std::collections::HashMap;
use std::path::{Path, PathBuf};

use misty_core::jobs::{Jobs, Kinds, Outcome};

use super::*;

fn scratch() -> tempfile::TempDir {
    tempfile::Builder::new()
        .prefix("misty-transfer-")
        .tempdir()
        .unwrap()
}

fn write(path: &Path, body: &str) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(path, body).unwrap();
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap()
}

async fn run(job: TransferJob) -> TransferResult {
    let mut kinds = Kinds::new();
    super::super::jobs::register(&mut kinds);
    let jobs = Jobs::in_memory(kinds, tokio::runtime::Handle::current(), 2).unwrap();
    jobs.start().unwrap();
    let id = jobs.dispatch(job).unwrap();
    match jobs.wait(id).await {
        Outcome::Completed(value) => serde_json::from_value(value).unwrap(),
        other => panic!("the transfer ended {other:?}"),
    }
}

fn job(op: TransferOp, window: &str, sources: Vec<PathBuf>, dir: &Path) -> TransferJob {
    TransferJob::new(op, window, sources, dir.to_path_buf(), HashMap::new())
}

fn answered(
    op: TransferOp,
    window: &str,
    sources: Vec<PathBuf>,
    dir: &Path,
    resolution: Resolution,
) -> TransferJob {
    let resolutions = sources
        .iter()
        .map(|source| (source.display().to_string(), resolution))
        .collect();
    TransferJob::new(op, window, sources, dir.to_path_buf(), resolutions)
}

#[tokio::test(flavor = "multi_thread")]
async fn copying_a_folder_keeps_the_original_and_every_file_inside() {
    let root = scratch();
    let from = root.path().join("Trip");
    write(&from.join("day1/beach.txt"), "sand");
    write(&from.join("notes.md"), "plan");
    let into = root.path().join("Backup");
    std::fs::create_dir_all(&into).unwrap();

    let result = run(job(
        TransferOp::Copy,
        "copy-folder",
        vec![from.clone()],
        &into,
    ))
    .await;

    assert!(result.failed.is_empty(), "{:?}", result.failed);
    assert_eq!(result.created.len(), 1);
    assert_eq!(read(&into.join("Trip/day1/beach.txt")), "sand");
    assert_eq!(read(&into.join("Trip/notes.md")), "plan");
    assert_eq!(read(&from.join("day1/beach.txt")), "sand");
}

#[tokio::test(flavor = "multi_thread")]
async fn moving_on_one_drive_renames_and_undo_puts_it_back() {
    let root = scratch();
    let file = root.path().join("draft.txt");
    write(&file, "words");
    let into = root.path().join("Done");
    std::fs::create_dir_all(&into).unwrap();
    let window = "move-undo";

    let result = run(job(TransferOp::Move, window, vec![file.clone()], &into)).await;

    assert!(result.failed.is_empty(), "{:?}", result.failed);
    assert!(!file.exists());
    assert_eq!(read(&into.join("draft.txt")), "words");
    assert_eq!(undo::state_of(window).undo.as_deref(), Some("Undo Move"));

    undo::step(window, true).unwrap();
    assert_eq!(read(&file), "words");
    assert!(!into.join("draft.txt").exists());
    assert_eq!(undo::state_of(window).redo.as_deref(), Some("Redo Move"));

    undo::step(window, false).unwrap();
    assert!(!file.exists());
    assert_eq!(read(&into.join("draft.txt")), "words");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_name_already_there_is_skipped_unless_answered() {
    let root = scratch();
    let file = root.path().join("a/report.txt");
    write(&file, "new");
    let into = root.path().join("b");
    write(&into.join("report.txt"), "old");

    let conflicts = conflicts(std::slice::from_ref(&file), &into).unwrap();
    assert_eq!(conflicts.len(), 1);
    assert_eq!(conflicts[0].source, file.display().to_string());
    assert_eq!(conflicts[0].existing.name, "report.txt");

    let result = run(job(TransferOp::Move, "skip", vec![file.clone()], &into)).await;
    assert!(result.created.is_empty());
    // It turned up after the person was asked, so they hear of it.
    assert_eq!(result.failed.len(), 1);
    assert_eq!(result.failed[0].path, file.display().to_string());
    assert_eq!(read(&file), "new");
    assert_eq!(read(&into.join("report.txt")), "old");

    let result = run(answered(
        TransferOp::Move,
        "skip",
        vec![file.clone()],
        &into,
        Resolution::Skip,
    ))
    .await;
    assert!(result.created.is_empty() && result.failed.is_empty());
    assert_eq!(read(&file), "new");
}

#[tokio::test(flavor = "multi_thread")]
async fn keep_both_lands_beside_what_was_there() {
    let root = scratch();
    let file = root.path().join("a/report.txt");
    write(&file, "new");
    let into = root.path().join("b");
    write(&into.join("report.txt"), "old");

    let result = run(answered(
        TransferOp::Copy,
        "keep-both",
        vec![file.clone()],
        &into,
        Resolution::KeepBoth,
    ))
    .await;

    assert!(result.failed.is_empty(), "{:?}", result.failed);
    assert_eq!(read(&into.join("report.txt")), "old");
    assert_eq!(read(&into.join("report 2.txt")), "new");
    assert_eq!(read(&file), "new");
}

#[tokio::test(flavor = "multi_thread")]
async fn copying_into_its_own_folder_makes_a_copy_beside_it() {
    let root = scratch();
    let file = root.path().join("photo.jpg");
    write(&file, "pixels");

    let copied = run(job(
        TransferOp::Copy,
        "beside",
        vec![file.clone()],
        root.path(),
    ))
    .await;
    assert!(copied.failed.is_empty(), "{:?}", copied.failed);
    assert_eq!(read(&root.path().join("photo copy.jpg")), "pixels");
    assert_eq!(read(&file), "pixels");

    run(job(
        TransferOp::Copy,
        "beside",
        vec![file.clone()],
        root.path(),
    ))
    .await;
    assert_eq!(read(&root.path().join("photo copy 2.jpg")), "pixels");

    let moved = run(job(
        TransferOp::Move,
        "beside",
        vec![file.clone()],
        root.path(),
    ))
    .await;
    assert!(moved.created.is_empty() && moved.failed.is_empty());
    assert_eq!(read(&file), "pixels");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_folder_never_goes_into_itself() {
    let root = scratch();
    let folder = root.path().join("Projects");
    write(&folder.join("a.txt"), "a");
    let inside = folder.join("Inner");
    std::fs::create_dir_all(&inside).unwrap();

    let result = run(job(
        TransferOp::Copy,
        "itself",
        vec![folder.clone()],
        &inside,
    ))
    .await;

    assert!(result.created.is_empty());
    assert_eq!(result.failed.len(), 1);
    assert_eq!(read(&folder.join("a.txt")), "a");
    assert!(!inside.join("Projects").exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_missing_item_fails_alone_and_the_rest_still_moves() {
    let root = scratch();
    let here = root.path().join("here.txt");
    write(&here, "here");
    let gone = root.path().join("gone.txt");
    let into = root.path().join("Into");
    std::fs::create_dir_all(&into).unwrap();

    let result = run(job(
        TransferOp::Move,
        "missing",
        vec![gone.clone(), here.clone()],
        &into,
    ))
    .await;

    assert_eq!(result.failed.len(), 1);
    assert_eq!(result.failed[0].path, gone.display().to_string());
    assert_eq!(result.created.len(), 1);
    assert_eq!(read(&into.join("here.txt")), "here");
}

#[tokio::test(flavor = "multi_thread")]
#[allow(clippy::await_holding_lock)]
async fn replacing_keeps_the_replaced_bytes_and_trashes_them() {
    let _serial = super::super::versions::tests::serial();
    let root = scratch();
    let file = root.path().join("a/plan.md");
    write(&file, "new plan");
    let into = root.path().join("b");
    let existing = into.join("plan.md");
    write(&existing, "old plan");

    let result = run(answered(
        TransferOp::Copy,
        "replace",
        vec![file.clone()],
        &into,
        Resolution::Replace,
    ))
    .await;

    assert!(result.failed.is_empty(), "{:?}", result.failed);
    assert_eq!(read(&existing), "new plan");
    assert_eq!(read(&file), "new plan");
    let kept = super::super::versions::list(&existing);
    assert!(
        kept.iter().any(|version| version.who == "files"),
        "the replaced bytes are a version: {kept:?}"
    );
    let trashed: Vec<_> = super::super::trash::trashed_now()
        .into_iter()
        .filter(|item| item.original_path == existing.display().to_string())
        .collect();
    assert_eq!(trashed.len(), 1, "the replaced file went to the Trash");
    assert_eq!(read(Path::new(&trashed[0].trashed_path)), "old plan");
    let ids: Vec<String> = trashed.into_iter().map(|item| item.id).collect();
    assert!(super::super::trash::delete_trashed_now(&ids).is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_planned_job_moves_into_folders_it_makes() {
    let root = scratch();
    let first = root.path().join("one.jpg");
    let second = root.path().join("two.pdf");
    write(&first, "1");
    write(&second, "2");
    let steps = vec![
        Step {
            source: first.clone(),
            name: "one.jpg".into(),
            how: How::Rename,
            replace: false,
            size: 0,
            dir: Some(root.path().join("Pictures")),
            identity: None,
        },
        Step {
            source: second.clone(),
            name: "two.pdf".into(),
            how: How::CopyThenRemove,
            replace: false,
            size: 1,
            dir: Some(root.path().join("Documents/2024")),
            identity: None,
        },
    ];
    let job = TransferJob::planned(
        "planned",
        "Organizing".into(),
        root.path().to_path_buf(),
        steps,
        Vec::new(),
    );
    assert_eq!(job.label(), "Organizing");

    let result = run(job).await;

    assert!(result.failed.is_empty(), "{:?}", result.failed);
    assert_eq!(read(&root.path().join("Pictures/one.jpg")), "1");
    assert_eq!(read(&root.path().join("Documents/2024/two.pdf")), "2");
    assert!(!first.exists() && !second.exists());
}

#[test]
fn labels_name_what_moves_and_where() {
    let dir = PathBuf::from("/x/Into");
    let one = job(TransferOp::Copy, "w", vec![PathBuf::from("/x/a.txt")], &dir);
    assert_eq!(one.label(), "Copying \u{201c}a.txt\u{201d} to Into");
    let many = job(
        TransferOp::Move,
        "w",
        vec![PathBuf::from("/x/a"), PathBuf::from("/x/b")],
        &dir,
    );
    assert_eq!(many.label(), "Moving 2 items to Into");
}
