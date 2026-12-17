//! T3 Code GitHubPullRequestApi and pullRequestMutations.graphql, MIT (see NOTICE).
//! A request applies through the selected layer, never to one branch by accident.
use super::*;
use serde_json::json;

const ENABLE: &str = r#"mutation EnablePullRequestAutoMerge($input: EnablePullRequestAutoMergeInput!) {
  enablePullRequestAutoMerge(input: $input) {
    pullRequest { id number headRefOid merged autoMergeRequest { enabledAt } }
  }
}"#;
const DISABLE: &str = r#"mutation DisableStackAutoMerge($pullRequestId: ID!) {
  disablePullRequestAutoMerge(input: { pullRequestId: $pullRequestId, includeStack: true }) {
    pullRequest { id number headRefOid merged autoMergeRequest { enabledAt } }
  }
}"#;
const UNKNOWN: &str = "Check the automatic merge on GitHub before trying again.";

fn build(
    snapshot: &Snapshot,
    t: &Target,
    expected: &Stack,
    method: Option<&str>,
    enable: bool,
) -> Result<(&'static str, Value), &'static str> {
    let id = snapshot.node.as_ref().ok_or(CHANGED)?;
    if snapshot.armed != Some(!enable)
        || snapshot.stack.as_ref() != Some(expected)
        || snapshot.head != t.head_sha
    {
        return Err(CHANGED);
    }
    if enable {
        let method = method.ok_or(CHANGED)?;
        merge::approved(snapshot, t, expected, method)?;
        Ok((
            ENABLE,
            json!({"input":{
                "pullRequestId":id, "mergeMethod":method.to_ascii_uppercase(),
                "expectedHeadOid":t.head_sha, "includeStack":true
            }}),
        ))
    } else if method.is_none() {
        // Cancellation stays available when the lower layers are blocked.
        Ok((DISABLE, json!({"pullRequestId":id})))
    } else {
        Err(CHANGED)
    }
}

fn receipt(data: &Value, id: &str, t: &Target, enable: bool) -> Result<&'static str, &'static str> {
    let field = if enable {
        "enablePullRequestAutoMerge"
    } else {
        "disablePullRequestAutoMerge"
    };
    let pr = &data[field]["pullRequest"];
    if pr["id"] != id || pr["number"] != t.number || pr["headRefOid"] != t.head_sha {
        return Err(UNKNOWN);
    }
    match (pr["merged"].as_bool(), pr.get("autoMergeRequest")) {
        (Some(true), _) if enable => Ok("merged"),
        (Some(false), Some(Value::Null)) if !enable => Ok("disabled"),
        (Some(false), Some(request)) if enable && request["enabledAt"].is_string() => Ok("enabled"),
        _ => Err(UNKNOWN),
    }
}

#[tauri::command]
pub async fn repo_pr_stack_auto<R: Runtime>(
    webview: tauri::Webview<R>,
    target: Target,
    expected: Stack,
    method: Option<String>,
    enable: bool,
) -> Result<String, String> {
    let before = scope(&webview, &target).await?;
    let _guard = CheckoutWrite::acquire(&before.0)?;
    let current = inspect(&before.1, target.number, Some(&target.head_sha)).await?;
    let (query, vars) = build(&current, &target, &expected, method.as_deref(), enable)?;
    let id = current.node.as_deref().ok_or(CHANGED)?;
    if scope(&webview, &target).await? != before {
        return Err(CHANGED.into());
    }
    // One mutation only. Never turn a failure into an immediate merge.
    #[cfg(test)]
    let data = tests::automatic(query, vars)?;
    #[cfg(not(test))]
    let data = super::super::graphql::execute(query, vars)
        .await
        .map_err(|_| UNKNOWN)?;
    receipt(&data, id, &target, enable)
        .map(str::to_owned)
        .map_err(str::to_owned)
}

#[cfg(test)]
mod checks {
    use super::*;
    #[test]
    fn only_exact_matching_receipts_confirm_auto_merge() {
        let t = tests::target();
        let mut pr = json!({"id":"A","number":8,"headRefOid":t.head_sha,"merged":false,"autoMergeRequest":{"enabledAt":"time"}});
        let check = |pr: &Value| {
            receipt(
                &json!({"enablePullRequestAutoMerge":{"pullRequest":pr}}),
                "A",
                &t,
                true,
            )
        };
        assert_eq!(check(&pr), Ok("enabled"));
        pr["autoMergeRequest"] = Value::Null;
        assert_eq!(check(&pr), Err(UNKNOWN));
        assert_eq!(
            receipt(
                &json!({"disablePullRequestAutoMerge":{"pullRequest":pr}}),
                "A",
                &t,
                false
            ),
            Ok("disabled")
        );
        pr["merged"] = json!(true);
        assert_eq!(check(&pr), Ok("merged"));
        for key in ["headRefOid", "id", "number"] {
            let mut changed = pr.clone();
            changed[key] = json!("other");
            assert_eq!(check(&changed), Err(UNKNOWN));
        }
    }
    #[test]
    fn cancellation_stays_possible_when_an_earlier_layer_is_blocked() {
        let t = tests::target();
        let mut stack = tests::decode(&tests::response()).unwrap();
        stack.layers[0].is_draft = true;
        let mut current = Snapshot {
            head: t.head_sha.clone(),
            stack: Some(stack.clone()),
            node: Some("pr".into()),
            armed: Some(true),
        };
        assert_eq!(
            build(&current, &t, &stack, None, false),
            Ok((DISABLE, json!({"pullRequestId":"pr"})))
        );
        assert!(merge::approved(&current, &t, &stack, "merge").is_err());
        current.armed = None;
        assert!(build(&current, &t, &stack, None, false).is_err());
        current.armed = Some(false);
        assert!(build(&current, &t, &stack, Some("merge"), true).is_err());
    }
}
