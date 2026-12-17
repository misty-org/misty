//! Adapted from Orca's GitLab issue-update, merge-request-update,
//! merge-request-draft-title and use-gitlab-details-editing. MIT, Lovecast Inc.
use super::*;
use serde_json::json;

fn payload(t: &Target, old: &Details, op: &Operation) -> Result<Value, &'static str> {
    let mr = t.head_sha.is_some();
    match op {
        Operation::Edit { title, body } => {
            let fields = edit_payload(old, title, body, "description")?;
            if mr
                && title
                    .as_ref()
                    .is_some_and(|s| draft_prefix(s) != draft_prefix(&old.title))
            {
                return Err(CHANGED);
            }
            // GitLab can interpret slash-prefixed description lines as quick
            // actions. Do not quietly change labels, visibility or approval.
            if body.as_ref().is_some_and(|s| {
                s.lines().any(|line| {
                    line.trim_start()
                        .strip_prefix('/')
                        .and_then(|s| s.chars().next())
                        .is_some_and(|c| c.is_ascii_alphabetic())
                })
            }) {
                return Err(CHANGED);
            }
            Ok(Value::Object(fields))
        }
        Operation::CloseIssue if !mr && old.state == "open" => Ok(json!({"state_event":"close"})),
        Operation::Reopen if !mr && old.state == "closed" => Ok(json!({"state_event":"reopen"})),
        _ => Err(CHANGED),
    }
}

fn draft_prefix(title: &str) -> bool {
    let re=regex::Regex::new(r"(?i)^(?:(?:draft|wip)\s*:\s*|(?:draft|wip)\s+-\s+|\[(?:draft|wip)\]\s*|\((?:draft|wip)\)\s*)").expect("fixed draft regex");
    re.is_match(title)
}

pub(super) async fn details<R: tauri::Runtime>(
    view: &tauri::Webview<R>,
    t: &Target,
) -> Result<Details, String> {
    let project = gitlab::scope(view, t, 1).await?;
    let (raw, viewer) = gitlab::current(&project, t).await?;
    let observed = parse(t, &raw, &viewer)?;
    if gitlab::scope(view, t, 1).await? != project {
        return Err(CHANGED.into());
    }
    Ok(observed)
}

pub(super) async fn update<R: tauri::Runtime>(
    view: &tauri::Webview<R>,
    t: &Target,
    edit: Update,
) -> Result<(), String> {
    let project = gitlab::scope(view, t, 1).await?;
    let _guard = CheckoutWrite::acquire(&project.root)?;
    let (raw, viewer) = gitlab::current(&project, t).await?;
    let old = parse(t, &raw, &viewer)?;
    if old.viewer != edit.viewer || old.revision != edit.revision {
        return Err(CHANGED.into());
    }
    let patch = payload(t, &old, &edit.operation)?;
    if gitlab::scope(view, t, 1).await? != project {
        return Err(CHANGED.into());
    }
    let result = gitlab::put(&project, patch).await?;
    let item = gitlab::checked(t, &result).map_err(|_| UNCONFIRMED)?;
    let next = parse(t, &item, &viewer).map_err(|_| UNCONFIRMED)?;
    let confirmed = match edit.operation {
        Operation::CloseIssue => next.state == "closed",
        _ => edit.operation.confirmed(&next, &item),
    };
    if !confirmed || t.head_sha.is_some() && item["draft"] != raw["draft"] {
        return Err(UNCONFIRMED.into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_requested_fields_preserving_mr_draft_and_rejecting_quick_actions() {
        let mut t = Target {
            account: "a".into(),
            folder: "".into(),
            number: 3,
            remote: "".into(),
            url: "".into(),
            head_sha: Some("a".repeat(40)),
        };
        let old = Details {
            number: 3,
            title: "Draft: plan".into(),
            body: "".into(),
            viewer: Entry {
                id: 2,
                name: "alex".into(),
            },
            state: "open".into(),
            revision: "v".into(),
        };
        let edit = |title: &str, body: &str| Operation::Edit {
            title: Some(title.into()),
            body: Some(body.into()),
        };
        assert_eq!(
            payload(&t, &old, &edit("[Draft] Code", "docs")).unwrap(),
            json!({"title":"[Draft] Code","description":"docs"})
        );
        assert!(payload(&t, &old, &edit("Ready", "docs")).is_err());
        assert!(payload(&t, &old, &edit("WIP: Code", "hello\n  /label ~feature")).is_err());
        assert!(payload(&t, &old, &Operation::CloseIssue).is_err());
        t.head_sha = None;
        assert!(payload(
            &t,
            &old,
            &Operation::Close {
                reason: Reason::Completed
            }
        )
        .is_err());
        assert_eq!(
            payload(&t, &old, &Operation::CloseIssue).unwrap(),
            json!({"state_event":"close"})
        );
    }
}
