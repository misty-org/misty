use super::*;

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

struct GeminiHome {
    _outer: parking_lot::MutexGuard<'static, ()>,
    _inner: parking_lot::MutexGuard<'static, ()>,
    saved: Vec<(&'static str, Option<std::ffi::OsString>)>,
}

impl GeminiHome {
    fn set(home: &Path) -> Self {
        let outer = crate::engine_config::support::HOME_ENV_LOCK.lock();
        let inner = crate::engines::support::paths::HOME_ENV_LOCK.lock();
        let keys = [
            "GEMINI_CLI_HOME",
            "GEMINI_CLI_TRUST_WORKSPACE",
            "GEMINI_RESTRICTED_MODE",
            "GEMINI_CLI_SYSTEM_SETTINGS_PATH",
        ];
        let saved = keys
            .into_iter()
            .map(|key| (key, std::env::var_os(key)))
            .collect();
        std::env::set_var("GEMINI_CLI_HOME", home);
        std::env::set_var("GEMINI_CLI_TRUST_WORKSPACE", "true");
        std::env::remove_var("GEMINI_RESTRICTED_MODE");
        Self {
            _outer: outer,
            _inner: inner,
            saved,
        }
    }
}

impl Drop for GeminiHome {
    fn drop(&mut self) {
        for (key, value) in &self.saved {
            match value {
                Some(value) => std::env::set_var(key, value),
                None => std::env::remove_var(key),
            }
        }
    }
}

#[test]
fn commands_are_named_by_their_path_and_project_ones_win() {
    let dir = tempfile::tempdir().unwrap();
    let user = dir.path().join("user");
    write(
        &user.join("commands/git/commit.toml"),
        "description = \"Write a commit message\"\nprompt = \"Write a commit for {{args}}\"\n",
    );
    write(
        &user.join("commands/review.toml"),
        "prompt = \"User review\"\n",
    );
    write(&user.join("commands/broken.toml"), "prompt = [\n");
    write(
        &user.join("commands/no-prompt.toml"),
        "description = \"x\"\n",
    );
    write(&user.join("commands/readme.md"), "not a command");

    let found = custom_commands_from(Some(&user), None);
    let names: Vec<&str> = found.iter().map(|command| command.name.as_str()).collect();
    assert_eq!(names, ["git:commit", "review"]);
    assert_eq!(found[0].description, "Write a commit message");
    assert_eq!(found[0].scope, "User");
    assert_eq!(found[1].description, "Custom command from review.toml");
    assert!(custom_commands_from(None, None).is_empty());
}

#[test]
fn a_trusted_project_adds_its_own_commands_over_the_users() {
    let dir = tempfile::tempdir().unwrap();
    let _home = GeminiHome::set(&dir.path().join("home"));
    let user = dir.path().join("home/.gemini");
    let project = dir.path().join("work");
    write(
        &user.join("commands/review.toml"),
        "prompt = \"User review\"\n",
    );
    write(
        &project.join(".gemini/commands/review.toml"),
        "prompt = \"Project review of {{args}}\"\n",
    );
    write(
        &project.join(".gemini/commands/ship.toml"),
        "prompt = \"Ship it\"\n",
    );

    let found = custom_commands_from(Some(&user), Some(&project));
    let review = found
        .iter()
        .find(|command| command.name == "review")
        .unwrap();
    assert_eq!(review.scope, "Project");
    assert_eq!(review.prompt, "Project review of {{args}}");
    assert_eq!(found.len(), 2);

    assert_eq!(
        expand_custom_command("/review the parser", &project).as_deref(),
        Some("Project review of the parser")
    );
    assert_eq!(
        expand_custom_command("/ship now\n\n[CCGUI internal tail]", &project).as_deref(),
        Some("Ship it\n\n/ship now\n\n[CCGUI internal tail]")
    );
    assert!(expand_custom_command("/missing", &project).is_none());
    assert!(expand_custom_command("review", &project).is_none());
    assert!(expand_custom_command("/", &project).is_none());

    let home_commands = custom_commands_from(Some(&user), Some(&dir.path().join("home")));
    assert_eq!(home_commands.len(), 1);
    assert_eq!(home_commands[0].scope, "User");
}

#[test]
fn arguments_fill_the_prompt_but_never_its_shell_or_file_injections() {
    assert_eq!(
        expand_prompt("Fix {{args}} now", "the bug", "/fix the bug").as_deref(),
        Some("Fix the bug now")
    );
    assert_eq!(
        expand_prompt("Run !{echo {{args}}} for {{args}}", "x", "/run x").as_deref(),
        Some("Run !{echo {{args}}} for x")
    );
    assert_eq!(
        expand_prompt("Read @{src/{{args}}} {{args}}", "a", "/r a").as_deref(),
        Some("Read @{src/{{args}}} a")
    );
    assert_eq!(
        expand_prompt("Nested !{a {b} c} {{args}}", "z", "/n z").as_deref(),
        Some("Nested !{a {b} c} z")
    );
    assert_eq!(
        expand_prompt("Open !{never closed {{args}}", "z", "/o z"),
        None
    );
    assert_eq!(
        expand_prompt("Plain", "", "/plain").as_deref(),
        Some("Plain")
    );
    assert_eq!(
        expand_prompt("Plain", "extra words", "/plain extra words").as_deref(),
        Some("Plain\n\n/plain extra words")
    );
}

#[test]
fn names_and_descriptions_are_cleaned_for_the_menu() {
    assert_eq!(command_segment("fix bug"), "fix_bug");
    assert_eq!(command_segment("é"), "_");
    assert_eq!(command_segment("😀"), "__");
    let long = command_segment(&"a".repeat(60));
    assert_eq!(long.len(), 50);
    assert!(long.ends_with("..."));
    assert_eq!(display_text("a\tb\nc\u{7}", 100), "a b c");
    assert_eq!(display_text(&"x".repeat(10), 5), "xx...");
}
