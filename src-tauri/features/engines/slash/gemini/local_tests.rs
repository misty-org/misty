use super::*;

struct Gemini {
    _outer: parking_lot::MutexGuard<'static, ()>,
    _inner: parking_lot::MutexGuard<'static, ()>,
    saved: Vec<(&'static str, Option<std::ffi::OsString>)>,
    dir: tempfile::TempDir,
}

impl Gemini {
    fn new() -> Self {
        let outer = crate::engine_config::support::HOME_ENV_LOCK.lock();
        let inner = crate::engines::support::paths::HOME_ENV_LOCK.lock();
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        std::fs::create_dir_all(home.join(".gemini")).unwrap();
        std::fs::create_dir_all(dir.path().join("work")).unwrap();
        let keys = [
            "GEMINI_CLI_HOME",
            "GEMINI_CLI_SYSTEM_SETTINGS_PATH",
            "GEMINI_CLI_TRUSTED_FOLDERS_PATH",
            "GEMINI_CLI_TRUST_WORKSPACE",
            "GEMINI_RESTRICTED_MODE",
        ];
        let saved = keys
            .into_iter()
            .map(|key| (key, std::env::var_os(key)))
            .collect();
        std::env::set_var("GEMINI_CLI_HOME", &home);
        std::env::set_var(
            "GEMINI_CLI_SYSTEM_SETTINGS_PATH",
            dir.path().join("system.json"),
        );
        std::env::remove_var("GEMINI_CLI_TRUSTED_FOLDERS_PATH");
        std::env::remove_var("GEMINI_CLI_TRUST_WORKSPACE");
        std::env::remove_var("GEMINI_RESTRICTED_MODE");
        Self {
            _outer: outer,
            _inner: inner,
            saved,
            dir,
        }
    }

    fn gemini(&self) -> PathBuf {
        self.dir.path().join("home/.gemini")
    }

    fn work(&self) -> PathBuf {
        self.dir.path().join("work")
    }

    fn write(&self, path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn trust(&self, rules: &[(&Path, &str)]) {
        let map: serde_json::Map<String, Value> = rules
            .iter()
            .map(|(path, level)| (path.to_string_lossy().into_owned(), json!(level)))
            .collect();
        self.write(
            &self.gemini().join("trustedFolders.json"),
            &Value::Object(map).to_string(),
        );
    }

    fn context(&self, args: &str) -> Context {
        Context {
            engine: "gemini".into(),
            account: "acc".into(),
            conversation: "chat".into(),
            folder: Some(self.work()),
            session: None,
            args: args.into(),
            db: database::store::Store::at(self.dir.path().join("misty.db")),
        }
    }
}

impl Drop for Gemini {
    fn drop(&mut self) {
        for (key, value) in &self.saved {
            match value {
                Some(value) => std::env::set_var(key, value),
                None => std::env::remove_var(key),
            }
        }
    }
}

fn info(output: Output) -> (String, Vec<Section>) {
    match output {
        Output::Info { title, sections } => (title, sections),
        other => panic!("expected info, got {other:?}"),
    }
}

fn opened(output: Output) -> String {
    match output {
        Output::Open { target } => target,
        other => panic!("expected open, got {other:?}"),
    }
}

fn rows(section: &Section) -> Vec<(String, String)> {
    section
        .rows
        .iter()
        .map(|row| (row.label.clone(), row.value.clone()))
        .collect()
}

#[tokio::test]
async fn custom_commands_list_by_scope_and_say_when_a_folder_is_untrusted() {
    let gemini = Gemini::new();
    gemini.write(
        &gemini.gemini().join("commands/git/commit.toml"),
        "description = \"Commit\"\nprompt = \"x\"\n",
    );
    gemini.write(
        &gemini.work().join(".gemini/commands/ship.toml"),
        "prompt = \"y\"\n",
    );
    let real = std::fs::canonicalize(gemini.work()).unwrap();
    gemini.trust(&[(real.as_path(), "TRUST_FOLDER")]);
    let (title, sections) = info(run(gemini.context(""), "commands").await.unwrap());
    assert_eq!(title, "Gemini CLI custom commands");
    assert!(sections[0]
        .heading
        .as_deref()
        .unwrap()
        .starts_with("User · "));
    assert_eq!(
        rows(&sections[0]),
        [("/git:commit".to_string(), "Commit".to_string())]
    );
    assert!(sections[1]
        .heading
        .as_deref()
        .unwrap()
        .starts_with("Project · "));
    assert_eq!(rows(&sections[1])[0].0, "/ship");

    gemini.trust(&[(real.as_path(), "DO_NOT_TRUST")]);
    std::fs::remove_dir_all(gemini.gemini().join("commands")).unwrap();
    let (_, sections) = info(run(gemini.context(""), "commands").await.unwrap());
    assert!(sections[0]
        .text
        .as_deref()
        .unwrap()
        .ends_with("This folder isn't trusted, so its own commands don't load."));
}

#[tokio::test]
async fn links_follow_how_the_person_signed_in() {
    let gemini = Gemini::new();
    let bug = opened(run(gemini.context("crash on start"), "bug").await.unwrap());
    assert!(bug.starts_with("url:https://github.com/google-gemini/gemini-cli/issues/new"));
    assert!(bug.contains("title=crash%20on%20start"));
    assert_eq!(
        opened(run(gemini.context(""), "docs").await.unwrap()),
        "url:https://goo.gle/gemini-cli-docs"
    );
    assert_eq!(
        opened(run(gemini.context(""), "privacy").await.unwrap()),
        "url:https://ai.google.dev/gemini-api/terms"
    );
    assert!(matches!(
        run(gemini.context(""), "upgrade").await.unwrap(),
        Output::Done { .. }
    ));

    gemini.write(
        &gemini.gemini().join("settings.json"),
        r#"{ "security": { "auth": { "selectedType": "oauth-personal" } },
             "advanced": { "bugCommand": { "urlTemplate": "https://bugs.test/new?t={title}&i={info}" } } }"#,
    );
    assert!(
        opened(run(gemini.context(""), "privacy").await.unwrap()).contains("gemini-code-assist")
    );
    assert_eq!(
        opened(run(gemini.context(""), "upgrade").await.unwrap()),
        "url:https://goo.gle/set-up-gemini-code-assist"
    );
    assert!(opened(run(gemini.context("a/b"), "bug").await.unwrap())
        .starts_with("url:https://bugs.test/new?t=a%2Fb&i="));

    gemini.write(
        &gemini.gemini().join("settings.json"),
        r#"{ "security": { "auth": { "selectedType": "vertex-ai" } } }"#,
    );
    assert_eq!(
        opened(run(gemini.context(""), "privacy").await.unwrap()),
        "url:https://cloud.google.com/terms/service-terms"
    );
    assert!(run(gemini.context(""), "nonsense").await.is_err());
}

#[tokio::test]
async fn folder_trust_reads_the_closest_rule() {
    let gemini = Gemini::new();
    assert_eq!(
        opened(run(gemini.context(""), "permissions").await.unwrap()),
        "picker:mode"
    );
    assert!(run(gemini.context("grant"), "permissions").await.is_err());

    let (_, sections) = info(run(gemini.context("trust"), "permissions").await.unwrap());
    assert!(sections[0].rows[0].value.starts_with("No rule"));
    assert_eq!(sections[1].text.as_deref(), Some("No trust rules yet."));

    let parent = std::fs::canonicalize(gemini.dir.path()).unwrap();
    let work = parent.join("work");
    gemini.trust(&[
        (parent.as_path(), "TRUST_FOLDER"),
        (work.as_path(), "DO_NOT_TRUST"),
    ]);
    let (_, sections) = info(run(gemini.context("trust"), "permissions").await.unwrap());
    assert_eq!(sections[0].rows[0].value, "Not trusted");
    assert_eq!(sections[1].rows.len(), 2);

    std::fs::create_dir_all(gemini.work().join("sub")).unwrap();
    gemini.trust(&[(work.join("sub/file").as_path(), "TRUST_PARENT")]);
    let (_, sections) = info(
        run(gemini.context("trust sub"), "permissions")
            .await
            .unwrap(),
    );
    assert_eq!(sections[0].rows[0].value, "Trusted");

    assert!(run(gemini.context("trust missing-dir"), "permissions")
        .await
        .unwrap_err()
        .starts_with("Path is not a directory"));
    let mut no_folder = gemini.context("trust");
    no_folder.folder = None;
    assert!(run(no_folder, "permissions").await.is_err());
}

#[tokio::test]
async fn hooks_and_policies_are_read_from_each_settings_layer() {
    let gemini = Gemini::new();
    let (_, sections) = info(run(gemini.context(""), "hooks").await.unwrap());
    assert_eq!(
        sections[0].text.as_deref(),
        Some("No hooks configured in the system, user or project settings.")
    );
    gemini.write(
        &gemini.gemini().join("settings.json"),
        r#"{ "hooks": { "BeforeTool": [ { "matcher": "run_shell_command", "hooks": [ { "command": "./guard.sh" } ] } ] },
             "hooksConfig": { "disabled": ["guard"] } }"#,
    );
    gemini.write(
        &gemini.work().join(".gemini/settings.json"),
        r#"{ "hooksConfig": { "enabled": false } }"#,
    );
    let (_, sections) = info(run(gemini.context(""), "hooks").await.unwrap());
    assert_eq!(
        rows(&sections[0]),
        [(
            "BeforeTool · run_shell_command".to_string(),
            "./guard.sh".to_string()
        )]
    );
    let notes = sections.last().unwrap().text.as_deref().unwrap();
    assert!(notes.contains("Turned off: guard"));
    assert!(notes.contains("Hooks are turned off"));

    let (_, sections) = info(run(gemini.context(""), "policies").await.unwrap());
    assert!(sections[0]
        .text
        .as_deref()
        .unwrap()
        .starts_with("No policy files"));
    gemini.write(
        &gemini.gemini().join("policies/mine.toml"),
        r#"
        [[rule]]
        toolName = "run_shell_command"
        commandPrefix = ["git status", "git diff"]
        decision = "allow"
        priority = 100
        modes = ["yolo"]

        [[rule]]
        mcpName = "github"
        decision = "ask_user"

        [[rule]]
        "#,
    );
    gemini.write(&gemini.gemini().join("policies/broken.toml"), "rule = [");
    gemini.write(&gemini.gemini().join("policies/notes.md"), "ignored");
    let (_, sections) = info(run(gemini.context(""), "policies").await.unwrap());
    assert_eq!(rows(&sections[0])[0].0, "Not valid TOML");
    assert_eq!(
        rows(&sections[1]),
        [
            (
                "run_shell_command · git status, git diff".to_string(),
                "allow (priority 100) in yolo".to_string()
            ),
            ("MCP github".to_string(), "ask_user".to_string()),
            ("Any tool".to_string(), "?".to_string()),
        ]
    );
    assert_eq!(
        sections.last().unwrap().text.as_deref(),
        Some("Gemini CLI's built-in default policies also apply.")
    );
}

#[tokio::test]
async fn restore_needs_checkpointing_and_can_turn_it_on() {
    let gemini = Gemini::new();
    let (_, sections) = info(run(gemini.context("list"), "restore").await.unwrap());
    assert_eq!(
        rows(&sections[0]),
        [("Checkpointing".to_string(), "Off".to_string())]
    );
    assert!(sections[0]
        .text
        .as_deref()
        .unwrap()
        .contains("/restore enable"));

    match run(gemini.context("enable"), "restore").await.unwrap() {
        Output::Done { notice } => assert!(notice.unwrap().starts_with("Checkpointing is on")),
        other => panic!("{other:?}"),
    }
    let written = std::fs::read_to_string(gemini.gemini().join("settings.json")).unwrap();
    assert!(written.contains("\"checkpointing\""));
    match run(gemini.context("list"), "restore").await.unwrap() {
        Output::Send { text } => assert_eq!(text, "/restore list"),
        other => panic!("{other:?}"),
    }
    match run(gemini.context("ENABLE"), "restore").await.unwrap() {
        Output::Done { notice } => {
            assert_eq!(notice.unwrap(), "Gemini CLI's checkpointing is already on")
        }
        other => panic!("{other:?}"),
    }

    gemini.write(
        &gemini.dir.path().join("system.json"),
        r#"{ "general": { "checkpointing": { "enabled": false } } }"#,
    );
    let (_, sections) = info(run(gemini.context(""), "restore").await.unwrap());
    assert!(sections[0]
        .text
        .as_deref()
        .unwrap()
        .contains("the system settings"));
    let (_, sections) = info(run(gemini.context("enable"), "restore").await.unwrap());
    assert!(sections[0]
        .text
        .as_deref()
        .unwrap()
        .contains("Misty left them alone"));

    std::fs::remove_file(gemini.dir.path().join("system.json")).unwrap();
    gemini.write(&gemini.gemini().join("settings.json"), "[1]");
    assert!(run(gemini.context("enable"), "restore").await.is_err());
}

#[tokio::test]
async fn chat_checkpoints_are_listed_and_deleted_by_tag() {
    let gemini = Gemini::new();
    let work = gemini.work();
    let tmp = gemini.gemini().join("tmp");
    gemini.write(
        &tmp.join("my-project/.project_root"),
        &work.to_string_lossy(),
    );
    gemini.write(&tmp.join("my-project/checkpoint-first.json"), "{}");
    gemini.write(&tmp.join("my-project/checkpoint-with%20space.json"), "{}");
    gemini.write(&tmp.join("my-project/logs.json"), "{}");

    let (_, sections) = info(run(gemini.context("list"), "chat").await.unwrap());
    let mut tags: Vec<String> = rows(&sections[0]).into_iter().map(|(tag, _)| tag).collect();
    tags.sort();
    assert_eq!(tags, ["first", "with space"]);
    assert!(rows(&sections[0])[0].1.starts_with("saved "));

    match run(gemini.context("delete with space"), "chat")
        .await
        .unwrap()
    {
        Output::Done { notice } => {
            assert!(notice.unwrap().contains("'with space' has been deleted"))
        }
        other => panic!("{other:?}"),
    }
    assert!(!tmp.join("my-project/checkpoint-with%20space.json").exists());
    assert_eq!(
        run(gemini.context("delete gone"), "chat")
            .await
            .unwrap_err(),
        "No checkpoint found with tag 'gone'."
    );
    assert!(run(gemini.context("delete"), "chat").await.is_err());
    assert!(run(gemini.context("save x"), "chat").await.is_err());
    assert!(run(gemini.context("rename x"), "chat").await.is_err());
    let mut no_folder = gemini.context("");
    no_folder.folder = None;
    assert!(run(no_folder, "chat").await.is_err());

    std::fs::remove_dir_all(&tmp).unwrap();
    let (_, sections) = info(run(gemini.context(""), "chat").await.unwrap());
    assert!(sections[0]
        .text
        .as_deref()
        .unwrap()
        .starts_with("No saved checkpoints"));
}
