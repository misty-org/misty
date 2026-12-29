//! What a move or a replacement must never lose, between this computer and storage and from one
//! storage to another.
use std::path::Path;

use misty_core::jobs::{Jobs, Kinds, Outcome};

use super::super::testing::{far_place, scratch, webdav, webdav_where, Kept};
use super::*;

async fn run(
    direction: Direction,
    op: TransferOp,
    answers: &[(&str, Resolution)],
) -> TransferResult {
    let mut kinds = Kinds::new();
    crate::files::jobs::register(&mut kinds);
    let jobs = Jobs::in_memory(kinds, tokio::runtime::Handle::current(), 2).unwrap();
    jobs.start().unwrap();
    let answers = answers
        .iter()
        .map(|(path, answer)| ((*path).to_owned(), *answer))
        .collect();
    let job = SourceTransferJob::with(direction, op, Some(answers), "test").unwrap();
    let id = jobs.dispatch(job).unwrap();
    match jobs.wait(id).await {
        Outcome::Completed(value) => serde_json::from_value(value).unwrap(),
        other => panic!("the transfer ended {other:?}"),
    }
}

fn put(kept: &Kept, files: &[(&str, Option<&[u8]>)]) {
    let mut kept = kept.lock().unwrap();
    for (path, bytes) in files {
        kept.insert((*path).to_owned(), bytes.map(<[u8]>::to_vec));
    }
}

fn read(kept: &Kept, path: &str) -> Option<Vec<u8>> {
    kept.lock().unwrap().get(path).cloned().flatten()
}

/// Every name there that isn't in `.trash`.
fn names(kept: &Kept) -> Vec<String> {
    let kept = kept.lock().unwrap();
    kept.keys()
        .filter(|path| !path.is_empty() && !path.starts_with(".trash"))
        .cloned()
        .collect()
}

fn thrown_away(kept: &Kept) -> Vec<Vec<u8>> {
    let kept = kept.lock().unwrap();
    kept.iter()
        .filter(|(path, _)| path.starts_with(".trash/"))
        .filter_map(|(_, bytes)| bytes.clone())
        .collect()
}

fn names_here(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

fn between(from: &Source, paths: &[&str], to: &Source, folder: &str) -> Direction {
    Direction::Between {
        source: from.id.0.clone(),
        paths: paths.iter().map(|path| (*path).to_owned()).collect(),
        to: to.id.0.clone(),
        folder: folder.to_owned(),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_move_between_storages_arrives_whole_before_the_original_goes() {
    let ((one, here), (two, there)) = (webdav().await, webdav().await);
    let from = far_place("Move from", &one.origin);
    let to = far_place("Move to", &two.origin);
    put(
        &here,
        &[
            ("trip", None),
            ("trip/a.jpg", Some(b"aaa")),
            ("trip/day", None),
            ("trip/day/b.jpg", Some(b"")),
            ("stays.txt", Some(b"mine")),
        ],
    );
    put(&there, &[("in", None)]);
    let result = run(between(&from, &["trip"], &to, "in"), TransferOp::Move, &[]).await;
    assert!(result.failed.is_empty(), "{:?}", result.failed);
    assert_eq!(result.created, ["in/trip"]);
    assert_eq!(read(&there, "in/trip/a.jpg").unwrap(), b"aaa");
    assert_eq!(read(&there, "in/trip/day/b.jpg").unwrap(), b"");
    assert_eq!(names(&here), ["stays.txt"]);
    assert_eq!(
        names(&there),
        [
            "in",
            "in/trip",
            "in/trip/a.jpg",
            "in/trip/day",
            "in/trip/day/b.jpg"
        ]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_move_that_misses_a_file_keeps_the_whole_original() {
    let ((one, here), (two, there)) = (webdav().await, webdav().await);
    let from = far_place("Partly from", &one.origin);
    let to = far_place("Partly to", &two.origin);
    let files: [(&str, Option<&[u8]>); 5] = [
        ("trip", None),
        ("trip/a.jpg", Some(b"aaa")),
        ("trip/unreadable", Some(b"secret")),
        ("restless", Some(b"one")),
        ("trip/day", None),
    ];
    put(&here, &files);
    let before = names(&here);
    let result = run(
        between(&from, &["trip", "restless"], &to, ""),
        TransferOp::Move,
        &[],
    )
    .await;
    assert_eq!(names(&here), before);
    assert_eq!(read(&there, "trip/a.jpg").unwrap(), b"aaa");
    // One that changed while it was read didn't arrive at all.
    assert_eq!(names(&there), ["trip", "trip/a.jpg", "trip/day"]);
    let told: Vec<_> = result
        .failed
        .iter()
        .map(|item| item.path.as_str())
        .collect();
    assert_eq!(told, ["trip/unreadable", "trip", "restless"]);
}

/// Two files and two folders whose names differ only in capitals.
const TWINS: [(&str, Option<&[u8]>); 7] = [
    ("trip", None),
    ("trip/A.txt", Some(b"one")),
    ("trip/a.txt", Some(b"other")),
    ("trip/Day", None),
    ("trip/Day/x.txt", Some(b"big")),
    ("trip/day", None),
    ("trip/day/y.txt", Some(b"small")),
];

#[tokio::test(flavor = "multi_thread")]
async fn names_a_storage_takes_for_one_never_cost_a_file() {
    let ((one, here), (two, there)) = (webdav().await, webdav_where(true).await);
    let from = far_place("Twins from", &one.origin);
    let to = far_place("Twins to", &two.origin);
    put(&here, &TWINS);
    let before = names(&here);
    let result = run(between(&from, &["trip"], &to, ""), TransferOp::Move, &[]).await;
    assert_eq!(names(&here), before);
    // The first of each two is there as it was, and nothing of the other is in its place.
    for path in names(&there) {
        assert_eq!(read(&there, &path), read(&here, &path), "{path}");
    }
    assert_eq!(names(&there).len(), 4, "{:?}", names(&there));
    let said = result
        .failed
        .iter()
        .filter(|item| item.error.contains("has the same name there"));
    assert_eq!(said.count(), 2, "{:?}", result.failed);
}

#[tokio::test(flavor = "multi_thread")]
async fn names_a_storage_tells_apart_all_arrive() {
    let ((one, here), (two, there)) = (webdav().await, webdav().await);
    let from = far_place("Apart from", &one.origin);
    let to = far_place("Apart to", &two.origin);
    put(&here, &TWINS);
    let before = names(&here);
    let result = run(between(&from, &["trip"], &to, ""), TransferOp::Move, &[]).await;
    assert!(result.failed.is_empty(), "{:?}", result.failed);
    assert_eq!(names(&there), before);
    assert!(names(&here).is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn names_this_disk_takes_for_one_keep_the_originals() {
    let (fake, kept) = webdav().await;
    let place = far_place("Twins down", &fake.origin);
    put(&kept, &TWINS);
    let before = names(&kept);
    let dir = scratch("misty-source-twins-");
    let result = run(
        Direction::Download {
            source: place.id.0.clone(),
            paths: vec!["trip".into()],
            dir: dir.display().to_string(),
        },
        TransferOp::Move,
        &[],
    )
    .await;
    let landed = dir.join("trip");
    let (upper, lower) = (landed.join("A.txt"), landed.join("a.txt"));
    let both = names_here(&landed).len() == 4;
    if both {
        // A disk that tells them apart, as most are on Linux.
        assert!(result.failed.is_empty() && names(&kept).is_empty());
        assert_eq!(std::fs::read(upper).unwrap(), b"one");
        assert_eq!(std::fs::read(lower).unwrap(), b"other");
    } else {
        assert_eq!(names_here(&landed).len(), 2);
        assert_eq!(names(&kept), before);
        assert!(!result.failed.is_empty());
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_name_that_is_taken_is_only_replaced_when_the_person_said_so() {
    for op in [TransferOp::Copy, TransferOp::Move] {
        for inside in [true, false] {
            let (one, here) = webdav().await;
            let (two, other) = webdav().await;
            let from = far_place("Asked from", &one.origin);
            let (to, there) = if inside {
                (from.clone(), here.clone())
            } else {
                (far_place("Asked to", &two.origin), other)
            };
            let picked = ["old.txt", "both.txt", "skip.txt", "unasked.txt"];
            put(&there, &[("in", None)]);
            for name in picked {
                put(&here, &[(name, Some(b"new"))]);
                put(&there, &[(&format!("in/{name}"), Some(b"was there"))]);
            }
            let result = run(
                between(&from, &picked, &to, "in"),
                op,
                &[
                    ("old.txt", Resolution::Replace),
                    ("both.txt", Resolution::KeepBoth),
                    ("skip.txt", Resolution::Skip),
                ],
            )
            .await;
            assert_eq!(result.created, ["in/old.txt", "in/both 2.txt"]);
            assert_eq!(read(&there, "in/old.txt").unwrap(), b"new");
            assert_eq!(thrown_away(&there), [b"was there".to_vec()]);
            assert_eq!(read(&there, "in/both.txt").unwrap(), b"was there");
            assert_eq!(read(&there, "in/both 2.txt").unwrap(), b"new");
            assert_eq!(read(&there, "in/skip.txt").unwrap(), b"was there");
            assert_eq!(read(&there, "in/unasked.txt").unwrap(), b"was there");
            assert_eq!(result.failed.len(), 1);
            assert_eq!(result.failed[0].path, "unasked.txt");
            for name in picked {
                let gone = op == TransferOp::Move && (name == "old.txt" || name == "both.txt");
                assert_eq!(read(&here, name).is_none(), gone, "{name}");
            }
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_folder_that_lacks_a_part_replaces_nothing() {
    let ((one, here), (two, there)) = (webdav().await, webdav().await);
    let from = far_place("Lacking from", &one.origin);
    let to = far_place("Lacking to", &two.origin);
    put(
        &here,
        &[
            ("trip", None),
            ("trip/a.jpg", Some(b"new")),
            ("trip/unreadable", Some(b"secret")),
        ],
    );
    put(&there, &[("trip", None), ("trip/old.jpg", Some(b"old"))]);
    let result = run(
        between(&from, &["trip"], &to, ""),
        TransferOp::Move,
        &[("trip", Resolution::Replace)],
    )
    .await;
    assert!(result.created.is_empty());
    assert_eq!(names(&there), ["trip", "trip/old.jpg"]);
    assert_eq!(names(&here).len(), 3);
    assert!(thrown_away(&there).is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_folder_never_goes_into_itself() {
    let (fake, kept) = webdav().await;
    let place = far_place("Itself", &fake.origin);
    put(&kept, &[("a", None), ("a/b", None), ("a/b/c", Some(b"c"))]);
    for op in [TransferOp::Copy, TransferOp::Move] {
        for folder in ["a", "a/b"] {
            let result = run(between(&place, &["a"], &place, folder), op, &[]).await;
            assert_eq!(result.failed.len(), 1);
            assert_eq!(names(&kept), ["a", "a/b", "a/b/c"]);
        }
    }
    // Nor does an item take the place of the folder it is in.
    put(&kept, &[("a/b/b", Some(b"inner"))]);
    let answers = [("a/b/b", Resolution::Replace)];
    let result = run(
        between(&place, &["a/b/b"], &place, "a"),
        TransferOp::Move,
        &answers,
    )
    .await;
    assert_eq!(result.failed.len(), 1);
    assert_eq!(names(&kept), ["a", "a/b", "a/b/b", "a/b/c"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_copy_beside_its_original_is_named_a_copy() {
    let (fake, kept) = webdav().await;
    let place = far_place("Duplicate", &fake.origin);
    put(&kept, &[("in", None), ("in/a.txt", Some(b"a"))]);
    let result = run(
        between(&place, &["in/a.txt"], &place, "in"),
        TransferOp::Copy,
        &[],
    )
    .await;
    assert_eq!(result.created, ["in/a copy.txt"]);
    // A move to where it is already changes nothing.
    let result = run(
        between(&place, &["in/a.txt"], &place, "in"),
        TransferOp::Move,
        &[],
    )
    .await;
    assert!(result.created.is_empty() && result.failed.is_empty());
    assert_eq!(names(&kept), ["in", "in/a copy.txt", "in/a.txt"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn moving_from_this_computer_puts_the_original_in_the_trash_once_it_arrived() {
    let (fake, kept) = webdav().await;
    let place = far_place("Up", &fake.origin);
    let dir = scratch("misty-source-move-up-");
    std::fs::create_dir(dir.join("trip")).unwrap();
    std::fs::write(dir.join("trip/a.jpg"), b"aaa").unwrap();
    std::fs::create_dir(dir.join("links")).unwrap();
    std::fs::write(dir.join("links/b.jpg"), b"bbb").unwrap();
    std::os::unix::fs::symlink("b.jpg", dir.join("links/link")).unwrap();
    let result = run(
        Direction::Upload {
            source: place.id.0.clone(),
            folder: String::new(),
            paths: vec![
                dir.join("trip").display().to_string(),
                dir.join("links").display().to_string(),
            ],
        },
        TransferOp::Move,
        &[],
    )
    .await;
    assert_eq!(result.created, ["trip", "links"]);
    assert_eq!(read(&kept, "trip/a.jpg").unwrap(), b"aaa");
    // A link has nothing to send, so the folder it is in stays as it was.
    assert_eq!(names_here(&dir), ["links"]);
    assert_eq!(names_here(&dir.join("links")), ["b.jpg", "link"]);
    let was = dir.join("trip").display().to_string();
    let trashed = crate::files::trash::trashed_now();
    assert!(trashed.iter().any(|item| item.original_path == was));
}

#[tokio::test(flavor = "multi_thread")]
async fn moving_to_this_computer_replaces_through_the_trash() {
    let (fake, kept) = webdav().await;
    let place = far_place("Down", &fake.origin);
    put(
        &kept,
        &[("a.txt", Some(b"new")), ("b.txt", Some(b"theirs"))],
    );
    let dir = scratch("misty-source-move-down-");
    std::fs::write(dir.join("a.txt"), b"old").unwrap();
    std::fs::write(dir.join("b.txt"), b"mine").unwrap();
    let result = run(
        Direction::Download {
            source: place.id.0.clone(),
            paths: vec!["a.txt".into(), "b.txt".into()],
            dir: dir.display().to_string(),
        },
        TransferOp::Move,
        &[("a.txt", Resolution::Replace)],
    )
    .await;
    assert_eq!(result.failed.len(), 1);
    assert_eq!(std::fs::read(dir.join("a.txt")).unwrap(), b"new");
    assert_eq!(std::fs::read(dir.join("b.txt")).unwrap(), b"mine");
    assert_eq!(names_here(&dir), ["a.txt", "b.txt"]);
    assert_eq!(names(&kept), ["b.txt"]);
    let was = dir.join("a.txt").display().to_string();
    let old = crate::files::trash::trashed_now()
        .into_iter()
        .find(|item| item.original_path == was)
        .unwrap();
    assert_eq!(std::fs::read(old.trashed_path).unwrap(), b"old");
}

/// A move that stopped after its first file, as it would be kept.
async fn stopped_halfway(kept: &Kept, from: &Source, to: &Source) -> SourceTransferJob {
    let direction = between(from, &["trip"], to, "");
    let mut job = SourceTransferJob::with(direction, TransferOp::Move, None, "test").unwrap();
    let stat = |path: &str, folder| Stat {
        path: path.into(),
        name: store::name_of(path).into(),
        folder,
        size: if folder { 0 } else { 3 },
        ..Stat::default()
    };
    let build = format!(".misty-{}-g0.part", job.mark);
    for (path, folder) in [("trip", true), ("trip/a.jpg", false), ("trip/b.jpg", false)] {
        job.steps.push(Step {
            from: path.into(),
            to: path.replacen("trip", &build, 1),
            size: 0,
            folder,
            was: stat(path, folder),
            made: None,
            twins: 0,
        });
    }
    put(kept, &[(&build, None)]);
    put(kept, &[(&format!("{build}/a.jpg"), Some(b"aaa"))]);
    job.groups.push(Group {
        from: "trip".into(),
        was: stat("trip", true),
        to: "trip".into(),
        build,
        end: 3,
        replaces: None,
        any_name: true,
        whole: true,
        stage: Stage::Copying,
        swap: None,
    });
    job.next = 2;
    job.planned = true;
    job
}

#[tokio::test(flavor = "multi_thread")]
async fn stopping_halfway_leaves_both_sides_as_they_were() {
    let ((one, here), (two, there)) = (webdav().await, webdav().await);
    let from = far_place("Halfway from", &one.origin);
    let to = far_place("Halfway to", &two.origin);
    let files: [(&str, Option<&[u8]>); 3] = [
        ("trip", None),
        ("trip/a.jpg", Some(b"aaa")),
        ("trip/b.jpg", Some(b"bbb")),
    ];
    put(&here, &files);
    put(&there, &[("mine.txt", Some(b"mine"))]);
    let mut job = stopped_halfway(&there, &from, &to).await;
    let ends = Ends::of(&job.direction).unwrap();
    job.clear(&ends).await;
    assert_eq!(names(&there), ["mine.txt"]);
    assert_eq!(names(&here), ["trip", "trip/a.jpg", "trip/b.jpg"]);
}
