use serde::{Deserialize, Serialize};

use super::pull_request::gh_json;

const MOST_PULL_REQUESTS: &str = "50";

#[derive(Debug, Serialize)]
pub struct RepoPullRequest {
    pub number: u64,
    pub title: String,
    pub body: String,
    pub branch: String,
    pub author_login: String,
    pub draft: bool,
    pub merged: bool,
    pub closed: bool,
    pub merged_at: Option<String>,
    pub review_requested: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GhListedPr {
    number: u64,
    title: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    head_ref_name: String,
    state: String,
    #[serde(default)]
    is_draft: bool,
    merged_at: Option<String>,
    author: Option<GhAuthor>,
    #[serde(default)]
    review_requests: Vec<serde_json::Value>,
}

#[derive(Debug, Deserialize)]
struct GhAuthor {
    login: String,
}

pub(super) fn valid_repo(repo: &str) -> bool {
    let mut parts = repo.split('/');
    let (Some(owner), Some(name), None) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    [owner, name].iter().all(|part| {
        !part.is_empty()
            && part.len() <= 100
            && !part.starts_with(['-', '.'])
            && part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    })
}

#[tauri::command]
pub async fn project_repo_pull_requests(
    repo: String,
) -> Result<Option<Vec<RepoPullRequest>>, String> {
    if !valid_repo(&repo) {
        return Err("That isn't a GitHub repository.".into());
    }
    let listed = gh_json::<Vec<GhListedPr>>(
        &std::env::temp_dir(),
        &[
            "pr",
            "list",
            "--repo",
            &repo,
            "--state",
            "all",
            "--limit",
            MOST_PULL_REQUESTS,
            "--json",
            "number,title,body,headRefName,state,isDraft,mergedAt,author,reviewRequests",
        ],
    )
    .await;
    Ok(listed.map(|items| {
        items
            .into_iter()
            .map(|pr| {
                let state = pr.state.to_ascii_uppercase();
                RepoPullRequest {
                    number: pr.number,
                    title: pr.title,
                    body: pr.body,
                    branch: pr.head_ref_name,
                    author_login: pr.author.map(|author| author.login).unwrap_or_default(),
                    draft: pr.is_draft,
                    merged: state == "MERGED" || pr.merged_at.is_some(),
                    closed: state != "OPEN",
                    merged_at: pr.merged_at,
                    review_requested: !pr.review_requests.is_empty(),
                }
            })
            .collect()
    }))
}

#[cfg(test)]
mod tests {
    use super::valid_repo;

    #[test]
    fn only_owner_and_name_pass() {
        assert!(valid_repo("misty-org/misty"));
        assert!(valid_repo("a_b/c.d"));
        assert!(!valid_repo("--repo/x"));
        assert!(!valid_repo("owner/name/extra"));
        assert!(!valid_repo("owner"));
        assert!(!valid_repo("owner/na me"));
    }
}
