use tauri::test::MockRuntime;

use super::super::testing::{far_place, folder_place, webdav, written as known};
use super::*;

fn window() -> (
    tauri::App<MockRuntime>,
    tauri::Webview<MockRuntime>,
    tauri::Webview<MockRuntime>,
) {
    let app = tauri::test::mock_app();
    for label in ["window-7", "settings"] {
        tauri::WebviewWindowBuilder::new(&app, label, tauri::WebviewUrl::default())
            .build()
            .unwrap();
    }
    let person = app.get_webview("window-7").unwrap();
    let other = app.get_webview("settings").unwrap();
    (app, person, other)
}

fn at(source: &Source, path: &str) -> CopyAt {
    CopyAt {
        source: source.id.0.clone(),
        path: path.into(),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_place_s_folders_are_sized_largest_first() {
    let (_app, person, other) = window();
    let (root, source) = folder_place("Sized", false);
    known(
        &source,
        &root,
        &[
            ("small.txt", b"ab", None),
            ("big/one.bin", &[1u8; 300], None),
            ("big/deep/two.bin", &[2u8; 200], None),
        ],
    );
    let parts = sources_size_tree(person.clone(), source.id.0.clone(), "/".into())
        .await
        .unwrap();
    let shown: Vec<(&str, u64, u64)> = parts
        .iter()
        .map(|part| (part.name.as_str(), part.bytes, part.items))
        .collect();
    assert_eq!(shown, vec![("big", 500, 2), ("small.txt", 2, 1)]);
    assert!(parts[0].folder && !parts[1].folder);
    assert!(sources_size_tree(other, source.id.0.clone(), String::new())
        .await
        .is_err());
    assert!(sources_copies(person, Some(source.id.0.clone()))
        .await
        .is_ok());
}

#[tokio::test(flavor = "multi_thread")]
async fn the_copies_of_a_file_are_found_in_every_place_but_its_own() {
    let (_app, person, _) = window();
    let (first_root, first) = folder_place("First copies", false);
    let (second_root, second) = folder_place("Second copies", false);
    known(
        &first,
        &first_root,
        &[
            ("photo.jpg", b"same bytes", Some("cid-copies-photo")),
            ("lone.txt", b"x", None),
        ],
    );
    known(
        &second,
        &second_root,
        &[("backup/photo.jpg", b"same bytes", Some("cid-copies-photo"))],
    );

    let by_id = sources_copies_of(
        person.clone(),
        Some(first.id.0.clone()),
        "/photo.jpg".into(),
    )
    .await
    .unwrap();
    assert_eq!(by_id.len(), 1);
    assert_eq!(by_id[0].source, second.id.0);
    assert_eq!(by_id[0].path, "backup/photo.jpg");

    let by_path = sources_copies_of(
        person.clone(),
        None,
        second_root.join("backup/photo.jpg").display().to_string(),
    )
    .await
    .unwrap();
    assert_eq!(by_path.len(), 1);
    assert_eq!(by_path[0].source, first.id.0);

    assert!(
        sources_copies_of(person.clone(), Some(first.id.0.clone()), "lone.txt".into())
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        sources_copies_of(person.clone(), None, "/nowhere/at/all.txt".into())
            .await
            .unwrap()
            .is_empty()
    );

    let sets = sources_duplicates(person).await.unwrap();
    let set = sets
        .iter()
        .find(|set| set.content_id == "cid-copies-photo")
        .unwrap();
    assert_eq!(set.copies.len(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn only_copies_with_the_very_same_bytes_are_trashed() {
    let (_app, person, _) = window();
    let (root, source) = folder_place("Trash copies", false);
    known(
        &source,
        &root,
        &[
            ("keep.txt", b"identical", None),
            ("same.txt", b"identical", None),
            ("differs.txt", b"different", None),
        ],
    );
    let failed = sources_trash_duplicates(
        person,
        at(&source, "keep.txt"),
        vec![
            at(&source, "same.txt"),
            at(&source, "differs.txt"),
            at(&source, "missing.txt"),
        ],
    )
    .await
    .unwrap();
    assert!(!root.join("same.txt").exists());
    assert!(root.join("keep.txt").exists());
    assert!(root.join("differs.txt").exists());
    assert_eq!(failed.len(), 2);
    assert_eq!(
        failed[0].error,
        "Its bytes differ from the copy you keep, so it was left alone."
    );
    assert!(failed[1].path.ends_with("/missing.txt"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_of_a_place_is_opened_from_a_local_copy() {
    let (_app, person, _) = window();
    let (root, source) = folder_place("Open copies", false);
    known(&source, &root, &[("docs/report.txt", b"the report", None)]);
    let opened_at = sources_open_copy(
        person.clone(),
        source.id.0.clone(),
        "docs/report.txt".into(),
    )
    .await
    .unwrap();
    assert_eq!(std::fs::read(&opened_at).unwrap(), b"the report");
    assert!(opened_at.starts_with(&opened_dir(&source.id).display().to_string()));
    assert_eq!(
        sources_open_copy(person.clone(), source.id.0.clone(), "docs".into())
            .await
            .err()
            .as_deref(),
        Some("That's a folder.")
    );
    assert!(
        sources_open_copy(person, "src_missing".into(), "a.txt".into())
            .await
            .is_err()
    );

    let (hash, _) = whole_hash(&source, "docs/report.txt").await.unwrap();
    assert_eq!(hash, blake3::hash(b"the report"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_copy_that_is_the_kept_file_by_another_address_stays() {
    let (fake, kept) = webdav().await;
    let put = |path: &str, bytes: &[u8]| {
        let mut kept = kept.lock().unwrap();
        kept.insert(path.into(), Some(bytes.to_vec()));
    };
    put("same.txt", b"identical");
    put("copy.txt", b"identical");
    // Nothing in the addresses says that both lead to one server.
    let one = far_place(
        "One address",
        &fake.origin.replace("127.0.0.1", "localhost"),
    );
    let other = far_place("Other address", &fake.origin);
    let (hash, stat) = whole_hash(&one, "same.txt").await.unwrap();
    let keep = Keeping {
        source: &one,
        path: "same.txt",
        hash,
        stat,
    };
    let refused = trash_copy(&at(&other, "same.txt"), &keep).await;
    assert_eq!(refused.unwrap_err(), SAME_FILE);
    let names = || -> Vec<String> { kept.lock().unwrap().keys().cloned().collect() };
    assert_eq!(names(), ["", "copy.txt", "same.txt"]);
    trash_copy(&at(&other, "copy.txt"), &keep).await.unwrap();
    assert_eq!(names(), ["", "same.txt"]);
}
