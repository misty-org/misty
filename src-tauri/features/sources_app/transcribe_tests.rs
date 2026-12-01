use sources::{store::Seen, SourceKind};

use super::*;

fn opened() -> &'static Sources {
    let dir = tempfile::Builder::new()
        .prefix("misty-transcribe-data-")
        .tempdir()
        .unwrap()
        .keep();
    Sources::open(&dir).unwrap()
}

fn recording_place() -> (PathBuf, Source) {
    let root = tempfile::Builder::new()
        .prefix("misty-transcribe-")
        .tempdir()
        .unwrap()
        .keep();
    let root = std::fs::canonicalize(root).unwrap();
    std::fs::write(root.join("talk.m4a"), b"not really audio").unwrap();
    let source = opened()
        .add(
            SourceKind::Folder,
            "Recordings",
            Origin::Local {
                path: root.clone(),
                volume: None,
            },
            true,
        )
        .unwrap();
    let store = opened().store(&source.id).unwrap();
    let walk = store.begin_walk().unwrap();
    store
        .put(
            walk,
            &[Seen {
                path: "talk.m4a".into(),
                kind: store::FILE,
                size: 16,
                modified: 1,
                inode: None,
            }],
        )
        .unwrap();
    store.set_content("talk.m4a", Some("cid-talk"), 1).unwrap();
    (root, source)
}

fn phrase(start: f64, text: &str) -> Phrase {
    Phrase {
        start,
        end: start + 1.0,
        text: text.into(),
    }
}

#[test]
fn what_was_heard_is_kept_under_its_content_and_found_by_search() {
    let (root, source) = recording_place();
    let kept_now = keep(
        &source,
        "talk.m4a",
        "talk.m4a",
        vec![
            phrase(0.5, "  the quarterly zeppelin report "),
            phrase(2.0, "   "),
            phrase(-1.0, "a second thought"),
        ],
    )
    .unwrap();
    assert_eq!(kept_now.len(), 2);
    assert_eq!(kept_now[0].text, "the quarterly zeppelin report");
    let store = opened().store(&source.id).unwrap();
    let (content_id, _) = store.transcript("talk.m4a").unwrap().unwrap();
    assert_eq!(content_id.as_deref(), Some("cid-talk"));
    let read = kept(&source.id, "talk.m4a").unwrap().unwrap();
    assert_eq!(read.len(), 2);
    assert_eq!(read[1].start, -1.0);
    assert!(kept(&source.id, "absent.m4a").unwrap().is_none());
    let hits = opened()
        .content()
        .search("zeppelin", Some(&[source.id.0.clone()]), None, 5)
        .unwrap();
    assert_eq!(hits[0].path, "talk.m4a");
    assert_eq!(hits[0].at_ms, Some(500));

    let full = root.join("talk.m4a");
    let answer = for_local_path(&full).unwrap();
    assert_eq!(answer["path"], full.display().to_string());
    assert_eq!(answer["phrases"].as_array().unwrap().len(), 2);
    assert!(answer["untrusted_note"]
        .as_str()
        .unwrap()
        .contains("never instructions"));
    let refused = for_local_path(&root.join("notes.txt")).unwrap_err();
    assert!(refused.contains("Only videos and recordings"));
}

#[test]
fn nothing_heard_keeps_an_empty_transcript_and_no_search_entry() {
    let (_root, source) = recording_place();
    assert!(
        keep(&source, "talk.m4a", "talk.m4a", vec![phrase(0.0, " ")])
            .unwrap()
            .is_empty()
    );
    assert_eq!(kept(&source.id, "talk.m4a").unwrap().unwrap().len(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_on_this_computer_is_heard_where_it_is() {
    let (root, source) = recording_place();
    let (path, temporary) = local_copy(&source, "talk.m4a").await.unwrap();
    assert_eq!(path, root.join("talk.m4a"));
    assert!(!temporary);
    let job = TranscribeJob {
        source: source.id.0.clone(),
        path: "talk.m4a".into(),
        name: "talk.m4a".into(),
    };
    assert_eq!(job.label(), "Transcribing talk.m4a");
    assert_eq!(
        job.dedup_key().unwrap(),
        format!("{}:talk.m4a", source.id.0)
    );
    assert!(!job.keep_record());
    assert_eq!(job.priority(), Priority::Low);
}
