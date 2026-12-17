// T3 Code 3230a8a3 gitLabMergeRequestJson.ts and GitLabPullRequestCli.ts.
// Copyright (c) 2026 T3 Tools Inc. MIT, see NOTICE.
use super::*;
use serde_json::json;
use std::collections::HashMap;

// GitLab's REST listing omits counts. Read one bounded batch for the verified
// page, checking the GraphQL project and viewer before attaching any stats.
const QUERY: &str = r#"query($fullPath: ID!, $iids: [String!]) {
  currentUser { username }
  project(fullPath: $fullPath) {
    fullPath
    mergeRequests(iids: $iids, first: 50) {
      nodes { iid diffStatsSummary { additions deletions } }
    }
  }
}"#;

fn attach(page: &mut Page, path: &str, raw: &str) -> Option<()> {
    let reply: Value = serde_json::from_str(raw).ok()?;
    let data = &reply["data"];
    let project = &data["project"];
    if (!reply["errors"].is_null() && !reply["errors"].as_array()?.is_empty())
        || !project["fullPath"].as_str()?.eq_ignore_ascii_case(path)
        || page.viewer.as_deref()? != data["currentUser"]["username"].as_str()?
    {
        return None;
    }
    let nodes = project["mergeRequests"]["nodes"].as_array()?;
    if nodes.len() > page.items.len() {
        return None;
    }
    let mut results = HashMap::new();
    for node in nodes.iter().filter(|node| !node.is_null()) {
        let iid = node["iid"].as_str()?;
        let count = DiffStats::deserialize(&node["diffStatsSummary"]).ok();
        if !page.items.iter().any(|row| row.number.to_string() == iid)
            || results.insert(iid, count).is_some()
        {
            return None;
        }
    }
    for row in &mut page.items {
        row.stats = results.remove(row.number.to_string().as_str()).flatten();
    }
    Some(())
}

pub(super) async fn enrich(root: &Path, path: &str, page: &mut Page) {
    if page.viewer.is_none() || page.items.is_empty() {
        return;
    }
    let iids: Vec<String> = page
        .items
        .iter()
        .map(|row| row.number.to_string())
        .collect();
    let Ok(input) = serde_json::to_vec(&json!({
        "query":QUERY, "variables":{"fullPath":path, "iids":iids}
    })) else {
        return;
    };
    let args = [
        "api",
        "--hostname",
        "gitlab.com",
        "graphql",
        "--method",
        "POST",
        "--input",
        "-",
        "--header",
        "Content-Type: application/json",
    ];
    // Stats are optional. A provider without GraphQL still gets its REST list.
    let read = cli_with_input("glab", &args, root, Some(input));
    if let Ok(Ok(raw)) = tokio::time::timeout(Duration::from_secs(4), read).await {
        let _ = attach(page, path, &raw);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gitlab_stats_bind_project_viewer_and_exact_iids() {
        let key = "gitlab.com/org/sub/repo";
        let path = "org/sub/repo";
        let items = [7, 28].map(|n| {
            json!({
                "iid":n,"web_url":format!("https://{key}/-/merge_requests/{n}"),"state":"opened"
            })
        });
        let mut page = parse_gitlab(
            &json!(items).to_string(),
            key,
            Kind::Prs,
            1,
            Some("me".into()),
        )
        .unwrap();
        let reply = |viewer: &str, iid: &str| {
            json!({"data":{
                "currentUser":{"username":viewer}, "project":{"fullPath":path, "mergeRequests":{
                    "nodes":[{"iid":"28","diffStatsSummary":{"additions":0,"deletions":8}},
                        {"iid":iid,"diffStatsSummary":null}]
                }}
            }})
            .to_string()
        };
        for (scope, raw) in [
            ("other/repo", reply("me", "7")),
            (path, reply("other", "7")),
            (path, reply("me", "28")),
            (path, reply("me", "99")),
        ] {
            assert!(attach(&mut page, scope, &raw).is_none());
            assert!(page.items.iter().all(|row| row.stats.is_none()));
        }
        assert!(attach(&mut page, path, &reply("me", "7")).is_some());
        assert!(page.items[0].stats.is_none());
        assert_eq!(page.items[1].stats.as_ref().unwrap().deletions, 8);
    }
}
