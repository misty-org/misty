use sources::{
    media::{self, Media},
    store::{self, Seen, Store, Tag},
};

fn seen(path: &str, kind: i64, size: u64, modified: i64) -> Seen {
    Seen {
        path: path.into(),
        kind,
        size,
        modified,
        inode: None,
    }
}

fn filled() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path()).unwrap();
    let walk = store.begin_walk().unwrap();
    store
        .put(
            walk,
            &[
                seen("", store::FOLDER, 0, 0),
                seen("Photos", store::FOLDER, 0, 1),
                seen("Photos/beach.jpg", store::FILE, 300, 10),
                seen("Photos/city.jpg", store::FILE, 200, 20),
                seen("Photos/clip.mov", store::FILE, 900, 30),
                seen("Music/song.mp3", store::FILE, 50, 40),
                seen("notes_100%.txt", store::FILE, 7, 50),
            ],
        )
        .unwrap();
    (dir, store)
}

#[test]
fn a_walk_reports_what_changed_and_keeps_identities_of_unchanged_files() {
    let (_dir, store) = filled();
    store
        .set_content("Photos/beach.jpg", Some("c-beach"), 2)
        .unwrap();
    let before = store.revision().unwrap();
    let walk = store.begin_walk().unwrap();
    let changed = store
        .put(
            walk,
            &[
                seen("Photos/beach.jpg", store::FILE, 300, 10),
                seen("Photos/city.jpg", store::FILE, 201, 21),
            ],
        )
        .unwrap();
    assert_eq!(changed, vec!["Photos/city.jpg".to_owned()]);
    assert!(store.revision().unwrap() > before);
    assert_eq!(
        store
            .get("Photos/beach.jpg")
            .unwrap()
            .unwrap()
            .content_id
            .as_deref(),
        Some("c-beach")
    );
    let pending: Vec<String> = store
        .pending_content(50)
        .unwrap()
        .into_iter()
        .map(|record| record.path)
        .collect();
    assert!(pending.contains(&"Photos/city.jpg".to_owned()));
    assert!(!pending.contains(&"Photos/beach.jpg".to_owned()));
    store
        .set_placeholders(&[("Photos/city.jpg".into(), true)])
        .unwrap();
    assert!(!store
        .pending_content(50)
        .unwrap()
        .iter()
        .any(|record| record.path == "Photos/city.jpg"));
    store.forget_text().unwrap();
    assert!(store
        .pending_content(50)
        .unwrap()
        .iter()
        .any(|record| record.path == "Photos/beach.jpg"));
}

#[test]
fn folders_sizes_names_and_copies_are_read_back() {
    let (dir, store) = filled();
    let photos: Vec<String> = store
        .children("Photos", 10)
        .unwrap()
        .into_iter()
        .map(|record| record.name)
        .collect();
    assert_eq!(photos, vec!["beach.jpg", "city.jpg", "clip.mov"]);
    assert_eq!(store.size_under("Photos").unwrap(), (1400, 3));
    assert_eq!(store.size_under("").unwrap(), (1457, 5));
    assert_eq!(store.size_under("notes_100%").unwrap(), (0, 0));
    assert_eq!(store.totals().unwrap(), (5, 1457));
    assert_eq!(store.files().unwrap(), 5);
    let found = store.find_names(&["jpg".into(), "c".into()], 10).unwrap();
    assert_eq!(found.len(), 2);
    assert_eq!(store.find_names(&["jpg".into()], 1).unwrap().len(), 1);
    store
        .set_content("Photos/beach.jpg", Some("same"), 2)
        .unwrap();
    store
        .set_content("Music/song.mp3", Some("same"), 2)
        .unwrap();
    let mut holding = store.holding("same").unwrap();
    holding.sort();
    assert_eq!(holding, vec!["Music/song.mp3", "Photos/beach.jpg"]);
    assert_eq!(store.identified().unwrap().len(), 2);
    let gone = store.remove_under("Photos").unwrap();
    assert_eq!(gone.len(), 4);
    assert!(store.remove_under("Photos").unwrap().is_empty());
    store.set_meta("degraded", "1 of 2").unwrap();
    assert_eq!(store.meta("degraded").unwrap().as_deref(), Some("1 of 2"));
    let copy = dir.path().join("snapshot.db");
    store.snapshot(&copy).unwrap();
    store.snapshot(&copy).unwrap();
    let reopened = Store::open(&dir.path().join("again")).unwrap();
    assert_eq!(reopened.files().unwrap(), 0);
    assert!(copy.exists());
}

#[test]
fn tags_and_notes_are_what_people_added_and_survive_their_changes() {
    let (_dir, store) = filled();
    let red = Tag {
        name: "Red".into(),
        color: 6,
    };
    let work = Tag {
        name: "Work".into(),
        color: 4,
    };
    store
        .set_tags("Photos/beach.jpg", &[red.clone(), work.clone()])
        .unwrap();
    store.set_tags("Photos/city.jpg", &[work.clone()]).unwrap();
    let under = store.tags_under("Photos").unwrap();
    assert_eq!(under.len(), 3);
    assert_eq!(under[0], ("Photos/beach.jpg".to_owned(), red.clone()));
    assert_eq!(store.tagged("Work").unwrap().len(), 2);
    assert_eq!(store.tag_names().unwrap(), vec![red.clone(), work.clone()]);
    let job = Tag {
        name: "Job".into(),
        color: 3,
    };
    store.change_tag("Work", Some(&job)).unwrap();
    assert!(store.tagged("Work").unwrap().is_empty());
    assert_eq!(store.tagged("Job").unwrap().len(), 2);
    store.change_tag("Red", None).unwrap();
    assert_eq!(store.tag_names().unwrap(), vec![job]);
    store.set_tags("Photos/beach.jpg", &[]).unwrap();
    assert_eq!(store.tagged("Job").unwrap().len(), 1);

    assert_eq!(store.note("Photos/city.jpg").unwrap(), None);
    store.set_note("Photos/city.jpg", "from the roof").unwrap();
    store
        .set_note("Photos/city.jpg", "from the bridge")
        .unwrap();
    assert_eq!(
        store.note("Photos/city.jpg").unwrap().as_deref(),
        Some("from the bridge")
    );
    store.set_note("Photos/city.jpg", "  ").unwrap();
    assert_eq!(store.note("Photos/city.jpg").unwrap(), None);
}

#[test]
fn pictures_carry_where_and_when_and_recordings_their_transcript() {
    let (_dir, store) = filled();
    let placed = Media {
        kind: "picture".into(),
        width: Some(4000),
        height: Some(3000),
        taken_at: Some(1_000),
        latitude: Some(48.85),
        longitude: Some(2.35),
        ..Media::default()
    };
    store.set_media("Photos/beach.jpg", &placed).unwrap();
    store
        .set_media(
            "Photos/city.jpg",
            &Media {
                kind: "picture".into(),
                taken_at: Some(5_000),
                ..Media::default()
            },
        )
        .unwrap();
    store
        .set_media(
            "Photos/clip.mov",
            &Media {
                kind: "video".into(),
                duration_ms: Some(12_000),
                ..Media::default()
            },
        )
        .unwrap();
    store
        .set_media(
            "Music/song.mp3",
            &Media {
                kind: "audio".into(),
                artist: Some("Someone".into()),
                ..Media::default()
            },
        )
        .unwrap();
    assert_eq!(store.media("Photos/beach.jpg").unwrap(), Some(placed));
    assert_eq!(store.media("absent").unwrap(), None);
    let located = store.located(10).unwrap();
    assert_eq!(located.len(), 1);
    assert_eq!(located[0].0.path, "Photos/beach.jpg");
    assert_eq!(
        (located[0].1, located[0].2, located[0].3),
        (48.85, 2.35, Some(1_000))
    );
    let dated: Vec<(String, Option<i64>)> = store
        .by_date(10)
        .unwrap()
        .into_iter()
        .map(|(record, taken)| (record.path, taken))
        .collect();
    assert_eq!(
        dated,
        vec![
            ("Photos/city.jpg".to_owned(), Some(5_000)),
            ("Photos/beach.jpg".to_owned(), Some(1_000)),
            ("Photos/clip.mov".to_owned(), None),
        ]
    );

    assert_eq!(store.transcript("Photos/clip.mov").unwrap(), None);
    store
        .set_transcript("Photos/clip.mov", Some("c1"), "[0] hello there")
        .unwrap();
    store
        .set_transcript("Photos/clip.mov", Some("c2"), "[0] hello again")
        .unwrap();
    assert_eq!(
        store.transcript("Photos/clip.mov").unwrap(),
        Some((Some("c2".into()), "[0] hello again".into()))
    );
    assert_eq!(store.transcripts().unwrap().len(), 1);
}

#[test]
fn media_kinds_and_a_picture_s_size_are_read_from_its_bytes() {
    assert!(media::speaks("talk.m4a") && media::speaks("clip.MP4"));
    assert!(!media::speaks("photo.png") && !media::speaks("noextension"));
    assert_eq!(media::Kind::Video.as_str(), "video");
    assert_eq!(
        media::read("notes.txt", &mut std::io::Cursor::new(b"x")),
        None
    );
    let png: Vec<u8> = [
        &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A][..],
        &[0, 0, 0, 13, b'I', b'H', b'D', b'R'],
        &[0, 0, 0, 3, 0, 0, 0, 2, 8, 2, 0, 0, 0],
        &[0, 0, 0, 0],
    ]
    .concat();
    let read = media::read("tiny.png", &mut std::io::Cursor::new(png)).unwrap();
    assert_eq!(
        (read.kind.as_str(), read.width, read.height),
        ("picture", Some(3), Some(2))
    );
    let broken = media::read("broken.mp3", &mut std::io::Cursor::new(vec![0u8; 64])).unwrap();
    assert_eq!(broken.kind, "audio");
    assert_eq!(broken.duration_ms, None);
}
