use super::*;

pub(super) fn parse_github_checks(item: &serde_json::Value) -> Vec<ForgePrCheck> {
    let mut checks = Vec::new();
    let Some(rollup) = item["statusCheckRollup"].as_array() else {
        return checks;
    };
    for entry in rollup {
        let name = entry["name"]
            .as_str()
            .or_else(|| entry["context"].as_str())
            .unwrap_or("check")
            .to_owned();
        let raw_status = entry["conclusion"]
            .as_str()
            .filter(|s| !s.is_empty())
            .or_else(|| entry["state"].as_str())
            .or_else(|| entry["status"].as_str())
            .unwrap_or("PENDING")
            .to_uppercase();
        let status = match raw_status.as_str() {
            "SUCCESS" | "NEUTRAL" | "SKIPPED" => "pass",
            "FAILURE" | "ERROR" | "TIMED_OUT" | "CANCELLED" | "STALE" | "STARTUP_FAILURE" => "fail",
            _ => "pending",
        };
        let url = entry["detailsUrl"]
            .as_str()
            .or_else(|| entry["targetUrl"].as_str())
            .map(str::to_owned);
        checks.push(ForgePrCheck {
            name,
            status: status.to_owned(),
            provider_status: Some(raw_status),
            url,
        });
    }
    checks
}

pub(super) fn parse_github_review_comments(item: &serde_json::Value) -> Vec<ForgePrReviewComment> {
    let mut comments = Vec::new();
    if let Some(reviews) = item["reviews"].as_array() {
        for (idx, review) in reviews.iter().enumerate() {
            let body = review["body"].as_str().unwrap_or("").trim();
            if body.is_empty() {
                continue;
            }
            comments.push(ForgePrReviewComment {
                id: review["id"]
                    .as_str()
                    .map(str::to_owned)
                    .unwrap_or_else(|| format!("review-{idx}")),
                author: review["author"]["login"].as_str().unwrap_or("").to_owned(),
                body: body.to_owned(),
                path: None,
                line: None,
                created_at: review["submittedAt"].as_str().map(str::to_owned),
            });
        }
    }
    if let Some(arr) = item["comments"].as_array() {
        for (idx, comment) in arr.iter().take(20).enumerate() {
            let body = comment["body"].as_str().unwrap_or("").trim();
            if body.is_empty() {
                continue;
            }
            comments.push(ForgePrReviewComment {
                id: comment["id"]
                    .as_str()
                    .map(str::to_owned)
                    .unwrap_or_else(|| format!("comment-{idx}")),
                author: comment["author"]["login"].as_str().unwrap_or("").to_owned(),
                body: body.to_owned(),
                path: comment["path"].as_str().map(str::to_owned),
                line: comment["line"].as_u64().map(|n| n as u32),
                created_at: comment["createdAt"].as_str().map(str::to_owned),
            });
        }
    }
    comments
}

pub(super) fn parse_gitlab_checks(item: &serde_json::Value) -> Vec<ForgePrCheck> {
    let mut checks = Vec::new();
    if let Some(pipeline) = item["head_pipeline"].as_object() {
        let state = pipeline
            .get("status")
            .and_then(|v| v.as_str())
            .unwrap_or("pending")
            .to_lowercase();
        let status = match state.as_str() {
            "success" => "pass",
            "failed" | "canceled" => "fail",
            _ => "pending",
        };
        checks.push(ForgePrCheck {
            name: "GitLab pipeline".to_owned(),
            status: status.to_owned(),
            provider_status: Some(state),
            url: pipeline
                .get("web_url")
                .and_then(|v| v.as_str())
                .map(str::to_owned),
        });
    }
    checks
}

pub(super) fn parse_labels_and_colors(
    item: &serde_json::Value,
) -> (Vec<String>, HashMap<String, String>) {
    let mut labels = Vec::new();
    let mut colors = HashMap::new();
    if let Some(arr) = item["labels"].as_array() {
        for l in arr {
            if let Some(name) = l["name"].as_str().or_else(|| l.as_str()) {
                labels.push(name.to_owned());
                if let Some(color) = l["color"].as_str().filter(|c| !c.trim().is_empty()) {
                    colors.insert(name.to_owned(), color.trim().to_owned());
                }
            }
        }
    }
    (labels, colors)
}
