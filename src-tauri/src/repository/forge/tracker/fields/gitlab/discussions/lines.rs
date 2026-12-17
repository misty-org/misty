//! Orca 298e0587 mr-file-diffs.ts, mr-inline-comment-position.ts and
//! merge-request-review-mutations.ts, MIT © 2026 Lovecast Inc. See NOTICE.
use super::*;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Comment {
    path: String,
    left: bool,
    line: u32,
    body: String,
    revision: String,
}

fn path(value: &Value) -> Result<&str, &'static str> {
    value
        .as_str()
        .filter(|s| {
            !s.is_empty()
                && s.len() <= 4096
                && !s.chars().any(char::is_control)
                && !s.split('/').any(|part| matches!(part, "" | "." | ".."))
        })
        .ok_or(RELOAD)
}

// GitLab wants both coordinates for unchanged lines, only one on an
// insertion/deletion. Do not attach a note beyond a complete, matching hunk.
fn coordinates(
    diff: &str,
    left: bool,
    line: u32,
) -> Result<(Option<u32>, Option<u32>), &'static str> {
    if line == 0 || line > i32::MAX as u32 {
        return Err(RELOAD);
    }
    let header =
        regex::Regex::new(r"^@@ -(\d+)(?:,(\d+))? \+(\d+)(?:,(\d+))? @@").map_err(|_| RELOAD)?;
    let mut found = None;
    let mut position = None;
    let mut remaining = (0u32, 0u32);
    for row in diff.lines() {
        if let Some(h) = header.captures(row) {
            if remaining != (0, 0) {
                return Err(RELOAD);
            }
            let get = |index| {
                h.get(index)
                    .map_or(Ok(1), |m| m.as_str().parse::<u32>().map_err(|_| RELOAD))
            };
            position = Some((get(1)?, get(3)?));
            remaining = (get(2)?, get(4)?);
            continue;
        }
        if row.starts_with('\\') {
            continue;
        }
        let Some((old, new)) = position else {
            return Err(RELOAD);
        };
        let prefix = row.as_bytes().first().ok_or(RELOAD)?;
        let (has_old, has_new) = match prefix {
            b' ' => (true, true),
            b'-' => (true, false),
            b'+' => (false, true),
            _ => return Err(RELOAD),
        };
        if (has_old && old == 0) || (has_new && new == 0) {
            return Err(RELOAD);
        }
        if (if left {
            has_old && old == line
        } else {
            has_new && new == line
        }) && found
            .replace((has_old.then_some(old), has_new.then_some(new)))
            .is_some()
        {
            return Err(RELOAD);
        }
        remaining.0 = remaining.0.checked_sub(has_old as u32).ok_or(RELOAD)?;
        remaining.1 = remaining.1.checked_sub(has_new as u32).ok_or(RELOAD)?;
        position = Some((
            old.checked_add(has_old as u32).ok_or(RELOAD)?,
            new.checked_add(has_new as u32).ok_or(RELOAD)?,
        ));
    }
    if remaining != (0, 0) {
        return Err(RELOAD);
    }
    found.ok_or(RELOAD)
}

struct Page {
    files: Vec<Value>,
    viewer: Value,
    mr: Value,
    more: bool,
    signature: String,
}
async fn load(project: &Project, t: &Target, page: u32) -> Result<Page, &'static str> {
    let raw = read(&format!(
        "{}/diffs?per_page={LIMIT}&page={page}",
        project.item
    ))
    .await?;
    let list = raw.as_array().filter(|a| a.len() <= LIMIT).ok_or(RELOAD)?;
    let (mr, viewer) = current(project, t).await?;
    let refs = &mr["diff_refs"];
    if refs["head_sha"].as_str() != t.head_sha.as_deref()
        || ["base_sha", "start_sha"]
            .iter()
            .any(|key| !refs[*key].as_str().is_some_and(valid_id))
    {
        return Err(RELOAD);
    }
    let signature = fingerprint(t, &mr, &viewer, &Value::Null)?;
    let mut files = Vec::new();
    for f in list {
        let Some(diff) = f["diff"].as_str() else {
            continue;
        };
        if diff.is_empty()
            || f["too_large"] == true
            || f["binary"] == true
            || f["collapsed"] == true
        {
            continue;
        }
        let path_new = path(&f["new_path"])?;
        let path_old = path(&f["old_path"])?;
        if files.iter().any(|other: &Value| other["path"] == path_new) {
            return Err(RELOAD);
        }
        files.push(json!({"path":path_new,"oldPath":path_old,"patch":diff,"revision":fingerprint(t,&mr,&viewer,f)?}));
    }
    Ok(Page {
        files,
        viewer,
        mr,
        signature,
        more: list.len() == LIMIT && page < LAST,
    })
}

#[tauri::command]
pub async fn repo_gitlab_review_files<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    target: Target,
    page: u32,
) -> Result<Value, String> {
    let project = mr_scope(&webview, &target, page).await?;
    let snapshot = load(&project, &target, page).await?;
    if mr_scope(&webview, &target, page).await? != project {
        return Err(RELOAD.into());
    }
    Ok(json!({"files":snapshot.files,"revision":snapshot.signature,"more":snapshot.more}))
}

fn position(snapshot: &Page, c: &Comment) -> Result<Value, &'static str> {
    let file = snapshot
        .files
        .iter()
        .find(|f| f["path"] == c.path && f["revision"] == c.revision)
        .ok_or(RELOAD)?;
    let (old, new) = coordinates(file["patch"].as_str().ok_or(RELOAD)?, c.left, c.line)?;
    let refs = &snapshot.mr["diff_refs"];
    let mut pos = json!({"position_type":"text","old_path":file["oldPath"],"new_path":file["path"],
        "base_sha":refs["base_sha"],"start_sha":refs["start_sha"],"head_sha":refs["head_sha"]});
    if let Some(n) = old {
        pos["old_line"] = json!(n);
    }
    if let Some(n) = new {
        pos["new_line"] = json!(n);
    }
    Ok(pos)
}

#[tauri::command]
pub async fn repo_gitlab_line_comment<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    target: Target,
    page: u32,
    comment: Comment,
) -> Result<Value, String> {
    validate_body(&comment.body)?;
    let project = mr_scope(&webview, &target, page).await?;
    let _guard = CheckoutWrite::acquire(&project.root)?;
    let snapshot = load(&project, &target, page).await?;
    let pos = position(&snapshot, &comment)?;
    if mr_scope(&webview, &target, page).await? != project {
        return Err(RELOAD.into());
    }
    // glab bracketed fields are ambiguous. Send a nested JSON position via
    // stdin so neither the note text nor file path enters the process list.
    let response = send(
        "POST",
        &format!("{}/discussions", project.item),
        &json!({"body":comment.body,"position":pos}),
    )
    .await?;
    let note = &response["notes"][0];
    if !response["id"].as_str().is_some_and(valid_id)
        || note["id"].as_u64().is_none_or(|id| id == 0)
        || note["noteable_id"] != snapshot.mr["id"]
        || note["noteable_type"] != "MergeRequest"
        || note["author"]["id"] != snapshot.viewer["id"]
        || note["body"] != comment.body
        || [
            "new_path",
            "old_path",
            "base_sha",
            "start_sha",
            "head_sha",
            "new_line",
            "old_line",
            "position_type",
        ]
        .iter()
        .any(|k| note["position"][*k] != pos[*k])
    {
        return Err(UNKNOWN.into());
    }
    Ok(json!({"id":note["id"].to_string(),"threadId":response["id"]}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn added_removed_context_and_no_newline_markers_use_exact_sides() {
        let patch="@@ -2,2 +2,3 @@\n-old\n+new\n+extra\n context\n\\ No newline at end of file\n@@ -7 +8 @@\n same\n";
        assert_eq!(coordinates(patch, true, 2), Ok((Some(2), None)));
        assert_eq!(coordinates(patch, false, 2), Ok((None, Some(2))));
        assert_eq!(coordinates(patch, false, 4), Ok((Some(3), Some(4))));
        assert_eq!(coordinates(patch, true, 7), Ok((Some(7), Some(8))));
        assert!(coordinates(patch, false, 7).is_err());
        assert!(coordinates("@@ -2,2 +2,2 @@\n a", false, 2).is_err());
        assert!(coordinates("@@ -1 +1 @@\n a\n@@ -1 +1 @@\n a\n", true, 1).is_err());
        assert!(path(&json!("../outside")).is_err());
    }
}
