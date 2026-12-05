use super::*;

fn store() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::at(dir.path().join("misty.db"));
    (dir, store)
}

fn topic(file: &str, title: &str, text: &str, stamp: &str) -> Indexed {
    Indexed {
        file: file.into(),
        title: title.into(),
        text: text.into(),
        stamp: stamp.into(),
    }
}

#[test]
fn a_stamp_changes_with_the_save_time_or_the_length() {
    let file = super::super::MemoryFile {
        name: "a.md".into(),
        content: "hello".into(),
        updated_at: "2026-11-30T10:00:00Z".into(),
        updated_by: "Ana".into(),
        ..Default::default()
    };
    assert_eq!(stamp_of(&file), "2026-11-30T10:00:00Z:5");
    let longer = super::super::MemoryFile {
        content: "hello!".into(),
        ..file.clone()
    };
    assert_ne!(stamp_of(&file), stamp_of(&longer));
}

#[test]
fn saved_topics_are_listed_as_deletable_notes_of_that_agent_only() {
    let (_dir, store) = store();
    save(
        &store,
        "space-1",
        "agent-a",
        &[],
        &[
            topic("usr_ana/zebra.md", "Zebra facts", "stripes", "s1"),
            topic("usr_ana/apple.md", "apple notes", "red fruit", "s2"),
            topic("usr_ana/MEMORY.md", "Memory", "- [Zebra](zebra.md)", "s3"),
        ],
    )
    .unwrap();
    save(
        &store,
        "space-1",
        "agent-b",
        &[],
        &[topic("usr_ana/other.md", "Other", "not mine", "s4")],
    )
    .unwrap();

    let listed = notes(&store, "space-1", "agent-a").unwrap();
    let titles: Vec<&str> = listed.iter().map(|note| note.title.as_str()).collect();
    assert_eq!(titles, ["apple notes", "Zebra facts"]);
    assert_eq!(listed[0].id, "space:usr_ana/apple.md");
    assert_eq!(listed[0].source, SOURCE);
    assert_eq!(listed[0].content, "red fruit");
    assert!(listed.iter().all(|note| note.deletable));

    assert!(notes(&store, "space-2", "agent-a").unwrap().is_empty());
}

#[test]
fn saving_again_replaces_a_topic_and_drops_the_gone_ones() {
    let (_dir, store) = store();
    save(
        &store,
        "s",
        "a",
        &[],
        &[
            topic("keep.md", "Keep", "first", "1"),
            topic("drop.md", "Drop", "bye", "1"),
        ],
    )
    .unwrap();
    save(
        &store,
        "s",
        "a",
        &["drop.md".into()],
        &[topic("keep.md", "Keep", "second", "2")],
    )
    .unwrap();

    let stamps = known_stamps(&store, "s", "a").unwrap();
    assert_eq!(stamps.len(), 1);
    assert_eq!(stamps.get("keep.md").map(String::as_str), Some("2"));
    let listed = notes(&store, "s", "a").unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].content, "second");
}

#[test]
fn matching_searches_full_text_or_falls_back_to_like() {
    let (_dir, store) = store();
    save(
        &store,
        "s",
        "a",
        &[],
        &[
            topic(
                "deploy.md",
                "Deploy",
                "Staging deploys from the release branch",
                "1",
            ),
            topic("food.md", "Food", "Ana likes ramen", "1"),
        ],
    )
    .unwrap();
    save(
        &store,
        "s",
        "b",
        &[],
        &[topic(
            "deploy.md",
            "Deploy",
            "another agent's deploy notes",
            "1",
        )],
    )
    .unwrap();

    let hits = matching(&store, "s", "a", "\"dep\" OR \"plo\"", "deploy", 10).unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].title, "Deploy");
    assert!(hits[0].text.contains("release branch"));

    let liked = matching(&store, "s", "a", "", " ramen ", 10).unwrap();
    assert_eq!(liked.len(), 1);
    assert_eq!(liked[0].title, "Food");

    assert!(matching(&store, "s", "a", "", "sushi", 10)
        .unwrap()
        .is_empty());

    let capped = matching(&store, "s", "a", "", "a", 1).unwrap();
    assert_eq!(capped.len(), 1);
}
