#![allow(
    clippy::disallowed_methods,
    reason = "tests make throwaway folders and links to check containment"
)]
use super::*;

fn folder() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    (dir, root)
}

#[test]
fn kinds_follow_the_acp_tool_kind() {
    assert_eq!(
        request_kind(&json!({ "kind": "read" })),
        RequestKind::FileRead
    );
    assert_eq!(
        request_kind(&json!({ "kind": "edit" })),
        RequestKind::FileChange
    );
    assert_eq!(
        request_kind(&json!({ "kind": "delete" })),
        RequestKind::FileChange
    );
    assert_eq!(
        request_kind(&json!({ "kind": "execute" })),
        RequestKind::Command
    );
    assert_eq!(request_kind(&json!({})), RequestKind::Command);
}

#[test]
fn touches_reads_locations_diffs_and_path_inputs() {
    let call = json!({
        "kind": "edit",
        "locations": [{ "path": "/a/one.txt" }],
        "content": [{ "type": "diff", "path": "/a/two.txt" }],
        "rawInput": { "file_path": "/a/three.txt", "content": "pear" },
    });
    assert_eq!(
        touches(&call),
        Touches::Paths(vec![
            "/a/one.txt".into(),
            "/a/two.txt".into(),
            "/a/three.txt".into()
        ])
    );
    assert_eq!(
        touches(&json!({ "locations": [{ "path": "~/x" }] })),
        Touches::Unknown
    );
    assert_eq!(
        touches(&json!({ "content": [{ "type": "mystery" }] })),
        Touches::Unknown
    );
    assert_eq!(
        touches(&json!({ "kind": "move", "rawInput": {} })),
        Touches::Unknown
    );
}

#[test]
fn a_dot_dot_path_never_counts_as_inside() {
    let (_dir, root) = folder();
    let escape = format!("{}/../outside.txt", root.display());
    assert!(!inside_roots(&escape, std::slice::from_ref(&root), &root));
    assert!(confine(std::slice::from_ref(&root), &escape).is_err());
    assert!(inside_roots(
        "notes.txt",
        std::slice::from_ref(&root),
        &root
    ));
}

#[cfg(unix)]
#[test]
fn a_link_out_of_the_folder_is_outside_by_its_real_path() {
    let (_dir, root) = folder();
    let other = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(other.path(), root.join("out")).unwrap();
    assert!(!inside_roots(
        &format!("{}/out/secret.txt", root.display()),
        std::slice::from_ref(&root),
        &root
    ));
    let linked = tempfile::tempdir().unwrap();
    let alias = linked.path().join("alias");
    std::os::unix::fs::symlink(&root, &alias).unwrap();
    assert!(inside_roots(
        &format!("{}/notes.txt", alias.display()),
        std::slice::from_ref(&root),
        &root
    ));
}

#[test]
fn reads_and_writes_stay_inside_the_run_s_folders() {
    let (_dir, root) = folder();
    let roots = vec![root.clone()];
    let path = root.join("sub/notes.txt");
    fs_write(
        &roots,
        &json!({ "path": path.to_string_lossy(), "content": "one\ntwo\nthree\n" }),
    )
    .unwrap();
    let read = fs_read(&roots, &json!({ "path": path.to_string_lossy() })).unwrap();
    assert_eq!(read["content"], "one\ntwo\nthree\n");
    let window = fs_read(
        &roots,
        &json!({ "path": path.to_string_lossy(), "line": 2, "limit": 1 }),
    )
    .unwrap();
    assert_eq!(window["content"], "two\n");
    let missing = fs_read(
        &roots,
        &json!({ "path": root.join("nope").to_string_lossy() }),
    );
    assert_eq!(missing, Err("That file doesn't exist.".to_owned()));
    let outside = tempfile::tempdir().unwrap();
    let refused = fs_write(
        &roots,
        &json!({ "path": outside.path().join("x").to_string_lossy(), "content": "no" }),
    );
    assert!(refused.is_err());
    assert!(!outside.path().join("x").exists());
}

#[test]
fn reads_inside_the_folder_pass_and_everything_else_asks() {
    let (_dir, root) = folder();
    let roots = vec![root.clone()];
    let read_inside =
        json!({ "kind": "read", "locations": [{ "path": root.join("a.txt").to_string_lossy() }] });
    assert_eq!(verdict(&read_inside, &roots, false), GateVerdict::Allow);
    let read_outside = json!({ "kind": "read", "locations": [{ "path": "/etc/hosts" }] });
    assert_eq!(verdict(&read_outside, &roots, false), GateVerdict::Ask);
    let edit_inside =
        json!({ "kind": "edit", "locations": [{ "path": root.join("a.txt").to_string_lossy() }] });
    assert_eq!(verdict(&edit_inside, &roots, false), GateVerdict::Ask);
    assert_eq!(
        verdict(&edit_inside, &roots, true),
        GateVerdict::Deny(PLANNING.to_owned())
    );
    assert_eq!(
        verdict(&json!({ "kind": "execute" }), &roots, false),
        GateVerdict::Ask
    );
}

#[test]
fn rules_name_the_command_or_the_paths() {
    assert_eq!(
        rule_of(&json!({ "kind": "execute", "rawInput": { "command": " ls -la " } })),
        Some("execute:ls -la".to_owned())
    );
    assert_eq!(
        rule_of(&json!({ "kind": "edit", "locations": [{ "path": "/b" }, { "path": "/a" }] })),
        Some("edit:/a\n/b".to_owned())
    );
    assert_eq!(
        rule_of(&json!({ "kind": "edit", "locations": [{ "path": "~/a" }] })),
        None
    );
    assert_eq!(rule_of(&json!({ "kind": "execute" })), None);
}

#[test]
fn mcp_servers_keep_commands_and_drop_transports_the_agent_lacks() {
    let config = json!({
        "misty": { "type": "http", "url": "http://127.0.0.1:1/mcp", "headers": { "Authorization": "x" } },
        "local": { "command": "tool", "args": ["--a"], "env": { "K": "V" } },
    });
    let without = mcp_servers(&config, &json!({}));
    assert_eq!(without.as_array().unwrap().len(), 1);
    assert_eq!(without[0]["name"], "local");
    let with = mcp_servers(
        &config,
        &json!({ "agentCapabilities": { "mcpCapabilities": { "http": true } } }),
    );
    assert_eq!(with.as_array().unwrap().len(), 2);
    assert_eq!(mcp_servers(&Value::Null, &json!({})), json!([]));
}

#[test]
fn a_read_whose_paths_hide_under_other_keys_never_passes_unchecked() {
    let (_dir, root) = folder();
    let roots = vec![root.clone()];
    let listed = json!({ "kind": "read", "rawInput": { "paths": ["/etc/passwd"] } });
    assert_eq!(touches(&listed), Touches::Paths(vec!["/etc/passwd".into()]));
    assert_eq!(verdict(&listed, &roots, false), GateVerdict::Ask);
    for key in ["dir", "directory", "file", "cwd"] {
        let call = json!({ "kind": "search", "rawInput": { key: "/etc", "pattern": "root" } });
        assert_eq!(verdict(&call, &roots, false), GateVerdict::Ask, "{key}");
    }
    let unnamed = json!({ "kind": "read", "rawInput": { "target": "../../etc/passwd" } });
    assert_eq!(verdict(&unnamed, &roots, false), GateVerdict::Ask);
    let home = json!({ "kind": "read", "rawInput": { "where": "~/.ssh/id_rsa" } });
    assert_eq!(touches(&home), Touches::Unknown);
    assert_eq!(verdict(&home, &roots, false), GateVerdict::Ask);
    let nothing_named = json!({ "kind": "search", "rawInput": { "pattern": "TODO" } });
    assert_eq!(verdict(&nothing_named, &roots, false), GateVerdict::Ask);
    let inside = json!({
        "kind": "search",
        "rawInput": { "paths": [root.join("src").to_string_lossy()], "pattern": "TODO" },
    });
    assert_eq!(verdict(&inside, &roots, false), GateVerdict::Allow);
    assert_eq!(
        verdict(&json!({ "kind": "think" }), &roots, false),
        GateVerdict::Allow
    );
}

#[test]
fn git_push_and_push_hook_prompts_always_ask_in_auto_mode() {
    let (_dir, root) = folder();
    let roots = vec![root.clone()];

    assert!(is_git_push_command("git push origin main"));
    assert!(is_git_push_command("git -C repo push --force"));
    assert!(is_git_push_command("npm test && git push --no-verify"));
    assert!(!is_git_push_command("git status"));
    assert!(!is_git_push_command("echo 'git push'"));

    assert!(is_git_push_hook_prompt(
        "pre-push hook failed, bypass with --no-verify?"
    ));
    assert!(!is_git_push_hook_prompt("cargo test passed"));

    let safe_cmd = json!({ "kind": "execute", "rawInput": { "command": "cargo test" } });
    assert_eq!(
        verdict_for_mode(&safe_cmd, &roots, crate::engine::modes::MistyMode::Auto),
        GateVerdict::Allow
    );
    assert_eq!(
        verdict_for_mode(&safe_cmd, &roots, crate::engine::modes::MistyMode::AcceptEdits),
        GateVerdict::Ask
    );

    let push_cmd = json!({ "kind": "execute", "rawInput": { "command": "git push origin HEAD" } });
    assert_eq!(
        verdict_for_mode(&push_cmd, &roots, crate::engine::modes::MistyMode::Auto),
        GateVerdict::Ask
    );
    assert_eq!(
        verdict_for_mode(&push_cmd, &roots, crate::engine::modes::MistyMode::FullAccess),
        GateVerdict::Allow
    );
}
