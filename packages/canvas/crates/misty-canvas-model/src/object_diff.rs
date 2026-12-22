// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 CasualOffice

//! What turns one `document.json` back into an earlier one.
//!
//! - `content`: `[["k", n] | ["d", n] | ["i", [node…]]]` over the top-level blocks: keep `n`,
//!   drop `n`, insert the older version's blocks.
//! - `meta`, `databases`, `boards`: an object diff `{"s": {key: older value}, "d": [key…],
//!   "o": {key: nested object diff}}` (set, delete, recurse), absent when equal.

use serde_json::{Map as JsonMap, Value, json};

use crate::diff::{Op, myers_unbounded};

fn obj_diff(newer: &Value, older: &Value) -> Option<Value> {
    if newer == older {
        return None;
    }
    let (Some(n), Some(o)) = (newer.as_object(), older.as_object()) else {
        return Some(json!({"replace": older}));
    };
    let mut s = JsonMap::new();
    let mut d = Vec::new();
    let mut sub = JsonMap::new();
    for (k, ov) in o {
        match n.get(k) {
            None => {
                s.insert(k.clone(), ov.clone());
            }
            Some(nv) if nv == ov => {}
            Some(nv) if nv.is_object() && ov.is_object() => {
                if let Some(x) = obj_diff(nv, ov) {
                    sub.insert(k.clone(), x);
                }
            }
            Some(_) => {
                s.insert(k.clone(), ov.clone());
            }
        }
    }
    for k in n.keys() {
        if !o.contains_key(k) {
            d.push(json!(k));
        }
    }
    let mut out = JsonMap::new();
    if !s.is_empty() {
        out.insert("s".into(), Value::Object(s));
    }
    if !d.is_empty() {
        out.insert("d".into(), Value::Array(d));
    }
    if !sub.is_empty() {
        out.insert("o".into(), Value::Object(sub));
    }
    Some(Value::Object(out))
}

fn obj_apply(newer: &Value, diff: &Value) -> Value {
    if let Some(r) = diff.get("replace") {
        return r.clone();
    }
    let mut out = newer.as_object().cloned().unwrap_or_default();
    for k in diff["d"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
    {
        out.remove(k);
    }
    for (k, v) in diff["s"].as_object().into_iter().flatten() {
        out.insert(k.clone(), v.clone());
    }
    for (k, d) in diff["o"].as_object().into_iter().flatten() {
        let cur = out.get(k).cloned().unwrap_or_else(|| json!({}));
        out.insert(k.clone(), obj_apply(&cur, d));
    }
    Value::Object(out)
}

/// Applies an object diff (the `meta`, `databases` or `boards` part of a reverse diff).
pub fn apply_object_diff(newer: &Value, diff: &Value) -> Value {
    obj_apply(newer, diff)
}

const ROOTS: [&str; 3] = ["meta", "databases", "boards"];

/// The diff that turns `newer` back into `older` (both `document.json`).
pub fn reverse_diff(newer: &Value, older: &Value) -> Value {
    let empty = Vec::new();
    let a = newer["content"].as_array().unwrap_or(&empty);
    let b = older["content"].as_array().unwrap_or(&empty);
    let mut ops: Vec<Value> = Vec::new();
    let mut push = |kind: &str, n: usize, ins: Option<Value>| {
        if let Some(last) = ops.last_mut()
            && last[0] == kind
        {
            match ins {
                Some(node) => last[1].as_array_mut().expect("insert list").push(node),
                None => last[1] = json!(last[1].as_u64().unwrap_or(0) + n as u64),
            }
            return;
        }
        ops.push(match ins {
            Some(node) => json!([kind, [node]]),
            None => json!([kind, n]),
        });
    };
    for op in myers_unbounded(a, b) {
        match op {
            Op::Eq(..) => push("k", 1, None),
            Op::Del(_) => push("d", 1, None),
            Op::Ins(j) => push("i", 0, Some(b[j].clone())),
        }
    }
    let mut out = json!({"v": 1});
    // All kept: nothing to say about the content.
    if !(ops.len() == 1 && ops[0][0] == "k") && !(a.is_empty() && b.is_empty()) {
        out["content"] = Value::Array(ops);
    }
    for r in ROOTS {
        let (n, o) = (
            newer.get(r).cloned().unwrap_or_else(|| json!({})),
            older.get(r).cloned().unwrap_or_else(|| json!({})),
        );
        if let Some(d) = obj_diff(&n, &o) {
            out[r] = d;
        }
    }
    out
}
