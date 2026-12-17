// Orca src/main/github/client/create/add-pr-review-comment.ts adapted to the
// verified Misty checkout. Copyright (c) 2026 Lovecast Inc. MIT, see NOTICE.
use super::{write_file, Page, Target, CHANGED};
use crate::repository::{forge::augmented_cli_path, threads::github_slug};
use serde::Deserialize;
use serde_json::{json, Value};
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

const UNCONFIRMED: &str =
    "GitHub did not confirm this comment. Check the discussion before trying again.";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Comment {
    viewer: String,
    base_sha: String,
    path: String,
    line: u32,
    start_line: Option<u32>,
    left: bool,
    body: String,
}

fn payload(target: &Target, page: &Page, comment: &Comment) -> Result<Value, String> {
    if comment.viewer != page.viewer
        || comment.base_sha != page.base_sha
        || !page.files.contains_key(&comment.path)
    {
        return Err(CHANGED.into());
    }
    if comment.body.trim().is_empty() || comment.body.len() > 60_000 || comment.body.contains('\0')
    {
        return Err("Enter a comment of up to 60 KB.".into());
    }
    let start = comment.start_line.unwrap_or(comment.line);
    if start == 0 || start > comment.line || comment.line > i32::MAX as u32 {
        return Err("Select a valid line range in the diff.".into());
    }
    let side = if comment.left { "LEFT" } else { "RIGHT" };
    let mut input = json!({
        "body":comment.body, "commit_id":target.head_sha, "path":comment.path,
        "line":comment.line, "side":side,
    });
    if start != comment.line {
        input["start_line"] = json!(start);
        input["start_side"] = json!(side);
    }
    Ok(input)
}

fn parse_response(result: &Value, input: &Value) -> Result<String, String> {
    if result["commit_id"] != input["commit_id"]
        || result["path"] != input["path"]
        || result["line"] != input["line"]
        || result["side"] != input["side"]
        || result["start_line"] != input["start_line"]
        || !result["errors"].is_null()
    {
        return Err(UNCONFIRMED.into());
    }
    result["id"]
        .as_u64()
        .filter(|id| *id > 0)
        .map(|id| id.to_string())
        .ok_or_else(|| UNCONFIRMED.into())
}

fn post(root: &Path, target: &Target, page: &Page, comment: &Comment) -> Result<String, String> {
    let input = payload(target, page, comment)?;
    let slug = github_slug(target)?;
    let endpoint = format!("repos/{slug}/pulls/{}/comments", target.number);
    // Use stdin as in Orca. Neither the body nor the file path belongs in a
    // process listing, and @, braces and command-like strings stay literal.
    let mut child = Command::new("gh")
        .args([
            "api",
            "--hostname",
            "github.com",
            "-X",
            "POST",
            &endpoint,
            "-H",
            "Content-Type: application/json; charset=utf-8",
            "--input",
            "-",
        ])
        .current_dir(root)
        .env("PATH", augmented_cli_path())
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GH_PROMPT_DISABLED", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "Couldn't start the GitHub CLI.")?;
    let sent = child
        .stdin
        .take()
        .is_some_and(|mut stdin| stdin.write_all(input.to_string().as_bytes()).is_ok());
    let output = child.wait_with_output().map_err(|_| UNCONFIRMED)?;
    if !sent || !output.status.success() {
        return Err(UNCONFIRMED.into());
    }
    let data = serde_json::from_slice(&output.stdout).map_err(|_| UNCONFIRMED)?;
    parse_response(&data, &input)
}

#[tauri::command]
pub async fn repo_pr_line_comment<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    folder: String,
    target: Target,
    comment: Comment,
) -> Result<String, String> {
    write_file(webview, folder, target, move |root, target, page| {
        post(root, target, page, &comment)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> (Target, Page, Comment) {
        let path = "a b/f.ts";
        let target = Target {
            number: 2,
            head_sha: "ab".repeat(20),
            url: "https://github.com/owner/pull/pull/2".into(),
            cursor: None,
        };
        let page = Page {
            viewer: "me".into(),
            base_sha: "bc".repeat(20),
            pull_request_id: "PR_2".into(),
            remaining: 90,
            next: None,
            files: [(path.into(), false)].into(),
        };
        let comment = Comment {
            viewer: "me".into(),
            base_sha: page.base_sha.clone(),
            path: path.into(),
            line: 17,
            start_line: Some(12),
            left: false,
            body: "@file\n--help {repo}".into(),
        };
        (target, page, comment)
    }

    #[test]
    fn posts_a_literal_review_on_the_selected_revision_and_side() {
        let (target, page, mut comment) = fixture();
        assert_eq!(github_slug(&target).unwrap(), "owner/pull");
        let input = payload(&target, &page, &comment).unwrap();
        assert_eq!(
            input,
            json!({"commit_id":target.head_sha,"path":"a b/f.ts","body":"@file\n--help {repo}","side":"RIGHT","start_side":"RIGHT","start_line":12,"line":17})
        );
        let mut result = input.clone();
        assert!(parse_response(&result, &input).is_err());
        result["id"] = json!(1024);
        assert_eq!(parse_response(&result, &input).unwrap(), "1024");
        result["commit_id"] = json!("moved");
        assert!(parse_response(&result, &input).is_err());
        comment.left = true;
        comment.start_line = None;
        let input = payload(&target, &page, &comment).unwrap();
        assert_eq!(input["side"], "LEFT");
        assert!(input.get("start_side").is_none());
        assert!(input.get("start_line").is_none());
    }

    #[test]
    fn refuses_unknown_paths_stale_viewers_invalid_ranges_and_empty_comments() {
        let (target, page, mut comment) = fixture();
        for start in [0, 18] {
            comment.start_line = Some(start);
            assert!(payload(&target, &page, &comment).is_err());
        }
        comment.start_line = None;
        comment.viewer = "different".into();
        assert!(payload(&target, &page, &comment).is_err());
        comment.viewer = "me".into();
        comment.path = "other".into();
        assert!(payload(&target, &page, &comment).is_err());
        comment.path = "a b/f.ts".into();
        for body in [" ".to_owned(), "x".repeat(60001), "a\0b".into()] {
            comment.body = body;
            assert!(payload(&target, &page, &comment).is_err());
        }
    }
}
