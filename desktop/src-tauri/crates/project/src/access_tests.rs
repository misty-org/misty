use std::collections::BTreeSet;

use serde_json::Value;

use super::*;

/// What the page sends, written by `project_access.test.ts`.
const SENT: &str =
    include_str!("../../../../../packages/work/src/project/project_access_requests.json");

/// Every name this enum accepts, from the error for a name it doesn't.
fn names<T: serde::de::DeserializeOwned>(tag: &str) -> BTreeSet<String> {
    let Err(error) = serde_json::from_value::<T>(serde_json::json!({ (tag): "?" })) else {
        panic!("accepted an unknown name");
    };
    error
        .to_string()
        .split('`')
        .skip(3)
        .step_by(2)
        .map(str::to_owned)
        .collect()
}

/// A field that was read comes back when the request is written again.
fn assert_kept(sent: &Value, read: &Value, place: &str) {
    match (sent, read) {
        (Value::Object(sent), Value::Object(read)) => {
            for (key, value) in sent {
                let place = format!("{place}.{key}");
                let kept = read
                    .get(key)
                    .unwrap_or_else(|| panic!("{place} was ignored"));
                assert_kept(value, kept, &place);
            }
        }
        (Value::Array(sent), Value::Array(read)) => {
            assert_eq!(sent.len(), read.len(), "{place}");
            for (sent, read) in sent.iter().zip(read) {
                assert_kept(sent, read, place);
            }
        }
        _ => assert_eq!(sent, read, "{place}"),
    }
}

#[test]
fn reads_every_request_the_page_sends() {
    let sent: Vec<Value> = serde_json::from_str(SENT).unwrap();
    let mut ops = BTreeSet::new();
    let mut previews = BTreeSet::new();
    for request in &sent {
        let op = request["op"].as_str().unwrap();
        ops.insert(op.to_owned());
        if let Some(kind) = request["preview"]["kind"].as_str() {
            previews.insert(kind.to_owned());
        }
        let read: ProjectRequest =
            serde_json::from_value(request.clone()).unwrap_or_else(|e| panic!("{op}: {e}"));
        assert_kept(request, &serde_json::to_value(read).unwrap(), op);
    }
    // Some file requests come from Misty itself rather than this client.
    let unsent: Vec<String> = names::<ProjectRequest>("op")
        .difference(&ops)
        .filter(|op| op.starts_with("git"))
        .cloned()
        .collect();
    assert!(unsent.is_empty(), "not covered: {unsent:?}");
    assert_eq!(previews, names::<GitPreviewRequest>("kind"));
}
