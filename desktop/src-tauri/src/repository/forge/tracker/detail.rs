// A cross-project selection may predate the project list's first page. Resolve
// only its exact number under the same verified local checkout and origin.
use super::*;
use crate::repository::forge::{parse_issues, parse_prs, GH_ISSUE_FIELDS, GH_PR_FIELDS};

fn validate_target(key: &str, kind: Kind, target: &Item) -> Result<(), &'static str> {
    verify_identity(key, kind, target.number, &target.url)
}

fn parse(
    raw: &str,
    key: &str,
    kind: Kind,
    filter: Filter,
    target: &Item,
) -> Result<TrackerResult, &'static str> {
    let item: Value = serde_json::from_str(raw).map_err(|_| UNAVAILABLE)?;
    let checked = row(&item, key, kind)?;
    let state_matches = match filter {
        Filter::Open => checked.state == "open",
        Filter::Closed => checked.state == "closed",
        Filter::Merged => checked.state == "merged",
        Filter::All => matches!(checked.state.as_str(), "open" | "closed" | "merged"),
    };
    if checked.url != target.url || checked.number != target.number || !state_matches {
        return Err(MISMATCH);
    }
    // The old list normalizers accept multiple forges. Ensure the resulting
    // identities still match even if a provider adds a field alias.
    match kind {
        Kind::Issues => {
            let issue = parse_issues(vec![item]).pop().ok_or(UNAVAILABLE)?;
            if issue.url != target.url || issue.number != target.number {
                return Err(MISMATCH);
            }
            Ok(TrackerResult::Issue(issue))
        }
        Kind::Prs => {
            let forge = if key.starts_with("gitlab.com/") {
                "gitlab"
            } else {
                "github"
            };
            let pr = parse_prs(vec![item], forge).pop().ok_or(UNAVAILABLE)?;
            if pr.url != target.url || pr.number != target.number {
                return Err(MISMATCH);
            }
            Ok(TrackerResult::PullRequest(pr))
        }
    }
}

pub(super) async fn read(
    root: &Path,
    key: &str,
    kind: Kind,
    filter: Filter,
    target: &Item,
) -> Result<TrackerResult, &'static str> {
    validate_target(key, kind, target)?;
    let number = target.number.to_string();
    let raw = if let Some(path) = key.strip_prefix("gitlab.com/") {
        let resource = if kind == Kind::Issues {
            "issues"
        } else {
            "merge_requests"
        };
        let endpoint = format!("projects/{}/{resource}/{number}", path.replace('/', "%2F"));
        cli(
            "glab",
            &["api", "--hostname", "gitlab.com", &endpoint],
            root,
        )
        .await?
    } else {
        let (resource, fields) = match kind {
            Kind::Issues => ("issue", GH_ISSUE_FIELDS),
            Kind::Prs => ("pr", GH_PR_FIELDS),
        };
        cli(
            "gh",
            &[resource, "view", &number, "--repo", key, "--json", fields],
            root,
        )
        .await?
    };
    parse(&raw, key, kind, filter, target)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn detail_is_bound_to_the_exact_number_kind_state_and_repository() {
        let target = Item {
            number: 29,
            url: "https://github.com/o/r/pull/29".into(),
        };
        let raw =
            json!({"url":target.url,"number":29,"state":"OPEN","headRefOid":"head","title":"Fix"})
                .to_string();
        assert!(validate_target("github.com/o/r", Kind::Prs, &target).is_ok());
        assert!(validate_target("github.com/other/r", Kind::Prs, &target).is_err());
        assert!(validate_target("github.com/o/r", Kind::Issues, &target).is_err());
        assert!(parse(&raw, "github.com/o/r", Kind::Prs, Filter::Merged, &target).is_err());
        let TrackerResult::PullRequest(pr) =
            parse(&raw, "github.com/o/r", Kind::Prs, Filter::Open, &target).unwrap()
        else {
            panic!("missing PR")
        };
        assert_eq!(pr.head_sha.as_deref(), Some("head"));
        let issue = Item {
            number: 3,
            url: "https://gitlab.com/org/sub/repo/-/issues/3".into(),
        };
        let mut data = json!({"web_url":issue.url,"iid":3,"state":"opened","description":"body"});
        assert!(matches!(
            parse(
                &data.to_string(),
                "gitlab.com/org/sub/repo",
                Kind::Issues,
                Filter::Open,
                &issue
            ),
            Ok(TrackerResult::Issue(_))
        ));
        data["number"] = json!(12);
        assert!(parse(
            &data.to_string(),
            "gitlab.com/org/sub/repo",
            Kind::Issues,
            Filter::Open,
            &issue
        )
        .is_err());
    }
}
