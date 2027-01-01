// SPDX-License-Identifier: Apache-2.0

use serde_json::Value;

pub const SCHEME: &str = "misty-pending:";

/// The upload id of a pending reference.
fn id_of(v: &str) -> Option<&str> {
    v.strip_prefix(SCHEME)
}

/// Whether `v` is a pending reference, well formed or not.
pub fn has_scheme(v: &str) -> bool {
    id_of(v).is_some()
}

pub fn refs(doc: &Value) -> Vec<(String, String, String)> {
    fn walk(n: &Value, out: &mut Vec<(String, String, String)>) {
        let ty = n["type"].as_str().unwrap_or_default();
        let key = match ty {
            "image" => Some("src"),
            "fileAttachment" => Some("url"),
            _ => None,
        };
        if let Some(k) = key
            && let Some(v) = n["attrs"][k].as_str()
            && has_scheme(v.trim_start())
        {
            let by = n["attrs"]["pendingBy"].as_str().unwrap_or_default();
            out.push((ty.to_string(), v.to_string(), by.to_string()));
        }
        if let Some(c) = n["content"].as_array() {
            for x in c {
                walk(x, out);
            }
        }
    }
    let mut out = Vec::new();
    walk(doc, &mut out);
    out
}
