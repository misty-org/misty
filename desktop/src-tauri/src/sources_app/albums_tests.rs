use std::path::Path;

use misty_core::sources::{media::Media, store};

use super::super::items::every_by_date;
use super::super::testing::{far_place, folder_place, indexed, opened, written};
use super::*;

fn disk(root: &Path, path: &str) -> ItemRef {
    ItemRef::Disk {
        path: store::absolute(root, path).unwrap().display().to_string(),
    }
}

fn json_of(item: &ShownItem) -> serde_json::Value {
    serde_json::to_value(item).unwrap()
}

fn paths(items: &[ShownItem]) -> Vec<String> {
    items
        .iter()
        .map(json_of)
        .map(|item| match item["kind"].as_str() {
            Some("disk") => item["entry"]["path"].as_str().unwrap_or("").to_owned(),
            _ => item["stat"]["path"].as_str().unwrap_or("").to_owned(),
        })
        .collect()
}

#[test]
fn an_album_is_made_named_filled_and_emptied() {
    let (root, source) = folder_place("Album photos", false);
    written(
        &source,
        &root,
        &[("a.jpg", b"picture a", Some("cid-album-a"))],
    );
    written(
        &source,
        &root,
        &[("b.jpg", b"picture b", Some("cid-album-b"))],
    );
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
    assert_eq!(items_of(id.clone()).unwrap().len(), 2);
    remove(id.clone(), vec![disk(&root, "b.jpg")]).unwrap();
    assert_eq!(
        paths(&items_of(id.clone()).unwrap()),
        vec![store::absolute(&root, "a.jpg")
            .unwrap()
            .display()
            .to_string()]
    );
    assert!(add("alb_missing".into(), vec![disk(&root, "a.jpg")]).is_err());
    delete(id.clone()).unwrap();
    assert!(!list().unwrap().iter().any(|album| album.id == id));
    assert!(items_of(id).unwrap().is_empty());
}

#[test]
fn an_item_that_moved_is_found_again_by_its_content() {
    let (root, source) = folder_place("Moving photos", false);
    written(
        &source,
        &root,
        &[("old/sunset.jpg", b"the sunset", Some("cid-album-moving"))],
    );
    let id = create("Moved".into()).unwrap();
    add(id.clone(), vec![disk(&root, "old/sunset.jpg")]).unwrap();
    let store = opened().store(&source.id).unwrap();
    std::fs::create_dir_all(root.join("new")).unwrap();
    std::fs::rename(root.join("old/sunset.jpg"), root.join("new/renamed.jpg")).unwrap();
    store.remove_under("old/sunset.jpg").unwrap();
    written(
        &source,
        &root,
        &[("new/renamed.jpg", b"the sunset", Some("cid-album-moving"))],
    );
    let found = items_of(id.clone()).unwrap();
    let moved = store::absolute(&root, "new/renamed.jpg")
        .unwrap()
        .display()
        .to_string();
    assert_eq!(paths(&found), vec![moved.clone()]);
    let again = items_of(id.clone()).unwrap();
    assert_eq!(paths(&again), vec![moved]);
    std::fs::remove_file(root.join("new/renamed.jpg")).unwrap();
    store.remove_under("new/renamed.jpg").unwrap();
    assert!(items_of(id).unwrap().is_empty());
}

#[test]
fn an_item_in_a_place_elsewhere_is_shown_from_its_store() {
    let remote = far_place("Album storage", "http://127.0.0.1:9");
    let store = indexed(&remote, &[("Pics/far.jpg", 9, None)]);
    let item = ItemRef::Place {
        source: remote.id.0.clone(),
        path: "Pics/far.jpg".into(),
    };
    let id = create("Far".into()).unwrap();
    add(id.clone(), vec![item.clone()]).unwrap();
    let shown_items = json_of(&items_of(id).unwrap()[0]);
    assert_eq!(shown_items["kind"], "source");
    assert_eq!(shown_items["writable"], true);
    assert_eq!(shown_items["stat"]["size"], 9);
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
        .find(|located| json_of(&located.item)["source"] == remote.id.0.as_str())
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
    let (root, source) = folder_place("Map photos", false);
    written(
        &source,
        &root,
        &[("pin.jpg", b"pinned", Some("cid-album-pin"))],
    );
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
    let wanted = store::absolute(&root, "pin.jpg")
        .unwrap()
        .display()
        .to_string();
    let pinned = on_map()
        .unwrap()
        .into_iter()
        .find(|located| json_of(&located.item)["entry"]["path"] == wanted.as_str())
        .unwrap();
    assert_eq!((pinned.latitude, pinned.taken), (51.5, None));
}

#[test]
fn photos_of_every_place_come_newest_first_and_once() {
    let (root, whole) = folder_place("Every photo", false);
    let inner = root.join("trip");
    written(&whole, &root, &[("trip/new.jpg", b"new", None)]);
    let origin = Origin::Local {
        path: inner.clone(),
        volume: None,
    };
    let part = opened()
        .add(SourceKind::Folder, "Trip", origin, false)
        .unwrap();
    indexed(&part, &[("new.jpg", 3, None)]);
    let far = far_place("Every far photo", "http://127.0.0.1:1/every");
    indexed(&far, &[("old.jpg", 3, None), ("notes.txt", 3, None)]);
    let picture = |at| Media {
        kind: "picture".into(),
        taken_at: Some(at),
        ..Media::default()
    };
    // Later than any picture the other tests put in.
    let at = 90_000_000_000_000;
    for (place, path, taken) in [
        (&whole, "trip/new.jpg", at + 2),
        (&part, "new.jpg", at + 2),
        (&far, "old.jpg", at + 1),
    ] {
        let store = opened().store(&place.id).unwrap();
        store.set_media(path, &picture(taken)).unwrap();
    }
    let found = serde_json::to_value(every_by_date(2).unwrap()).unwrap();
    let new = store::absolute(&inner, "new.jpg").unwrap();
    assert_eq!(found[0]["item"]["entry"]["path"], new.display().to_string());
    assert_eq!(found[1]["item"]["source"], far.id.0.as_str());
    assert_eq!(found[1]["item"]["stat"]["path"], "old.jpg");
    assert_eq!(found[1]["taken"], at + 1);
}
