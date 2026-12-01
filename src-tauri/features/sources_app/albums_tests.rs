use std::path::{Path, PathBuf};

use sources::{
    media::Media,
    store::{self, Seen},
    Origin, Source, SourceKind,
};

use super::*;

fn opened() -> &'static Sources {
    let dir = tempfile::Builder::new()
        .prefix("misty-albums-data-")
        .tempdir()
        .unwrap()
        .keep();
    Sources::open(&dir).unwrap()
}

fn place(name: &str) -> (PathBuf, Source) {
    let root = tempfile::Builder::new()
        .prefix("misty-albums-")
        .tempdir()
        .unwrap()
        .keep();
    let root = std::fs::canonicalize(root).unwrap();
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

fn known(source: &Source, root: &Path, path: &str, bytes: &[u8], content_id: &str) {
    let full = store::absolute(root, path);
    std::fs::create_dir_all(full.parent().unwrap()).unwrap();
    std::fs::write(&full, bytes).unwrap();
    let store = opened().store(&source.id).unwrap();
    let walk = store.begin_walk().unwrap();
    store
        .put(
            walk,
            &[Seen {
                path: path.into(),
                kind: store::FILE,
                size: bytes.len() as u64,
                modified: 1,
                inode: None,
            }],
        )
        .unwrap();
    store.set_content(path, Some(content_id), 2).unwrap();
}

fn disk(root: &Path, path: &str) -> ItemRef {
    ItemRef::Disk {
        path: store::absolute(root, path).display().to_string(),
    }
}

fn paths(items: &[Value]) -> Vec<String> {
    items
        .iter()
        .map(|item| match item["kind"].as_str() {
            Some("disk") => item["entry"]["path"].as_str().unwrap_or("").to_owned(),
            _ => item["stat"]["path"].as_str().unwrap_or("").to_owned(),
        })
        .collect()
}

#[test]
fn an_album_is_made_named_filled_and_emptied() {
    let (root, source) = place("Album photos");
    known(&source, &root, "a.jpg", b"picture a", "cid-album-a");
    known(&source, &root, "b.jpg", b"picture b", "cid-album-b");
    assert!(clean_name("  ").is_err());
    assert!(clean_name(&"x".repeat(101)).is_err());
    assert_eq!(clean_name("  Trip ").unwrap(), "Trip");
    let id = create("Zebra trip".into()).unwrap();
    assert!(id.starts_with("alb_"));
    rename(id.clone(), "Aardvark trip".into()).unwrap();
    add(id.clone(), vec![disk(&root, "a.jpg"), disk(&root, "b.jpg")]).unwrap();
    add(id.clone(), vec![disk(&root, "a.jpg")]).unwrap();
    let view = list()
        .unwrap()
        .into_iter()
        .find(|album| album.id == id)
        .unwrap();
    assert_eq!((view.name.as_str(), view.count), ("Aardvark trip", 2));
    assert!(view.cover.is_some());
    assert_eq!(items(id.clone()).unwrap().len(), 2);
    remove(id.clone(), vec![disk(&root, "b.jpg")]).unwrap();
    assert_eq!(
        paths(&items(id.clone()).unwrap()),
        vec![store::absolute(&root, "a.jpg").display().to_string()]
    );
    assert!(add("alb_missing".into(), vec![disk(&root, "a.jpg")]).is_err());
    delete(id.clone()).unwrap();
    assert!(!list().unwrap().iter().any(|album| album.id == id));
    assert!(items(id).unwrap().is_empty());
}

#[test]
fn an_item_that_moved_is_found_again_by_its_content() {
    let (root, source) = place("Moving photos");
    known(
        &source,
        &root,
        "old/sunset.jpg",
        b"the sunset",
        "cid-album-moving",
    );
    let id = create("Moved".into()).unwrap();
    add(id.clone(), vec![disk(&root, "old/sunset.jpg")]).unwrap();
    let store = opened().store(&source.id).unwrap();
    std::fs::create_dir_all(root.join("new")).unwrap();
    std::fs::rename(root.join("old/sunset.jpg"), root.join("new/renamed.jpg")).unwrap();
    store.remove_under("old/sunset.jpg").unwrap();
    known(
        &source,
        &root,
        "new/renamed.jpg",
        b"the sunset",
        "cid-album-moving",
    );
    let found = items(id.clone()).unwrap();
    let moved = store::absolute(&root, "new/renamed.jpg")
        .display()
        .to_string();
    assert_eq!(paths(&found), vec![moved.clone()]);
    let again = items(id.clone()).unwrap();
    assert_eq!(paths(&again), vec![moved]);
    std::fs::remove_file(root.join("new/renamed.jpg")).unwrap();
    store.remove_under("new/renamed.jpg").unwrap();
    assert!(items(id).unwrap().is_empty());
}

#[test]
fn an_item_in_a_place_elsewhere_is_shown_from_its_store() {
    opened();
    let remote = opened()
        .add(
            SourceKind::Computer,
            "Album laptop",
            Origin::Computer {
                device: "laptop".into(),
                device_name: "Laptop".into(),
                source: "theirs".into(),
                root: String::new(),
            },
            false,
        )
        .unwrap();
    let store = opened().store(&remote.id).unwrap();
    let walk = store.begin_walk().unwrap();
    store
        .put(
            walk,
            &[Seen {
                path: "Pics/far.jpg".into(),
                kind: store::FILE,
                size: 9,
                modified: 3,
                inode: None,
            }],
        )
        .unwrap();
    let item = ItemRef::Place {
        source: remote.id.0.clone(),
        path: "Pics/far.jpg".into(),
    };
    let id = create("Far".into()).unwrap();
    add(id.clone(), vec![item.clone()]).unwrap();
    let shown_items = items(id).unwrap();
    assert_eq!(shown_items[0]["kind"], "source");
    assert_eq!(shown_items[0]["writable"], true);
    assert_eq!(shown_items[0]["stat"]["size"], 9);
    assert!(shown(&ItemRef::Place {
        source: remote.id.0.clone(),
        path: "absent.jpg".into()
    })
    .is_none());
    assert!(shown(&ItemRef::Disk {
        path: "/nowhere/at/all.jpg".into()
    })
    .is_none());
    store
        .set_media(
            "Pics/far.jpg",
            &Media {
                kind: "picture".into(),
                latitude: Some(-33.86),
                longitude: Some(151.2),
                taken_at: Some(42),
                ..Media::default()
            },
        )
        .unwrap();
    let pinned = on_map()
        .unwrap()
        .into_iter()
        .find(|located| located.item["source"] == remote.id.0.as_str())
        .unwrap();
    assert_eq!(
        (pinned.latitude, pinned.longitude, pinned.taken),
        (-33.86, 151.2, Some(42))
    );
    let json = serde_json::to_value(&item).unwrap();
    assert_eq!(json["kind"], "place");
    assert_eq!(serde_json::from_value::<ItemRef>(json).unwrap(), item);
}

#[test]
fn a_picture_on_this_computer_with_a_place_is_on_the_map() {
    let (root, source) = place("Map photos");
    known(&source, &root, "pin.jpg", b"pinned", "cid-album-pin");
    opened()
        .store(&source.id)
        .unwrap()
        .set_media(
            "pin.jpg",
            &Media {
                kind: "picture".into(),
                latitude: Some(51.5),
                longitude: Some(-0.12),
                ..Media::default()
            },
        )
        .unwrap();
    let wanted = store::absolute(&root, "pin.jpg").display().to_string();
    let pinned = on_map()
        .unwrap()
        .into_iter()
        .find(|located| located.item["entry"]["path"] == wanted.as_str())
        .unwrap();
    assert_eq!((pinned.latitude, pinned.taken), (51.5, None));
}
