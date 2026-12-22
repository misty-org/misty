// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 CasualOffice

//! In-file bounded history (ADR-055, docs/30 §13).
//!
//! Earlier versions travel inside the `.ocanvas` as **reverse diffs**: each entry turns the next
//! newer state (the file's own content for the newest entry) back into that version. Nothing is
//! a full copy, and Yjs garbage collection stays on: the diffs are over the `document.json`
//! projection (`content`, `meta`, `databases`, `boards`; comments and people are not history).
//!
//! Layout, additive to format version 1 (readers that do not know it ignore it):
//! - `history/index.json`: `{"format": 1, "versions": [{id, kind, name?, authors, at,
//!   restoredFrom?, size}]}`, oldest first; `size` is the compressed diff's byte count.
//! - `history/<id>.deflate`: the reverse diff as raw-deflate JSON (stored, not re-compressed).
//!
//! Reverse diff JSON (`{"v": 1, …}`):
//! - `content`: `[["k", n] | ["d", n] | ["i", [node…]]]` over the top-level blocks: keep `n`,
//!   drop `n`, insert the older version's blocks.
//! - `meta`, `databases`, `boards`: an object diff `{"s": {key: older value}, "d": [key…],
//!   "o": {key: nested object diff}}` (set, delete, recurse), absent when equal.
//!
//! Bounds: a byte budget and a count. Over either, the oldest automatic version goes first (its
//! neighbours' diffs are recomputed so the chain stays whole); named and restore versions are
//! kept until only they remain, then the oldest of them.

use std::io::{Read, Write};

use serde_json::{Map as JsonMap, Value, json};

use crate::canvas_file::CommitKind;
use crate::diff::{Op, myers_unbounded};

pub const INDEX: &str = "history/index.json";
pub const PREFIX: &str = "history/";

/// One kept version.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub id: String,
    pub kind: CommitKind,
    pub name: Option<String>,
    pub authors: Vec<String>,
    pub at: String,
    pub restored_from: Option<String>,
    /// The reverse diff, raw-deflate compressed.
    pub diff: Vec<u8>,
}

/// The kept versions, oldest first.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FileHistory {
    pub entries: Vec<Entry>,
}

// ---------- compression ----------

// ---------- reverse diff ----------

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

// ---------- the chain ----------

impl FileHistory {
    pub fn bytes(&self) -> usize {
        self.entries.iter().map(|e| e.diff.len()).sum()
    }

    // ---------- zip layout ----------

    /// `history/index.json` and the entries' file names and bytes.
    pub fn to_files(&self) -> Vec<(String, Vec<u8>)> {
        let mut out = Vec::new();
        let mut index = Vec::new();
        for e in &self.entries {
            let mut m = json!({"id": e.id, "kind": e.kind.as_str(), "authors": e.authors, "at": e.at, "size": e.diff.len()});
            if let Some(n) = &e.name {
                m["name"] = json!(n);
            }
            if let Some(r) = &e.restored_from {
                m["restoredFrom"] = json!(r);
            }
            index.push(m);
            out.push((
                format!("{PREFIX}{}.deflate", safe_id(&e.id)),
                e.diff.clone(),
            ));
        }
        out.insert(
            0,
            (
                INDEX.to_string(),
                serde_json::to_vec(&json!({"format": 1, "versions": index})).unwrap_or_default(),
            ),
        );
        out
    }
}

/// Entry file names: the id with anything outside `[A-Za-z0-9_-]` replaced.
fn safe_id(id: &str) -> String {
    id.chars()
        .take(64)
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect()
}
