use super::*;

#[test]
fn sqlite_roundtrip_persists_repos_and_bindings_per_account() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::at(dir.path().join("misty.db"));

    let repo = serde_json::json!({
        "repoUrl": "https://github.com/anthropics/skills",
        "owner": "anthropics",
        "repo": "skills",
        "commitSha": "abc1234",
        "digestSha256": "deadbeef",
        "extensions": []
    });
    save_repo_row(
        &store,
        "alice",
        "https://github.com/anthropics/skills",
        "abc1234",
        "deadbeef",
        &repo,
    )
    .unwrap();
    save_install_row(
        &store,
        "alice",
        "anthropics/skills:frontend",
        true,
        &["claude".into(), "codex".into()],
        &["bot:reviewer".into()],
    )
    .unwrap();

    let alice = load_state(&store, "alice").unwrap();
    assert_eq!(alice.repos.len(), 1);
    assert_eq!(alice.installed_ids, vec!["anthropics/skills:frontend"]);
    assert_eq!(
        alice.bindings["anthropics/skills:frontend"].engines,
        vec!["claude", "codex"]
    );

    let bob = load_state(&store, "bob").unwrap();
    assert!(bob.repos.is_empty());
    assert!(bob.installed_ids.is_empty());

    remove_repo_row(&store, "alice", "https://github.com/anthropics/skills").unwrap();
    assert!(load_state(&store, "alice").unwrap().repos.is_empty());
}

#[test]
fn parses_valid_github_urls() {
    assert_eq!(
        parse_github_repo_url("https://github.com/anthropics/skills").unwrap(),
        (
            "anthropics".into(),
            "skills".into(),
            "https://github.com/anthropics/skills".into()
        )
    );
    assert_eq!(
        parse_github_repo_url("modelcontextprotocol/servers").unwrap(),
        (
            "modelcontextprotocol".into(),
            "servers".into(),
            "https://github.com/modelcontextprotocol/servers".into()
        )
    );
}

#[test]
fn rejects_non_github_and_traversal_urls() {
    assert!(parse_github_repo_url("https://evil.example/owner/repo").is_err());
    assert!(parse_github_repo_url("https://github.com/../etc").is_err());
    assert!(parse_github_repo_url("https://user:pass@github.com/a/b").is_err());
    assert!(is_unsafe_path("../../.ssh/id_rsa"));
    assert!(is_unsafe_path("-rf"));
    assert!(is_binary_path("bin/tool.exe"));
}

#[test]
fn parses_npx_skills_sources_and_rejects_shell_injection() {
    let parsed =
        skills_ops::parse_npx_source("npx skills add vercel-labs/agent-skills --skill review-pr")
            .unwrap();
    assert_eq!(parsed.spec, "vercel-labs/agent-skills");
    assert_eq!(parsed.skill_filter.as_deref(), Some("review-pr"));
    assert_eq!(
        parsed.github_url.as_deref(),
        Some("https://github.com/vercel-labs/agent-skills")
    );

    let sh = skills_ops::parse_npx_source("https://skills.sh/acme/tools/lint").unwrap();
    assert_eq!(
        sh.github_url.as_deref(),
        Some("https://github.com/acme/tools")
    );
    assert_eq!(sh.skill_filter.as_deref(), Some("lint"));

    assert!(skills_ops::parse_npx_source("npx skills add a/b; rm -rf /").is_err());
    assert!(skills_ops::parse_npx_source("npx skills add $(whoami)").is_err());
    assert!(skills_ops::parse_npx_source("npx skills add --evil-flag").is_err());
}

#[test]
fn enabled_hub_skills_resolve_and_format_into_run_prompt() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::at(dir.path().join("misty.db"));
    let skills_root = dir.path().join("skills");
    let repo = serde_json::json!({
        "repoUrl": "https://github.com/acme/skills",
        "owner": "acme",
        "repo": "skills",
        "commitSha": "abc1234",
        "digestSha256": "deadbeef",
        "security": { "verdict": "safe", "findings": [] },
        "extensions": [{
            "id": "acme/skills:review-pr",
            "kind": "skill",
            "name": "review-pr",
            "description": "Review pull requests carefully",
            "content": "---\nname: review-pr\n---\nCheck tests and security."
        }]
    });
    save_repo_row(
        &store,
        "alice",
        "https://github.com/acme/skills",
        "abc1234",
        "deadbeef",
        &repo,
    )
    .unwrap();
    save_install_row(
        &store,
        "alice",
        "acme/skills:review-pr",
        true,
        &["claude".into()],
        &[],
    )
    .unwrap();

    let requested = vec!["acme/skills:review-pr".to_owned()];
    let for_claude = resolve_enabled_skills(&store, "alice", "claude", Some(&requested));
    assert_eq!(for_claude.len(), 1);
    assert_eq!(for_claude[0].slug, "review-pr");
    assert!(resolve_enabled_skills(&store, "alice", "codex", Some(&requested)).is_empty());

    let system_note = format_skills_system_note(&for_claude, "claude").unwrap();
    assert!(system_note.contains("/review-pr"));
    let active = format_invoked_skills_prompt(&for_claude, "/review-pr check auth").unwrap();
    assert!(active.contains("[ACTIVE SKILL: /review-pr]"));
    assert!(active.contains("Check tests and security."));

    // Local import roundtrip into managed_skills.
    let src = dir.path().join("local-pack").join("triage");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(
        src.join("SKILL.md"),
        "---\nname: triage\ndescription: Triage bugs\n---\nSort by severity.\n",
    )
    .unwrap();
    let scanned = skills_ops::scan_skills_directory(&dir.path().join("local-pack")).unwrap();
    assert_eq!(scanned.len(), 1);
    assert!(!scanned[0].blocked);
    let imported = persist_imported_skills(
        &store,
        "alice",
        &skills_root,
        &scanned,
        "local",
        "/tmp/local-pack",
        None,
    )
    .unwrap();
    assert_eq!(imported.len(), 1);
    assert_eq!(imported[0].skill_id, "managed-skill:triage");
}
