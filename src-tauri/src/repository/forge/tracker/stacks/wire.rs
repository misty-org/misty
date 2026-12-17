//! T3 gitHubPullRequestJson.decodePullRequestStacksJson, with fail-closed
//! identity checks for the repository and requested layer.
use super::*;
use std::collections::HashSet;

pub(super) fn positive(v: &Value) -> Result<u64, &'static str> {
    v.as_u64()
        .filter(|n| (1..=9007199254740991).contains(n))
        .ok_or(CHANGED)
}
pub(super) fn name(v: &Value) -> Result<String, &'static str> {
    v.as_str()
        .filter(|s| !s.trim().is_empty() && s.len() <= 1024 && !s.chars().any(char::is_control))
        .map(str::to_owned)
        .ok_or(CHANGED)
}
pub(super) fn head(v: &Value) -> Result<String, &'static str> {
    let s = name(v)?;
    if !valid_head(&s) {
        return Err(CHANGED);
    }
    Ok(s)
}
pub(super) fn valid_head(s: &str) -> bool {
    s.len() == 40 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

fn layer(item: &Value) -> Result<Layer, &'static str> {
    let number = positive(&item["number"])?;
    let state = name(&item["state"])?.to_ascii_lowercase();
    let merged = match item.get("merged_at") {
        Some(Value::String(stamp)) if !stamp.trim().is_empty() => true,
        None | Some(Value::Null) => false,
        _ => return Err(CHANGED),
    };
    let state = match (state.as_str(), merged) {
        ("merged", _) | ("closed", true) => "merged",
        ("open", false) => "open",
        ("closed", false) => "closed",
        _ => return Err(CHANGED),
    };
    Ok(Layer {
        number,
        title: item["title"]
            .as_str()
            .ok_or(CHANGED)?
            .chars()
            .take(512)
            .collect(),
        head_branch: name(&item["head"]["ref"])?,
        head_sha: head(&item["head"]["sha"])?,
        state: state.into(),
        // Missing draft metadata must not authorize a layer merge.
        is_draft: item["draft"].as_bool().ok_or(CHANGED)?,
    })
}

pub(super) fn decode(
    body: &Value,
    number: u64,
    sha: &str,
    viewer: &Value,
) -> Result<Option<Stack>, &'static str> {
    let raw = match body.as_array().map(|rows| rows.as_slice()) {
        Some([]) => return Ok(None),
        Some([item]) => item,
        _ => return Err(CHANGED),
    };
    let layers = raw["pull_requests"]
        .as_array()
        .filter(|rows| !rows.is_empty() && rows.len() <= 200)
        .ok_or(CHANGED)?
        .iter()
        .map(layer)
        .collect::<Result<Vec<_>, _>>()?;
    let mut seen = HashSet::new();
    if !layers.iter().all(|v| seen.insert(v.number))
        || !layers
            .iter()
            .any(|l| l.number == number && l.head_sha == sha)
    {
        return Err(CHANGED);
    }
    Ok(Some(Stack {
        viewer: name(&viewer["login"])?,
        number: positive(&raw["number"])?,
        base: name(if raw["base"].is_string() {
            &raw["base"]
        } else {
            &raw["base"]["ref"]
        })?,
        layers,
    }))
}

pub(super) fn response(ok: bool, raw: &[u8]) -> Result<Value, &'static str> {
    let raw = std::str::from_utf8(raw).map_err(|_| UNAVAILABLE)?;
    let (headers, body) = raw
        .split_once("\r\n\r\n")
        .or_else(|| raw.split_once("\n\n"))
        .ok_or(UNAVAILABLE)?;
    let mut status = headers
        .lines()
        .next()
        .unwrap_or_default()
        .split_whitespace();
    if !status.next().is_some_and(|s| s.starts_with("HTTP/")) {
        return Err(UNAVAILABLE);
    }
    match (ok, status.next()) {
        (true, Some("200")) => serde_json::from_str(body).map_err(|_| UNAVAILABLE),
        // T3 treats a 404 on a verified readable PR as a host without stacks.
        (false, Some("404")) => Ok(serde_json::json!([])),
        _ => Err(UNAVAILABLE),
    }
}

pub(super) fn validate_pr(
    v: &Value,
    key: &str,
    n: u64,
    expected: Option<&str>,
) -> Result<String, &'static str> {
    if positive(&v["number"])? != n {
        return Err(CHANGED);
    }
    verify_identity(key, Kind::Prs, n, v["html_url"].as_str().ok_or(CHANGED)?)?;
    let sha = head(&v["head"]["sha"])?;
    if expected.is_some_and(|e| e != sha) {
        return Err(CHANGED);
    }
    Ok(sha)
}
