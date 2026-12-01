use std::path::PathBuf;

use sources::{store::Seen, SourceKind};

use super::*;

fn opened() -> &'static Sources {
    let dir = tempfile::Builder::new()
        .prefix("misty-search-data-")
        .tempdir()
        .unwrap()
        .keep();
    Sources::open(&dir).unwrap()
}

fn folder_place(name: &str) -> (PathBuf, Source) {
    let root = tempfile::Builder::new()
        .prefix("misty-search-")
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
            true,
        )
        .unwrap();
    (root, source)
}

fn computer_place(root: &str) -> Source {
    opened()
        .add(
            SourceKind::Computer,
            "Laptop",
            Origin::Computer {
                device: format!("device-{root}"),
                device_name: "Laptop".into(),
                source: "src_far".into(),
                root: root.into(),
            },
            false,
        )
        .unwrap()
}

fn said(source: &Source, path: &str, body: &str) {
    let name = sources::store::name_of(path).to_owned();
    opened()
        .content()
        .put(&source.id.0, path, &name, body)
        .unwrap();
    opened().content().commit().unwrap();
}

#[test]
fn content_search_names_each_hit_by_its_full_path() {
    let (root, source) = folder_place("Notes");
    std::fs::create_dir_all(root.join("trips")).unwrap();
    std::fs::write(root.join("trips/norway.md"), b"zebrafjordal crossing").unwrap();
    std::fs::write(root.join("home.md"), b"zebrafjordal at home").unwrap();
    said(&source, "trips/norway.md", "zebrafjordal crossing");
    said(&source, "home.md", "zebrafjordal at home");

    let found = search_content("zebrafjordal", None, 10).unwrap();
    let mut paths: Vec<String> = found.iter().map(|(_, full)| full.clone()).collect();
    paths.sort();
    assert_eq!(
        paths,
        vec![
            root.join("home.md").display().to_string(),
            root.join("trips").join("norway.md").display().to_string(),
        ]
    );

    let under = search_content("zebrafjordal", Some(&root.join("trips")), 10).unwrap();
    assert_eq!(under.len(), 1);
    assert_eq!(under[0].0.path, "trips/norway.md");

    let all = opened().list().unwrap();
    let item = found_item(opened(), &all, under[0].0.clone()).unwrap();
    assert_eq!(item["item"]["kind"], "disk");
    assert_eq!(item["item"]["entry"]["name"], "norway.md");

    std::fs::remove_file(root.join("home.md")).unwrap();
    let gone = found
        .iter()
        .find(|(hit, _)| hit.path == "home.md")
        .unwrap()
        .0
        .clone();
    assert!(found_item(opened(), &all, gone).is_none());
}

#[test]
fn a_hit_in_a_place_that_is_gone_is_dropped() {
    let hits = vec![Hit {
        source: "src_nowhere".into(),
        path: "a.txt".into(),
        name: "a.txt".into(),
        score: 1.0,
        snippet: String::new(),
        at_ms: None,
    }];
    assert!(with_full(&opened().list().unwrap(), hits.clone()).is_empty());
    assert!(found_item(opened(), &[], hits[0].clone()).is_none());
}

#[test]
fn a_hit_on_another_computer_is_named_by_its_address() {
    let source = computer_place("Shared");
    let store = opened().store(&source.id).unwrap();
    let walk = store.begin_walk().unwrap();
    store
        .put(
            walk,
            &[Seen {
                path: "plan.txt".into(),
                kind: sources::store::FILE,
                size: 12,
                modified: 5,
                inode: None,
            }],
        )
        .unwrap();
    let hit = Hit {
        source: source.id.0.clone(),
        path: "plan.txt".into(),
        name: "plan.txt".into(),
        score: 2.0,
        snippet: "the plan".into(),
        at_ms: Some(1500),
    };
    let all = opened().list().unwrap();
    let full = with_full(&all, vec![hit.clone()]);
    assert_eq!(full[0].1, format!("{}/plan.txt", source.uri()));

    let item = found_item(opened(), &all, hit.clone()).unwrap();
    assert_eq!(item["item"]["kind"], "source");
    assert_eq!(item["item"]["writable"], true);
    assert_eq!(item["item"]["stat"]["size"], 12);
    assert_eq!(item["atMs"], 1500);
    assert_eq!(item["snippet"], "the plan");

    let missing = Hit {
        path: "nothing.txt".into(),
        ..hit
    };
    assert!(found_item(opened(), &all, missing).is_none());
}

#[test]
fn an_agent_search_needs_words_and_returns_at_most_its_limit() {
    let (root, source) = folder_place("Agent notes");
    for index in 0..4 {
        let name = format!("quokkavelt-{index}.md");
        std::fs::write(root.join(&name), b"quokkavelt").unwrap();
        said(&source, &name, "quokkavelt");
    }
    assert_eq!(
        agent_search_content(&json!({ "query": "  " })).unwrap_err(),
        "Say query."
    );
    assert_eq!(agent_search_content(&json!({})).unwrap_err(), "Say query.");
    let found = agent_search_content(&json!({ "query": "quokkavelt", "limit": 2 })).unwrap();
    assert_eq!(found["query"], "quokkavelt");
    let results = found["results"].as_array().unwrap();
    assert_eq!(results.len(), 2);
    assert!(results[0]["path"]
        .as_str()
        .unwrap()
        .starts_with(&root.display().to_string()));
    assert!(results[0]["atSeconds"].is_null());

    let none = agent_search_content(&json!({ "query": "nothingwouldmatchthis" })).unwrap();
    assert!(none["results"].as_array().unwrap().is_empty());
}

#[test]
fn a_place_file_is_previewed_with_its_content_id_and_only_far_places_take_writes() {
    let (root, source) = folder_place("Preview place");
    std::fs::write(root.join("pic.txt"), b"twelve bytes").unwrap();
    let store = opened().store(&source.id).unwrap();
    let walk = store.begin_walk().unwrap();
    store
        .put(
            walk,
            &[Seen {
                path: "pic.txt".into(),
                kind: sources::store::FILE,
                size: 12,
                modified: 1,
                inode: None,
            }],
        )
        .unwrap();
    store
        .set_content("pic.txt", Some("cid-preview-pic"), 2)
        .unwrap();
    let (_, stat, content) = super::super::provider_for_preview(&source.id.0, "pic.txt").unwrap();
    assert_eq!(stat.size, 12);
    assert_eq!(content.as_deref(), Some("cid-preview-pic"));
    assert!(super::super::provider_for_preview(&source.id.0, "gone.txt").is_err());
    assert!(super::super::provider_for_preview("src_missing", "a").is_err());

    assert_eq!(
        super::super::writer_of(&source.id.0).err().as_deref(),
        Some("That place is changed in Files' own folders, not here.")
    );
    let far = computer_place("Writable");
    assert!(matches!(
        super::super::writer_of(&far.id.0),
        Ok((_, super::super::Writer::Computer(_)))
    ));
}
