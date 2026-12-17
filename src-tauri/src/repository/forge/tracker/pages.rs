// Adapted from Orca src/main/github/client/list/{work-item-issue-page,
// work-item-search-page}.ts, Copyright (c) 2026 Lovecast Inc., MIT.
// Use a repository connection instead of search so closed and merged
// requests have distinct states and no global search result ceiling applies.
use super::*;
mod gitlab_stats;

const PAGE_SIZE: usize = 50;
const GH_FIELDS: &str = "number title state url createdAt updatedAt
    author { login } labels(first:100) { nodes { name } }";
const ISSUE_FIELDS: &str = "assignees(first:100) { nodes { login } }";
// T3 pullRequestBatches.graphql.ts requests the same two counts for list rows.
const PR_FIELDS: &str = "headRefName isDraft additions deletions reviewRequests(first:100) {
    nodes { requestedReviewer { ... on User { login } } } }";

fn github_query(kind: Kind, filter: Filter) -> String {
    let (resource, fields) = match kind {
        Kind::Issues => ("issues", ISSUE_FIELDS),
        Kind::Prs => ("pullRequests", PR_FIELDS),
    };
    let states = match filter {
        Filter::Open => "states:[OPEN],",
        Filter::Merged => "states:[MERGED],",
        Filter::Closed => "states:[CLOSED],",
        Filter::All => "",
    };
    format!(
        "query Tracker($owner:String!, $repo:String!, $after:String) {{
          viewer {{ login }}
          repository(owner:$owner, name:$repo) {{
            nameWithOwner
            items:{resource}(first:{PAGE_SIZE},after:$after,{states}orderBy:{{field:CREATED_AT,direction:DESC}}) {{
              totalCount
              nodes {{ {GH_FIELDS} {fields} }}
              pageInfo {{ hasNextPage endCursor }}
            }}
          }}
        }}"
    )
}

fn github_cursor(value: &str) -> Result<&str, &'static str> {
    if value.is_empty()
        || value.len() > 1024
        || !value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"+/=_-".contains(&b))
    {
        return Err(UNAVAILABLE);
    }
    Ok(value)
}

fn parse_github(
    raw: &str,
    key: &str,
    kind: Kind,
    after: Option<&str>,
) -> Result<Page, &'static str> {
    let response: Value = serde_json::from_str(raw).map_err(|_| UNAVAILABLE)?;
    if !response["errors"].is_null() && response["errors"].as_array().is_none_or(|e| !e.is_empty())
    {
        return Err(UNAVAILABLE);
    }
    let data = &response["data"];
    let repository = &data["repository"];
    if !repository["nameWithOwner"].as_str().is_some_and(|name| {
        key.strip_prefix("github.com/")
            .is_some_and(|repo| repo.eq_ignore_ascii_case(name))
    }) {
        return Err(MISMATCH);
    }
    let connection = &repository["items"];
    let nodes = connection["nodes"].as_array().ok_or(UNAVAILABLE)?;
    if nodes.len() > PAGE_SIZE {
        return Err(UNAVAILABLE);
    }
    let info = &connection["pageInfo"];
    let next = if info["hasNextPage"].as_bool().ok_or(UNAVAILABLE)? {
        let cursor = github_cursor(info["endCursor"].as_str().ok_or(UNAVAILABLE)?)?;
        if Some(cursor) == after || nodes.is_empty() {
            return Err(UNAVAILABLE);
        }
        Some(cursor.to_owned())
    } else {
        None
    };
    let mut items = Vec::with_capacity(nodes.len());
    for node in nodes {
        let mut item = node.clone();
        if !item.is_object() {
            return Err(UNAVAILABLE);
        }
        item["labels"] = node["labels"]["nodes"].clone();
        match kind {
            Kind::Issues => item["assignees"] = node["assignees"]["nodes"].clone(),
            Kind::Prs => {
                item["reviewRequests"] = Value::Array(
                    node["reviewRequests"]["nodes"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(|r| r["requestedReviewer"].clone())
                        .collect(),
                )
            }
        }
        items.push(row(&item, key, kind)?);
    }
    let viewer = data["viewer"]["login"]
        .as_str()
        .filter(|v| !v.is_empty())
        .map(str::to_owned);
    Ok(Page {
        repository: key.to_owned(),
        total_count: connection["totalCount"]
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .filter(|&n| n as usize >= nodes.len()),
        viewer,
        items,
        next,
    })
}

fn gitlab_page(cursor: Option<&str>) -> Result<u32, &'static str> {
    let Some(cursor) = cursor else { return Ok(1) };
    let number: u32 = cursor.parse().map_err(|_| UNAVAILABLE)?;
    if number < 2 || number.to_string() != cursor {
        return Err(UNAVAILABLE);
    }
    Ok(number)
}

fn gitlab_endpoint(path: &str, kind: Kind, filter: Filter, page: u32) -> String {
    let resource = match kind {
        Kind::Prs => "merge_requests",
        Kind::Issues => "issues",
    };
    let state = match filter {
        Filter::Open => "opened",
        Filter::Closed => "closed",
        Filter::Merged => "merged",
        Filter::All => "all",
    };
    format!(
        "projects/{}/{resource}?state={state}&scope=all&order_by=created_at&sort=desc&per_page={PAGE_SIZE}&page={page}",
        path.replace('/', "%2F"))
}

fn parse_gitlab(
    raw: &str,
    key: &str,
    kind: Kind,
    page: u32,
    viewer: Option<String>,
) -> Result<Page, &'static str> {
    let values: Vec<Value> = serde_json::from_str(raw).map_err(|_| UNAVAILABLE)?;
    if values.len() > PAGE_SIZE {
        return Err(UNAVAILABLE);
    }
    // glab prints only the JSON body. An exact multiple of 50 needs a final
    // empty page. Never follow a URL from the provider's headers.
    let next = if values.len() == PAGE_SIZE {
        Some(page.checked_add(1).ok_or(UNAVAILABLE)?.to_string())
    } else {
        None
    };
    let items = values
        .iter()
        .map(|item| row(item, key, kind))
        .collect::<Result<_, _>>()?;
    Ok(Page {
        repository: key.to_owned(),
        total_count: None,
        viewer,
        items,
        next,
    })
}

pub(super) async fn list(
    root: &Path,
    key: &str,
    kind: Kind,
    filter: Filter,
    cursor: Option<&str>,
) -> Result<Page, &'static str> {
    if let Some(path) = key.strip_prefix("gitlab.com/") {
        let page = gitlab_page(cursor)?;
        let endpoint = gitlab_endpoint(path, kind, filter, page);
        let args = ["api", "--hostname", "gitlab.com", &endpoint];
        let user = ["api", "--hostname", "gitlab.com", "user"];
        let (raw, account) = tokio::join!(cli("glab", &args, root), cli("glab", &user, root));
        let viewer = account
            .ok()
            .and_then(|response| serde_json::from_str::<Value>(&response).ok())
            .and_then(|value| {
                value["username"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
            });
        let mut result = parse_gitlab(&raw?, key, kind, page, viewer)?;
        if kind == Kind::Prs {
            gitlab_stats::enrich(root, path, &mut result).await;
        }
        Ok(result)
    } else {
        let (owner, repo) = key
            .strip_prefix("github.com/")
            .and_then(|path| path.split_once('/'))
            .ok_or(MISMATCH)?;
        let query = format!("query={}", github_query(kind, filter));
        let owner = format!("owner={owner}");
        let repo = format!("repo={repo}");
        let mut args = vec![
            "api",
            "--hostname",
            "github.com",
            "graphql",
            "-f",
            &query,
            "-f",
            &owner,
            "-f",
            &repo,
        ];
        let after;
        if let Some(value) = cursor {
            after = format!("after={}", github_cursor(value)?);
            args.extend(["-f", &after]);
        }
        parse_github(&cli("gh", &args, root).await?, key, kind, cursor)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn github_projection_preserves_people_and_title_without_following_other_targets() {
        let key = "github.com/example/demo";
        let mut payload = json!({"data":{"viewer":{"login":"viewer"},"repository":{
            "nameWithOwner":"Example/Demo",
            "items":{"totalCount":51,"nodes":[{
                "title":"Example", "number":22,"state":"OPEN","url":"https://github.com/Example/Demo/pull/22",
                "additions":3,"deletions":0,
                "labels":{"nodes":[{"name":"ready"}]},
                "reviewRequests":{"nodes":[{"requestedReviewer":{"login":"person"}},{"requestedReviewer":null}]}
            }],"pageInfo":{"hasNextPage":true,"endCursor":"abc+/="}}
        }}});
        let page = parse_github(&payload.to_string(), key, Kind::Prs, None).unwrap();
        assert_eq!(page.next.as_deref(), Some("abc+/="));
        assert_eq!(page.total_count, Some(51));
        assert_eq!(page.items[0].stats.as_ref().unwrap().additions, 3);
        assert_eq!(page.items[0].stats.as_ref().unwrap().deletions, 0);
        assert_eq!(page.viewer.as_deref(), Some("viewer"));
        assert_eq!(page.items[0].people, ["person"]);
        assert_eq!(page.items[0].labels, ["ready"]);
        assert!(parse_github(&payload.to_string(), key, Kind::Prs, Some("abc+/=")).is_err());
        assert!(parse_github(&payload.to_string(), "github.com/o/r", Kind::Prs, None).is_err());
        let connection = &mut payload["data"]["repository"]["items"];
        connection["nodes"][0]["url"] = json!("https://github.com/example/demo/issues/22");
        connection["nodes"][0]["assignees"] = json!({"nodes":[{"login":"author"}]});
        connection["pageInfo"] = json!({"hasNextPage":false,"endCursor":null});
        let last = parse_github(&payload.to_string(), key, Kind::Issues, Some("abc+/=")).unwrap();
        assert!(last.next.is_none());
        assert!(last.items[0].stats.is_none());
        assert_eq!(last.items[0].people, ["author"]);
        payload["errors"] = json!([{"message":"partial failure"}]);
        assert!(parse_github(&payload.to_string(), key, Kind::Issues, None).is_err());
    }

    #[test]
    fn provider_requests_have_fixed_pages_and_no_raw_cursor_interpolation() {
        let query = github_query(Kind::Prs, Filter::Merged);
        assert!(query.contains("additions deletions") && query.contains("totalCount"));
        assert!(!github_query(Kind::Issues, Filter::Open).contains("additions"));
        assert!(query.contains("pullRequests(first:50,after:$after,states:[MERGED]"));
        assert!(github_query(Kind::Issues, Filter::Open)
            .contains("issues(first:50,after:$after,states:[OPEN]"));
        assert!(!github_query(Kind::Issues, Filter::All).contains("states:"));
        for value in ["", "a b", "x&query=", "@private", &"a".repeat(1025)] {
            assert!(github_cursor(value).is_err());
        }
        for value in ["1", "0", "-4", "02", "2&host=other", "4294967296"] {
            assert!(gitlab_page(Some(value)).is_err());
        }
        assert!(
            gitlab_endpoint("org/sub/app", Kind::Issues, Filter::Open, 2)
                .starts_with("projects/org%2Fsub%2Fapp/issues?state=opened")
        );
        assert!(gitlab_endpoint("org/app", Kind::Prs, Filter::Merged, 3)
            .ends_with("&per_page=50&page=3"));
    }

    #[test]
    fn gitlab_empty_tail_and_exact_boundaries() {
        let key = "gitlab.com/demo/app";
        let items = (1..=50).map(|n| json!({"iid":n, "web_url":format!("https://{key}/-/issues/{n}"), "state":"opened"})).collect::<Vec<_>>();
        let second = parse_gitlab(&json!(items).to_string(), key, Kind::Issues, 2, None).unwrap();
        assert_eq!(second.items.len(), 50);
        assert!(second.total_count.is_none());
        assert_eq!(second.next.as_deref(), Some("3"));
        let last = parse_gitlab("[]", key, Kind::Issues, 3, None).unwrap();
        assert!(last.items.is_empty() && last.next.is_none());
    }
}
