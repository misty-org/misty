use rusqlite::Connection;
use serde_json::json;

use super::{clear, record, rows, LogEntryIn};

fn database() -> Connection {
    let mut connection = Connection::open_in_memory().unwrap();
    database::store::migrate(&mut connection).unwrap();
    connection
}

fn start(connection: &Connection, run: &str, account: &str, parent: &str) {
    let mut body = json!({ "account": account, "conversation_id": "c1" });
    if !parent.is_empty() {
        body["parent_run_id"] = json!(parent);
    }
    crate::agents::run_control::run_ledger::record_start(connection, run, &body, 1).unwrap();
    crate::agents::run_control::run_steps::record_start(connection, run, parent, 1).unwrap();
}

fn click(run: &str, call: &str) -> LogEntryIn {
    LogEntryIn {
        run_id: run.into(),
        call_id: call.into(),
        scope_id: "agent-scope-1".into(),
        operation: "browser.click".into(),
        target: "button \"Search\"".into(),
        url: "https://example.com/".into(),
        title: "Example".into(),
        verdict: "navigated".into(),
        state: "completed".into(),
        ..LogEntryIn::default()
    }
}

#[test]
fn actions_are_numbered_in_order_under_their_tool_call() {
    let connection = database();
    start(&connection, "r1", "me", "");
    assert_eq!(
        record(&connection, "me", &click("r1", "toolu_a"), 5).unwrap(),
        Some(("r1".into(), 1))
    );
    let mut failed = click("r1", "toolu_a");
    failed.state = "failed".into();
    failed.error = "covered by a dialog".into();
    record(&connection, "me", &failed, 6).unwrap();
    let log = rows(&connection, "me", "r1").unwrap();
    assert_eq!(log.len(), 2);
    assert_eq!(log[0].call_id, "r1:toolu_a");
    assert_eq!(log[0].verdict, "navigated");
    assert_eq!(
        (log[1].seq, log[1].state.as_str(), log[1].error.as_str()),
        (2, "failed", "covered by a dialog")
    );
}

#[test]
fn a_sub_agents_actions_go_under_the_run_that_started_it() {
    let connection = database();
    start(&connection, "r1", "me", "");
    start(&connection, "r2", "me", "r1");
    record(&connection, "me", &click("r2", "toolu_b"), 5).unwrap();
    let log = rows(&connection, "me", "r1").unwrap();
    assert_eq!(log.len(), 1);
    assert!(log[0].nested);
    assert_eq!(log[0].call_id, "r2:toolu_b");
}

#[test]
fn another_accounts_run_is_neither_logged_nor_read() {
    let connection = database();
    start(&connection, "r1", "me", "");
    assert_eq!(
        record(&connection, "someone", &click("r1", "toolu_a"), 5).unwrap(),
        None
    );
    record(&connection, "me", &click("r1", "toolu_a"), 5).unwrap();
    assert!(rows(&connection, "someone", "r1").unwrap().is_empty());
    clear(&connection, "me").unwrap();
    assert!(rows(&connection, "me", "r1").unwrap().is_empty());
}

#[test]
fn a_failure_is_kept_as_failed_and_anything_else_as_completed() {
    let connection = database();
    start(&connection, "r9", "me", "");
    let mut failed = click("r9", "c1");
    failed.state = "failed".into();
    failed.error = "  Element went away  ".into();
    failed.duration_ms = -5;
    super::record(&connection, "me", &failed, 10).unwrap();
    let mut odd = click("r9", "c2");
    odd.state = "weird".into();
    super::record(&connection, "me", &odd, 11).unwrap();
    let logged = rows(&connection, "me", "r9").unwrap();
    assert_eq!(logged[0].state, "failed");
    assert_eq!(logged[0].error, "Element went away");
    assert_eq!(logged[0].duration_ms, 0);
    assert_eq!(logged[0].call_id, "r9:c1");
    assert_eq!(logged[1].state, "completed");
    assert_eq!(logged[1].picture, "");
}

#[test]
fn long_text_is_clipped() {
    assert_eq!(super::clip(&"x".repeat(1000)).len(), super::MAX_TEXT);
    assert_eq!(super::clip("  a  "), "a");
}

#[test]
fn a_picture_is_attached_to_its_row() {
    let connection = database();
    start(&connection, "r8", "me", "");
    let (root, seq) = super::record(&connection, "me", &click("r8", "c"), 1)
        .unwrap()
        .unwrap();
    super::set_picture(&connection, &root, seq, "data:image/jpeg;base64,AA==").unwrap();
    assert_eq!(
        rows(&connection, "me", "r8").unwrap()[0].picture,
        "data:image/jpeg;base64,AA=="
    );
}

#[test]
fn old_rows_are_pruned_and_one_account_is_cleared_alone() {
    let connection = database();
    start(&connection, "old", "me", "");
    start(&connection, "new", "you", "");
    super::record(&connection, "me", &click("old", "c"), 5).unwrap();
    super::record(&connection, "you", &click("new", "c"), 50).unwrap();
    super::prune(&connection, 10).unwrap();
    assert!(rows(&connection, "me", "old").unwrap().is_empty());
    assert_eq!(rows(&connection, "you", "new").unwrap().len(), 1);
    clear(&connection, "me").unwrap();
    assert_eq!(rows(&connection, "you", "new").unwrap().len(), 1);
    clear(&connection, "you").unwrap();
    assert!(rows(&connection, "you", "new").unwrap().is_empty());
}

#[test]
fn a_run_logs_at_most_its_limit() {
    let connection = database();
    start(&connection, "busy", "me", "");
    connection
        .execute(
            "INSERT INTO agent_browser_log (run_id, seq, account, call_id, at, scope_id, operation, target, url, title, verdict, state, error, note, duration_ms, nested)
             VALUES ('busy', ?1, 'me', 'busy:c', 1, '', '', '', '', '', '', 'completed', '', '', 0, 0)",
            [super::MAX_ENTRIES],
        )
        .unwrap();
    assert!(super::record(&connection, "me", &click("busy", "c"), 2)
        .unwrap()
        .is_none());
}
