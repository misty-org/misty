use misty_core::storage::store::Store;
use serde_json::{json, Value};

use super::chats::{installed_folder, said_in, Said};
use super::*;
use crate::starts::config::support::HOME_ENV_LOCK;

struct Home {
    _lock: parking_lot::MutexGuard<'static, ()>,
    saved: Vec<(&'static str, Option<std::ffi::OsString>)>,
    dir: tempfile::TempDir,
}

impl Home {
    fn new() -> Self {
        let lock = HOME_ENV_LOCK.lock();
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

fn conversation(store: &Store, account: &str, id: &str, workspace: &str, folder: &str) {
    store
        .connect()
        .unwrap()
        .execute(
            "INSERT INTO conversations (account, id, workspace_id, engine_id, title, folder)
             VALUES (?1, ?2, ?3, 'claude', 'Chat', ?4)",
            rusqlite::params![account, id, workspace, folder],
        )
        .unwrap();
}

fn turn(store: &Store, account: &str, conversation: &str, id: &str, at: &str, document: &Value) {
    store
        .connect()
        .unwrap()
        .execute(
            "INSERT INTO conversation_turns (account, conversation, id, state, started_at, document)
             VALUES (?1, ?2, ?3, ?4, unixepoch(?5) * 1000, ?6)",
            rusqlite::params![
                account,
                conversation,
                id,
                document["status"].as_str().unwrap_or("completed"),
                at,
                document.to_string()
            ],
        )
        .unwrap();
}

fn said(asked: &str, answered: &str) -> Value {
    with_steps(asked, answered, &[])
}

/// A turn in which the agent also used these tools.
fn with_steps(asked: &str, answered: &str, steps: &[Value]) -> Value {
    let mut events: Vec<Value> = steps
        .iter()
        .map(|step| json!({ "kind": "item", "payload": { "item": step } }))
        .collect();
    events.push(json!({ "kind": "text_delta", "payload": { "delta": answered } }));
    json!({ "run": { "prompt": asked }, "events": events })
}

const FOLDER: &str = "/Users/ana/shop";

fn chat<'a>(account: &'a str, id: &'a str, engine: &'a str) -> Chat<'a> {
    Chat {
        account,
        id,
        engine,
        folder: Path::new(FOLDER),
    }
}

fn lines(found: &Found) -> Vec<String> {
    found
        .hits
        .iter()
        .map(|hit| format!("[{}] {}", hit.from, hit.text))
        .collect()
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
    chunks(
        "note",
        &format!("First para.\n\n  \n\n{long}"),
        true,
        &mut found,
    );
    assert_eq!(found[0].0.text, "First para.");
    assert!(found.len() >= 4);
    assert!(found
        .iter()
        .all(|chunk| chunk.0.text.chars().count() < CHUNK_CHARS + 5));
    assert!(found
        .iter()
        .all(|chunk| chunk.0.from == "note" && chunk.0.outside));
    assert_eq!(found[1].as_ref(), found[1].0.text);
}

#[test]
fn a_query_is_looked_for_by_every_three_letters() {
    assert_eq!(pieces("Deploy"), ["dep", "epl", "plo", "loy"]);
    assert_eq!(pieces("abab"), ["aba", "bab"]);
    assert!(pieces("a b-cd").is_empty());
    let words: Vec<String> = (0..50).map(|n| format!("x{n:02}y")).collect();
    assert_eq!(pieces(&words.join(" ")).len(), 40);
}

#[test]
fn search_needs_a_chat_this_computer_keeps() {
    let _home = Home::new();
    let (dir, store) = store();
    conversation(&store, "acc", "c1", "w1", FOLDER);
    turn(
        &store,
        "acc",
        "c1",
        "t1",
        "2026-11-02",
        &said("Rotate the keys", "Done"),
    );
    let look = |chat: Chat<'_>| search(store.path(), &chat, "rotate", 0).unwrap();
    assert_eq!(look(chat("acc", "c1", "none")).hits.len(), 1);
    assert_eq!(look(chat("", "c1", "none")), Found::default());
    assert_eq!(look(chat("acc", "", "none")), Found::default());
    let elsewhere = Chat {
        folder: Path::new("/Users/ana/other"),
        ..chat("acc", "unknown", "none")
    };
    assert_eq!(look(elsewhere), Found::default());

    let missing = dir.path().join("none/misty.db");
    assert_eq!(
        search(&missing, &chat("acc", "c1", "none"), "rotate", 0),
        Ok(Found::default())
    );
    assert!(!missing.parent().unwrap().exists(), "nothing is made");
}

#[test]
fn an_installed_app_says_which_folder_it_uses() {
    let home = tempfile::tempdir().unwrap();
    let root = home.path().join(".misty");
    std::fs::create_dir_all(&root).unwrap();
    assert_eq!(installed_folder(&root), None);
    misty_core::files::conf::write_root(&root, Path::new("rel/1.4.0")).unwrap();
    assert_eq!(installed_folder(&root), Some("rel/1.4.0".into()));
    misty_core::files::conf::write_root(&root, Path::new("dev/default")).unwrap();
    assert_eq!(
        installed_folder(&root),
        None,
        "a developer's build isn't installed"
    );
}

#[test]
fn search_finds_this_projects_chats_with_typos_and_says_who_said_it() {
    let _home = Home::new();
    let (_dir, store) = store();
    conversation(&store, "acc", "c1", "w1", FOLDER);
    conversation(&store, "acc", "c2", "w1", FOLDER);
    conversation(&store, "acc", "c3", "w2", "/Users/ana/site");
    turn(
        &store,
        "acc",
        "c2",
        "t1",
        "2026-11-02",
        &said(
            "Remember the deployment password rotation happens on fridays",
            "I will rotate the staging keys on friday",
        ),
    );
    turn(
        &store,
        "acc",
        "c3",
        "t2",
        "2026-11-04",
        &said("deployment for another project", "ok"),
    );
    let look =
        |id: &str, query: &str| search(store.path(), &chat("acc", id, "none"), query, 0).unwrap();
    let typed = look("c1", "deploymnt");
    assert_eq!(
        lines(&typed),
        ["[chat, you, 2026-11-02] Remember the deployment password rotation happens on fridays"]
    );
    assert_eq!(
        lines(&look("c1", "staging keys")),
        ["[chat, me, 2026-11-02] I will rotate the staging keys on friday"]
    );
    assert_eq!(look("c1", "zz"), Found::default());
    // Its agent calls some chats by another name, so the project's folder says which chats are beside it.
    assert_eq!(look("another-name", "deploymnt"), typed);
}

#[test]
fn another_persons_chats_are_never_found() {
    let _home = Home::new();
    let (_dir, store) = store();
    for account in ["ana", "ben"] {
        conversation(&store, account, "c1", "w1", FOLDER);
        let asked = format!("The invoice of {account}");
        turn(
            &store,
            account,
            "c1",
            "t1",
            "2026-11-02",
            &said(&asked, "ok"),
        );
    }
    let found = search(store.path(), &chat("ana", "c1", "none"), "invoice", 0).unwrap();
    assert_eq!(
        lines(&found),
        ["[chat, you, 2026-11-02] The invoice of ana"]
    );
    let stranger = search(store.path(), &chat("eve", "c1", "none"), "invoice", 0).unwrap();
    assert_eq!(stranger, Found::default());
}

#[test]
fn a_bots_conversation_neither_searches_nor_is_found() {
    let home = Home::new();
    home.write(".agents/AGENTS.md", "The invoice rules");
    let (_dir, store) = store();
    conversation(&store, "acc", "c1", "w1", FOLDER);
    conversation(&store, "acc", "b1", "bot:b1", FOLDER);
    turn(
        &store,
        "acc",
        "c1",
        "t1",
        "2026-11-02",
        &said("The invoice is late", "ok"),
    );
    turn(
        &store,
        "acc",
        "b1",
        "t2",
        "2026-11-03",
        &said("The Bot's invoice", "ok"),
    );
    let look = |id: &str| search(store.path(), &chat("acc", id, "agy"), "invoice", 0).unwrap();
    assert_eq!(look("b1"), Found::default(), "not even notes");
    let found = lines(&look("c1"));
    assert_eq!(found.len(), 2);
    assert!(
        !found.iter().any(|line| line.contains("Bot's")),
        "{found:?}"
    );
}

#[test]
fn an_answer_that_could_repeat_a_private_page_or_message_is_left_out() {
    let tool = |server: &str, name: &str| json!({ "type": "tool", "server": server, "name": name });
    for step in [
        tool("misty", "spaces_messages_read"),
        tool("", "mcp__misty__library_open"),
        tool("misty", "calendar.read"),
    ] {
        let said = said_in(&with_steps("What did Ben say?", "He quits", &[step]).to_string());
        assert_eq!(
            said.unwrap(),
            Said {
                asked: "What did Ben say?".into(),
                ..Said::default()
            }
        );
    }
    let read = |steps: &[Value]| said_in(&with_steps("a", "b", steps).to_string()).unwrap();
    let typed = |run: &str| json!({ "type": "tool", "server": "misty", "name": "misty", "input": { "run": run } });
    let shell = |command: &str| json!({ "type": "command", "command": command });
    for step in [
        typed("open example.com && spaces messages-read general"),
        shell("cd /x && misty library open plan"),
        tool("misty", "misty"),
    ] {
        assert_eq!(read(std::slice::from_ref(&step)).answered, "", "{step}");
    }
    for step in [typed("recall x"), shell("misty recall x"), shell("ls")] {
        let said = read(std::slice::from_ref(&step));
        assert!(said.answered == "b" && !said.outside, "{step}");
    }
    assert!(read(&[typed("open example.com")]).outside);
    assert!(read(&[shell("misty search ramen")]).outside);
    assert!(!read(&[tool("misty", "memory_recall")]).outside);
    assert_eq!(read(&[tool("misty", "memory_recall")]).answered, "b");
    for web in [
        json!({ "type": "search", "kind": "web" }),
        tool("misty", "browser_read"),
        tool("", "WebFetch"),
        tool("github", "issues_list"),
        tool("", "mcp__github__issues_list"),
    ] {
        assert!(read(std::slice::from_ref(&web)).outside, "{web}");
    }
    assert!(!read(&[json!({ "type": "search", "kind": "files" })]).outside);
    assert_eq!(said_in("{}"), None, "nobody can say what it read");
}

#[test]
fn only_finished_turns_are_found_and_reports_are_never_the_persons_words() {
    let _home = Home::new();
    let (_dir, store) = store();
    conversation(&store, "acc", "c1", "w1", FOLDER);
    let mut open = said("The invoice question of now", "");
    open["status"] = json!("running");
    turn(&store, "acc", "c1", "t1", "2026-11-03", &open);
    let mut woken = said("Reports: invoice agent finished", "The invoice is paid");
    woken["run"]["by_itself"] = json!(true);
    turn(&store, "acc", "c1", "t2", "2026-11-02", &woken);
    let found = search(store.path(), &chat("acc", "c1", "none"), "invoice", 0).unwrap();
    assert_eq!(
        lines(&found),
        ["[chat, me, 2026-11-02] The invoice is paid"]
    );
    assert!(found.hits[0].outside);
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
    conversation(&store, "acc", "c1", "w1", FOLDER);
    for day in 1..=9 {
        turn(
            &store,
            "acc",
            "c1",
            &format!("t{day}"),
            &format!("2026-11-0{day}"),
            &said(&format!("release checklist item {day}"), ""),
        );
    }
    let here = Chat {
        folder: &folder,
        ..chat("acc", "c1", "none")
    };
    let found = search(store.path(), &here, "release checklist", 3).unwrap();
    assert_eq!(found.hits.len(), 3);
    assert_eq!(
        found.hits[0].from,
        "note: project instructions · project/AGENTS.md"
    );
    assert!(found.hits[0].outside && !found.hits[1].outside);

    let look = |limit| {
        search(store.path(), &chat("acc", "c1", "none"), "release", limit)
            .unwrap()
            .hits
            .len()
    };
    assert_eq!(look(50), 9);
    assert_eq!(look(0), MAX_HITS);
}

#[test]
fn unreadable_memory_is_reported_beside_the_hits() {
    let home = Home::new();
    let (_dir, store) = store();
    home.write(
        ".claude/CLAUDE.md",
        &"x".repeat(MAX_NOTE_BYTES as usize + 1),
    );
    conversation(&store, "acc", "c1", "w1", FOLDER);
    turn(
        &store,
        "acc",
        "c1",
        "t1",
        "2026-11-01",
        &said("hello there", ""),
    );
    let found = search(store.path(), &chat("acc", "c1", "claude"), "hello", 0).unwrap();
    assert_eq!(lines(&found), ["[chat, you, 2026-11-01] hello there"]);
    assert_eq!(found.problems, ["Couldn't read Claude Code's memory."]);
}

#[test]
fn what_codex_wrote_down_for_another_project_stays_there() {
    let home = Home::new();
    let (_dir, store) = store();
    conversation(&store, "acc", "c1", "w1", FOLDER);
    codex_db(
        &home.path().join(".codex/memories_1.sqlite"),
        &[
            (
                "here",
                "In /Users/ana/shop the invoice job runs nightly",
                "",
                1,
            ),
            ("there", "In /Users/ana/site the invoice job is off", "", 2),
        ],
    );
    let found = search(store.path(), &chat("acc", "c1", "codex"), "invoice", 0).unwrap();
    assert_eq!(found.hits.len(), 1);
    assert!(found.hits[0].text.contains("nightly") && found.hits[0].outside);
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
    add_markdown_tree(&root, "Grok memory", &mut notes, &mut seen);
    add_markdown_tree(
        &dir.path().join("missing"),
        "Grok memory",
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
    std::fs::write(inner.join("GEMINI.md"), "antigravity rules").unwrap();
    let mut notes = MemoryNotes::default();
    let mut seen = BTreeSet::new();
    project_instructions(Some(&inner), &mut notes, &mut seen);
    project_instructions(None, &mut notes, &mut seen);
    let contents: Vec<&str> = notes
        .notes
        .iter()
        .map(|note| note.content.as_str())
        .collect();
    assert_eq!(contents, ["app rules", "antigravity rules", "repo rules"]);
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
fn a_worktree_and_a_subfolder_share_their_repositorys_claude_memory() {
    let home = Home::new();
    let main = home.path().canonicalize().unwrap().join("harbor");
    let admin = main.join(".git/worktrees/tide");
    let tree = main.join(".worktrees/tide");
    for folder in [&admin, &tree, &main.join("src")] {
        std::fs::create_dir_all(folder).unwrap();
    }
    std::fs::write(admin.join("commondir"), "../..\n").unwrap();
    std::fs::write(
        admin.join("gitdir"),
        format!("{}\n", tree.join(".git").display()),
    )
    .unwrap();
    std::fs::write(tree.join(".git"), format!("gitdir: {}\n", admin.display())).unwrap();

    let kept = claude_memory_dir(&main).unwrap();
    assert_eq!(claude_memory_dir(&tree).unwrap(), kept);
    assert_eq!(claude_memory_dir(&main.join("src")).unwrap(), kept);

    // A link the repository doesn't return is not followed.
    std::fs::write(admin.join("gitdir"), "/somewhere/else/.git\n").unwrap();
    assert_ne!(claude_memory_dir(&tree).unwrap(), kept);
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
fn other_engines_read_the_shared_instruction_files() {
    let home = Home::new();
    home.write(".gemini/GEMINI.md", "antigravity global");
    home.write(".agents/AGENTS.md", "agents global");
    home.write(".claude/CLAUDE.md", "claude global");
    let mut other: Vec<String> = memory_notes("agy", None)
        .notes
        .into_iter()
        .map(|note| note.content)
        .collect();
    other.sort();
    assert_eq!(
        other,
        ["agents global", "antigravity global", "claude global"]
    );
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
fn only_the_agents_own_notes_of_this_workspace_can_be_changed() {
    let home = Home::new();
    let folder = Path::new("/Users/ana/shop");
    home.write(
        ".claude/projects/-Users-ana-shop/memory/run-tests.md",
        "Run tests",
    );
    home.write(
        ".claude/projects/-Users-ana-site/memory/run-tests.md",
        "Run tests",
    );
    home.write(
        ".claude/projects/-Users-ana-site/memory/prices.md",
        "One file",
    );
    home.write(".claude/CLAUDE.md", "Everywhere");

    let found = workspace::workspace_notes("claude", folder);
    assert_eq!(found.notes.len(), 1);
    let note = &found.notes[0];
    assert!(note.saved && note.editable && note.at.is_some());
    assert_eq!(
        note.path,
        "~/.claude/projects/-Users-ana-shop/memory/run-tests.md"
    );

    let write = |id: &str, was: Option<&str>| {
        workspace::write_note(
            "claude",
            folder,
            id,
            "Run them all",
            was,
            |path, content| std::fs::write(path, content).map_err(|error| error.to_string()),
        )
    };
    assert!(write(&note.id, Some("something else")).is_err());
    write(&note.id, Some("Run tests")).unwrap();
    let other = note.id.replace("ana-shop", "ana-site");
    let outside = note.id.replace(
        "memory/run-tests.md",
        "memory/../../-Users-ana-site/memory/prices.md",
    );
    for id in [
        other.as_str(),
        outside.as_str(),
        "file:/etc/hosts",
        "codex:1",
    ] {
        assert!(write(id, Some("One file")).is_err());
        assert!(workspace::delete_note("claude", folder, id).is_err());
    }
    workspace::delete_note("claude", folder, &note.id).unwrap();
    assert!(workspace::workspace_notes("claude", folder)
        .notes
        .is_empty());
    write(&note.id, None).unwrap();
    assert_eq!(
        workspace::workspace_notes("claude", folder).notes[0].content,
        "Run them all"
    );
}

#[test]
fn every_other_agent_keeps_markdown_files_in_a_folder_of_its_own() {
    let folder = Path::new("/Users/ana/shop");
    assert_eq!(workspace::kept_by_misty("claude", folder), None);
    assert_eq!(workspace::kept_by_misty("../codex", folder), None);
    let own = workspace::kept_by_misty("codex", folder).unwrap();
    let project = crate::engine::memory_folder::root().join("-Users-ana-shop");
    assert_eq!(own, project.join("codex"));

    std::fs::create_dir_all(&own).unwrap();
    std::fs::create_dir_all(project.join("grok")).unwrap();
    std::fs::write(own.join("tests.md"), "Run them first").unwrap();
    std::fs::write(project.join("grok/other.md"), "Not Codex's").unwrap();
    let found = workspace::workspace_notes("codex", folder);
    assert_eq!(found.notes.len(), 1);
    assert!(found.notes[0].saved && found.notes[0].editable);
    workspace::delete_note("codex", folder, &found.notes[0].id).unwrap();
    assert!(!own.join("tests.md").exists() && own.join("../grok/other.md").exists());
}
