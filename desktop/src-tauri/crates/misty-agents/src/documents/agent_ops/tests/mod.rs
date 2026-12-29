//! Each step on a real file: done, saved, opened again and read back.

mod docs;
mod sheets;
mod slides;

use std::collections::BTreeSet;

use serde_json::{json, Value};

/// A picture of 2 by 1 pixels.
const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAIAAAABCAYAAAD0In+KAAAADklEQVR4nGP4z8AARAAF/gH/q842iQAAAABJRU5ErkJggg==";

/// Every step an agent is told about, and none besides, has an example that works.
fn covers_all(domain: &str, examples: &[Value]) {
    let told: BTreeSet<&str> = crate::tools::office_ops::office_ops(domain)
        .unwrap()
        .iter()
        .map(|op| op.name)
        .collect();
    let tried: BTreeSet<&str> = examples
        .iter()
        .map(|op| op["op"].as_str().unwrap())
        .collect();
    assert_eq!(told, tried, "{domain}");
}

/// The keys of the examples are all in the schema, so that an agent hears of each of them.
fn told_of_all_fields(domain: &str, examples: &[Value]) {
    let schema = crate::tools::office_ops::ops_schema(domain).unwrap();
    for op in examples {
        for key in op.as_object().unwrap().keys() {
            assert!(
                !schema["items"]["properties"][key].is_null(),
                "{domain}: {key}"
            );
        }
    }
}

fn says(result: Result<impl Sized, String>, parts: &[&str]) {
    let why = result.err().expect("it should have failed");
    for part in parts {
        assert!(why.contains(part), "`{part}` isn't in: {why}");
    }
}

#[test]
fn a_step_that_is_not_one_says_what_there_is() {
    let doc = docs::file("Hello");
    let run = |op: Value| super::edit_docs(&doc, None, &[op]);
    says(
        run(json!({ "op": "teleport" })),
        &["ops[0]", "`teleport`", "insert, replace"],
    );
    says(run(json!({ "text": "x" })), &["ops[0]", "needs `op`"]);
    says(run(json!("insert")), &["ops[0]", "has to be an object"]);
    says(
        run(json!({ "op": "insert", "text": 5 })),
        &[
            "`text` has to be text, not a number",
            "It takes: text (Markdown)",
        ],
    );
    says(run(json!({ "op": "insert" })), &["`text` is missing"]);
    says(
        run(json!({ "op": "insert", "text": "x", "where": "end" })),
        &["doesn't take `where`"],
    );
}

#[test]
fn the_old_names_are_still_understood() {
    for domain in ["docs", "sheets", "slides"] {
        for op in crate::tools::office_ops::office_ops(domain).unwrap() {
            for name in std::iter::once(&op.name).chain(op.aliases) {
                match super::fields::read_step(domain, &json!({ "op": name })) {
                    Ok(super::fields::Step::Op(read)) => assert_eq!(read.name(), op.name),
                    _ => panic!("{domain}: {name}"),
                }
            }
        }
    }
}
