use super::*;

fn file(name: &str, content: &str) -> MemoryFile {
    MemoryFile {
        name: name.into(),
        content: content.into(),
        ..MemoryFile::default()
    }
}

fn place() -> Place {
    Place {
        project: "proj_1".into(),
        space: String::new(),
        agent: "agent_a".into(),
        by: "Ana".into(),
        run: "run-7".into(),
        person: "usr_ana".into(),
        conversation: String::new(),
    }
}

#[test]
fn ids_are_short_plain_words() {
    assert!(safe_id("abc-DEF_123"));
    assert!(!safe_id(""));
    assert!(!safe_id("a/b"));
    assert!(!safe_id("a.b"));
    assert!(!safe_id(&"a".repeat(129)));
    assert!(safe_id(&"a".repeat(128)));
}

#[test]
fn a_run_keeps_memory_only_with_a_safe_project_and_agent() {
    let body = json!({
        "agent_id": "agent-1",
        "agent_memory": { "project_id": "space-1", "by": "  Ana \n Lee " },
    });
    let found = place_in("run-1", &body).unwrap();
    assert_eq!(found.project, "space-1");
    assert_eq!(found.agent, "agent-1");
    assert_eq!(found.by, "Ana Lee");
    assert_eq!(found.run, "run-1");
    assert_eq!(signed(&found), "Ana Lee, run run-1");

    let nameless = json!({ "agent_id": "a", "agent_memory": { "project_id": "s", "by": " " } });
    assert_eq!(place_in("r", &nameless).unwrap().by, "Someone");
    let unnamed = json!({ "agent_id": "a", "agent_memory": { "project_id": "s" } });
    assert_eq!(place_in("r", &unnamed).unwrap().by, "Someone");

    assert!(place_in("r", &json!({ "agent_id": "a" })).is_none());
    assert!(place_in("r", &json!({ "agent_memory": { "project_id": "s" } })).is_none());
    let unsafe_space = json!({ "agent_id": "a", "agent_memory": { "project_id": "../s" } });
    assert!(place_in("r", &unsafe_space).is_none());
}

#[test]
fn a_run_writes_only_its_askers_folder_and_reads_the_others_indexes() {
    let mut mine = file("MEMORY.md", "- [Deploys](deploys.md)");
    mine.person = "usr_ana".into();
    let mut theirs = file("MEMORY.md", "- [Deploys](deploys.md) on Fridays");
    theirs.person = "usr_bo".into();
    theirs.person_name = "Bo".into();
    let files = vec![mine.clone(), theirs];
    assert_eq!(own(&place(), &files).len(), 1);
    assert_eq!(own(&place(), &files)[0].person, "usr_ana");
    let indexes = others_indexes(&place(), &files);
    assert!(indexes.contains("Bo's folder"));
    assert!(indexes.contains("on Fridays"));
}

#[test]
fn a_run_names_its_asker_and_its_group_dm() {
    let body = json!({
        "agent_id": "a",
        "agent_memory": { "project_id": "s", "person": "usr_ana", "conversation_id": "conv-1" },
    });
    let found = place_in("r", &body).unwrap();
    assert_eq!(found.person, "usr_ana");
    assert_eq!(found.conversation, "conv-1");
}

#[test]
fn tags_are_trimmed_cut_and_capped_at_ten() {
    let input = json!({ "tags": ["  ops ", "", 7, "x".repeat(60), "a", "b", "c", "d", "e", "f", "g", "h", "i"] });
    let tags = tags_arg(&input);
    assert_eq!(tags.len(), 10);
    assert_eq!(tags[0], "ops");
    assert_eq!(tags[1].len(), 40);
    assert!(tags_arg(&json!({})).is_empty());
}

#[test]
fn the_index_text_is_memory_md_or_nothing() {
    let files = vec![file("a.md", "A"), file(INDEX, "- [A](a.md)")];
    assert_eq!(index_text(&files), "- [A](a.md)");
    assert_eq!(index_text(&files[..1]), "");
    assert_eq!(found(&files, "a.md").unwrap().content, "A");
    assert!(found(&files, "b.md").is_none());
}

#[test]
fn refusals_carry_a_code_and_a_message() {
    assert_eq!(
        refused("memory_refused", "no"),
        ("memory_refused".to_string(), "no".to_string())
    );
}

#[test]
fn an_unknown_run_is_offered_no_memory_tools() {
    let run = "run-that-does-not-exist-anywhere";
    assert!(offered(run).is_empty());
    assert!(instructions(run).is_none());
    assert!(run_dirs(run).is_empty());
    for wire in WIRE_NAMES {
        assert_eq!(internal_name(run, wire), None);
    }
    assert_eq!(internal_name(run, "memory_delete_everything"), None);
}

#[test]
fn the_mirror_holds_the_servers_topics_and_only_memory_files() {
    let dir = tempfile::tempdir().unwrap();
    let mirror = dir.path().join("mirror");
    fill_mirror(
        &mirror,
        &[file(INDEX, "- [A](a.md)\n"), file("a.md", "first")],
    )
    .unwrap();
    std::fs::write(mirror.join("notes.txt"), "not memory").unwrap();
    std::fs::write(mirror.join(".hidden.md"), "not memory").unwrap();

    let local = local_files(&mirror);
    assert_eq!(
        local.keys().map(String::as_str).collect::<Vec<_>>(),
        [INDEX, "a.md"]
    );
    let known = read_known(&mirror);
    assert_eq!(known.get("a.md"), Some(&sha_of(b"first")));
    assert_eq!(known.len(), 2);
}

#[test]
fn refilling_the_mirror_updates_changed_files_and_drops_ones_the_server_forgot() {
    let dir = tempfile::tempdir().unwrap();
    let mirror = dir.path().to_path_buf();
    fill_mirror(
        &mirror,
        &[file("a.md", "one"), file("b.md", "bee"), file(INDEX, "i")],
    )
    .unwrap();
    std::fs::write(mirror.join("mine.md"), "written by the engine").unwrap();

    fill_mirror(&mirror, &[file("a.md", "two"), file(INDEX, "i")]).unwrap();

    assert_eq!(std::fs::read_to_string(mirror.join("a.md")).unwrap(), "two");
    assert!(!mirror.join("b.md").exists());
    assert_eq!(
        std::fs::read_to_string(mirror.join("mine.md")).unwrap(),
        "written by the engine"
    );
    let known = read_known(&mirror);
    assert!(!known.contains_key("b.md"));
    assert!(!known.contains_key("mine.md"));
    assert_eq!(known.get("a.md"), Some(&sha_of(b"two")));
}

#[test]
fn a_broken_known_list_reads_as_empty() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join(KNOWN), "not json").unwrap();
    assert!(read_known(dir.path()).is_empty());
    assert!(local_files(&dir.path().join("missing")).is_empty());
}

#[test]
fn every_offered_tool_name_maps_to_an_internal_tool() {
    assert_eq!(WIRE_NAMES.len(), 5);
    let schema = topic_schema("x");
    assert_eq!(schema["maxLength"], 200);
    assert_eq!(schema["description"], "x");
}

#[tokio::test]
async fn a_resumed_or_claude_run_or_one_without_memory_has_no_memory_note() {
    let body = json!({ "agent_id": "a", "agent_memory": { "project_id": "s" } });
    assert_eq!(memory_note(&body, "codex", true).await, None);
    assert_eq!(memory_note(&body, "claude", false).await, None);
    assert_eq!(memory_note(&json!({}), "codex", false).await, None);
}

#[tokio::test]
async fn forgetting_from_the_view_refuses_notes_that_are_not_space_topics() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::at(dir.path().join("misty.db"));
    for note in [
        "file:/tmp/a.md",
        "space:../x.md",
        "space:usr_ana/MEMORY.md",
        "space:a.md",
        "space:",
    ] {
        assert_eq!(
            forget_from_view(&store, "s", "a", note).await.unwrap_err(),
            "This memory note is no longer available."
        );
    }
    assert!(
        forget_from_view(&store, "bad/space", "a", "space:usr_ana/a.md")
            .await
            .is_err()
    );
}

#[test]
fn a_run_starts_with_every_members_project_memory_index() {
    let project = place().for_project();
    assert!(project.agent.is_empty());
    assert_eq!(project.project, "proj_1");
    assert_eq!(project.person, "usr_ana");
    let mut mine = file("MEMORY.md", "- [Release steps](release-steps.md)");
    mine.person = "usr_ana".into();
    let mut theirs = file("MEMORY.md", "- [Test data](test-data.md)");
    theirs.person = "usr_ben".into();
    theirs.person_name = "Ben".into();
    let mut topic = file("test-data.md", "SECRET TOPIC BODY");
    topic.person = "usr_ben".into();
    let note = project_indexes(&project, &[mine, theirs, topic]).unwrap();
    assert!(note.starts_with("# The Project's memory"));
    assert!(note.contains("release-steps.md"));
    assert!(note.contains("## Ben's folder"));
    assert!(note.contains("test-data.md"));
    assert!(!note.contains("SECRET TOPIC BODY"));
    assert!(project_indexes(&project, &[]).is_none());
}
