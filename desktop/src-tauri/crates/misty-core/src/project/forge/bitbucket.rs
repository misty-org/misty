use super::*;

fn valid_bitbucket_segment(seg: &str) -> bool {
    !seg.is_empty()
        && seg.len() <= 100
        && seg != "."
        && seg != ".."
        && seg
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

pub(super) fn parse_bitbucket_slug(remote_url: &str) -> Option<(String, String)> {
    let trimmed = remote_url.trim().trim_end_matches('/');
    if trimmed.contains("..") {
        return None;
    }
    let path = if let Some(rest) = trimmed.strip_prefix("git@bitbucket.org:") {
        rest.to_owned()
    } else {
        let parsed = reqwest::Url::parse(trimmed).ok()?;
        if !matches!(parsed.scheme(), "https" | "ssh")
            || parsed.host_str() != Some("bitbucket.org")
            || parsed.port().is_some()
            || parsed.query().is_some()
            || parsed.fragment().is_some()
        {
            return None;
        }
        parsed.path().trim_start_matches('/').to_owned()
    };
    let path = path.strip_suffix(".git").unwrap_or(&path);
    let mut parts = path.split('/');
    let workspace = parts.next()?;
    let repo = parts.next()?;
    if parts.next().is_some()
        || !valid_bitbucket_segment(workspace)
        || !valid_bitbucket_segment(repo)
    {
        return None;
    }
    Some((workspace.to_owned(), repo.to_owned()))
}

pub(super) fn is_allowed_bitbucket_api_url(raw: &str) -> bool {
    let Ok(parsed) = reqwest::Url::parse(raw) else {
        return false;
    };
    parsed.scheme() == "https"
        && parsed.host_str() == Some("api.bitbucket.org")
        && parsed.port().is_none()
        && parsed.username().is_empty()
        && parsed.password().is_none()
}

fn bitbucket_http_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(15))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|err| format!("Couldn't initialize Bitbucket HTTP client: {err}"))
}

fn bitbucket_client_request(client: &reqwest::Client, url: &str) -> reqwest::RequestBuilder {
    let mut req = client.get(url);
    if let Ok(token) = std::env::var("BITBUCKET_TOKEN") {
        if !token.trim().is_empty() {
            req = req.bearer_auth(token.trim());
            return req;
        }
    }
    if let (Ok(user), Ok(pass)) = (
        std::env::var("BITBUCKET_USERNAME"),
        std::env::var("BITBUCKET_APP_PASSWORD"),
    ) {
        if !user.trim().is_empty() && !pass.trim().is_empty() {
            req = req.basic_auth(user.trim(), Some(pass.trim()));
        }
    }
    req
}

pub(super) async fn fetch_bitbucket_prs_rest(
    remote_url: &str,
) -> Result<Vec<ForgePullRequest>, String> {
    let (workspace, repo) = parse_bitbucket_slug(remote_url).ok_or_else(|| {
        "Couldn't determine Bitbucket workspace/repository from origin URL.".to_owned()
    })?;
    let client = bitbucket_http_client()?;
    let url = format!(
        "https://api.bitbucket.org/2.0/repositories/{workspace}/{repo}/pullrequests?state=OPEN&pagelen=50"
    );
    let resp = bitbucket_client_request(&client, &url)
        .send()
        .await
        .map_err(|err| format!("Bitbucket API request failed: {err}"))?;
    if !resp.status().is_success() {
        return Err(format!("Bitbucket API returned {}", resp.status()));
    }
    let payload: serde_json::Value = resp
        .json()
        .await
        .map_err(|err| format!("Couldn't parse Bitbucket PR response: {err}"))?;
    let values = payload["values"].as_array().cloned().unwrap_or_default();
    let mut prs = Vec::with_capacity(values.len());
    for item in values {
        let number = item["id"].as_u64().unwrap_or(0);
        let title = item["title"].as_str().unwrap_or("").to_owned();
        let state = item["state"].as_str().unwrap_or("OPEN").to_owned();
        let author = item["author"]["display_name"]
            .as_str()
            .or_else(|| item["author"]["nickname"].as_str())
            .unwrap_or("")
            .to_owned();
        let head_ref = item["source"]["branch"]["name"]
            .as_str()
            .unwrap_or("")
            .to_owned();
        let base_ref = item["destination"]["branch"]["name"]
            .as_str()
            .unwrap_or("")
            .to_owned();
        let pr_url = item["links"]["html"]["href"]
            .as_str()
            .unwrap_or("")
            .to_owned();
        let is_draft = item["draft"].as_bool().unwrap_or(false);

        let mut checks = Vec::new();
        if let Some(statuses_url) = item["links"]["statuses"]["href"]
            .as_str()
            .filter(|url| is_allowed_bitbucket_api_url(url))
        {
            if let Ok(s_resp) = bitbucket_client_request(&client, statuses_url).send().await {
                if let Ok(s_json) = s_resp.json::<serde_json::Value>().await {
                    if let Some(arr) = s_json["values"].as_array() {
                        for st in arr {
                            let state_str = st["state"].as_str().unwrap_or("").to_uppercase();
                            let status = match state_str.as_str() {
                                "SUCCESSFUL" => "pass",
                                "FAILED" | "STOPPED" => "fail",
                                _ => "pending",
                            };
                            checks.push(ForgePrCheck {
                                name: st["name"]
                                    .as_str()
                                    .or_else(|| st["key"].as_str())
                                    .unwrap_or("build")
                                    .to_owned(),
                                status: status.to_owned(),
                                provider_status: Some(state_str),
                                url: st["url"].as_str().map(str::to_owned),
                            });
                        }
                    }
                }
            }
        }

        let mut review_comments = Vec::new();
        if let Some(comments_url) = item["links"]["comments"]["href"]
            .as_str()
            .filter(|url| is_allowed_bitbucket_api_url(url))
        {
            if let Ok(c_resp) = bitbucket_client_request(&client, comments_url).send().await {
                if let Ok(c_json) = c_resp.json::<serde_json::Value>().await {
                    if let Some(arr) = c_json["values"].as_array() {
                        for cm in arr.iter().take(20) {
                            let body = cm["content"]["raw"].as_str().unwrap_or("").trim();
                            if body.is_empty() {
                                continue;
                            }
                            review_comments.push(ForgePrReviewComment {
                                id: cm["id"].to_string(),
                                author: cm["user"]["display_name"]
                                    .as_str()
                                    .unwrap_or("")
                                    .to_owned(),
                                body: body.to_owned(),
                                path: cm["inline"]["path"].as_str().map(str::to_owned),
                                line: cm["inline"]["to"].as_u64().map(|n| n as u32),
                                created_at: cm["created_on"].as_str().map(str::to_owned),
                            });
                        }
                    }
                }
            }
        }

        let review_decision = item["participants"].as_array().and_then(|participants| {
            if participants
                .iter()
                .any(|p| p["state"].as_str() == Some("changes_requested"))
            {
                Some("CHANGES_REQUESTED".to_owned())
            } else if participants
                .iter()
                .any(|p| p["approved"].as_bool() == Some(true))
            {
                Some("APPROVED".to_owned())
            } else {
                None
            }
        });

        prs.push(ForgePullRequest {
            number,
            title,
            state,
            author,
            head_ref,
            head_sha: item["source"]["commit"]["hash"].as_str().map(str::to_owned),
            ci_head_sha: None,
            merge_state: None,
            auto_merge: false,
            base_ref,
            url: pr_url,
            is_draft,
            review_decision,
            checks,
            review_comments,
            body: item["description"].as_str().unwrap_or("").to_owned(),
            created_at: item["created_on"].as_str().unwrap_or("").to_owned(),
            updated_at: item["updated_on"].as_str().unwrap_or("").to_owned(),
            additions: 0,
            deletions: 0,
            changed_files: 0,
            labels: Vec::new(),
            label_colors: HashMap::new(),
        });
    }
    Ok(prs)
}

pub(super) async fn fetch_bitbucket_issues_rest(
    remote_url: &str,
) -> Result<Vec<ForgeIssue>, String> {
    let (workspace, repo) = parse_bitbucket_slug(remote_url).ok_or_else(|| {
        "Couldn't determine Bitbucket workspace/repository from origin URL.".to_owned()
    })?;
    let client = bitbucket_http_client()?;
    let url =
        format!("https://api.bitbucket.org/2.0/repositories/{workspace}/{repo}/issues?pagelen=50");
    let resp = bitbucket_client_request(&client, &url)
        .send()
        .await
        .map_err(|err| format!("Bitbucket API request failed: {err}"))?;
    if !resp.status().is_success() {
        return Err(format!("Bitbucket API returned {}", resp.status()));
    }
    let payload: serde_json::Value = resp
        .json()
        .await
        .map_err(|err| format!("Couldn't parse Bitbucket issues response: {err}"))?;
    let values = payload["values"].as_array().cloned().unwrap_or_default();
    let mut issues = Vec::with_capacity(values.len());
    for item in values {
        let mut labels = Vec::new();
        if let Some(kind) = item["kind"].as_str() {
            labels.push(kind.to_owned());
        }
        if let Some(priority) = item["priority"].as_str() {
            labels.push(priority.to_owned());
        }
        issues.push(ForgeIssue {
            number: item["id"].as_u64().unwrap_or(0),
            title: item["title"].as_str().unwrap_or("").to_owned(),
            state: item["state"].as_str().unwrap_or("open").to_owned(),
            author: item["reporter"]["display_name"]
                .as_str()
                .unwrap_or("")
                .to_owned(),
            url: item["links"]["html"]["href"]
                .as_str()
                .unwrap_or("")
                .to_owned(),
            labels,
            label_colors: HashMap::new(),
            body: item["content"]["raw"].as_str().unwrap_or("").to_owned(),
            created_at: item["created_on"].as_str().unwrap_or("").to_owned(),
            updated_at: item["updated_on"].as_str().unwrap_or("").to_owned(),
            assignees: item["assignee"]["display_name"]
                .as_str()
                .map(|s| vec![s.to_owned()])
                .unwrap_or_default(),
            comments: Vec::new(),
        });
    }
    Ok(issues)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bitbucket_slug_and_api_url_guards_reject_spoofed_hosts() {
        assert_eq!(
            parse_bitbucket_slug("https://bitbucket.org/acme/widget.git"),
            Some(("acme".into(), "widget".into()))
        );
        assert_eq!(
            parse_bitbucket_slug("git@bitbucket.org:acme/widget"),
            Some(("acme".into(), "widget".into()))
        );
        assert_eq!(
            parse_bitbucket_slug("https://evilbitbucket.org/acme/widget"),
            None
        );
        assert_eq!(
            parse_bitbucket_slug("https://bitbucket.org/../secret/widget"),
            None
        );
        assert_eq!(
            parse_bitbucket_slug("https://bitbucket.org/acme/widget/extra"),
            None
        );

        assert!(is_allowed_bitbucket_api_url(
            "https://api.bitbucket.org/2.0/repositories/a/b/statuses"
        ));
        assert!(!is_allowed_bitbucket_api_url(
            "http://api.bitbucket.org/2.0/repositories/a/b"
        ));
        assert!(!is_allowed_bitbucket_api_url(
            "https://evil.example/2.0/repositories/a/b"
        ));
        assert!(!is_allowed_bitbucket_api_url(
            "https://user@api.bitbucket.org/2.0/repositories/a/b"
        ));
        assert!(!is_allowed_bitbucket_api_url(
            "https://api.bitbucket.org:8443/2.0/repositories/a/b"
        ));
    }

    #[test]
    fn detect_forge_url_checks_host_not_path() {
        assert_eq!(
            detect_forge_url("https://github.com/org/gitlab-sync.git"),
            "github"
        );
        assert_eq!(
            detect_forge_url("https://github.com/org/bitbucket-mirror"),
            "github"
        );
        assert_eq!(detect_forge_url("git@gitlab.com:org/repo.git"), "gitlab");
        assert_eq!(
            detect_forge_url("https://bitbucket.org/org/repo"),
            "bitbucket"
        );
    }
}
