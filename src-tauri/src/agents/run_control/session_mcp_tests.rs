use super::*;
use crate::{
    agents::run_control::{run_ledger::record_start, step_pictures::tests::Fixture},
    config::mcp::runtime::{claude_section, mark_run_ended, record_from_run, register_run},
};
use serde_json::json;
use std::sync::atomic::{AtomicBool, Ordering};

#[test]
fn simultaneous_sessions_in_a_shared_checkout_remain_distinct() {
    let dir = "/isolated-mcp-session-fixture";
    let first = "mcp-shared-first";
    let second = "mcp-shared-second";
    for id in [first, second] {
        register_run(id, dir);
        record_from_run(
            id,
            Some(id),
            vec![(id.into(), Some("connected".into()))],
            vec![],
        );
    }
    assert_eq!(session_report(first).unwrap().1[0].name, first);
    assert_eq!(session_report(second).unwrap().1[0].name, second);
    mark_run_ended(first);
    assert!(session_report(first).is_none());
    assert_eq!(claude_section(Some(dir)).status, "ready");
    record_from_run(first, None, vec![], vec![]);
    assert_eq!(
        claude_section(Some(dir)).session_id.as_deref(),
        Some(second)
    );
    mark_run_ended(second);
    assert!(session_report(second).is_none());
    assert_eq!(claude_section(Some(dir)).status, "session_ended");
}

#[test]
fn status_never_contains_free_text_or_private_authentication_data() {
    let run = "mcp-private-status";
    register_run(run, "/fake/workspace");
    record_from_run(
        run,
        Some("secret-session"),
        vec![
            ("misty".into(), Some("connected".into())),
            ("other".into(), Some("provider stderr and secrets".into())),
            ("https://private.example".into(), None),
            ("sk-aaaaaaaaaaaaaaaa".into(), None),
            ("Case".into(), None),
            ("case".into(), None),
        ],
        vec![
            "mcp__misty__project_list".into(),
            "MCP__MISTY__project_list".into(),
            "mcp__misty__ghp_aaaaaaaaaaaaaaa".into(),
            "mcp__misty__a__b".into(),
            "mcp__misty__https://private.example".into(),
            "Bash".into(),
        ],
    );
    let (at, entries) = session_report(run).unwrap();
    let report = presentation(at, &entries);
    assert_eq!(report.servers.len(), 2);
    assert_eq!(report.servers[0].status, "connected");
    assert!(report.servers[0].builtin);
    assert_eq!(report.servers[0].tools, vec!["project_list"]);
    assert_eq!(report.servers[1].status, "unreported");
    assert!(report.filtered);
    let view = serde_json::to_string(&report).unwrap();
    for forbidden in [
        "workspace",
        "private",
        "aaaa",
        "stderr",
        "secret",
        "Bash",
        "Case",
        "a__b",
    ] {
        assert!(!view.contains(forbidden));
    }
    mark_run_ended(run);
}

#[tokio::test]
async fn session_report_checks_the_exact_launch_and_window_before_and_after() {
    let _serial = crate::browser::app_windows::TEST_WINDOWS.lock().await;
    let fixture = Fixture::new();
    let db = fixture.store().connect().unwrap();
    let label = "window-53717";
    let view = fixture.window(label, "local");
    app_windows::set_current(
        label,
        app_windows::WindowState {
            profile: "p".into(),
            window_id: "desk".into(),
            space: Some("s".into()),
        },
    );
    let owner = Request {
        account: "local".into(),
        profile: "p".into(),
        space_id: Some("s".into()),
        window_id: "desk".into(),
        conversation_id: "thread".into(),
    };
    let context = json!({"account":"local","profile":"p","space_id":"s","conversation_id":"thread","engine":{"id":"claude"}});
    let run = "mcp-owner-run";
    record_start(&db, run, &context, 1000).unwrap();
    register_run(run, "/fixture/only");
    let cold = read(view.clone(), owner.clone(), || None).await.unwrap();
    assert!(!cold.active);
    let current = || Some(run.to_string());
    let pending = read(view.clone(), owner.clone(), current).await.unwrap();
    assert!(pending.active && pending.collected_at.is_none());
    record_from_run(
        run,
        None,
        vec![("misty".into(), Some("connected".into()))],
        vec!["mcp__misty__read".into()],
    );
    let result = read(view.clone(), owner.clone(), current).await.unwrap();
    assert_eq!(result.servers[0].tools, vec!["read"]);
    for invalid in [
        Request {
            account: "changed".into(),
            ..owner.clone()
        },
        Request {
            profile: "changed".into(),
            ..owner.clone()
        },
        Request {
            window_id: "changed".into(),
            ..owner.clone()
        },
        Request {
            space_id: None,
            ..owner.clone()
        },
        Request {
            conversation_id: "other".into(),
            ..owner.clone()
        },
    ] {
        assert!(read(view.clone(), invalid, current).await.is_err());
    }
    for (idx, field) in [
        "account",
        "profile",
        "space_id",
        "conversation_id",
        "engine",
    ]
    .iter()
    .enumerate()
    {
        let id = format!("mcp-foreign-{idx}");
        let mut body = context.clone();
        body[*field] = if *field == "engine" {
            json!({"id":"codex"})
        } else {
            json!("other")
        };
        record_start(&db, &id, &body, 1000).unwrap();
        assert!(read(view.clone(), owner.clone(), || Some(id.clone()))
            .await
            .is_err());
    }
    let changed = AtomicBool::new(false);
    assert!(read(view.clone(), owner.clone(), || {
        if changed.swap(true, Ordering::Relaxed) {
            Some("newer".into())
        } else {
            current()
        }
    })
    .await
    .is_err());
    mark_run_ended(run);
    app_windows::forget_current(label);
    assert!(read(view, owner, current).await.is_err());
}
