//! Orca 298e0587 github/comments/comment-reactions and
//! github/client/update/pr-comment-reaction. MIT © 2026 Lovecast Inc.
use super::*;
pub(crate) mod edit;
use crate::repository::forge::tracker;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Reaction {
    thread_id: String,
    comment_id: String,
    revision: String,
    content: String,
    reacted: bool,
}

pub(in crate::repository) const TYPES: [(&str, &str); 8] = [
    ("+1", "THUMBS_UP"),
    ("-1", "THUMBS_DOWN"),
    ("laugh", "LAUGH"),
    ("confused", "CONFUSED"),
    ("heart", "HEART"),
    ("hooray", "HOORAY"),
    ("rocket", "ROCKET"),
    ("eyes", "EYES"),
];
const CHANGED: &str = "The review, account or reaction changed. Refresh the thread.";
const UNKNOWN: &str = "GitHub did not confirm the reaction. Refresh the thread before retrying.";

pub(in crate::repository) fn node(v: &Value) -> Option<&str> {
    v.as_str().filter(|s| {
        !s.is_empty()
            && s.len() <= 256
            && s.bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"+/=_-".contains(&c))
    })
}

pub(in crate::repository) fn groups(raw: &Value) -> Option<Vec<Value>> {
    let source = raw.as_array()?;
    let mut entries = Vec::new();
    for (content, code) in TYPES {
        let mut rows = source.iter().filter(|entry| entry["content"] == code);
        let Some(row) = rows.next() else {
            continue;
        };
        let count = row["reactors"]["totalCount"].as_u64()?;
        let reacted = row["viewerHasReacted"].as_bool()?;
        if rows.next().is_some() || count > i32::MAX as u64 || (reacted && count == 0) {
            return None;
        }
        if count > 0 {
            entries.push(json!({"content":content,"count":count,"viewerHasReacted":reacted}));
        }
    }
    Some(entries)
}

// Bind actor, repository revision, thread and exact comment. Neither a GraphQL
// subject nor an arbitrary mutation can be supplied by the caller.
pub(super) fn summary(
    response: &Value,
    pr: &Value,
    thread: &str,
    comment: &Value,
) -> Option<Value> {
    let actor = &response["data"]["viewer"];
    let login = node(&actor["login"])?;
    let id = comment["databaseId"].as_u64().filter(|n| *n > 0)?;
    let payload = serde_json::to_vec(&(
        node(&actor["id"])?,
        login,
        &pr["url"],
        &pr["headRefOid"],
        thread,
        id,
        node(&comment["id"])?,
        comment["body"].as_str()?,
        &comment["author"]["login"],
        &comment["path"],
        &comment["url"],
    ))
    .ok()?;
    let revision = blake3::hash(&payload).to_hex().to_string();
    let items = groups(&comment["reactionGroups"])?;
    let mut result = json!({"revision":revision,"viewer":login,"items":items});
    if comment["viewerDidAuthor"] == true
        && comment["viewerCanUpdate"] == true
        && comment["author"]["login"] == login
    {
        result["canUpdate"] = json!(true);
    }
    Some(result)
}

fn reviewed_comment<'a>(
    response: &'a Value,
    t: &Target,
    thread_id: &str,
    comment_id: &str,
    revision: &str,
) -> Result<(&'a Value, Value), String> {
    let pr = verified_pr(response, t)?;
    let rows = pr["reviewThreads"]["nodes"].as_array().ok_or(CHANGED)?;
    let mut matching = rows.iter().filter(|r| r["id"] == thread_id);
    let row = matching.next().ok_or(CHANGED)?;
    if matching.next().is_some() {
        return Err(CHANGED.into());
    }
    let mut matches = row["comments"]["nodes"]
        .as_array()
        .ok_or(CHANGED)?
        .iter()
        .filter(|note| {
            note["databaseId"]
                .as_u64()
                .is_some_and(|n| n.to_string() == comment_id)
        });
    let comment = matches.next().ok_or(CHANGED)?;
    let meta = summary(response, pr, thread_id, comment).ok_or(CHANGED)?;
    if matches.next().is_some() || meta["revision"] != revision {
        return Err(CHANGED.into());
    }
    Ok((comment, meta))
}

fn subject<'a>(response: &'a Value, t: &Target, change: &Reaction) -> Result<&'a str, String> {
    let (comment, meta) = reviewed_comment(
        response,
        t,
        &change.thread_id,
        &change.comment_id,
        &change.revision,
    )?;
    if meta["items"]
        .as_array()
        .ok_or(CHANGED)?
        .iter()
        .any(|item| item["content"] == change.content && item["viewerHasReacted"] == true)
        == change.reacted
    {
        return Err(CHANGED.into());
    }
    node(&comment["id"]).ok_or_else(|| CHANGED.into())
}

pub(in crate::repository) async fn github_query(
    query: &str,
    variables: Value,
) -> Result<Value, String> {
    let data =
        serde_json::to_vec(&json!({"query":query,"variables":variables})).map_err(|_| CHANGED)?;
    let raw = tracker::cli_with_input(
        "gh",
        &["api", "graphql", "--hostname", "github.com", "--input", "-"],
        &tracker::neutral_dir()?,
        Some(data),
    )
    .await?;
    serde_json::from_str(&raw).map_err(|_| CHANGED.into())
}
#[cfg(not(test))]
use self::github_query as graphql;
#[cfg(test)]
use tests::graphql;

#[tauri::command]
pub async fn repo_pr_reaction<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    folder: String,
    account: String,
    remote: String,
    target: Target,
    change: Reaction,
) -> Result<(), String> {
    check_target(&target)?;
    let slug = github_slug(&target)?;
    let (owner, name) = slug.split_once('/').ok_or(CHANGED)?;
    let code = TYPES
        .iter()
        .find(|(kind, _)| *kind == change.content)
        .map(|v| v.1)
        .ok_or(CHANGED)?;
    let origin = format!("github.com/{slug}");
    let root = crate::project::workspace_folder(&webview, &account, &folder).await?;
    let _guard = CheckoutWrite::acquire(&root)?;
    if !tracker::origin(&root, Some(&remote))?.eq_ignore_ascii_case(&origin) {
        return Err(CHANGED.into());
    }
    let response = graphql(
        THREADS.strip_prefix("query=").ok_or(CHANGED)?,
        json!({"owner":owner,"repo":name,"pr":target.number,"cursor":target.cursor}),
    )
    .await?;
    let subject_id = subject(&response, &target, &change)?;
    if crate::project::workspace_folder(&webview, &account, &folder).await? != root
        || !tracker::origin(&root, Some(&remote))?.eq_ignore_ascii_case(&origin)
    {
        return Err(CHANGED.into());
    }
    let op = if change.reacted {
        "addReaction"
    } else {
        "removeReaction"
    };
    let query=format!("mutation($subjectId: ID!, $content: ReactionContent!) {{ {op}(input: {{subjectId: $subjectId, content: $content}}) {{subject {{id}}}} }}");
    let result = graphql(&query, json!({"subjectId":subject_id,"content":code}))
        .await
        .map_err(|_| UNKNOWN)?;
    if result["data"][op]["subject"]["id"] != subject_id || !result["errors"].is_null() {
        return Err(UNKNOWN.into());
    }
    Ok(())
}
#[cfg(test)]
mod tests;
