#![allow(clippy::disallowed_methods, clippy::disallowed_types)]

use super::*;

struct Scratch {
    root: PathBuf,
    _home: support::TestHome,
}

impl Scratch {
    fn new(name: &str) -> Self {
        let root =
            std::env::temp_dir().join(format!("misty-prompts-more-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("project")).unwrap();
        std::fs::create_dir_all(root.join("home")).unwrap();
        let home = support::TestHome::set(&root.join("home"));
        Self { root, _home: home }
    }

    fn folder(&self) -> String {
        self.root.join("project").to_string_lossy().into_owned()
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

#[test]
fn a_folder_lists_its_own_prompts_before_the_global_ones() {
    let scratch = Scratch::new("list");
    let folder = scratch.folder();
    for (scope, name) in [
        ("global", "zeta"),
        ("workspace", "beta"),
        ("workspace", "alpha"),
    ] {
        prompts_create_blocking(&folder, scope, name, None, None, format!("{name} body")).unwrap();
    }
    let workspace_dir = workspace_prompts_dir(&support::ensure_allowed(&folder).unwrap());
    std::fs::write(workspace_dir.join("notes.txt"), "not a prompt").unwrap();
    std::fs::create_dir_all(workspace_dir.join("folder.md")).unwrap();

    let listed: Vec<(String, String)> = prompts_list_blocking(&folder)
        .unwrap()
        .into_iter()
        .map(|entry| (entry.scope, entry.name))
        .collect();
    assert_eq!(
        listed,
        [
            ("workspace".to_string(), "alpha".to_string()),
            ("workspace".to_string(), "beta".to_string()),
            ("global".to_string(), "zeta".to_string()),
        ]
    );
    let dirs = prompts_dirs_blocking(&folder).unwrap();
    assert!(dirs.workspace.ends_with("prompts"));
    assert!(Path::new(&dirs.workspace).starts_with(support::ensure_allowed(&folder).unwrap()));
}

#[test]
fn a_prompt_moves_between_scopes_and_refuses_to_clobber() {
    let scratch = Scratch::new("move");
    let folder = scratch.folder();
    let created = prompts_create_blocking(
        &folder,
        "workspace",
        "ship",
        Some("Ship it".into()),
        Some("<branch>".into()),
        "Release $ARGUMENTS\n".into(),
    )
    .unwrap();
    assert_eq!(created.scope, "workspace");
    assert_eq!(
        prompts_create_blocking(&folder, "workspace", "ship", None, None, "x".into()).unwrap_err(),
        "Prompt already exists."
    );
    assert_eq!(
        prompts_create_blocking(&folder, "team", "other", None, None, "x".into()).unwrap_err(),
        "Invalid scope."
    );
    assert_eq!(
        prompts_move_blocking(&folder, &created.path, "workspace").unwrap_err(),
        "Prompt is already in that scope."
    );
    assert_eq!(
        prompts_move_blocking(&folder, &created.path, "nowhere").unwrap_err(),
        "Invalid scope."
    );

    let moved = prompts_move_blocking(&folder, &created.path, "global").unwrap();
    assert_eq!(moved.scope, "global");
    assert_eq!(moved.name, "ship");
    assert_eq!(moved.description.as_deref(), Some("Ship it"));
    assert_eq!(moved.argument_hint.as_deref(), Some("<branch>"));
    assert_eq!(moved.content, "Release $ARGUMENTS\n");
    assert!(!Path::new(&created.path).exists());

    let again =
        prompts_create_blocking(&folder, "workspace", "ship", None, None, "local".into()).unwrap();
    assert_eq!(
        prompts_move_blocking(&folder, &again.path, "global").unwrap_err(),
        "Prompt with that name already exists."
    );
    assert_eq!(
        prompts_move_blocking(&folder, &format!("{}.gone", again.path), "global").unwrap_err(),
        "Prompt not found."
    );
}

#[test]
fn an_update_keeps_what_it_was_not_given_and_refuses_a_taken_name() {
    let scratch = Scratch::new("update");
    let folder = scratch.folder();
    let first = prompts_create_blocking(
        &folder,
        "workspace",
        "review",
        Some("Review".into()),
        Some("[pr]".into()),
        "Body one\n".into(),
    )
    .unwrap();
    prompts_create_blocking(&folder, "workspace", "taken", None, None, "x".into()).unwrap();

    let updated = prompts_update_blocking(
        &folder,
        &first.path,
        PromptUpdates {
            content: Some("Body two\n".into()),
            argument_hint: Some("  ".into()),
            ..PromptUpdates::default()
        },
    )
    .unwrap();
    assert_eq!(updated.path, first.path);
    assert_eq!(updated.description.as_deref(), Some("Review"));
    assert_eq!(updated.argument_hint, None);
    assert_eq!(updated.content, "Body two\n");
    assert_eq!(updated.scope, "workspace");
    let reread = read_prompt_entry(Path::new(&first.path), "workspace").unwrap();
    assert_eq!(reread.description.as_deref(), Some("Review"));
    assert_eq!(reread.content, "Body two\n");

    let clash = prompts_update_blocking(
        &folder,
        &first.path,
        PromptUpdates {
            name: Some("taken".into()),
            ..PromptUpdates::default()
        },
    );
    assert_eq!(clash.unwrap_err(), "Prompt with that name already exists.");
    let bad_name = prompts_update_blocking(
        &folder,
        &first.path,
        PromptUpdates {
            name: Some("two words".into()),
            ..PromptUpdates::default()
        },
    );
    assert!(bad_name.is_err());
    assert_eq!(
        prompts_update_blocking(&folder, "/nowhere/missing.md", PromptUpdates::default())
            .unwrap_err(),
        "Prompt not found."
    );
}

#[test]
fn prompts_outside_their_folders_are_never_touched() {
    let scratch = Scratch::new("fence");
    let folder = scratch.folder();
    let stray = scratch.root.join("stray.md");
    std::fs::write(&stray, "keep me").unwrap();
    let stray_path = stray.to_string_lossy().into_owned();
    assert!(prompts_delete_blocking(&folder, &stray_path).is_err());
    assert!(prompts_update_blocking(&folder, &stray_path, PromptUpdates::default()).is_err());
    assert!(prompts_move_blocking(&folder, &stray_path, "global").is_err());
    assert_eq!(std::fs::read_to_string(&stray).unwrap(), "keep me");
    assert!(prompt_roots("/definitely/not/linked/anywhere").is_err());
}

#[test]
fn front_matter_written_for_a_prompt_reads_back_and_leaves_its_body_alone() {
    let built = build_prompt_contents(
        Some(" Plan the week "),
        Some("  "),
        "---\nnot front matter\n",
    );
    let (description, hint, body) = parse_frontmatter(&built);
    assert_eq!(description.as_deref(), Some("Plan the week"));
    assert_eq!(hint, None);
    assert_eq!(body, "---\nnot front matter\n");
    assert_eq!(build_prompt_contents(Some(" "), None, "plain"), "plain");

    let (description, hint, body) =
        parse_frontmatter("---\r\n# a comment\r\n\r\nArgumentHint: '<x>'\r\nother: y\r\n---\r\n");
    assert_eq!(description, None);
    assert_eq!(hint.as_deref(), Some("<x>"));
    assert_eq!(body, "");
    assert_eq!(parse_frontmatter(""), (None, None, String::new()));
}
