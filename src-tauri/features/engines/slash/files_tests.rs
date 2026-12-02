use super::*;

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn rows(section: &Section) -> Vec<(String, String)> {
    section
        .rows
        .iter()
        .map(|row| (row.label.clone(), row.value.clone()))
        .collect()
}

fn info_sections(output: Output) -> (String, Vec<Section>) {
    match output {
        Output::Info { title, sections } => (title, sections),
        other => panic!("expected info, got {other:?}"),
    }
}

#[test]
fn comments_are_stripped_but_strings_are_kept() {
    let text = r#"{
  // the model
  "model": "gpt", /* inline */ "url": "http://x//y",
  "quote": "a \"/* not */\" b"
}"#;
    let stripped = strip_json_comments(text);
    let value: Value = serde_json::from_str(&stripped).unwrap();
    assert_eq!(value["model"], "gpt");
    assert_eq!(value["url"], "http://x//y");
    assert_eq!(value["quote"], "a \"/* not */\" b");
    assert_eq!(strip_json_comments("a // tail"), "a ");
    assert_eq!(strip_json_comments("a /* open"), "a ");
}

#[test]
fn json_with_comments_reads_and_broken_json_does_not() {
    let dir = tempfile::tempdir().unwrap();
    let good = dir.path().join("settings.json");
    write(&good, "{ // c\n \"a\": 1 }");
    assert_eq!(read_json(&good).unwrap()["a"], 1);
    let bad = dir.path().join("bad.json");
    write(&bad, "{ nope");
    assert!(read_json(&bad).is_none());
    assert!(read_json(&dir.path().join("missing.json")).is_none());
}

#[test]
fn paths_under_home_read_with_a_tilde() {
    let Some(home) = home() else { return };
    assert_eq!(display_path(&home), "~");
    assert_eq!(display_path(&home.join("a/b")), "~/a/b");
    assert_eq!(display_path(Path::new("/elsewhere/x")), "/elsewhere/x");
}

#[test]
fn the_project_chain_runs_from_the_repository_root_down_to_the_folder() {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path().join("repo");
    let inner = repo.join("pkg/app");
    std::fs::create_dir_all(&inner).unwrap();
    std::fs::create_dir_all(repo.join(".git")).unwrap();
    assert_eq!(
        project_chain(&inner),
        [repo.clone(), repo.join("pkg"), inner.clone()]
    );

    let loose = dir.path().join("loose/one");
    std::fs::create_dir_all(&loose).unwrap();
    assert_eq!(project_chain(&loose), [loose.clone()]);
}

#[test]
fn context_lists_global_and_project_files_with_their_line_counts() {
    let dir = tempfile::tempdir().unwrap();
    let global = dir.path().join("home/CLAUDE.md");
    write(&global, "one\ntwo\n");
    let repo = dir.path().join("repo");
    std::fs::create_dir_all(repo.join(".git")).unwrap();
    write(&repo.join("CLAUDE.md"), "root");
    write(&repo.join("app/CLAUDE.md"), "");
    write(&repo.join("app/AGENTS.md"), "a\nb\nc");

    let section = context_section(
        "Memory files",
        &[global.clone(), dir.path().join("home/missing.md")],
        &["CLAUDE.md", "AGENTS.md"],
        Some(&repo.join("app")),
    );
    assert_eq!(section.heading.as_deref(), Some("Memory files"));
    let values: Vec<String> = rows(&section).into_iter().map(|(_, v)| v).collect();
    assert_eq!(values, ["2 lines", "1 line", "0 lines", "3 lines"]);
    assert!(section.text.is_none());

    let empty = context_section("Memory", &[], &["GEMINI.md", "AGENTS.md"], None);
    assert!(empty.rows.is_empty());
    assert_eq!(
        empty.text.as_deref(),
        Some("No context files yet. The engine reads `GEMINI.md`, `AGENTS.md` here and in the folders above it.")
    );
}

#[test]
fn agents_are_read_from_front_matter_or_named_after_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let agents = dir.path().join("agents");
    write(
        &agents.join("reviewer.md"),
        "---\nname: code-reviewer\ndescription: |\n  Reviews diffs.\n  Second line.\n---\nBody",
    );
    write(&agents.join("plain.md"), "No front matter");
    write(
        &agents.join("team/designer.md"),
        "---\ndescription: \"  \"\n---\n",
    );
    write(
        &agents.join("long.md"),
        &format!("---\nname: long\ndescription: {}\n---\n", "w".repeat(300)),
    );
    write(&agents.join("broken.md"), "---\nname: [unclosed\n---\n");
    write(&agents.join("notes.txt"), "ignored");

    let section = agents_section("User agents", &agents).unwrap();
    assert_eq!(
        section.heading,
        Some(format!("User agents · {}", display_path(&agents)))
    );
    let found = rows(&section);
    let labels: Vec<&str> = found.iter().map(|(label, _)| label.as_str()).collect();
    assert_eq!(
        labels,
        ["broken", "code-reviewer", "designer", "long", "plain"]
    );
    assert_eq!(found[1].1, "Reviews diffs.");
    assert_eq!(found[2].1, "");
    assert_eq!(found[3].1.chars().count(), MOST_DESCRIPTION);
    assert!(found[3].1.ends_with('…'));

    assert!(agents_section("None", &dir.path().join("missing")).is_none());
}

#[test]
fn hooks_list_each_command_under_its_event_and_matcher() {
    let dir = tempfile::tempdir().unwrap();
    let settings = dir.path().join("settings.json");
    write(
        &settings,
        r#"{
          "hooks": {
            "PreToolUse": [
              { "matcher": "Bash", "hooks": [
                { "type": "command", "command": "  ./check.sh  " },
                { "type": "command", "command": "lint", "name": "Linter" }
              ]},
              { "matcher": "*", "hooks": [{ "type": "prompt", "prompt": "Be careful" }] }
            ],
            "Stop": [ { "hooks": [{ "type": "http", "url": "https://example.test/hook", "name": "https://example.test/hook" }] } ]
          }
        }"#,
    );
    let section = hooks_section("User", &settings).unwrap();
    assert_eq!(
        rows(&section),
        [
            ("PreToolUse · Bash".into(), "./check.sh".into()),
            ("PreToolUse · Bash".into(), "Linter: lint".into()),
            ("PreToolUse".into(), "Be careful".into()),
            ("Stop".into(), "https://example.test/hook".into()),
        ]
    );

    let empty = dir.path().join("empty.json");
    write(&empty, r#"{ "hooks": { "Stop": [] } }"#);
    assert!(hooks_section("User", &empty).is_none());
    write(&empty, r#"{ "model": "x" }"#);
    assert!(hooks_section("User", &empty).is_none());
}

#[test]
fn permission_rules_read_deny_first_then_mode_and_folders() {
    let dir = tempfile::tempdir().unwrap();
    let settings = dir.path().join("settings.json");
    write(
        &settings,
        r#"{ "permissions": {
            "allow": ["Bash(npm test)"],
            "deny": ["Read(./.env)", 3],
            "ask": ["WebFetch"],
            "defaultMode": "acceptEdits",
            "additionalDirectories": ["../shared"]
        } }"#,
    );
    let section = permissions_section("Project", &settings).unwrap();
    assert_eq!(
        rows(&section),
        [
            ("Deny".into(), "Read(./.env)".into()),
            ("Ask".into(), "WebFetch".into()),
            ("Allow".into(), "Bash(npm test)".into()),
            ("Default mode".into(), "acceptEdits".into()),
            ("Extra folder".into(), "../shared".into()),
        ]
    );
    write(&settings, r#"{ "permissions": {} }"#);
    assert!(permissions_section("Project", &settings).is_none());
}

#[test]
fn long_lists_are_capped_with_a_count_of_the_rest() {
    let dir = tempfile::tempdir().unwrap();
    let settings = dir.path().join("settings.json");
    let rules: Vec<String> = (0..205).map(|n| format!("\"Bash(cmd{n})\"")).collect();
    write(
        &settings,
        &format!(
            r#"{{ "permissions": {{ "allow": [{}] }} }}"#,
            rules.join(",")
        ),
    );
    let section = permissions_section("User", &settings).unwrap();
    assert_eq!(section.rows.len(), MOST_ROWS + 1);
    assert_eq!(section.rows[MOST_ROWS].label, "…");
    assert_eq!(section.rows[MOST_ROWS].value, "5 more");
}

#[test]
fn settings_files_add_the_project_and_its_local_file() {
    let user = Path::new("/home/ana/.claude");
    let folder = Path::new("/work/app");
    assert_eq!(
        settings_files(user, ".claude", Some(folder), true),
        [
            ("User", user.join("settings.json")),
            ("Project", folder.join(".claude/settings.json")),
            ("Local", folder.join(".claude/settings.local.json")),
        ]
    );
    assert_eq!(
        settings_files(user, ".gemini", Some(folder), false).len(),
        2
    );
    assert_eq!(settings_files(user, ".gemini", None, true).len(), 1);
}

#[test]
fn info_pages_say_when_nothing_is_configured() {
    let dir = tempfile::tempdir().unwrap();
    let files = vec![("User", dir.path().join("settings.json"))];

    let (title, sections) = info_sections(hooks_info("Claude Code", &files));
    assert_eq!(title, "Claude Code hooks");
    assert_eq!(
        sections[0].text.as_deref(),
        Some("No hooks configured in the user or project settings.")
    );

    let (title, sections) = info_sections(permissions_info("Gemini CLI", &files));
    assert_eq!(title, "Gemini CLI permission rules");
    assert_eq!(sections.len(), 1);
    assert!(sections[0].heading.is_none());

    let dirs = vec![
        ("User", dir.path().join("a")),
        ("Project", dir.path().join("b")),
    ];
    let (_, sections) = info_sections(agents_info("Claude Code", &dirs));
    assert_eq!(
        sections[0].text,
        Some(format!(
            "No custom agents in `{}` and `{}`.",
            display_path(&dir.path().join("a")),
            display_path(&dir.path().join("b"))
        ))
    );

    write(&dir.path().join("a/helper.md"), "x");
    let (_, sections) = info_sections(agents_info("Claude Code", &dirs));
    assert_eq!(sections.len(), 1);
    assert_eq!(sections[0].rows[0].label, "helper");
}

#[test]
fn engines_list_only_their_own_commands() {
    assert!(super::super::commands("nobody").is_empty());
    for engine in [
        "claude", "codex", "gemini", "qwen", "qoder", "agy", "kimi", "grok", "hermes",
    ] {
        let listed = super::super::commands(engine);
        assert!(!listed.is_empty(), "{engine} lists commands");
        let mut names: Vec<&str> = listed.iter().map(|command| command.name).collect();
        names.sort();
        let count = names.len();
        names.dedup();
        assert_eq!(names.len(), count, "{engine} lists each command once");
    }
}
