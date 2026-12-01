use std::path::PathBuf;

use jobs::{Jobs, Kinds, Outcome};
use sources::SourceKind;

use super::*;

fn opened() -> &'static Sources {
    let dir = tempfile::Builder::new()
        .prefix("misty-source-transfer-data-")
        .tempdir()
        .unwrap()
        .keep();
    Sources::open(&dir).unwrap()
}

fn scratch(prefix: &str) -> PathBuf {
    let dir = tempfile::Builder::new()
        .prefix(prefix)
        .tempdir()
        .unwrap()
        .keep();
    std::fs::canonicalize(dir).unwrap()
}

fn folder_place(name: &str) -> (PathBuf, Source) {
    let root = scratch("misty-source-transfer-");
    let source = opened()
        .add(
            SourceKind::Folder,
            name,
            Origin::Local {
                path: root.clone(),
                volume: None,
            },
            false,
        )
        .unwrap();
    (root, source)
}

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
    let (root, source) = folder_place("Library");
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
    let (_, source) = folder_place("Empty");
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
    let (_, source) = folder_place("Own folder");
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
                "That place is changed in Files' own folders, not here."
            )
        }
        other => panic!("the copy ended {other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_send_plans_every_item_and_says_which_could_not_go() {
    let from = scratch("misty-source-transfer-send-");
    std::fs::create_dir_all(from.join("trip/day")).unwrap();
    std::fs::write(from.join("trip/a.jpg"), b"a").unwrap();
    std::fs::write(from.join("trip/day/b.jpg"), b"bb").unwrap();
    std::fs::write(from.join("note.txt"), b"n").unwrap();
    let result = finished(
        run(Direction::Send {
            device: "device-nowhere".into(),
            computer: "Laptop".into(),
            paths: vec![
                from.join("trip").display().to_string(),
                from.join("note.txt").display().to_string(),
            ],
        })
        .await,
    );
    assert_eq!(result.created, vec!["trip".to_owned()]);
    let mut failed: Vec<String> = result
        .failed
        .iter()
        .map(|failure| {
            PathBuf::from(&failure.path)
                .file_name()
                .unwrap()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    failed.sort();
    assert_eq!(failed, vec!["a.jpg", "b.jpg", "note.txt"]);
}

#[test]
fn a_transfer_is_named_by_what_it_moves_and_where() {
    let (_, source) = folder_place("Photos place");
    let one = SourceTransferJob::new(Direction::Download {
        source: source.id.0.clone(),
        paths: vec!["Trip/a.jpg".into()],
        dir: "/tmp".into(),
    })
    .unwrap();
    assert_eq!(
        jobs::Job::label(&one),
        "Copying \u{201c}a.jpg\u{201d} from Photos place"
    );
    let many = SourceTransferJob::new(Direction::Download {
        source: source.id.0.clone(),
        paths: vec!["a".into(), "b".into()],
        dir: "/tmp".into(),
    })
    .unwrap();
    assert_eq!(jobs::Job::label(&many), "Copying 2 items from Photos place");
    let up = SourceTransferJob::new(Direction::Upload {
        source: source.id.0.clone(),
        folder: "x".into(),
        paths: vec!["/home/me/report.pdf".into()],
    })
    .unwrap();
    assert_eq!(
        jobs::Job::label(&up),
        "Copying \u{201c}report.pdf\u{201d} to Photos place"
    );
    let send = SourceTransferJob::new(Direction::Send {
        device: "d".into(),
        computer: "Laptop".into(),
        paths: vec!["/a".into(), "/b".into(), "/c".into()],
    })
    .unwrap();
    assert_eq!(jobs::Job::label(&send), "Sending 3 items to Laptop");
    assert!(SourceTransferJob::new(Direction::Download {
        source: "src_missing".into(),
        paths: vec![],
        dir: "/tmp".into(),
    })
    .is_err());
}

#[test]
fn a_free_name_here_keeps_both() {
    let dir = scratch("misty-source-transfer-free-");
    std::fs::write(dir.join("a.txt"), b"x").unwrap();
    let checked = CheckedDir::open(&dir, Access::Write).unwrap();
    assert_eq!(free_here(&checked, "b.txt").unwrap(), "b.txt");
    let other = free_here(&checked, "a.txt").unwrap();
    assert_ne!(other, "a.txt");
    assert!(other.ends_with(".txt"));
}
