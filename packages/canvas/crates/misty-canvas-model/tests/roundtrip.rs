// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 CasualOffice

use misty_canvas_model::import::apply_markdown;
use misty_canvas_model::{doc_to_json, new_doc};
use serde_json::json;
use yrs::{Map, ReadTxn, Transact};

#[test]
fn markdown_import_builds_blocks() {
    let doc = new_doc();
    apply_markdown(
        &doc,
        "# Title\n\nSome text\nmore\n\n- [x] done\n- [ ] todo\n\n```rust\nfn x() {}\n```\n",
    );
    let json = doc_to_json(&doc);
    let types: Vec<_> = json["content"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n["type"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(types, ["heading", "paragraph", "taskList", "codeBlock"]);
    assert_eq!(json["content"][1]["content"][0]["text"], "Some text more");
    let md = misty_canvas_model::export::to_markdown(&json);
    assert!(md.contains("- [x] done\n- [ ] todo"));
    assert!(md.contains("```rust\nfn x() {}\n```"));
}
