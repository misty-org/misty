// SPDX-License-Identifier: Apache-2.0

use misty_office::notes::model::import::apply_markdown;
use misty_office::notes::model::{doc_to_json, new_doc};
use yrs::Map;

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
    let md = misty_office::notes::model::export::to_markdown(&json);
    assert!(md.contains("- [x] done\n- [ ] todo"));
    assert!(md.contains("```rust\nfn x() {}\n```"));
}
