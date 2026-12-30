use std::path::PathBuf;

use super::super::testing::{far_place, folder_place, scratch, webdav};
use super::*;
use misty_core::jobs::{Jobs, Kinds, Outcome};

async fn run(direction: Direction) -> Outcome {
    let mut kinds = Kinds::new();
    crate::files::jobs::register(&mut kinds);
    let jobs = Jobs::in_memory(kinds, tokio::runtime::Handle::current(), 2).unwrap();
    jobs.start().unwrap();
    let job = SourceTransferJob::new(direction).unwrap();
    let id = jobs.dispatch(job).unwrap();
    jobs.wait(id).await
}

fn finished(outcome: Outcome) -> TransferResult {
    match outcome {
        Outcome::Completed(value) => serde_json::from_value(value).unwrap(),
        other => panic!("the copy ended {other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_copy_from_a_place_lands_files_and_folders_and_keeps_both_names() {
    let (root, source) = folder_place("Library", false);
    std::fs::write(root.join("notes.txt"), b"hello there").unwrap();
    std::fs::create_dir_all(root.join("album/inner")).unwrap();
    std::fs::write(root.join("album/one.jpg"), vec![7u8; 5000]).unwrap();
    std::fs::write(root.join("album/inner/two.jpg"), b"two").unwrap();
    let to = scratch("misty-source-transfer-to-");
    std::fs::write(to.join("notes.txt"), b"already here").unwrap();

    let result = finished(
        run(Direction::Download {
            source: source.id.0.clone(),
            paths: vec!["notes.txt".into(), "album".into()],
            dir: to.display().to_string(),
        })
        .await,
    );
    assert!(result.failed.is_empty(), "{:?}", result.failed.len());
    assert_eq!(result.created.len(), 2);
    assert_eq!(
        std::fs::read(to.join("notes.txt")).unwrap(),
        b"already here"
    );
    let kept = PathBuf::from(&result.created[0]);
    assert_ne!(kept, to.join("notes.txt"));
    assert_eq!(std::fs::read(&kept).unwrap(), b"hello there");
    assert_eq!(PathBuf::from(&result.created[1]), to.join("album"));
    assert_eq!(
        std::fs::read(to.join("album/one.jpg")).unwrap(),
        vec![7u8; 5000]
    );
    assert_eq!(
        std::fs::read(to.join("album/inner/two.jpg")).unwrap(),
        b"two"
    );
    let leftovers: Vec<_> = std::fs::read_dir(to.join("album"))
        .unwrap()
        .flatten()
        .filter(|entry| entry.file_name().to_string_lossy().ends_with(".part"))
        .collect();
    assert!(leftovers.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_copy_of_something_missing_fails_while_planning() {
    let (_, source) = folder_place("Empty", false);
    let to = scratch("misty-source-transfer-missing-");
    match run(Direction::Download {
        source: source.id.0.clone(),
        paths: vec!["nothing.txt".into()],
        dir: to.display().to_string(),
    })
    .await
    {
        Outcome::Failed(_) => {}
        other => panic!("the copy ended {other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_copy_into_a_folder_of_this_computer_is_refused_as_an_upload() {
    let (_, source) = folder_place("Own folder", false);
    let from = scratch("misty-source-transfer-up-");
    std::fs::write(from.join("a.txt"), b"a").unwrap();
    match run(Direction::Upload {
        source: source.id.0.clone(),
        folder: String::new(),
        paths: vec![from.join("a.txt").display().to_string()],
    })
    .await
    {
        Outcome::Failed(error) => {
            assert_eq!(
                error,
                "That place is changed in its own folder on this computer."
            )
        }
        other => panic!("the copy ended {other:?}"),
    }
}

#[test]
fn a_transfer_is_named_by_what_it_moves_and_where() {
    let (_, source) = folder_place("Photos place", false);
    let one = SourceTransferJob::new(Direction::Download {
        source: source.id.0.clone(),
        paths: vec!["Trip/a.jpg".into()],
        dir: "/tmp".into(),
    })
    .unwrap();
    assert_eq!(
        misty_core::jobs::Job::label(&one),
        "Copying \u{201c}a.jpg\u{201d} from Photos place"
    );
    let many = SourceTransferJob::new(Direction::Download {
        source: source.id.0.clone(),
        paths: vec!["a".into(), "b".into()],
        dir: "/tmp".into(),
    })
    .unwrap();
    assert_eq!(
        misty_core::jobs::Job::label(&many),
        "Copying 2 items from Photos place"
    );
    let up = SourceTransferJob::new(Direction::Upload {
        source: source.id.0.clone(),
        folder: "x".into(),
        paths: vec!["/home/me/report.pdf".into()],
    })
    .unwrap();
    assert_eq!(
        misty_core::jobs::Job::label(&up),
        "Copying \u{201c}report.pdf\u{201d} to Photos place"
    );
    assert!(SourceTransferJob::new(Direction::Download {
        source: "src_missing".into(),
        paths: vec![],
        dir: "/tmp".into(),
    })
    .is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn two_items_of_one_name_keep_both() {
    let (root, source) = folder_place("Same names", false);
    std::fs::create_dir_all(root.join("one")).unwrap();
    std::fs::write(root.join("one/a.txt"), b"1").unwrap();
    std::fs::write(root.join("a.txt"), b"2").unwrap();
    let to = scratch("misty-source-transfer-names-");
    let result = finished(
        run(Direction::Download {
            source: source.id.0,
            paths: vec!["one/a.txt".into(), "a.txt".into()],
            dir: to.display().to_string(),
        })
        .await,
    );
    let copied: Vec<_> = result
        .created
        .iter()
        .map(|path| std::fs::read(path).unwrap())
        .collect();
    assert_eq!(copied, vec![b"1".to_vec(), b"2".to_vec()]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_folder_goes_to_storage_and_back_and_nothing_there_is_written_over() {
    let (fake, kept) = webdav().await;
    let place = far_place("Round trip", &fake.origin);
    kept.lock()
        .unwrap()
        .insert("notes.txt".into(), Some(b"theirs".to_vec()));
    let from = scratch("misty-source-transfer-round-");
    std::fs::create_dir_all(from.join("trip/day")).unwrap();
    std::fs::write(from.join("trip/a.jpg"), vec![9u8; 70_000]).unwrap();
    std::fs::write(from.join("trip/day/b.jpg"), b"bb").unwrap();
    std::fs::write(from.join("trip/empty"), b"").unwrap();
    std::fs::write(from.join("notes.txt"), b"mine").unwrap();
    std::os::unix::fs::symlink("a.jpg", from.join("trip/link")).unwrap();

    let sent = finished(
        run(Direction::Upload {
            source: place.id.0.clone(),
            folder: "/".into(),
            paths: vec![
                from.join("trip").display().to_string(),
                from.join("notes.txt").display().to_string(),
            ],
        })
        .await,
    );
    assert_eq!(sent.created, vec!["trip", "notes 2.txt"]);
    assert_eq!(sent.failed.len(), 1, "a link has nothing to copy");
    assert!(sent.failed[0].path.ends_with("trip/link"));
    {
        let there = kept.lock().unwrap();
        assert_eq!(there["notes.txt"].as_deref(), Some(&b"theirs"[..]));
        assert_eq!(there["notes 2.txt"].as_deref(), Some(&b"mine"[..]));
        assert_eq!(there["trip/a.jpg"].as_deref(), Some(&[9u8; 70_000][..]));
        assert_eq!(there["trip/empty"].as_deref(), Some(&b""[..]));
        assert!(!there.keys().any(|path| path.contains(".misty-")));
    }

    let to = scratch("misty-source-transfer-back-");
    let back = finished(
        run(Direction::Download {
            source: place.id.0.clone(),
            paths: vec!["trip".into()],
            dir: to.display().to_string(),
        })
        .await,
    );
    assert!(back.failed.is_empty());
    assert_eq!(
        std::fs::read(to.join("trip/a.jpg")).unwrap(),
        vec![9u8; 70_000]
    );
    assert_eq!(std::fs::read(to.join("trip/day/b.jpg")).unwrap(), b"bb");
    assert_eq!(std::fs::read(to.join("trip/empty")).unwrap(), b"");
}

#[test]
fn giving_up_on_a_paused_copy_clears_what_it_left() {
    let (_, source) = folder_place("Paused", false);
    let to = scratch("misty-source-transfer-paused-");
    let mut job = SourceTransferJob::new(Direction::Download {
        source: source.id.0,
        paths: vec!["a.txt".into()],
        dir: to.display().to_string(),
    })
    .unwrap();
    let part = to.join(".misty-1-0.part");
    std::fs::write(&part, b"half").unwrap();
    std::fs::write(to.join("a.txt"), b"mine").unwrap();
    job.part = Some(part.clone());
    misty_core::jobs::Job::abandon(&mut job);
    assert!(!part.exists());
    assert_eq!(std::fs::read(to.join("a.txt")).unwrap(), b"mine");
}
