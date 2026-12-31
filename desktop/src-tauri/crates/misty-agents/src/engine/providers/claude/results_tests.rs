use serde_json::json;

use super::*;

#[test]
fn a_result_reads_as_words_and_only_names_its_pictures() {
    let block = json!({ "content": [
        { "type": "text", "text": "Here it is" },
        { "type": "image", "source": { "type": "base64", "data": "iVBORw0KGgo" } },
        { "type": "tool_reference", "tool_name": "Monitor" },
        { "type": "resource_link", "name": "Notes", "uri": "file:///notes.md" },
        { "type": "strange", "data": "iVBORw0KGgo" },
    ] });
    assert_eq!(
        text_of(&block),
        "Here it is\n[Image]\nMonitor\nNotes: file:///notes.md\n[strange]"
    );
}

#[test]
fn a_helper_s_answer_loses_the_notes_around_it() {
    let text = "<tools-used-before-summary>Read, Bash</tools-used-before-summary>\n\
        [Subagent hand-back] The text below is the final report of a subagent. The report follows:\n  \
        Two bugs.\n\n    let a = 1;\n\
        agentId: a12 (use SendMessage with to: 'a12' to go on)\n\
        <usage>total_tokens: 3</usage>";
    assert_eq!(report_of(text), "Two bugs.\n\n  let a = 1;");
    assert_eq!(report_of("Nothing to add."), "Nothing to add.");
    let quoted = "It prints\nagentId: a12 and stops.";
    assert_eq!(report_of(quoted), quoted);
}

#[test]
fn a_launch_is_not_an_answer() {
    assert!(only_launched(Some(&json!({ "isAsync": true })), ""));
    assert!(only_launched(
        None,
        "Async agent launched successfully.\nagentId: a1"
    ));
    assert!(!only_launched(None, "Launched the site."));
    assert_eq!(
        left_running(
            None,
            "Command running in background with ID: b1. Output is in /tmp/x"
        ),
        Some(Some("b1".into()))
    );
    assert_eq!(
        left_running(Some(&json!({ "backgroundTaskId": "b2", "stdout": "" })), ""),
        Some(Some("b2".into()))
    );
    assert_eq!(left_running(None, "Command failed"), None);
}

#[test]
fn an_edit_shows_the_lines_it_changed() {
    let said = json!({
        "filePath": "/w/a.rs",
        "structuredPatch": [{
            "oldStart": 3, "oldLines": 2, "newStart": 3, "newLines": 2,
            "lines": [" a", "-b", "+c"],
        }],
    });
    let Some(ItemBody::FileChange {
        path,
        additions,
        deletions,
        diff,
        ..
    }) = richer("Edit", &Value::Null, &said)
    else {
        panic!("no change");
    };
    assert_eq!(path, "/w/a.rs");
    assert_eq!((additions, deletions), (Some(1), Some(1)));
    assert_eq!(diff.as_deref(), Some("@@ -3,2 +3,2 @@\n a\n-b\n+c"));
    assert!(richer("Edit", &json!({ "file_path": "/w/a.rs" }), &json!({})).is_none());
}

#[test]
fn a_new_file_shows_whole() {
    let said = json!({
        "type": "create", "filePath": "/w/a.txt", "content": "one\ntwo\n", "structuredPatch": [],
    });
    let Some(ItemBody::FileChange { changes, diff, .. }) = richer("Write", &Value::Null, &said)
    else {
        panic!("no change");
    };
    assert_eq!(changes[0].kind, FileChangeKind::Add);
    assert_eq!(diff.as_deref(), Some("@@ -0,0 +1,2 @@\n+one\n+two"));
}

#[test]
fn a_web_search_lists_its_pages() {
    let said = json!({ "query": "rust", "results": [
        { "content": [{ "title": "Rust", "url": "https://rust-lang.org" }] },
        "Rust is a language.",
    ] });
    let Some(ItemBody::Search {
        queries, results, ..
    }) = richer("WebSearch", &Value::Null, &said)
    else {
        panic!("no search");
    };
    assert_eq!(queries, ["rust"]);
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].location, "https://rust-lang.org");
}

#[test]
fn a_call_cut_short_did_not_fail() {
    let frame =
        |kind: &str| json!({ "tool_result_meta": [{ "id": "t", "non_execution_kind": kind }] });
    assert_eq!(
        cut_short(&frame("interrupted"), "t", false),
        Some(ItemStatus::Interrupted)
    );
    assert_eq!(
        cut_short(&frame("user-rejected"), "t", false),
        Some(ItemStatus::Cancelled)
    );
    assert_eq!(
        cut_short(&frame("user-rejected"), "t", true),
        Some(ItemStatus::Interrupted)
    );
    assert_eq!(cut_short(&frame("permission-rule"), "t", false), None);
}
