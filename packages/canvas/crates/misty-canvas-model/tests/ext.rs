// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 CasualOffice

//! SDK blocks in the model (BSDK-01, BSDK-02, BSDK-05; docs/15 §4.2): validation against
//! installed manifests, the `ext` root, `.ocanvas` round trips, exports and server writes.
//!
//! The installed registry is process-wide, so every test installs its own type names.

use misty_canvas_model::ext::{self, Manifest, Registry};
use misty_canvas_model::patch::{PatchOp, apply_patch};
use serde_json::{Value, json};

fn manifest(ty: &str, major: u64) -> Manifest {
    let mut v = json!({
        "type": ty, "version": format!("{major}.1.0"), "title": "OKR", "icon": "target",
        "content": "blocks",
        "attrs": {"$schema": "https://json-schema.org/draft/2020-12/schema",
                  "type": "object", "additionalProperties": false,
                  "properties": {"objective": {"type": "string", "maxLength": 40},
                                 "progress": {"type": "number", "minimum": 0, "maximum": 1}},
                  "required": ["objective"]},
        "data": {"kind": "map", "schema": {"type": "object", "additionalProperties": false,
                  "properties": {"score": {"type": "integer", "minimum": 0}}}},
        "export": {"markdown": "**{{objective}}** ({{progress|percent}})", "text": "{{objective}}"},
        "entry": "block.js",
        "integrity": format!("sha384-{}", "A".repeat(64))
    });
    if major >= 2 {
        v["migrations"] =
            json!({"1": [{"op": "move", "from": "/attrs/name", "path": "/attrs/objective"}]});
    }
    Manifest::from_json(&v, false).unwrap()
}

fn install(ty: &str, major: u64) -> Registry {
    let mut r = Registry::new();
    r.insert(manifest(ty, major)).unwrap();
    ext::install(&r);
    r
}

fn block(ty: &str, v: u64, attrs: Value) -> Value {
    json!({"type": "extBlock",
        "attrs": {"blockId": "b_ext", "type": ty, "v": v, "attrs": attrs, "dataId": "d_1",
                  "fallback": {"markdown": "**Fallback** objective", "text": "Fallback objective"}},
        "content": [{"type": "paragraph", "content": [{"type": "text", "text": "child text"}]}]})
}

fn doc_with(node: Value, data: Value) -> Value {
    json!({"type": "doc", "content": [
        {"type": "paragraph", "attrs": {"blockId": "b_p"}, "content": [{"type": "text", "text": "before"}]},
        node
    ], "ext": {"d_1": data}})
}

fn messages(r: &[misty_canvas_model::Issue]) -> Vec<String> {
    r.iter().map(ToString::to_string).collect()
}

#[test]
fn validation_checks_installed_blocks_and_keeps_unknown_ones() {
    let reg = install("t.valid", 1);
    // Valid: no findings at all.
    let ok = misty_canvas_model::validate_json_with(
        &doc_with(
            block("t.valid", 1, json!({"objective": "Ship"})),
            json!({"score": 3}),
        ),
        &reg,
    );
    assert!(ok.errors.is_empty() && ok.warnings.is_empty(), "{ok:?}");
    // Schema-invalid attrs and data are errors that name the place.
    let bad = misty_canvas_model::validate_json_with(
        &doc_with(
            block("t.valid", 1, json!({"progress": 2})),
            json!({"score": -1}),
        ),
        &reg,
    );
    assert_eq!(
        messages(&bad.errors),
        [
            "/content/1/attrs/attrs/objective: t.valid: is required",
            "/content/1/attrs/attrs/progress: t.valid: must be at most 1",
            "/ext/d_1/score: t.valid: must be at least 0",
        ]
    );
    // A type nobody installed is kept: a warning, never an error (rule 7).
    let unknown = misty_canvas_model::validate_json_with(
        &doc_with(
            block("t.unknown", 7, json!({"anything": [1, {"x": 2}]})),
            json!({"z": 1}),
        ),
        &reg,
    );
    assert!(unknown.errors.is_empty(), "{unknown:?}");
    assert_eq!(unknown.warnings.len(), 1);
    assert!(unknown.warnings[0].message.contains("not installed"));
    // Data written by a newer package: kept and read-only, a warning.
    let newer = misty_canvas_model::validate_json_with(
        &doc_with(block("t.valid", 3, json!({"objective": 5})), json!({})),
        &reg,
    );
    assert!(newer.errors.is_empty(), "{newer:?}");
    assert!(
        newer.warnings[0].message.contains("newer version"),
        "{newer:?}"
    );
    // Malformed extBlock attributes are errors whatever is installed.
    for (attrs, needle) in [
        (json!({"type": "Not A Type", "v": 1}), "lowercase"),
        (
            json!({"type": "t.valid", "v": 0, "attrs": {"objective": "x"}}),
            "≥ 1",
        ),
        (
            json!({"type": "t.valid", "v": 1, "attrs": "x"}),
            "JSON object",
        ),
        (
            json!({"type": "t.valid", "v": 1, "attrs": {"objective": "x"}, "fallback": {"markdown": 3}}),
            "string",
        ),
        (json!({"v": 1}), "string type"),
    ] {
        let r = misty_canvas_model::validate_json_with(
            &json!({"content": [{"type": "extBlock", "attrs": attrs}]}),
            &reg,
        );
        assert!(
            r.errors.iter().any(|e| e.message.contains(needle)),
            "{needle}: {r:?}"
        );
    }
}

#[test]
fn older_data_validates_after_migration() {
    let reg = install("t.migrated", 2);
    // v1 stored `name`; v2's schema wants `objective` and allows nothing else.
    let r = misty_canvas_model::validate_json_with(
        &doc_with(block("t.migrated", 1, json!({"name": "Old"})), json!({})),
        &reg,
    );
    assert!(r.errors.is_empty() && r.warnings.is_empty(), "{r:?}");
    let bad = misty_canvas_model::validate_json_with(
        &doc_with(block("t.migrated", 1, json!({"name": 7})), json!({})),
        &reg,
    );
    assert!(
        bad.errors.is_empty(),
        "older data is never refused: {bad:?}"
    );
    assert!(
        bad.warnings[0].message.contains("does not match"),
        "{bad:?}"
    );
}

fn patch(doc: &yrs::Doc, ops: Value) -> Result<(), misty_canvas_model::patch::PatchError> {
    let ops: Vec<PatchOp> = serde_json::from_value(ops).unwrap();
    let mut n = 0;
    let out = apply_patch(doc, &ops, &mut || {
        n += 1;
        format!("id{n}")
    })?;
    misty_canvas_model::canvas_file::apply_update_bytes(doc, &out.update).unwrap();
    Ok(())
}

#[test]
fn patches_write_data_migrate_and_derive_fallbacks() {
    install("t.write", 2);
    let doc = misty_canvas_model::new_doc();
    // A v1 block written today is migrated to v2 on the way in; data goes to the ext root.
    patch(&doc, json!([{"op": "append", "blocks": [
        {"type": "extBlock", "attrs": {"type": "t.write", "v": 1, "attrs": {"name": "Q1", "progress": 0.1}},
         "data": {"score": 4}}
    ]}]))
    .unwrap();
    let j = misty_canvas_model::doc_to_json(&doc);
    let a = &j["content"][0]["attrs"];
    assert_eq!(a["v"], 2);
    assert_eq!(a["attrs"], json!({"objective": "Q1", "progress": 0.1}));
    assert_eq!(
        a["fallback"],
        json!({"markdown": "**Q1** (10%)", "text": "Q1", "title": "OKR"})
    );
    let data_id = a["dataId"].as_str().unwrap();
    assert_eq!(j["ext"][data_id], json!({"score": 4}));
    // Schema-invalid attrs or data are refused and nothing changes.
    for bad in [
        json!({"type": "extBlock", "attrs": {"type": "t.write", "v": 2, "attrs": {"objective": 3}}}),
        json!({"type": "extBlock", "attrs": {"type": "t.write", "v": 2, "attrs": {"objective": "x"}}, "data": {"score": "high"}}),
        json!({"type": "extBlock", "attrs": {"type": "t.write", "v": 3, "attrs": {"objective": "x"}}}),
    ] {
        let err = patch(&doc, json!([{"op": "append", "blocks": [bad.clone()]}])).unwrap_err();
        assert!(err.to_string().contains("t.write"), "{bad}: {err}");
    }
    assert_eq!(misty_canvas_model::doc_to_json(&doc), j);
}

#[test]
fn a_block_from_a_newer_version_is_not_overwritten() {
    install("t.newer", 1);
    let doc = misty_canvas_model::new_doc();
    misty_canvas_model::import::apply_document_json(
        &doc,
        &doc_with(block("t.newer", 2, json!({"future": true})), json!({})),
    );
    let err = patch(
        &doc,
        json!([{"op": "replace", "blockId": "b_ext", "markdown": "gone"}]),
    )
    .unwrap_err();
    assert!(err.to_string().contains("newer version"), "{err}");
    // Deleting it is a person's choice and is allowed.
    patch(&doc, json!([{"op": "delete", "blockId": "b_ext"}])).unwrap();
}
