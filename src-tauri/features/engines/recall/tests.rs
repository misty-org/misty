use super::*;

struct Home {
    _lock: parking_lot::MutexGuard<'static, ()>,
    saved: Vec<(&'static str, Option<std::ffi::OsString>)>,
    dir: tempfile::TempDir,
}

impl Home {
    fn new() -> Self {
        let lock = crate::engines::support::paths::HOME_ENV_LOCK.lock();
        let dir = tempfile::tempdir().unwrap();
        let saved = ["HOME", "USERPROFILE", "CODEX_HOME"]
            .into_iter()
            .map(|key| (key, std::env::var_os(key)))
            .collect();
        std::env::set_var("HOME", dir.path());
        std::env::remove_var("USERPROFILE");
        std::env::remove_var("CODEX_HOME");
        Self {
            _lock: lock,
            saved,
            dir,
        }
    }

    fn path(&self) -> &Path {
        self.dir.path()
    }

    fn write(&self, relative: &str, text: &str) -> PathBuf {
        let path = self.dir.path().join(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
        path
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        for (key, value) in &self.saved {
            match value {
                Some(value) => std::env::set_var(key, value),
                None => std::env::remove_var(key),
            }
        }
    }
}

fn store() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::at(dir.path().join("misty.db"));
    (dir, store)
}

fn said(store: &Store, account: &str, agent: &str, role: &str, at: &str, text: &str) {
    store
        .connect()
        .unwrap()
        .execute(
            "INSERT INTO chat_recall (text, account, agent_id, conversation, role, at, message)
             VALUES (?1, ?2, ?3, 'c1', ?4, ?5, 'm')",
            rusqlite::params![text, account, agent, role, at],
        )
        .unwrap();
}

fn codex_db(path: &Path, rows: &[(&str, &str, &str, i64)]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let connection = Connection::open(path).unwrap();
    connection
        .execute_batch(
            "CREATE TABLE stage1_outputs (thread_id TEXT, raw_memory TEXT, rollout_summary TEXT,
             source_updated_at INTEGER)",
        )
        .unwrap();
    for (thread, memory, summary, at) in rows {
        connection
            .execute(
                "INSERT INTO stage1_outputs VALUES (?1, ?2, ?3, ?4)",
                rusqlite::params![thread, memory, summary, at],
            )
            .unwrap();
    }
}

#[test]
fn text_is_cut_into_paragraph_chunks_under_the_chunk_size() {
    let mut found = Vec::new();
    let long = "word ".repeat(200);
    chunks("note", &format!("First para.\n\n  \n\n{long}"), &mut found);
    assert_eq!(found[0].text, "First para.");
    assert!(found.len() >= 4);
    assert!(found
        .iter()
        .all(|chunk| chunk.text.chars().count() < CHUNK_CHARS + 5));
    assert!(found.iter().all(|chunk| chunk.source == "note"));
    assert_eq!(found[1].as_ref(), found[1].text);
}

#[test]
fn queries_become_quoted_trigram_alternatives() {
    assert_eq!(pieces("Deploy"), "\"dep\" OR \"epl\" OR \"plo\" OR \"loy\"");
    assert_eq!(pieces("abab"), "\"aba\" OR \"bab\"");
    assert_eq!(pieces("a b-cd"), "");
    let words: Vec<String> = (0..50).map(|n| format!("x{n:02}y")).collect();
    let many = pieces(&words.join(" "));
    assert_eq!(many.matches(" OR ").count(), 39);
}

#[test]
fn search_needs_an_agent_chat() {
    let (_dir, store) = store();
    assert!(search(&store, "", "a", "codex", None, None, "x", 0).is_err());
    assert!(search(&store, "acc", "", "codex", None, None, "x", 0).is_err());
}

#[test]
fn search_finds_this_agents_chat_with_typos_and_says_who_said_it() {
    let _home = Home::new();
    let (_dir, store) = store();
    said(
        &store,
        "acc",
        "agent-1",
        "user",
        "2026-11-02T10:00:00Z",
        "Remember the deployment password rotation happens on fridays",
    );
    said(
        &store,
        "acc",
        "agent-1",
        "assistant",
        "2026-11-03T10:00:00Z",
        "I will rotate the staging keys on friday",
    );
    said(
        &store,
        "acc",
        "agent-2",
        "user",
        "2026-11-04",
        "deployment for another agent",
    );

    let found = search(&store, "acc", "agent-1", "none", None, None, "deploymnt", 0).unwrap();
    assert!(found.starts_with("[chat, you, 2026-11-02] Remember the deployment"));
    assert!(!found.contains("another agent"));

    let mine = search(
        &store,
        "acc",
        "agent-1",
        "none",
        None,
        None,
        "staging keys",
        0,
    )
    .unwrap();
    assert!(mine.contains("[chat, me, 2026-11-03]"));

    let nothing = search(&store, "acc", "agent-1", "none", None, None, "zz", 0).unwrap();
    assert_eq!(nothing, "Nothing in your memory matches that.");
}

#[test]
fn notes_rank_above_chat_and_the_limit_is_kept() {
    let home = Home::new();
    let (_dir, store) = store();
    let folder = home.path().join("project");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(
        folder.join("AGENTS.md"),
        "Release checklist: tag then publish",
    )
    .unwrap();
    for day in 1..=9 {
        said(
            &store,
            "acc",
            "a",
            "user",
            &format!("2026-11-0{day}"),
            &format!("release checklist item {day}"),
        );
    }
    let found = search(
        &store,
        "acc",
        "a",
        "none",
        Some(&folder),
        None,
        "release checklist",
        3,
    )
    .unwrap();
    let hits: Vec<&str> = found.split("\n\n").collect();
    assert_eq!(hits.len(), 3);
    assert!(hits[0].starts_with("[note: project instructions · project/AGENTS.md]"));

    let many = search(&store, "acc", "a", "none", None, None, "release", 50).unwrap();
    assert_eq!(many.split("\n\n").count(), 9);
    let default = search(&store, "acc", "a", "none", None, None, "release", 0).unwrap();
    assert_eq!(default.split("\n\n").count(), MAX_HITS);
}

#[test]
fn search_includes_the_agents_space_memory() {
    let _home = Home::new();
    let (_dir, store) = store();
    store
        .connect()
        .unwrap()
        .execute(
            "INSERT INTO agent_memory_recall (text, title, space_id, agent_id, file, stamp)
             VALUES ('Deploys go out on tuesdays', 'Deploy days', 'space-1', 'a', 'deploy.md', '1')",
            [],
        )
        .unwrap();
    let found = search(
        &store,
        "acc",
        "a",
        "none",
        None,
        Some("space-1"),
        "tuesdays",
        0,
    )
    .unwrap();
    assert_eq!(
        found,
        "[note: Space memory · Deploy days] Deploys go out on tuesdays"
    );
    let elsewhere = search(&store, "acc", "a", "none", None, Some(""), "tuesdays", 0).unwrap();
    assert_eq!(elsewhere, "Nothing in your memory matches that.");
}

#[test]
fn unreadable_memory_is_reported_after_the_hits() {
    let home = Home::new();
    let (_dir, store) = store();
    home.write(
        ".gemini/GEMINI.md",
        &"x".repeat(MAX_NOTE_BYTES as usize + 1),
    );
    said(&store, "acc", "a", "user", "2026-11-01", "hello there");
    let found = search(&store, "acc", "a", "gemini", None, None, "hello", 0).unwrap();
    assert_eq!(
        found,
        "[chat, you, 2026-11-01] hello there\n\nCouldn't read Gemini CLI's memory."
    );
}

#[test]
fn warnings_name_each_engines_memory() {
    assert_eq!(warning_for("Codex memory"), "Couldn't read Codex's memory.");
    assert_eq!(
        warning_for("project instructions"),
        "Couldn't read the project's instruction files."
    );
    assert_eq!(warning_for("Grok memory"), "Couldn't read Grok's memory.");
    assert_eq!(
        warning_for("Hermes memory"),
        "Couldn't read Hermes's memory."
    );
    assert_eq!(
        warning_for("Claude Code memory"),
        "Couldn't read Claude Code's memory."
    );
    assert_eq!(warning_for("Space memory"), "Couldn't read Space memory.");
}

#[test]
fn a_note_is_titled_by_its_folder_and_name() {
    assert_eq!(
        note_title(Path::new("/a/memory/deploy.md")),
        "memory/deploy.md"
    );
    assert_eq!(note_title(Path::new("deploy.md")), "deploy.md");
}

#[test]
fn file_notes_skip_missing_folders_and_repeats_and_flag_large_files() {
    let dir = tempfile::tempdir().unwrap();
    let mut notes = MemoryNotes::default();
    let mut seen = BTreeSet::new();
    let good = dir.path().join("AGENTS.md");
    std::fs::write(&good, "rules").unwrap();
    let big = dir.path().join("big.md");
    std::fs::write(&big, vec![b'x'; MAX_NOTE_BYTES as usize + 1]).unwrap();

    add_file_note(&good, "project instructions", &mut notes, &mut seen);
    add_file_note(&good, "project instructions", &mut notes, &mut seen);
    add_file_note(
        &dir.path().join("missing.md"),
        "project instructions",
        &mut notes,
        &mut seen,
    );
    add_file_note(dir.path(), "project instructions", &mut notes, &mut seen);
    add_file_note(&big, "Codex memory", &mut notes, &mut seen);
    let bigger = dir.path().join("bigger.md");
    std::fs::write(&bigger, vec![b'x'; MAX_NOTE_BYTES as usize + 2]).unwrap();
    add_file_note(&bigger, "Codex memory", &mut notes, &mut seen);

    assert_eq!(notes.notes.len(), 1);
    assert_eq!(notes.notes[0].id, format!("file:{}", good.display()));
    assert_eq!(notes.notes[0].content, "rules");
    assert_eq!(notes.errors, ["Couldn't read Codex's memory."]);
}

#[cfg(unix)]
#[test]
fn markdown_trees_read_nested_notes_but_no_links_or_other_files() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("memory");
    std::fs::create_dir_all(root.join("deep/er")).unwrap();
    std::fs::write(root.join("a.md"), "A").unwrap();
    std::fs::write(root.join("deep/er/b.MD"), "B").unwrap();
    std::fs::write(root.join("c.txt"), "C").unwrap();
    let outside = dir.path().join("outside.md");
    std::fs::write(&outside, "secret").unwrap();
    std::os::unix::fs::symlink(&outside, root.join("link.md")).unwrap();
    std::os::unix::fs::symlink(dir.path(), root.join("loop")).unwrap();

    let mut notes = MemoryNotes::default();
    let mut seen = BTreeSet::new();
    add_markdown_tree(&root, "Hermes memory", &mut notes, &mut seen);
    add_markdown_tree(
        &dir.path().join("missing"),
        "Hermes memory",
        &mut notes,
        &mut seen,
    );
    let mut titles: Vec<&str> = notes.notes.iter().map(|note| note.title.as_str()).collect();
    titles.sort();
    assert_eq!(titles, ["er/b.MD", "memory/a.md"]);
    assert!(notes.errors.is_empty());
}

#[test]
fn project_instructions_are_read_from_the_folder_and_its_parents() {
    let dir = tempfile::tempdir().unwrap();
    let inner = dir.path().join("repo/app");
    std::fs::create_dir_all(&inner).unwrap();
    std::fs::write(dir.path().join("repo/CLAUDE.md"), "repo rules").unwrap();
    std::fs::write(inner.join("AGENTS.md"), "app rules").unwrap();
    std::fs::write(inner.join("GEMINI.md"), "gemini rules").unwrap();
    let mut notes = MemoryNotes::default();
    let mut seen = BTreeSet::new();
    project_instructions(Some(&inner), &mut notes, &mut seen);
    project_instructions(None, &mut notes, &mut seen);
    let contents: Vec<&str> = notes
        .notes
        .iter()
        .map(|note| note.content.as_str())
        .collect();
    assert_eq!(contents, ["app rules", "gemini rules", "repo rules"]);
}

#[test]
fn grok_slugs_lowercase_the_folder_name() {
    assert_eq!(
        grok_slug(Path::new("/x/My App.v2")).as_deref(),
        Some("my-app-v2")
    );
    assert_eq!(grok_slug(Path::new("/")), None);
}

#[test]
fn claude_memory_lives_under_the_projects_folder_named_after_the_path() {
    let home = Home::new();
    let dir = claude_memory_dir(Path::new("/Users/ana/my app")).unwrap();
    assert_eq!(
        dir,
        home.path()
            .join(".claude/projects/-Users-ana-my-app/memory")
    );
}

#[test]
fn claude_memory_reads_the_global_file_and_the_projects_memory() {
    let home = Home::new();
    let folder = home.path().join("work");
    std::fs::create_dir_all(&folder).unwrap();
    home.write(".claude/CLAUDE.md", "global rules");
    let memory = claude_memory_dir(&folder).unwrap();
    std::fs::create_dir_all(&memory).unwrap();
    std::fs::write(memory.join("MEMORY.md"), "index").unwrap();
    std::fs::write(memory.join("user_role.md"), "Ana is a designer").unwrap();

    let found = memory_notes("claude", Some(&folder));
    let titles: Vec<(&str, &str)> = found
        .notes
        .iter()
        .map(|note| (note.source.as_str(), note.title.as_str()))
        .collect();
    assert_eq!(
        titles,
        [
            ("Claude Code memory", ".claude/CLAUDE.md"),
            ("Claude Code memory", "memory/MEMORY.md"),
            ("Claude Code memory", "memory/user_role.md"),
        ]
    );
    assert!(found.errors.is_empty());
}

#[test]
fn codex_memory_reads_its_database_newest_first_and_joins_memory_and_summary() {
    let home = Home::new();
    codex_db(
        &home.path().join(".codex/memories_1.sqlite"),
        &[
            ("t-old", "old memory", "", 1),
            ("t-new", " new memory ", " the summary ", 2),
            ("t-empty", " ", "", 3),
            ("t-summary", "", "only summary", 0),
        ],
    );
    home.write(".codex/AGENTS.md", "codex rules");

    let found = memory_notes("codex", None);
    let notes: Vec<(&str, &str)> = found
        .notes
        .iter()
        .map(|note| (note.id.as_str(), note.content.as_str()))
        .collect();
    assert_eq!(notes.len(), 4);
    assert!(notes.contains(&("codex:t-new", "new memory\n\nthe summary")));
    assert!(notes.contains(&("codex:t-summary", "only summary")));
    assert!(notes.contains(&("codex:t-old", "old memory")));
    assert!(!notes.iter().any(|(id, _)| *id == "codex:t-empty"));
    let rules = found
        .notes
        .iter()
        .find(|note| note.id.starts_with("file:"))
        .unwrap();
    assert_eq!(rules.content, "codex rules");
}

#[test]
fn codex_memory_follows_codex_home_and_reports_a_broken_database() {
    let home = Home::new();
    let elsewhere = home.path().join("custom-codex");
    std::env::set_var("CODEX_HOME", &elsewhere);
    assert_eq!(
        codex_memory_db().unwrap(),
        elsewhere.join("memories_1.sqlite")
    );
    assert!(memory_notes("codex", None).notes.is_empty());

    std::fs::create_dir_all(&elsewhere).unwrap();
    Connection::open(elsewhere.join("memories_1.sqlite"))
        .unwrap()
        .execute_batch("CREATE TABLE other (x)")
        .unwrap();
    let found = memory_notes("codex", None);
    assert_eq!(found.errors, ["Couldn't read Codex's memory."]);
}

#[test]
fn hermes_gemini_and_other_engines_read_their_own_files() {
    let home = Home::new();
    home.write(".hermes/SOUL.md", "soul");
    home.write(".hermes/memories/people/ana.md", "Ana");
    home.write(".gemini/GEMINI.md", "gemini global");
    home.write(".agents/AGENTS.md", "agents global");
    home.write(".claude/CLAUDE.md", "claude global");
    let folder = home.path().join("work");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("GEMINI.md"), "gemini local").unwrap();

    let contents = |engine: &str, folder: Option<&Path>| -> Vec<String> {
        memory_notes(engine, folder)
            .notes
            .into_iter()
            .map(|note| note.content)
            .collect()
    };
    assert_eq!(contents("hermes", None), ["soul", "Ana"]);
    let gemini = contents("gemini", Some(&folder));
    assert!(gemini.contains(&"gemini global".to_string()));
    assert!(gemini.contains(&"gemini local".to_string()));
    assert_eq!(gemini.len(), 2);
    let mut other = contents("opencode", None);
    other.sort();
    assert_eq!(other, ["agents global", "claude global", "gemini global"]);
}

#[test]
fn grok_reads_global_topics_and_its_workspaces_topics() {
    let home = Home::new();
    home.write(".grok/memory-v2/global/topics/style.md", "style");
    home.write(".grok/memory-v2/workspaces/my-app/topics/a.md", "mine");
    home.write(
        ".grok/memory-v2/workspaces/my-app-1a2b/topics/b.md",
        "mine too",
    );
    home.write(
        ".grok/memory-v2/workspaces/my-apple/topics/c.md",
        "not mine",
    );
    home.write(".grok/memory-v2/workspaces/my-app-file", "a file");
    let folder = home.path().join("My App");
    let mut contents: Vec<String> = memory_notes("grok", Some(&folder))
        .notes
        .into_iter()
        .map(|note| note.content)
        .collect();
    contents.sort();
    assert_eq!(contents, ["mine", "mine too", "style"]);
}

#[test]
fn deleting_a_file_note_removes_only_a_listed_file() {
    let home = Home::new();
    let note = home.write(".gemini/GEMINI.md", "remember this");
    let stray = home.write("stray.md", "not listed");
    let id = format!("file:{}", note.display());

    assert!(delete_memory_note("gemini", None, &format!("file:{}", stray.display())).is_err());
    assert!(stray.exists());
    assert!(delete_memory_note("gemini", None, "nonsense").is_err());

    delete_memory_note("gemini", None, &id).unwrap();
    assert!(!note.exists());
    assert_eq!(
        delete_memory_note("gemini", None, &id).unwrap_err(),
        "This memory note is no longer available."
    );
}

#[test]
fn deleting_a_codex_note_removes_its_thread_row() {
    let home = Home::new();
    let db = home.path().join(".codex/memories_1.sqlite");
    codex_db(&db, &[("t1", "one", "", 1), ("t2", "two", "", 2)]);

    delete_memory_note("codex", None, "codex:t1").unwrap();
    let left: Vec<String> = memory_notes("codex", None)
        .notes
        .into_iter()
        .map(|note| note.id)
        .collect();
    assert_eq!(left, ["codex:t2"]);
    assert!(delete_memory_note("codex", None, "codex:t1").is_err());
    assert!(delete_memory_note("codex", None, "codex:").is_err());
}

#[test]
fn an_agents_folder_comes_from_its_own_chat_only() {
    let (_dir, store) = store();
    let connection = store.connect().unwrap();
    for (id, agent) in [("c1", "agent-1"), ("c2", "agent-2")] {
        connection
            .execute(
                "INSERT INTO agent_chats (account, kind, id, document, updated_at)
                 VALUES ('acc', 'conversation', ?1, ?2, 0)",
                [id, &json!({ "agentId": agent }).to_string()],
            )
            .unwrap();
    }
    crate::engines::store::set_chat_folder(&store, "acc", "c1", "/work/app", "project").unwrap();

    assert!(resolve_agent_folder(&store, "", "agent-1", None).is_err());
    assert_eq!(
        resolve_agent_folder(&store, "acc", "agent-1", None),
        Ok(None)
    );
    assert_eq!(
        resolve_agent_folder(&store, "acc", "agent-1", Some("")),
        Ok(None)
    );
    assert_eq!(
        resolve_agent_folder(&store, "acc", "agent-1", Some("c1")),
        Ok(Some(PathBuf::from("/work/app")))
    );
    assert_eq!(
        resolve_agent_folder(&store, "acc", "agent-1", Some("c2")).unwrap_err(),
        "This chat belongs to another agent."
    );
    assert_eq!(
        resolve_agent_folder(&store, "acc", "agent-2", Some("c2")),
        Ok(None)
    );
    assert!(resolve_agent_folder(&store, "acc", "agent-1", Some("missing")).is_err());
}

#[test]
fn the_recall_tool_takes_a_query_and_reads_only() {
    let tool = tool();
    assert_eq!(tool["name"], RECALL);
    assert_eq!(tool["inputSchema"]["required"], json!(["query"]));
    assert_eq!(tool["annotations"]["readOnlyHint"], true);
}
