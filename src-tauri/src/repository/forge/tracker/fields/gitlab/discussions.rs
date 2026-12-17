//! Adapted from Orca 298e0587 gitlab/merge-requests/{mr-discussion-notes,
//! merge-request-review-mutations}. MIT © 2026 Lovecast Inc. See NOTICE.
pub(crate) mod lines;
use super::*;

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
pub enum ThreadAction {
    Reply { body: String },
    Resolve,
    Reopen,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ThreadChange {
    id: String,
    revision: String,
    action: ThreadAction,
}

const RELOAD: &str = "The GitLab discussion, account or revision changed. Refresh the review.";
const UNKNOWN: &str = "GitLab did not confirm this update. Refresh the thread before trying again.";

fn valid_id(id: &str) -> bool {
    id.len() == 40 && id.bytes().all(|c| c.is_ascii_hexdigit())
}

fn validate_body(body: &str) -> Result<(), &'static str> {
    if body.trim().is_empty() || body.contains('\0') || body.len() > 60_000 {
        return Err("Enter a comment of up to 60 KB.");
    }
    // GitLab expands quick actions in notes. A reply must never silently change
    // assignees, labels, approval or merge state.
    if body.split(['\n', '\r']).any(|line| {
        line.trim_start()
            .strip_prefix('/')
            .and_then(|s| s.chars().next())
            .is_some_and(|c| c.is_ascii_alphabetic())
    }) {
        return Err("Remove GitLab slash commands before posting a comment.");
    }
    Ok(())
}

async fn send(method: &str, path: &str, body: &Value) -> Result<Value, &'static str> {
    let data = serde_json::to_vec(body).map_err(|_| RELOAD)?;
    let raw = glab(
        &[
            "api",
            "--hostname",
            "gitlab.com",
            "-X",
            method,
            path,
            "-H",
            "Content-Type: application/json",
            "--input",
            "-",
        ],
        Some(data),
    )
    .await
    .map_err(|_| UNKNOWN)?;
    let response: Value = serde_json::from_str(&raw).map_err(|_| UNKNOWN)?;
    if !response["errors"].is_null() || !response["error"].is_null() {
        return Err(UNKNOWN);
    }
    Ok(response)
}

fn fingerprint(
    t: &Target,
    mr: &Value,
    viewer: &Value,
    source: &Value,
) -> Result<String, &'static str> {
    let payload = (
        &t.account,
        &t.folder,
        &t.url,
        &t.head_sha,
        &mr["id"],
        &mr["diff_refs"],
        viewer,
        source,
    );
    let raw = serde_json::to_vec(&payload).map_err(|_| RELOAD)?;
    Ok(blake3::hash(&raw).to_hex().to_string())
}

// Keep only actual code discussions. Regular MR notes, system activity,
// confidential notes and their bodies must never become public reply targets.
fn thread(
    t: &Target,
    mr: &Value,
    viewer: &Value,
    value: &Value,
) -> Result<Option<Value>, &'static str> {
    let notes = value["notes"].as_array().ok_or(RELOAD)?;
    let Some(root) = notes.first() else {
        return Ok(None);
    };
    let position = &root["position"];
    if root["system"] == true
        || root["resolvable"] != true
        || position["position_type"] != "text"
        || value["individual_note"] == true
        || notes
            .iter()
            .any(|n| n["internal"] == true || n["confidential"] == true)
    {
        return Ok(None);
    }
    let id = value["id"].as_str().filter(|s| valid_id(s)).ok_or(RELOAD)?;
    let resolved = root["resolved"].as_bool().ok_or(RELOAD)?;
    let path = position["new_path"]
        .as_str()
        .or_else(|| position["old_path"].as_str())
        .ok_or(RELOAD)?;
    let new_line = position["new_line"].as_u64();
    let line = new_line
        .or_else(|| position["old_line"].as_u64())
        .filter(|n| *n > 0 && *n <= i32::MAX as u64);
    let outdated = position["head_sha"].as_str() != t.head_sha.as_deref()
        || ["start_sha", "base_sha"]
            .iter()
            .any(|key| !mr["diff_refs"][*key].is_null() && position[*key] != mr["diff_refs"][*key]);
    let mut comments = Vec::new();
    for note in notes.iter().filter(|n| n["system"] != true) {
        if note["noteable_id"] != mr["id"] || note["noteable_type"] != "MergeRequest" {
            return Err(RELOAD);
        }
        let note_id = note["id"].as_u64().filter(|id| *id > 0).ok_or(RELOAD)?;
        let body = note["body"].as_str().ok_or(RELOAD)?;
        comments.push(json!({
            "id": note_id.to_string(), "author":note["author"]["username"].as_str().unwrap_or("unknown"),
            "body":body, "createdAt":note["created_at"].as_str(), "url":format!("{}#note_{note_id}",t.url)
        }));
    }
    Ok(Some(json!({
        "id":id,"path":path,"left":new_line.is_none(),"line":line,"resolved":resolved,
        "outdated":outdated, "comments":comments, "revision":fingerprint(t,mr,viewer,value)?
    })))
}

async fn rows(
    project: &Project,
    t: &Target,
    page: u32,
) -> Result<(Vec<Value>, Value, bool), &'static str> {
    let raw = read(&format!(
        "{}/discussions?per_page={LIMIT}&page={page}",
        project.item
    ))
    .await?;
    let list = raw.as_array().filter(|a| a.len() <= LIMIT).ok_or(RELOAD)?;
    let (mr, viewer) = current(project, t).await?;
    let mut rows = Vec::new();
    for entry in list {
        if let Some(row) = thread(t, &mr, &viewer, entry)? {
            if rows.iter().any(|prev: &Value| prev["id"] == row["id"]) {
                return Err(RELOAD);
            }
            rows.push(row);
        }
    }
    Ok((rows, viewer, list.len() == LIMIT && page < LAST))
}

async fn mr_scope<R: tauri::Runtime>(
    view: &tauri::Webview<R>,
    target: &Target,
    page: u32,
) -> Result<Project, String> {
    if target.head_sha.is_none() {
        return Err(RELOAD.into());
    }
    scope(view, target, page).await
}

#[tauri::command]
pub async fn repo_gitlab_discussions<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    target: Target,
    page: u32,
) -> Result<Value, String> {
    let project = mr_scope(&webview, &target, page).await?;
    let (threads, _, more) = rows(&project, &target, page).await?;
    if mr_scope(&webview, &target, page).await? != project {
        return Err(RELOAD.into());
    }
    Ok(json!({"threads":threads,"next":more.then(|| (page+1).to_string())}))
}

#[tauri::command]
pub async fn repo_gitlab_discussion_action<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    target: Target,
    page: u32,
    change: ThreadChange,
) -> Result<(), String> {
    let project = mr_scope(&webview, &target, page).await?;
    let _guard = CheckoutWrite::acquire(&project.root)?;
    if !valid_id(&change.id) {
        return Err(RELOAD.into());
    }
    let (threads, viewer, _) = rows(&project, &target, page).await?;
    let row = threads
        .iter()
        .find(|row| row["id"] == change.id && row["revision"] == change.revision)
        .ok_or(RELOAD)?;
    if mr_scope(&webview, &target, page).await? != project {
        return Err(RELOAD.into());
    }
    let path = format!("{}/discussions/{}", project.item, change.id);
    match change.action {
        ThreadAction::Reply { body } => {
            validate_body(&body)?;
            let response = send("POST", &format!("{path}/notes"), &json!({"body":body})).await?;
            if response["id"].as_u64().is_none_or(|id| id == 0)
                || response["author"]["id"] != viewer["id"]
                || response["body"] != body
                || response["noteable_iid"] != target.number
                || response["noteable_type"] != "MergeRequest"
            {
                return Err(UNKNOWN.into());
            }
        }
        status => {
            let resolved = matches!(status, ThreadAction::Resolve);
            if row["resolved"] == resolved {
                return Err(RELOAD.into());
            }
            let response = send("PUT", &path, &json!({"resolved":resolved})).await?;
            if response["id"] != change.id
                || response["notes"][0]["resolved"] != resolved
                || response["notes"][0]["id"]
                    .as_u64()
                    .map(|id| id.to_string())
                    .as_deref()
                    != row["comments"][0]["id"].as_str()
            {
                return Err(UNKNOWN.into());
            }
        }
    }
    Ok(())
}

#[cfg(test)]
pub(super) mod tests;
