use super::*;

const SCRIPT: &str = r#"#!/bin/sh
D='__DIR__'
[ "$1" = "-p" ] || exit 0
echo "$*" >> "$D/argv.log"
echo 'starting up'
if [ -f "$D/crash" ]; then IFS= read -r line; cat "$D/crash" >&2; exit 1; fi
while IFS= read -r line; do
  case "$line" in
    *'"type":"control_request"'*)
      id=$(printf '%s\n' "$line" | sed -n 's/.*"request_id":"\([^"]*\)".*/\1/p')
      sub=$(printf '%s\n' "$line" | sed -n 's/.*"subtype":"\([^"]*\)".*/\1/p')
      server=$(printf '%s\n' "$line" | sed -n 's/.*"serverName":"\([^"]*\)".*/\1/p')
      echo "$sub $server" >> "$D/asked.log"
      echo '{"type":"control_request","request_id":"in-1","request":{"subtype":"can_use_tool"}}'
      echo '{"type":"control_response","response":{"subtype":"success","request_id":"someone-else","response":{}}}'
      if [ -f "$D/$sub-$server.err" ]; then
        printf '{"type":"control_response","response":{"subtype":"error","request_id":"%s","error":"%s"}}\n' "$id" "$(cat "$D/$sub-$server.err")"
      elif [ -f "$D/$sub.json" ]; then
        printf '{"type":"control_response","response":{"subtype":"success","request_id":"%s","response":%s}}\n' "$id" "$(cat "$D/$sub.json")"
      else
        printf '{"type":"control_response","response":{"subtype":"error","request_id":"%s","error":" "}}\n' "$id"
      fi ;;
    *'"type":"user"'*)
      echo '{"type":"result","is_error":false,"result":""}'
      cat "$D/turn.json"; echo ;;
  esac
done
"#;

struct Fake {
    _held: parking_lot::MutexGuard<'static, ()>,
    dir: tempfile::TempDir,
    db: tempfile::TempDir,
    path: Option<std::ffi::OsString>,
}

impl Fake {
    fn new() -> Self {
        use std::os::unix::fs::PermissionsExt;
        let held = crate::engines::support::paths::HOME_ENV_LOCK.lock();
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("claude");
        let script = SCRIPT.replace("__DIR__", &dir.path().to_string_lossy());
        std::fs::write(&bin, script).unwrap();
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        let path = std::env::var_os("PATH");
        let mut dirs = vec![dir.path().to_path_buf()];
        dirs.extend(std::env::split_paths(path.as_deref().unwrap_or_default()));
        std::env::set_var("PATH", std::env::join_paths(dirs).unwrap());
        Self {
            _held: held,
            dir,
            db: tempfile::tempdir().unwrap(),
            path,
        }
    }

    fn answer(&self, subtype: &str, value: Value) {
        std::fs::write(
            self.dir.path().join(format!("{subtype}.json")),
            value.to_string(),
        )
        .unwrap();
    }

    fn refuse(&self, subtype: &str, server: &str, error: &str) {
        std::fs::write(
            self.dir.path().join(format!("{subtype}-{server}.err")),
            error,
        )
        .unwrap();
    }

    fn turn(&self, value: Value) {
        std::fs::write(self.dir.path().join("turn.json"), value.to_string()).unwrap();
    }

    fn log(&self, name: &str) -> String {
        std::fs::read_to_string(self.dir.path().join(name)).unwrap_or_default()
    }

    fn context(&self, session: Option<&str>, args: &str) -> Context {
        Context {
            engine: "claude".into(),
            account: "acc".into(),
            conversation: "chat".into(),
            folder: Some(self.dir.path().to_path_buf()),
            session: session.map(str::to_string),
            args: args.into(),
            db: database::store::Store::at(self.db.path().join("misty.db")),
        }
    }
}

impl Drop for Fake {
    fn drop(&mut self) {
        match &self.path {
            Some(path) => std::env::set_var("PATH", path),
            None => std::env::remove_var("PATH"),
        }
    }
}

fn info(output: Output) -> (String, Vec<Section>) {
    match output {
        Output::Info { title, sections } => (title, sections),
        other => panic!("expected info, got {other:?}"),
    }
}

fn notice(output: Output) -> String {
    match output {
        Output::Done { notice } => notice.unwrap_or_default(),
        other => panic!("expected a notice, got {other:?}"),
    }
}

fn rows(section: &Section) -> Vec<(String, String)> {
    section
        .rows
        .iter()
        .map(|row| (row.label.clone(), row.value.clone()))
        .collect()
}

fn pairs(items: &[(&str, &str)]) -> Vec<(String, String)> {
    items
        .iter()
        .map(|(label, value)| (label.to_string(), value.to_string()))
        .collect()
}

async fn run_named(context: Context, name: &str) -> Result<Output, String> {
    run(context, name).await
}

#[tokio::test(flavor = "multi_thread")]
async fn status_hides_internal_rows_and_names_the_folder() {
    let fake = Fake::new();
    fake.answer(
        "get_status",
        json!({ "sections": [{ "title": "Session", "rows": [
            { "label": "Session ID", "value": "s-1" },
            { "label": "Peer address", "value": "127.0.0.1" },
            { "label": "Session kind", "value": "print" },
            { "label": "cwd", "value": "/work" },
            { "label": "Model", "value": "opus" },
            { "label": "Fast mode", "value": true },
        ]}, { "title": "", "rows": [] }] }),
    );
    let (title, sections) = info(
        run_named(fake.context(Some("s-1"), ""), "status")
            .await
            .unwrap(),
    );
    assert_eq!(title, "Status");
    assert_eq!(sections[0].heading.as_deref(), Some("Session"));
    assert_eq!(
        rows(&sections[0]),
        pairs(&[
            ("Session ID", "s-1"),
            ("Folder", "/work"),
            ("Model", "opus"),
            ("Fast mode", "Yes")
        ])
    );
    assert!(sections[1].heading.is_none());

    let (_, fresh) = info(run_named(fake.context(None, ""), "status").await.unwrap());
    assert!(!rows(&fresh[0])
        .iter()
        .any(|(label, _)| label == "Session ID"));
    assert!(fake.log("argv.log").contains("--resume s-1"));
    assert!(fake.log("argv.log").contains("--input-format stream-json"));
}

#[tokio::test(flavor = "multi_thread")]
async fn context_usage_reads_tokens_shares_and_auto_compact() {
    let fake = Fake::new();
    fake.answer(
        "get_context_usage",
        json!({
            "model": "claude-opus", "totalTokens": 12500, "maxTokens": 200000, "percentage": 6,
            "isAutoCompactEnabled": true, "autoCompactThreshold": 1500000,
            "categories": [
                { "name": "System prompt", "tokens": 3000 },
                { "name": "MCP tools", "tokens": 999, "kind": "deferred" },
            ],
        }),
    );
    let (title, sections) = info(run_named(fake.context(None, ""), "context").await.unwrap());
    assert_eq!(title, "Context");
    assert_eq!(
        rows(&sections[0]),
        pairs(&[
            ("Model", "claude-opus"),
            ("Tokens", "12.5k / 200k (6%)"),
            ("Auto-compact", "At 1.5m")
        ])
    );
    assert_eq!(
        rows(&sections[1]),
        pairs(&[
            ("System prompt", "3k (1.5%)"),
            ("MCP tools", "999 (0.5%), loaded when used")
        ])
    );

    fake.answer(
        "get_context_usage",
        json!({ "model": "m", "totalTokens": 5, "maxTokens": 0, "categories": [{ "name": "x", "tokens": 5 }] }),
    );
    let (_, sections) = info(run_named(fake.context(None, ""), "context").await.unwrap());
    assert_eq!(
        rows(&sections[0])[2],
        ("Auto-compact".to_string(), "Off".to_string())
    );
    assert_eq!(rows(&sections[1]), pairs(&[("x", "5")]));
}

#[tokio::test(flavor = "multi_thread")]
async fn memory_lists_files_settings_and_saved_memories() {
    let fake = Fake::new();
    fake.answer(
        "get_memory_dialog",
        json!({
            "files": [
                { "label": "User memory", "path": "~/.claude/CLAUDE.md", "exists": true },
                { "label": "Project memory", "path": "./CLAUDE.md", "exists": false },
            ],
            "folders": [{ "label": "Auto-memory folder", "path": "~/.claude/projects/x/memory" }],
            "auto_memory": { "status": "On" },
            "auto_dream": { "shown": true, "status": "Off" },
            "memories": [
                { "name": "user_role", "description": "Ana designs", "type": "user" },
                { "name": "deploys", "type": "project" },
            ],
        }),
    );
    let (_, sections) = info(run_named(fake.context(None, ""), "memory").await.unwrap());
    assert_eq!(
        rows(&sections[0]),
        pairs(&[
            ("User memory", "~/.claude/CLAUDE.md"),
            ("Project memory", "./CLAUDE.md (not created yet)"),
            ("Auto-memory folder", "~/.claude/projects/x/memory"),
        ])
    );
    assert_eq!(
        rows(&sections[1]),
        pairs(&[("Auto-memory", "On"), ("Auto-dream", "Off")])
    );
    assert_eq!(
        rows(&sections[2]),
        pairs(&[("user_role", "Ana designs"), ("deploys", "project")])
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn hooks_and_permissions_list_what_the_settings_hold() {
    let fake = Fake::new();
    fake.answer(
        "get_hooks_listing",
        json!({ "policy": { "allDisabled": true }, "hooks": [
            { "event": "PreToolUse", "matcher": "Bash", "displayText": "./check.sh", "sourceLabel": "User" },
            { "event": "Stop", "displayText": "notify" },
        ]}),
    );
    let (_, sections) = info(run_named(fake.context(None, ""), "hooks").await.unwrap());
    assert_eq!(sections[0].text.as_deref(), Some("Hooks are turned off."));
    assert_eq!(
        rows(&sections[1]),
        pairs(&[
            ("PreToolUse · Bash", "./check.sh (User)"),
            ("Stop", "notify")
        ])
    );
    fake.answer("get_hooks_listing", json!({}));
    let (_, sections) = info(run_named(fake.context(None, ""), "hooks").await.unwrap());
    assert_eq!(sections[0].text.as_deref(), Some("No hooks are set up."));

    fake.answer(
        "list_permission_rules",
        json!({ "state": {
            "rules": [
                { "behavior": "deny", "rule": "Read(.env)", "source": "projectSettings" },
                { "behavior": "allow", "rule": "Bash(npm test)", "source": "userSettings" },
                { "behavior": "allow", "rule": "WebFetch", "source": "cliArg" },
            ],
            "workspaceDirectories": ["/shared", { "path": "/other", "source": "session" }],
        }}),
    );
    let (_, sections) = info(
        run_named(fake.context(None, ""), "permissions")
            .await
            .unwrap(),
    );
    let headings: Vec<&str> = sections
        .iter()
        .filter_map(|s| s.heading.as_deref())
        .collect();
    assert_eq!(headings, ["Allow", "Deny", "Folders"]);
    assert_eq!(
        rows(&sections[0]),
        pairs(&[
            ("Bash(npm test)", "User settings"),
            ("WebFetch", "Launch flag")
        ])
    );
    assert_eq!(
        rows(&sections[1]),
        pairs(&[("Read(.env)", "Project settings")])
    );
    assert_eq!(
        rows(&sections[2]),
        pairs(&[("/shared", ""), ("/other", "This session")])
    );
    fake.answer("list_permission_rules", json!({ "state": {} }));
    let (_, sections) = info(
        run_named(fake.context(None, ""), "permissions")
            .await
            .unwrap(),
    );
    assert_eq!(
        sections[0].text.as_deref(),
        Some("No permission rules are set.")
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn the_sandbox_shows_its_mode_limits_and_problems() {
    let fake = Fake::new();
    fake.answer("get_sandbox_dialog", json!({ "supported": false }));
    let (_, sections) = info(run_named(fake.context(None, ""), "sandbox").await.unwrap());
    assert!(sections[0]
        .text
        .as_deref()
        .unwrap()
        .contains("isn't available"));

    fake.answer(
        "get_sandbox_dialog",
        json!({
            "supported": true, "mode": "auto-allow", "enabled_in_settings": true,
            "unsandboxed_fallback": false, "locked": true, "excluded_commands": ["docker", "git"],
            "restrictions": { "fs_allow_write": ["/work", "/tmp"], "network_allowed_domains": [] },
            "dependencies": { "errors": ["bubblewrap missing"], "warnings": [""] },
        }),
    );
    let (_, sections) = info(run_named(fake.context(None, ""), "sandbox").await.unwrap());
    assert_eq!(
        rows(&sections[0]),
        pairs(&[
            ("Mode", "auto-allow"),
            ("On in settings", "Yes"),
            ("Commands may run outside it", "No"),
            ("Set by policy", "Yes"),
            ("Excluded commands", "docker, git"),
        ])
    );
    assert_eq!(rows(&sections[1]), pairs(&[("Can write", "/work, /tmp")]));
    assert_eq!(sections[2].heading.as_deref(), Some("Problems"));
    assert_eq!(sections[2].text.as_deref(), Some("bubblewrap missing"));
}

#[tokio::test(flavor = "multi_thread")]
async fn skills_are_split_into_on_and_off() {
    let fake = Fake::new();
    fake.answer(
        "get_skills_dialog",
        json!({ "skills": [
            { "name": "pdf", "display_name": "PDF", "state": "on", "source": "plugin", "tokens": 2400 },
            { "name": "film", "state": "off", "description": "Make a product film. Uses Remotion." },
        ]}),
    );
    let (_, sections) = info(run_named(fake.context(None, ""), "skills").await.unwrap());
    assert_eq!(sections[0].heading.as_deref(), Some("On"));
    assert_eq!(
        rows(&sections[0]),
        pairs(&[("PDF", "plugin · ~2.4k tokens")])
    );
    assert_eq!(
        rows(&sections[1]),
        pairs(&[("film", "Make a product film.")])
    );
    fake.answer("get_skills_dialog", json!({ "skills": [] }));
    let (_, sections) = info(run_named(fake.context(None, ""), "skills").await.unwrap());
    assert_eq!(
        sections[0].text.as_deref(),
        Some("No skills are installed.")
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn the_plan_is_shown_only_when_the_session_has_one() {
    let fake = Fake::new();
    assert!(run_named(fake.context(Some("s"), "edit"), "plan")
        .await
        .is_err());
    assert_eq!(
        notice(run_named(fake.context(None, ""), "plan").await.unwrap()),
        "There's no plan in this chat yet."
    );
    fake.answer("get_plan", json!({ "exists": false }));
    assert_eq!(
        notice(
            run_named(fake.context(Some("s"), "open"), "plan")
                .await
                .unwrap()
        ),
        "There's no plan in this chat yet."
    );
    fake.answer(
        "get_plan",
        json!({ "exists": true, "content": "1. Read\n2. Fix" }),
    );
    let (title, sections) = info(
        run_named(fake.context(Some("s"), ""), "plan")
            .await
            .unwrap(),
    );
    assert_eq!(title, "Plan");
    assert_eq!(sections[0].text.as_deref(), Some("1. Read\n2. Fix"));
}

#[tokio::test(flavor = "multi_thread")]
async fn help_and_version_come_from_the_engines_handshake() {
    let fake = Fake::new();
    fake.answer(
        "initialize",
        json!({
            "claude_code_version": "2.1.4",
            "commands": [
                { "name": "compact", "description": "Summarize. Frees context.", "argumentHint": "[notes]" },
                { "name": "__internal", "description": "hidden" },
                { "name": "status", "description": "Status" },
            ],
        }),
    );
    let (_, sections) = info(run_named(fake.context(None, ""), "help").await.unwrap());
    assert_eq!(
        rows(&sections[0]),
        pairs(&[("/compact [notes]", "Summarize."), ("/status", "Status")])
    );
    let misty_rows = rows(&sections[1]);
    assert!(misty_rows.iter().any(|(name, _)| name == "/context"));
    assert!(!misty_rows.iter().any(|(name, _)| name == "/status"));
    assert!(misty_rows.iter().any(|(name, _)| name == "/rename <name>"));

    assert_eq!(
        notice(run_named(fake.context(None, ""), "version").await.unwrap()),
        "Claude Code 2.1.4"
    );
    fake.answer("initialize", json!({}));
    assert_eq!(
        run_named(fake.context(None, ""), "version")
            .await
            .unwrap_err(),
        "Claude Code didn't say its version."
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn doctor_reports_failed_servers_and_sandbox_problems() {
    let fake = Fake::new();
    fake.answer("get_status", json!({ "sections": [{ "title": "Account", "rows": [{ "label": "Login", "value": "Ana" }] }] }));
    fake.answer(
        "mcp_status",
        json!({ "mcpServers": [
            { "name": "github", "status": "failed", "error": "401" },
            { "name": "files", "status": "failed" },
            { "name": "ok", "status": "connected" },
        ]}),
    );
    fake.answer(
        "get_sandbox_dialog",
        json!({ "supported": true, "dependencies": { "warnings": ["seccomp off"] } }),
    );
    let (title, sections) = info(run_named(fake.context(None, ""), "doctor").await.unwrap());
    assert_eq!(title, "Doctor");
    assert_eq!(rows(&sections[0]), pairs(&[("Login", "Ana")]));
    assert_eq!(
        rows(&sections[1]),
        pairs(&[("github", "401"), ("files", "Failed")])
    );
    assert_eq!(sections[2].text.as_deref(), Some("seccomp off"));

    fake.answer("mcp_status", json!({ "mcpServers": [] }));
    fake.answer("get_sandbox_dialog", json!({ "supported": false }));
    let (_, sections) = info(run_named(fake.context(None, ""), "doctor").await.unwrap());
    assert_eq!(sections[1].text.as_deref(), Some("None failed."));
    assert_eq!(sections.len(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn renaming_tells_a_running_session_and_always_renames_the_chat() {
    let fake = Fake::new();
    assert!(run_named(fake.context(None, "  "), "rename").await.is_err());
    match run_named(fake.context(None, " New \n name "), "rename")
        .await
        .unwrap()
    {
        Output::Rename { title } => assert_eq!(title, "New name"),
        other => panic!("{other:?}"),
    }
    assert!(fake.log("asked.log").is_empty());
    fake.answer("rename_session", json!({}));
    run_named(fake.context(Some("s-1"), "Parser fix"), "rename")
        .await
        .unwrap();
    assert!(fake.log("asked.log").contains("rename_session"));
}

#[tokio::test(flavor = "multi_thread")]
async fn branching_copies_the_session_under_a_new_name() {
    let fake = Fake::new();
    assert_eq!(
        run_named(fake.context(None, ""), "branch")
            .await
            .unwrap_err(),
        "Send Claude a message in this chat first."
    );
    assert!(run_named(fake.context(Some("s-1"), " "), "fork")
        .await
        .is_err());

    fake.answer(
        "get_status",
        json!({ "sections": [{ "rows": [{ "label": "Session name", "value": "Parser  work" }] }] }),
    );
    fake.turn(
        json!({ "type": "result", "is_error": false, "result": "Renamed", "session_id": "s-copy" }),
    );
    match run_named(fake.context(Some("s-1"), ""), "branch")
        .await
        .unwrap()
    {
        Output::Fork {
            session,
            title,
            prompt,
        } => {
            assert_eq!(session, "s-copy");
            assert_eq!(title.as_deref(), Some("Parser work (Branch)"));
            assert_eq!(prompt, None);
        }
        other => panic!("{other:?}"),
    }
    assert!(fake.log("argv.log").contains("--resume s-1 --fork-session"));

    match run_named(fake.context(Some("s-1"), "write the tests"), "fork")
        .await
        .unwrap()
    {
        Output::Fork { title, prompt, .. } => {
            assert_eq!(title.as_deref(), Some("Parser work (Branch)"));
            assert_eq!(prompt.as_deref(), Some("write the tests"));
        }
        other => panic!("{other:?}"),
    }

    match run_named(fake.context(Some("s-1"), "Named copy"), "branch")
        .await
        .unwrap()
    {
        Output::Fork { title, .. } => assert_eq!(title.as_deref(), Some("Named copy")),
        other => panic!("{other:?}"),
    }

    fake.turn(json!({ "type": "result", "result": "ok", "session_id": "s-1" }));
    assert_eq!(
        run_named(fake.context(Some("s-1"), "x"), "branch")
            .await
            .unwrap_err(),
        "Claude Code didn't make a copy of this session."
    );
    fake.turn(json!({ "type": "result", "is_error": true, "result": "No such session" }));
    assert_eq!(
        run_named(fake.context(Some("s-1"), "x"), "branch")
            .await
            .unwrap_err(),
        "No such session"
    );
    fake.answer("get_status", json!({ "sections": [] }));
    fake.turn(json!({ "type": "result", "result": "ok", "session_id": "s-2" }));
    match run_named(fake.context(Some("s-1"), ""), "branch")
        .await
        .unwrap()
    {
        Output::Fork { title, .. } => assert_eq!(title.as_deref(), Some("Branch")),
        other => panic!("{other:?}"),
    }
    assert!(run_named(fake.context(Some("bad session!"), ""), "branch")
        .await
        .unwrap_err()
        .contains("isn't one Misty can open"));
}

#[tokio::test(flavor = "multi_thread")]
async fn feedback_is_sent_or_says_why_it_wasnt() {
    let fake = Fake::new();
    assert!(run_named(fake.context(None, ""), "feedback").await.is_err());
    fake.answer("submit_feedback", json!({ "feedback_id": "fb-9" }));
    assert_eq!(
        notice(
            run_named(fake.context(None, "it crashed"), "bug")
                .await
                .unwrap()
        ),
        "Sent to Anthropic. Feedback ID: fb-9"
    );
    fake.answer(
        "submit_feedback",
        json!({ "unavailable_reason": "Feedback is off for your org." }),
    );
    assert_eq!(
        run_named(fake.context(None, "x"), "feedback")
            .await
            .unwrap_err(),
        "Feedback is off for your org."
    );
    fake.answer("submit_feedback", json!({}));
    assert_eq!(
        run_named(fake.context(None, "x"), "feedback")
            .await
            .unwrap_err(),
        "Claude Code couldn't send it."
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn mcp_reconnects_or_toggles_named_servers() {
    let fake = Fake::new();
    match run_named(fake.context(None, ""), "mcp").await.unwrap() {
        Output::Open { target } => assert_eq!(target, "settings:engine-mcp"),
        other => panic!("{other:?}"),
    }
    assert!(run_named(fake.context(None, "restart github"), "mcp")
        .await
        .is_err());
    assert!(run_named(fake.context(None, "enable"), "mcp")
        .await
        .is_err());

    fake.answer(
        "mcp_status",
        json!({ "mcpServers": [{ "name": "github" }, { "name": "files" }, { "name": "" }] }),
    );
    fake.answer("mcp_reconnect", json!({}));
    fake.answer("mcp_toggle", json!({}));
    assert_eq!(
        notice(
            run_named(fake.context(None, "reconnect github"), "mcp")
                .await
                .unwrap()
        ),
        "Reconnected github."
    );
    assert_eq!(
        notice(
            run_named(fake.context(None, "DISABLE all"), "mcp")
                .await
                .unwrap()
        ),
        "Turned off 2 MCP servers."
    );
    assert_eq!(
        run_named(fake.context(None, "enable nope"), "mcp")
            .await
            .unwrap_err(),
        "Claude Code has no MCP server called nope."
    );

    fake.refuse("mcp_toggle", "files", "timed out");
    let (_, sections) = info(
        run_named(fake.context(None, "enable all"), "mcp")
            .await
            .unwrap(),
    );
    assert_eq!(
        sections[0].text.as_deref(),
        Some("Turned on 1 of 2 MCP servers.")
    );
    assert_eq!(
        sections[1].text.as_deref(),
        Some("files is on but couldn't connect: timed out")
    );
    fake.refuse("mcp_reconnect", "github", "refused");
    assert_eq!(
        run_named(fake.context(None, "reconnect github"), "mcp")
            .await
            .unwrap_err(),
        "github: refused"
    );

    fake.answer("mcp_status", json!({ "mcpServers": [] }));
    assert_eq!(
        notice(
            run_named(fake.context(None, "reconnect all"), "mcp")
                .await
                .unwrap()
        ),
        "Claude Code has no MCP servers here."
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn an_unanswered_request_or_a_crash_says_what_went_wrong() {
    let fake = Fake::new();
    assert_eq!(
        run_named(fake.context(None, ""), "status")
            .await
            .unwrap_err(),
        "Claude Code couldn't do that."
    );
    std::fs::write(
        fake.dir.path().join("crash"),
        "warming up\nError: not logged in\n\n",
    )
    .unwrap();
    assert_eq!(
        run_named(fake.context(None, ""), "status")
            .await
            .unwrap_err(),
        "Claude Code stopped: Error: not logged in"
    );
    std::fs::write(fake.dir.path().join("crash"), "").unwrap();
    assert_eq!(
        run_named(fake.context(None, ""), "status")
            .await
            .unwrap_err(),
        "Claude Code stopped before answering."
    );
}

#[tokio::test]
async fn pages_open_and_terminal_only_commands_explain_themselves() {
    let dir = tempfile::tempdir().unwrap();
    let context = |name: &str| Context {
        engine: "claude".into(),
        account: "acc".into(),
        conversation: name.into(),
        folder: Some(dir.path().to_path_buf()),
        session: None,
        args: String::new(),
        db: database::store::Store::at(dir.path().join("misty.db")),
    };
    match run(context("a"), "upgrade").await.unwrap() {
        Output::Open { target } => assert_eq!(target, "url:https://claude.ai/upgrade/max"),
        other => panic!("{other:?}"),
    }
    for name in ["color", "focus", "reload-plugins"] {
        assert!(!notice(run(context(name), name).await.unwrap()).is_empty());
    }
    assert!(run(context("b"), "btw").await.is_err());
    assert!(run(context("c"), "compact").await.is_err());
    assert_eq!(
        crate::engines::slash::run(context("d"), "compact")
            .await
            .unwrap_err(),
        "Misty doesn't run /compact for this engine."
    );
    assert_eq!(
        notice(run(context("e"), "tasks").await.unwrap()),
        "Nothing is running in the background."
    );
    let mut stop = context("f");
    stop.args = "stop".into();
    assert!(run(stop, "tasks").await.is_err());
    let mut odd = context("g");
    odd.args = "list everything now".into();
    assert!(run(odd, "bashes").await.is_err());
    let mut missing = context("h");
    missing.args = "stop t-1".into();
    assert_eq!(
        notice(run(missing, "tasks").await.unwrap()),
        "Nothing is running in the background. There's no task to stop."
    );
}

#[test]
fn numbers_and_descriptions_read_short() {
    assert_eq!(tokens(0), "0");
    assert_eq!(tokens(999), "999");
    assert_eq!(tokens(1000), "1k");
    assert_eq!(tokens(15_300), "15.3k");
    assert_eq!(tokens(2_000_000), "2m");
    assert_eq!(brief("  First. Second.\nThird"), "First.");
    let long = "w".repeat(200);
    assert_eq!(brief(&long).chars().count(), 160);
    assert_eq!(source_name("policySettings"), "Managed settings");
    assert_eq!(source_name("custom"), "custom");
    assert_eq!(text(&json!(3)), "3");
    assert_eq!(text(&Value::Null), "");
}
