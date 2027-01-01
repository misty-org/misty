use super::super::testing::{far_place, folder_place, indexed, opened, written};
use super::*;

fn said(source: &Source, path: &str, body: &str) {
    let name = misty_core::sources::store::name_of(path).to_owned();
    opened()
        .content()
        .put(&source.id.0, path, &name, body)
        .unwrap();
    opened().content().commit().unwrap();
}

fn asked(query: &str, under: &Under) -> Vec<serde_json::Value> {
    let all = opened().list().unwrap();
    search(query, &all, under, 10)
        .unwrap()
        .iter()
        .map(|found| serde_json::to_value(found).unwrap())
        .collect()
}

#[test]
fn what_files_say_is_found_and_each_hit_names_its_item() {
    let (root, source) = folder_place("Notes", true);
    let norway: &[u8] = b"zebrafjordal crossing";
    let home: &[u8] = b"zebrafjordal at home";
    written(
        &source,
        &root,
        &[("trips/norway.md", norway, None), ("home.md", home, None)],
    );
    said(&source, "trips/norway.md", "zebrafjordal crossing");
    said(&source, "home.md", "zebrafjordal at home");

    let mut paths: Vec<String> = asked("zebrafjordal", &None)
        .iter()
        .map(|found| {
            assert_eq!(found["item"]["kind"], "disk");
            found["item"]["entry"]["path"].as_str().unwrap().to_owned()
        })
        .collect();
    paths.sort();
    assert_eq!(
        paths,
        vec![
            root.join("home.md").display().to_string(),
            root.join("trips").join("norway.md").display().to_string(),
        ]
    );

    let all = opened().list().unwrap();
    let trips = under_folder(&all, &root.join("trips"));
    assert_eq!(trips, Some((source.id.0.clone(), "trips".to_owned())));
    let under = asked("zebrafjordal", &trips);
    assert_eq!(under.len(), 1);
    assert_eq!(under[0]["item"]["entry"]["name"], "norway.md");

    std::fs::remove_file(root.join("home.md")).unwrap();
    assert_eq!(asked("zebrafjordal", &None).len(), 1);
}

#[test]
fn a_hit_in_a_place_that_is_gone_is_dropped() {
    let hit = Hit {
        source: "src_nowhere".into(),
        path: "a.txt".into(),
        name: "a.txt".into(),
        score: 1.0,
        snippet: String::new(),
    };
    assert!(found(&opened().list().unwrap(), hit).is_none());
}

#[test]
fn names_in_storage_are_found_with_their_tags_and_size() {
    let source = far_place("Shared", "http://127.0.0.1:9");
    let store = indexed(
        &source,
        &[
            ("work/quokkaplan.txt", 12, None),
            ("quokkaplan.md", 3, None),
        ],
    );
    let tag = misty_core::sources::store::Tag {
        name: "Red".into(),
        color: 6,
    };
    store
        .set_tags("work/quokkaplan.txt", std::slice::from_ref(&tag))
        .unwrap();
    assert_eq!(asked("quokkaplan", &None).len(), 2);
    let inside = asked("QUOKKAPLAN", &Some((source.id.0.clone(), "work".into())));
    assert_eq!(inside.len(), 1);
    let item = &inside[0]["item"];
    assert_eq!(item["kind"], "source");
    assert_eq!(item["source"], source.id.0.as_str());
    assert_eq!(item["writable"], true);
    assert_eq!(item["stat"]["size"], 12);
    assert_eq!(item["stat"]["tags"][0]["name"], "Red");
}

#[test]
fn a_place_file_is_previewed_with_its_content_id_and_only_storage_takes_writes() {
    let (root, source) = folder_place("Preview place", false);
    std::fs::write(root.join("pic.txt"), b"twelve bytes").unwrap();
    let modified = tauri::async_runtime::block_on(
        bytes::direct_provider_for(&source).unwrap().stat("pic.txt"),
    )
    .unwrap()
    .modified;
    let store = opened().store(&source.id).unwrap();
    let seen = misty_core::sources::store::Seen {
        path: "pic.txt".into(),
        kind: misty_core::sources::store::FILE,
        size: 12,
        modified,
        inode: None,
    };
    store.put(store.begin_walk().unwrap(), &[seen]).unwrap();
    store
        .set_content("pic.txt", Some("cid-preview-pic"), 2)
        .unwrap();
    let preview = |path: &str| items::provider_for_preview(&source.id.0, path);
    let (_, stat, content) = preview("pic.txt").unwrap();
    assert_eq!(stat.size, 12);
    assert_eq!(content.as_deref(), Some("cid-preview-pic"));
    std::fs::write(root.join("pic.txt"), b"changed since").unwrap();
    assert_eq!(preview("pic.txt").unwrap().2, None);
    assert!(preview("gone.txt").is_err());
    assert!(items::provider_for_preview("src_missing", "a").is_err());

    assert_eq!(
        items::storage_of(&source.id.0).err().as_deref(),
        Some("That place is changed in its own folder on this computer.")
    );
    let far = far_place("Writable", "http://127.0.0.1:9");
    assert!(items::storage_of(&far.id.0).is_ok());
}
