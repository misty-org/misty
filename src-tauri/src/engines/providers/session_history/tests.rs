use super::*;
use serde_json::json;
use std::fs;

fn scope() -> Scope {
    Scope {
        account: "local-user".into(),
        profile: "guest".into(),
        window_id: "primary".into(),
        space_id: "personal".into(),
        remote_key: "github.com/org/repo".into(),
        folder: "/work/repo".into(),
    }
}
const SERVER: &str = "https://local|local-user";

#[test]
fn transcript_scope_is_bound_to_profile_window_account_and_space() {
    let owner = scope();
    let mut window = app_windows::WindowState {
        profile: owner.profile.clone(),
        window_id: owner.window_id.clone(),
        space: Some(owner.space_id.clone()),
    };
    assert!(owner.matches(&window, "local-user", SERVER));
    assert!(!owner.matches(&window, "other", SERVER));
    assert!(!owner.matches(&window, "local-user", "url|other"));
    window.profile = "another".into();
    assert!(!owner.matches(&window, "local-user", SERVER));
    window.profile = owner.profile.clone();
    window.space = None;
    assert!(!owner.matches(&window, "local-user", SERVER));
}

fn parse(engine: &str, rows: &[serde_json::Value]) -> Option<Vec<String>> {
    let raw = rows
        .iter()
        .map(|v| v.to_string())
        .collect::<Vec<_>>()
        .join("\n");
    transcript::messages(engine, Path::new("/work/repo"), &raw).map(|ms| {
        ms.into_iter()
            .map(|m| format!("{} {}", m.role, m.text))
            .collect()
    })
}

#[test]
fn imports_only_the_exact_project_and_excludes_tools_and_hidden_context() {
    let user = json!({"type":"user","message":{"role":"user","content":"question"}});
    let reply = json!({"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"reply"},{"type":"thinking","text":"private"}]}});
    let header = json!({"cwd":"/work/repo","sessionId":"one"});
    let hidden = json!({"type":"assistant","isSidechain":true,"message":{"content":"hidden"}});
    assert_eq!(
        parse(
            "claude",
            &[header.clone(), hidden, user.clone(), reply.clone()]
        )
        .unwrap(),
        ["user question", "assistant reply"]
    );
    assert!(parse("claude", &[user.clone()]).is_none());
    for changed in [
        json!({"cwd":"/work/repo/sub"}),
        json!({"payload":{"cwd":"/work/else"}}),
        json!({"sessionId":"other"}),
    ] {
        assert!(parse(
            "claude",
            &[header.clone(), user.clone(), changed, reply.clone()]
        )
        .is_none());
    }
}

#[test]
fn codex_events_do_not_duplicate_canonical_response_items() {
    let rows = [
        json!({"type":"session_meta","payload":{"id":"id","cwd":"/work/repo"}}),
        json!({"type":"event_msg","payload":{"type":"user_message","message":"question"}}),
        json!({"type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"question"}]}}),
        json!({"type":"response_item","payload":{"type":"message","role":"developer","content":"hidden"}}),
        json!({"type":"response_item","payload":{"type":"function_call_output","output":"hidden"}}),
        json!({"type":"event_msg","payload":{"type":"agent_message","message":"answer"}}),
    ];
    assert_eq!(
        parse("codex", &rows).unwrap(),
        ["user question", "assistant answer"]
    );
}

#[test]
fn pi_keeps_current_leaf_and_rejects_cycles() {
    let mut rows = vec![
        json!({"type":"session","cwd":"/work/repo","id":"one"}),
        json!({"type":"message","id":"a","parentId":null,"message":{"role":"user","content":"start"}}),
        json!({"type":"message","id":"b","parentId":"a","message":{"role":"assistant","content":"old"}}),
        json!({"type":"message","id":"c","parentId":"a","message":{"role":"assistant","content":"new"}}),
    ];
    assert_eq!(parse("pi", &rows).unwrap(), ["user start", "assistant new"]);
    rows.push(json!({"type":"branch","id":"d","parentId":"d"}));
    assert!(parse("pi", &rows).is_none());
}

#[test]
fn selection_never_accepts_a_file_path_stale_revision_or_other_scope() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().canonicalize().unwrap();
    let file = root.join("secret.jsonl");
    let raw =
        r#"{"cwd":"/work/repo","type":"user","message":{"content":"private\n\u202erequest"}}"#;
    fs::write(&file, raw).unwrap();
    let scan = |scope: &Scope, choice: Option<(&str, &str)>| {
        reader::scan(
            scope,
            SERVER,
            choice.map(|(e, id)| (e.to_owned(), id.to_owned())),
            [
                ("claude", root.clone()),
                ("codex", root.join("missing")),
                ("pi", root.join("missing")),
            ],
        )
    };
    let owner = scope();
    let listed = scan(&owner, None);
    assert_eq!(listed.rows.len(), 1);
    let row = &listed.rows[0];
    let summary = serde_json::to_string(row).unwrap();
    assert!(
        !summary.contains("secret") && !summary.contains("private") && !summary.contains("path")
    );
    assert_eq!(row.id.len(), 64);
    let pick = Some(("claude", row.id.as_str()));
    assert_eq!(
        scan(&owner, pick).selected.unwrap().title,
        "private request"
    );
    let mut other = scope();
    other.window_id = "secondary".into();
    assert!(scan(&other, pick).selected.is_some());
    other.account = "another".into();
    assert!(scan(&other, pick).selected.is_none());
    assert!(scan(&owner, Some(("claude", file.to_str().unwrap())))
        .selected
        .is_none());
    fs::write(&file, raw.replace("private", "different")).unwrap();
    assert!(scan(&owner, pick).selected.is_none());
    #[cfg(unix)]
    {
        fs::remove_file(&file).unwrap();
        let other = root.join("outside");
        fs::write(&other, raw).unwrap();
        std::os::unix::fs::symlink(&other, &file).unwrap();
        assert!(scan(&owner, None).rows.is_empty());
        fs::remove_file(&file).unwrap();
        fs::hard_link(&other, &file).unwrap();
        assert!(scan(&owner, None).rows.is_empty());
    }
}

#[tokio::test]
async fn validation_only_requires_the_exact_live_grant_and_origin_without_reading_history() {
    use crate::agents::run_control::windows::note_window;
    use crate::engines::store;
    let _serial = app_windows::TEST_WINDOWS.lock().await;
    struct Restore(String);
    impl Drop for Restore {
        fn drop(&mut self) {
            app_windows::forget_current("window-59921");
            app_windows::set_scope(&self.0);
        }
    }
    let _restore = Restore(app_windows::current_scope());
    app_windows::set_scope(SERVER);
    let dir = tempfile::tempdir().unwrap();
    let root = tempfile::tempdir().unwrap();
    let path = root.path().canonicalize().unwrap();
    let mut owner = scope();
    owner.folder = path.to_string_lossy().into_owned();
    let app = tauri::test::mock_builder()
        .build(tauri::test::mock_context(tauri::test::noop_assets()))
        .unwrap();
    app.manage(MistyRuntime::new_with_data_root(Some(
        dir.path().to_path_buf(),
    )));
    let label = "window-59921";
    tauri::WebviewWindowBuilder::new(&app, label, tauri::WebviewUrl::default())
        .build()
        .unwrap();
    let view = app.get_webview(label).unwrap();
    let db = app.state::<MistyRuntime>().environment.store();
    note_window(label, &owner.account);
    app_windows::set_current(
        label,
        app_windows::WindowState {
            profile: owner.profile.clone(),
            window_id: owner.window_id.clone(),
            space: Some(owner.space_id.clone()),
        },
    );
    let repo = git2::Repository::init(&path).unwrap();
    let url = "https://github.com/org/repo.git";
    repo.remote("origin", url).unwrap();
    assert!(owner.read(&view, None, true).await.is_err());
    store::add_project(&db, &owner.account, &owner.folder).unwrap();
    assert!(owner.read(&view, None, true).await.is_err());
    clones::link(
        &db,
        &clones::require_git().unwrap(),
        &owner.account,
        url,
        &path,
        &[],
    )
    .unwrap();
    assert!(owner.read(&view, None, true).await.unwrap().rows.is_empty());
    repo.remote_set_url("origin", "https://github.com/org/other")
        .unwrap();
    assert!(owner.read(&view, None, true).await.is_err());
    repo.remote_set_url("origin", url).unwrap();
    store::remove_project(&db, &owner.account, &owner.folder).unwrap();
    assert!(owner.read(&view, None, true).await.is_err());
}

#[test]
fn cursor_validates_claude_and_codex_and_keeps_pi_preview_only() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().canonicalize().unwrap();
    let uuid = "123e4567-e89b-42d3-a456-426614174000";
    let folder = "/work/repo";

    // Claude valid cursor and prefix verification
    let claude_dir = root.join("-work-repo");
    fs::create_dir_all(&claude_dir).unwrap();
    let claude_file = claude_dir.join(format!("{uuid}.jsonl"));
    let claude_raw = format!(
        "{{\"type\":\"user\",\"cwd\":\"{folder}\",\"sessionId\":\"{uuid}\",\"message\":{{\"role\":\"user\",\"content\":\"hello\"}}}}\n"
    );
    fs::write(&claude_file, &claude_raw).unwrap();
    let cursor = cursor::from_source(&root, "claude", folder, &claude_file, &claude_raw).unwrap();
    assert_eq!(cursor.id, uuid);
    assert!(cursor.verify_file_for_test(&root, "claude", folder).is_ok());
    // Appended turn preserves approved prefix
    let appended = format!(
        "{claude_raw}{{\"type\":\"assistant\",\"cwd\":\"{folder}\",\"sessionId\":\"{uuid}\",\"message\":{{\"role\":\"assistant\",\"content\":\"reply\"}}}}\n"
    );
    fs::write(&claude_file, &appended).unwrap();
    assert!(cursor.verify_file_for_test(&root, "claude", folder).is_ok());
    // Tampered prefix fails verification
    fs::write(&claude_file, appended.replace("hello", "tampered")).unwrap();
    assert!(cursor.verify_file_for_test(&root, "claude", folder).is_err());
    // Sidechain and subagent logs are rejected
    let sidechain = format!(
        "{{\"type\":\"user\",\"isSidechain\":true,\"cwd\":\"{folder}\",\"sessionId\":\"{uuid}\",\"message\":{{\"role\":\"user\",\"content\":\"hi\"}}}}\n"
    );
    assert!(cursor::from_source(&root, "claude", folder, &claude_file, &sidechain).is_none());
    let subagent = format!(
        "{{\"type\":\"user\",\"agentId\":\"sub\",\"cwd\":\"{folder}\",\"sessionId\":\"{uuid}\",\"message\":{{\"role\":\"user\",\"content\":\"hi\"}}}}\n"
    );
    assert!(cursor::from_source(&root, "claude", folder, &claude_file, &subagent).is_none());
    // Bad UUID rejected
    let bad_file = claude_dir.join("not-a-uuid.jsonl");
    fs::write(&bad_file, claude_raw.replace(uuid, "not-a-uuid")).unwrap();
    assert!(cursor::from_source(&root, "claude", folder, &bad_file, &claude_raw.replace(uuid, "not-a-uuid")).is_none());

    // Codex valid cursor
    let codex_dir = root.join("2026/12/16");
    fs::create_dir_all(&codex_dir).unwrap();
    let codex_file = codex_dir.join(format!("rollout-2026-12-16T09-15-00-{uuid}.jsonl"));
    let codex_raw = format!(
        "{{\"type\":\"session_meta\",\"payload\":{{\"id\":\"{uuid}\",\"cwd\":\"{folder}\",\"model_provider\":\"openai\"}}}}\n\
         {{\"type\":\"response_item\",\"payload\":{{\"type\":\"message\",\"role\":\"user\",\"content\":[{{\"type\":\"input_text\",\"text\":\"hi\"}}]}}}}\n"
    );
    fs::write(&codex_file, &codex_raw).unwrap();
    let codex_cursor = cursor::from_source(&root, "codex", folder, &codex_file, &codex_raw).unwrap();
    assert_eq!(codex_cursor.id, uuid);
    assert!(codex_cursor.verify_file_for_test(&root, "codex", folder).is_ok());
    // Custom model_provider or parent_thread_id rejected
    let custom_provider = codex_raw.replace("\"openai\"", "\"custom\"");
    assert!(cursor::from_source(&root, "codex", folder, &codex_file, &custom_provider).is_none());
    let with_parent = codex_raw.replace("\"openai\"", "\"openai\",\"parent_thread_id\":\"p1\"");
    assert!(cursor::from_source(&root, "codex", folder, &codex_file, &with_parent).is_none());

    // Pi is strictly preview-only (never produces a resumable cursor)
    let pi_file = root.join(format!("{uuid}.jsonl"));
    let pi_raw = format!(
        "{{\"type\":\"session\",\"cwd\":\"{folder}\",\"id\":\"{uuid}\"}}\n\
         {{\"type\":\"message\",\"id\":\"a\",\"parentId\":null,\"message\":{{\"role\":\"user\",\"content\":\"hi\"}}}}\n"
    );
    fs::write(&pi_file, &pi_raw).unwrap();
    assert!(cursor::from_source(&root, "pi", folder, &pi_file, &pi_raw).is_none());
    let scanned = reader::scan(
        &scope(),
        SERVER,
        Some(("pi".into(), scope().receipt(SERVER, "pi", &pi_file, &pi_raw).unwrap())),
        [
            ("claude", root.join("none")),
            ("codex", root.join("none")),
            ("pi", root.clone()),
        ],
    );
    assert!(scanned.cursor.is_none());
    assert_eq!(scanned.selected.unwrap().can_resume, false);
}
