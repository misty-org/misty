//! T3 githubStackActions.ts. The reviewed layer order, heads and actor form
//! one confirmation. A queued merge remains pending until GitHub confirms it.
use super::*;
pub(super) fn approved(
    current: &Snapshot,
    target: &Target,
    expected: &Stack,
    method: &str,
) -> Result<Vec<u8>, &'static str> {
    if current.armed != Some(false)
        || current.stack.as_ref() != Some(expected)
        || current.head != target.head_sha
        || !matches!(method, "merge" | "squash" | "rebase")
    {
        return Err(CHANGED);
    }
    let end = expected
        .layers
        .iter()
        .position(|l| l.number == target.number)
        .ok_or(CHANGED)?;
    let active = &expected.layers[end];
    if active.head_sha != target.head_sha
        || active.state != "open"
        || expected.layers[..=end].iter().any(|l| {
            l.state != "merged"
                && (l.state != "open" || l.is_draft || !wire::valid_head(&l.head_sha))
        })
    {
        return Err("Each affected layer must be open and ready for review.");
    }
    serde_json::to_vec(&serde_json::json!({
        "merge_method":method,"merge_action":"default","sha":active.head_sha
    }))
    .map_err(|_| CHANGED)
}

pub(super) fn outcome(receipt: &Value) -> Result<&'static str, &'static str> {
    if !receipt["details"].is_object() {
        return Err(UNCONFIRMED);
    }
    match receipt["status"].as_str() {
        Some("merged") => Ok("merged"),
        Some("pending" | "enqueued") => Ok("pending"),
        Some("failed") => {
            Err("GitHub refused this stack merge. Check branch rules and required reviews.")
        }
        _ => Err(UNCONFIRMED),
    }
}
pub(super) fn poll(receipt: &Value) -> Result<Option<&str>, &'static str> {
    outcome(receipt)?;
    if receipt["status"] != "pending" {
        return Ok(None);
    }
    let uuid = receipt["details"]["uuid"]
        .as_str()
        .filter(|s| {
            !s.is_empty()
                && s.len() <= 128
                && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
        .ok_or(UNCONFIRMED)?;
    Ok(Some(uuid))
}
