//! T3 3230a8a3 gitHubPullRequestJson.ts permits stack summaries with
//! head.ref but no SHA, draft status or title. Only a read of the same
//! GitHub PR can supply these fields for Misty's pinned, writable snapshot.
use super::*;
use std::collections::HashSet;

const MAX_EXTRA_READS: usize = 32;

fn identity(item: &Value, key: &str, n: u64) -> Result<(), &'static str> {
    let repo = key.strip_prefix("github.com/").ok_or(CHANGED)?;
    if let Some(url) = item.get("html_url").filter(|v| !v.is_null()) {
        verify_identity(key, Kind::Prs, n, url.as_str().ok_or(CHANGED)?)?;
    }
    if let Some(url) = item.get("url").filter(|v| !v.is_null()) {
        if !url.as_str().is_some_and(|s| {
            s.eq_ignore_ascii_case(&format!("https://api.github.com/repos/{repo}/pulls/{n}"))
        }) {
            return Err(CHANGED);
        }
    }
    if let Some(base) = item.pointer("/base/repo/full_name") {
        if !base.as_str().is_some_and(|v| v.eq_ignore_ascii_case(repo)) {
            return Err(CHANGED);
        }
    }
    Ok(())
}

fn fill(row: &mut Value, key: &str, n: u64, detail: &Value) -> Result<(), &'static str> {
    identity(detail, key, n)?;
    let sha = wire::validate_pr(detail, key, n, row["head"]["sha"].as_str())?;
    if row["head"]["ref"] != detail["head"]["ref"] {
        return Err(CHANGED);
    }
    for path in [
        "/id",
        "/node_id",
        "/head/label",
        "/head/repo/id",
        "/head/repo/full_name",
        "/head/user/login",
    ] {
        if let Some(previous) = row.pointer(path).filter(|v| !v.is_null()) {
            if detail.pointer(path) != Some(previous) {
                return Err(CHANGED);
            }
        }
    }
    let state = wire::name(&detail["state"])?.to_ascii_lowercase();
    if let Some(previous) = row.get("state").filter(|v| !v.is_null()) {
        let previous = wire::name(previous)?.to_ascii_lowercase();
        if previous != state
            && !(previous == "merged" && state == "closed" && detail["merged_at"].is_string())
        {
            return Err(CHANGED);
        }
    }
    for field in ["title", "draft", "merged_at"] {
        let value = detail.get(field).ok_or(CHANGED)?;
        if row
            .get(field)
            .is_some_and(|v| (field == "merged_at" || !v.is_null()) && v != value)
        {
            return Err(CHANGED);
        }
        row[field] = value.clone();
    }
    if let Some(merged) = detail.get("merged") {
        if merged.as_bool() != Some(detail["merged_at"].is_string()) {
            return Err(CHANGED);
        }
    }
    row["head"]["sha"] = Value::String(sha);
    row["state"] = Value::String(state);
    Ok(())
}

fn plan(
    body: &mut Value,
    key: &str,
    n: u64,
    selected: &Value,
) -> Result<Vec<(usize, u64)>, &'static str> {
    let [stack] = body.as_array_mut().ok_or(CHANGED)?.as_mut_slice() else {
        return Err(CHANGED);
    };
    wire::positive(&stack["number"])?;
    let rows = stack["pull_requests"]
        .as_array_mut()
        .filter(|v| v.len() <= 200)
        .ok_or(CHANGED)?;
    let mut seen = HashSet::new();
    let mut needed = Vec::new();
    for (index, row) in rows.iter_mut().enumerate() {
        let number = wire::positive(&row["number"])?;
        if !seen.insert(number) {
            return Err(CHANGED);
        }
        identity(row, key, number)?;
        wire::name(&row["head"]["ref"])?;
        if !row["head"]["sha"].is_null() {
            wire::head(&row["head"]["sha"])?;
        }
        if number == n {
            fill(row, key, n, selected)?;
        } else if row["head"]["sha"].is_null()
            || row["draft"].is_null()
            || row["state"].is_null()
            || row["title"].is_null()
            || row.get("merged_at").is_none()
        {
            needed.push((index, number));
        }
    }
    if !seen.contains(&n) || needed.len() > MAX_EXTRA_READS {
        return Err(CHANGED);
    }
    Ok(needed)
}

pub(super) async fn complete(
    body: &mut Value,
    key: &str,
    n: u64,
    selected: &Value,
) -> Result<(), &'static str> {
    let reads = plan(body, key, n, selected)?;
    let repo = key.strip_prefix("github.com/").ok_or(CHANGED)?;
    tokio::time::timeout(Duration::from_secs(25), async {
        for group in reads.chunks(4) {
            // Numbers come from the bounded stack, never follow response URLs.
            let requests = group.iter().map(|&(_, number)| async move {
                request(&format!("repos/{repo}/pulls/{number}"), None).await
            });
            let data = futures_util::future::join_all(requests).await;
            for (&(index, number), result) in group.iter().zip(data) {
                fill(&mut body[0]["pull_requests"][index], key, number, &result?)?;
            }
        }
        Ok(())
    })
    .await
    .map_err(|_| UNAVAILABLE)?
}

#[cfg(test)]
pub(super) fn sample(n: u64) -> Value {
    let branch = match n {
        7 => "a",
        8 => "b",
        _ => "c",
    };
    serde_json::json!({
        "number":n, "id":n*100, "node_id":format!("pr{n}"),
        "html_url":format!("https://github.com/org/repo/pull/{n}"),
        "url":format!("https://api.github.com/repos/org/repo/pulls/{n}"),
        "title":format!("Layer {n}"), "draft":n==9,
        "head":{"ref":branch,"sha":branch.repeat(40),"repo":{"full_name":"org/repo"}},
        "state":if n==8 {"open"}else{"closed"},
        "merged_at":(n==7).then_some("2026-09-02T00:00:00Z"), "merged":n==7
    })
}

#[cfg(test)]
mod checks {
    use super::*;
    use serde_json::json;
    const KEY: &str = "github.com/org/repo";
    fn sparse() -> Value {
        // gitHubPullRequestJson.test.ts:1113 host-native stack decoding.
        json!([{"number":11,"base":"trunk","pull_requests":[
            {"number":7,"head":{"ref":"a"},"state":"closed","merged_at":"2026-09-02T00:00:00Z"},
            {"number":8,"head":{"ref":"b"},"state":null,"merged_at":null},
            {"number":9,"head":{"ref":"c"},"state":"closed"}
        ]}])
    }
    #[tokio::test]
    async fn hydrates_sparse_layers_in_order_reusing_the_active_pull_request() {
        let mut body = sparse();
        assert_eq!(
            plan(&mut body, KEY, 8, &sample(8)).unwrap(),
            vec![(0, 7), (2, 9)]
        );
        complete(&mut body, KEY, 8, &sample(8)).await.unwrap();
        let stack = tests::decode(&body).unwrap();
        assert_eq!(stack.layers[0].state, "merged");
        assert_eq!(stack.layers[1].title, "Layer 8");
        assert_eq!(stack.layers[2].state, "closed");
        assert!(stack.layers[2].is_draft);
        assert_eq!(stack.layers[2].head_sha, "c".repeat(40));
        assert!(plan(&mut body, KEY, 8, &sample(8)).unwrap().is_empty());
    }
    #[test]
    fn rejects_disagreeing_identity_or_head_instead_of_substituting_newer_data() {
        for (key, value) in [
            ("number", json!(9)),
            ("draft", json!(true)),
            ("id", json!(1)),
            ("html_url", json!("https://github.com/else/repo/pull/8")),
            (
                "url",
                json!("https://api.github.com/repos/org/repo/pulls/9"),
            ),
            ("title", json!("Other")),
            ("node_id", json!("else")),
            ("state", json!("closed")),
            ("merged_at", json!("earlier")),
            ("head", json!({"ref":"other"})),
            ("head", json!({"ref":"b","sha":"f".repeat(40)})),
            ("head", json!({"ref":"b","repo":{"full_name":"other/repo"}})),
        ] {
            let mut body = sparse();
            body[0]["pull_requests"][1][key] = value;
            assert!(plan(&mut body, KEY, 8, &sample(8)).is_err(), "{key}");
        }
        let mut body = sparse();
        let mut detail = sample(8);
        detail["html_url"] = json!("https://github.com/wrong/repo/pull/8");
        assert!(plan(&mut body, KEY, 8, &detail).is_err());
    }
    #[test]
    fn refuses_unbounded_reads_and_incomplete_verified_replies() {
        let mut body = sparse();
        let mut detail = sample(8);
        detail.as_object_mut().unwrap().remove("draft");
        assert!(plan(&mut body, KEY, 8, &detail).is_err());
        let mut body = sparse();
        let rows = body[0]["pull_requests"].as_array_mut().unwrap();
        for n in 100..(100 + MAX_EXTRA_READS) {
            rows.push(json!({"number":n,"head":{"ref":"topic"}}));
        }
        assert!(plan(&mut body, KEY, 8, &sample(8)).is_err());
    }
}
