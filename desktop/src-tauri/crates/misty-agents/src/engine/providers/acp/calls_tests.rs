use serde_json::{json, Value};

use super::{addresses, hunk, words_in, Call};
use crate::engine::items::{FileChangeKind, ItemBody};

fn call(update: Value) -> Call {
    let mut call = Call::default();
    call.learn(&update);
    call
}

#[test]
fn an_answer_is_words_and_not_its_wrapping() {
    let wrapped = json!([{ "type": "content", "content": { "type": "text", "text": "3 files" } }]);
    assert_eq!(words_in(&wrapped).as_deref(), Some("3 files"));
    assert_eq!(words_in(&json!([104, 105])).as_deref(), Some("hi"));
    assert_eq!(
        words_in(&json!({ "Result": { "stdout": "ok" } })).as_deref(),
        Some("ok")
    );
}

#[test]
fn another_server_s_tool_is_told_by_its_server() {
    let row = call(json!({
        "title": "docs",
        "_meta": { "is_mcp_tool_call": true },
        "rawInput": { "server": "library", "tool": "find", "arguments": { "q": "pear" } },
    }))
    .row();
    let ItemBody::Tool {
        name,
        server,
        input,
        ..
    } = row
    else {
        panic!("not a tool");
    };
    assert_eq!(name, "mcp__library__find");
    assert_eq!(server.as_deref(), Some("library"));
    assert_eq!(input, json!({ "q": "pear" }));
}

#[test]
fn an_edit_of_two_files_shows_both() {
    let row = call(json!({ "kind": "edit", "title": "Edit files", "content": [
        { "type": "diff", "path": "/w/a", "oldText": "one\ntwo", "newText": "one\nthree" },
        { "type": "diff", "path": "/w/b", "oldText": null, "newText": "new" },
    ] }))
    .row();
    let ItemBody::FileChange {
        changes,
        additions,
        deletions,
        ..
    } = row
    else {
        panic!("not a change");
    };
    assert_eq!(changes[0].kind, FileChangeKind::Update);
    assert_eq!(changes[1].kind, FileChangeKind::Add);
    assert_eq!((additions, deletions), (Some(2), Some(1)));
}

#[test]
fn a_hunk_holds_only_what_differs() {
    assert_eq!(
        hunk("a\nb\nc", "a\nx\nc").as_deref(),
        Some("@@ -1,3 +1,3 @@\n a\n-b\n+x\n c")
    );
    assert_eq!(hunk("", "a").as_deref(), Some("@@ -0,0 +1,1 @@\n+a"));
    assert_eq!(hunk("a", "a"), None);
}

#[test]
fn an_address_ends_before_the_sentence_does() {
    assert_eq!(
        addresses("See https://a.dev/x_(y), or (https://b.dev)."),
        ["https://a.dev/x_(y)", "https://b.dev"]
    );
}

#[test]
fn an_ask_takes_the_rest_from_its_call_and_keeps_every_file() {
    let known = call(json!({
        "kind": "edit",
        "title": "Edit a",
        "locations": [{ "path": "/w/a" }],
    }));
    let mut ask = json!({ "toolCallId": "c1", "locations": [{ "path": "/w/b" }] });
    known.fill(&mut ask);
    assert_eq!(ask["kind"], "edit");
    assert_eq!(
        ask["locations"],
        json!([{ "path": "/w/b" }, { "path": "/w/a" }])
    );
}
