//! T3 Code GitHubIssueTracker + issues.graphql, MIT © 2026 T3 Tools Inc.
//! Recheck the live issue before using any provider node as a mutation subject.
use super::*;
pub(crate) mod comments;
use crate::repository::threads::reactions::{github_query as graphql, groups, node, TYPES};
use serde_json::json;
use std::collections::HashSet;

const DETAIL: &str = r#"query($owner:String!, $name:String!, $number:Int!) {
  viewer { id login }
  repository(owner:$owner,name:$name) {
    issue(number:$number) {
      id number url title body state author { login }
      reactionGroups { content viewerHasReacted reactors { totalCount } }
      comments(last:100) {
        nodes {
          id body author { login } viewerCanDelete viewerCanUpdate viewerDidAuthor
          reactionGroups { content viewerHasReacted reactors { totalCount } }
        }
      }
    }
  }
}"#;
const MUTATE: &str = r#"mutation($subject:ID!, $content:ReactionContent!) {
  change: ACTION(input:{subjectId:$subject,content:$content}) {
    subject { id reactionGroups { content viewerHasReacted reactors { totalCount } } }
  }
}"#;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Change {
    comment_id: String,
    revision: String,
    content: String,
    reacted: bool,
}

fn confirmed(data: &Value) -> bool {
    data["data"].is_object()
        && (data["errors"].is_null() || data["errors"].as_array().is_some_and(Vec::is_empty))
}

fn parse(raw: &Value, target: &Target) -> Option<Value> {
    let viewer = &raw["data"]["viewer"];
    let login = node(&viewer["login"])?;
    let actor = node(&viewer["id"])?;
    let issue = &raw["data"]["repository"]["issue"];
    if !confirmed(raw)
        || target.head_sha.is_some()
        || issue["number"] != target.number
        || !issue["url"].as_str()?.eq_ignore_ascii_case(&target.url)
    {
        return None;
    }
    let issue_id = node(&issue["id"])?;
    let title = issue["title"].as_str()?;
    let state = issue["state"].as_str()?;
    let mut ids = HashSet::new();
    let mut rows = vec![];
    for source in std::iter::once(issue).chain(
        issue["comments"]["nodes"]
            .as_array()?
            .iter()
            .filter(|v| !v.is_null()),
    ) {
        let id = node(&source["id"])?;
        if !ids.insert(id) {
            return None;
        }
        let items = groups(&source["reactionGroups"])?;
        let author = source["author"]["login"].as_str().unwrap_or("unknown");
        let body = source["body"].as_str()?;
        let bytes = serde_json::to_vec(&(
            actor,
            login,
            &target.url,
            issue_id,
            title,
            state,
            id,
            author,
            body,
        ))
        .ok()?;
        let revision = blake3::hash(&bytes).to_hex().to_string();
        let owned = id != issue_id
            && source["viewerDidAuthor"] == true
            && login.eq_ignore_ascii_case(author);
        rows.push(json!({"id":id,"author":author,"body":body,
        "canUpdate":owned && source["viewerCanUpdate"]==true,
        "canDelete":owned && source["viewerCanDelete"]==true,
        "summary":{"viewer":login,"items":items,"revision":revision}}));
    }
    Some(json!({"title":title,"state":state,"rows":rows}))
}

fn has(items: &[Value], kind: &str) -> bool {
    items
        .iter()
        .any(|r| r["content"] == kind && r["viewerHasReacted"] == true)
}

impl Change {
    fn prepare(&self, page: &Value) -> Option<(&'static str, Value)> {
        let (_, code) = TYPES.iter().find(|(kind, _)| *kind == self.content)?;
        let item = page["rows"]
            .as_array()?
            .iter()
            .find(|r| r["id"] == self.comment_id)?;
        let summary = &item["summary"];
        if summary["revision"] != self.revision
            || has(summary["items"].as_array()?, &self.content) == self.reacted
        {
            return None;
        }
        let op = if self.reacted {
            "addReaction"
        } else {
            "removeReaction"
        };
        Some((op, json!({"subject":item["id"],"content":code})))
    }

    fn acknowledged(&self, data: &Value) -> bool {
        let subject = &data["data"]["change"]["subject"];
        confirmed(data)
            && subject["id"] == self.comment_id
            && groups(&subject["reactionGroups"])
                .is_some_and(|values| has(&values, &self.content) == self.reacted)
    }
}

async fn read(target: &Target, repo: &str) -> Result<Value, String> {
    if target.head_sha.is_some() || !(1..=i32::MAX as u64).contains(&target.number) {
        return Err(CHANGED.into());
    }
    let (owner, name) = repo
        .strip_prefix("repos/")
        .and_then(|s| s.split_once('/'))
        .ok_or(MISMATCH)?;
    let raw = graphql(
        DETAIL,
        json!({"owner":owner,"name":name,"number":target.number}),
    )
    .await
    .map_err(|_| UNAVAILABLE)?;
    parse(&raw, target).ok_or_else(|| CHANGED.into())
}

#[tauri::command]
pub async fn repo_issue_reactions<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    target: Target,
) -> Result<Value, String> {
    let base = scope(&webview, &target, 1).await?;
    let result = read(&target, &base.1).await?;
    if scope(&webview, &target, 1).await? != base {
        return Err(CHANGED.into());
    }
    Ok(result)
}

#[tauri::command]
pub async fn repo_issue_react<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    target: Target,
    change: Change,
) -> Result<(), String> {
    let base = scope(&webview, &target, 1).await?;
    let _guard = CheckoutWrite::acquire(&base.0)?;
    let page = read(&target, &base.1).await?;
    let (op, vars) = change.prepare(&page).ok_or(CHANGED)?;
    if scope(&webview, &target, 1).await? != base {
        return Err(CHANGED.into());
    }
    let response = graphql(&MUTATE.replace("ACTION", op), vars)
        .await
        .map_err(|_| UNCONFIRMED)?;
    if !change.acknowledged(&response) {
        return Err(UNCONFIRMED.into());
    }
    Ok(())
}

#[cfg(test)]
mod tests;
