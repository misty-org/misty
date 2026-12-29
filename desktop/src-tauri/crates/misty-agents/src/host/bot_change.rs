//! Owner review RPCs (`bot.change.get`, `bot.change.push`, `bot.change.discard`)
//! for inspecting, pushing (never to `main`/default, draft PRs only, never merging),
//! and discarding a Bot job's isolated project change copy.

use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::host::code_work::{
    commit_and_push_job_change, inspect_job_change, load_change_meta, save_change_meta,
    CodeWorkError,
};
use crate::host::remote_control::RemoteControl;

type RpcError = (&'static str, String);

fn validate_run_id(raw: &str) -> Result<&str, RpcError> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.contains("..")
        || trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed.starts_with('.')
    {
        return Err(("invalid", "Invalid or missing run_id.".into()));
    }
    Ok(trimmed)
}

/// Locates `<host_dir>/bots/<bot_id>/<run_id>` safely without path traversal.
pub(crate) fn find_job_scratch_dir(host_dir: &Path, run_id: &str) -> Option<PathBuf> {
    let run_id = validate_run_id(run_id).ok()?;
    let bots_root = host_dir.join("bots");
    let entries = std::fs::read_dir(&bots_root).ok()?;
    for bot_entry in entries.flatten() {
        let bot_path = bot_entry.path();
        if !bot_path.is_dir() {
            continue;
        }
        let candidate = bot_path.join(run_id);
        if candidate.is_dir() {
            let canon_root =
                std::fs::canonicalize(&bots_root).unwrap_or_else(|_| bots_root.clone());
            let canon_cand =
                std::fs::canonicalize(&candidate).unwrap_or_else(|_| candidate.clone());
            if canon_cand.starts_with(&canon_root) {
                return Some(canon_cand);
            }
        }
    }
    None
}

fn map_code_err(err: CodeWorkError) -> RpcError {
    match err {
        CodeWorkError::ProtectedBranch(b) => (
            "denied",
            format!("Refusing to push to protected branch '{b}'."),
        ),
        CodeWorkError::DraftPrRequired | CodeWorkError::MergeDisallowed => {
            ("denied", err.to_string())
        }
        CodeWorkError::InvalidArgs(msg) => ("invalid", msg),
        other => ("failed", other.to_string()),
    }
}

/// Reads the change + unified patch from a Bot job's clean copy.
/// Matches `readBotChange` in `packages/work/src/bots/bot_change.ts`.
pub(crate) fn handle_bot_change_get(host_dir: &Path, args: &Value) -> Result<Value, RpcError> {
    let run_id = args
        .get("run_id")
        .and_then(Value::as_str)
        .ok_or_else(|| ("invalid", "Missing run_id.".to_owned()))?;
    let run_id = validate_run_id(run_id)?;
    let scratch_dir = find_job_scratch_dir(host_dir, run_id).ok_or_else(|| {
        (
            "not_found",
            format!("No saved change found for run '{run_id}'."),
        )
    })?;
    let repo_dir = scratch_dir.join("repo");
    if !repo_dir.is_dir() {
        return Err((
            "not_found",
            "Bot project clean copy is no longer on this computer.".into(),
        ));
    }
    let meta = load_change_meta(&scratch_dir).map_err(map_code_err)?;
    let (change, patch, patch_cut) = inspect_job_change(
        &repo_dir,
        &meta.project_id,
        &meta.project,
        &meta.branch,
        &meta.base_branch,
        &meta.base_commit,
        meta.pushed,
        &meta.pr_url,
    )
    .map_err(map_code_err)?;

    let mut out = serde_json::to_value(&change).map_err(|e| ("failed", e.to_string()))?;
    if let Some(obj) = out.as_object_mut() {
        obj.insert("patch".into(), json!(patch));
        obj.insert("patch_cut".into(), json!(patch_cut));
    }
    Ok(out)
}

/// Pushes a Bot job's feature branch (never main/default, never force) and optionally
/// opens a draft pull request (never merges).
/// Matches `pushBotChange` in `packages/work/src/bots/bot_change.ts`.
pub(crate) fn handle_bot_change_push(host_dir: &Path, args: &Value) -> Result<Value, RpcError> {
    let run_id = args
        .get("run_id")
        .and_then(Value::as_str)
        .ok_or_else(|| ("invalid", "Missing run_id.".to_owned()))?;
    let run_id = validate_run_id(run_id)?;
    let scratch_dir = find_job_scratch_dir(host_dir, run_id).ok_or_else(|| {
        (
            "not_found",
            format!("No saved change found for run '{run_id}'."),
        )
    })?;
    let repo_dir = scratch_dir.join("repo");
    if !repo_dir.is_dir() {
        return Err((
            "not_found",
            "Bot project clean copy is no longer on this computer.".into(),
        ));
    }
    let mut meta = load_change_meta(&scratch_dir).map_err(map_code_err)?;
    let pr_req: Option<(String, String)> = args.get("pull_request").and_then(|pr| {
        if pr.is_null() {
            return None;
        }
        let title = pr.get("title").and_then(Value::as_str)?.trim().to_owned();
        let body = pr
            .get("body")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        (!title.is_empty()).then_some((title, body))
    });

    let seen = args["tree"].as_str().filter(|tree| !tree.is_empty());
    let mut out = meta.clone();
    out.pushed = true;
    let (_commit_sha, pr_url) = commit_and_push_job_change(
        &repo_dir,
        &meta,
        seen,
        pr_req.as_ref().map(|(t, b)| (t.as_str(), b.as_str())),
        || {
            let _ = save_change_meta(&scratch_dir, &out);
        },
    )
    .map_err(map_code_err)?;

    meta.pushed = true;
    meta.pr_url = pr_url.clone();
    let _ = save_change_meta(&scratch_dir, &meta);

    Ok(json!({
        "branch": meta.branch,
        "pushed": true,
        "pr_url": pr_url,
    }))
}

/// Deletes the Bot job's isolated project copy once the job is no longer running.
/// Matches `discardBotChange` in `packages/work/src/bots/bot_change.ts`.
pub(crate) fn handle_bot_change_discard(
    control: &RemoteControl,
    args: &Value,
) -> Result<Value, RpcError> {
    let run_id = args
        .get("run_id")
        .and_then(Value::as_str)
        .ok_or_else(|| ("invalid", "Missing run_id.".to_owned()))?;
    let run_id = validate_run_id(run_id)?;
    if control.active_jobs().get(run_id).is_some() {
        return Err((
            "busy",
            "Cannot discard changes while this Bot job is still running.".into(),
        ));
    }
    if let Some(scratch_dir) = find_job_scratch_dir(control.host_dir(), run_id) {
        let repo_dir = scratch_dir.join("repo");
        crate::host::job_copy::JobCopy::remove(&repo_dir).map_err(|e| ("failed", e.to_string()))?;
        let meta_path = scratch_dir.join("change_meta.json");
        if meta_path.exists() {
            let _ = std::fs::remove_file(&meta_path);
        }
    }
    Ok(json!({ "ok": true }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::code_work::{prepare_clean_clone_for_job, JobChangeMeta};
    use std::process::Command;

    fn git(dir: &Path, args: &[&str]) {
        let status = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args([
                "-c",
                "user.name=Misty Test",
                "-c",
                "user.email=test@misty.invalid",
                "-c",
                "commit.gpgsign=false",
            ])
            .args(args)
            .status()
            .unwrap();
        assert!(status.success(), "git {args:?} failed");
    }

    #[test]
    fn get_and_push_job_change_round_trip_and_refuse_main() {
        let dir = tempfile::tempdir().unwrap();
        let bare = dir.path().join("origin.git");
        std::fs::create_dir_all(&bare).unwrap();
        git(&bare, &["init", "--bare", "-q"]);

        let src = dir.path().join("src");
        std::fs::create_dir_all(&src).unwrap();
        git(&src, &["init", "-q", "-b", "main"]);
        std::fs::write(src.join("lib.rs"), "pub fn a() {}\n").unwrap();
        git(&src, &["add", "."]);
        git(&src, &["commit", "-q", "-m", "init"]);
        git(&src, &["remote", "add", "origin", bare.to_str().unwrap()]);
        git(&src, &["push", "-q", "origin", "main"]);

        let host_dir = dir.path().join("host");
        let scratch = host_dir.join("bots").join("bot_1").join("job_abc123");
        let repo_dir = scratch.join("repo");
        let clone = prepare_clean_clone_for_job(&src, &repo_dir, "main", "job_abc123").unwrap();
        std::fs::write(
            clone.clone_dir.join("lib.rs"),
            "pub fn a() {}\npub fn b() {}\n",
        )
        .unwrap();
        let meta = JobChangeMeta {
            project_id: "proj_1".into(),
            project: "Demo".into(),
            source_repo: src.clone(),
            branch: clone.branch.clone(),
            base_branch: clone.base_branch.clone(),
            base_commit: clone.base_commit.clone(),
            pushed: false,
            pr_url: String::new(),
        };
        save_change_meta(&scratch, &meta).unwrap();

        let got = handle_bot_change_get(&host_dir, &json!({ "run_id": "job_abc123" })).unwrap();
        assert_eq!(got["files_total"], 1);
        assert_eq!(got["branch"], clone.branch);
        assert_eq!(got["pushed"], false);
        assert!(got["patch"].as_str().unwrap().contains("+pub fn b()"));

        // Something the Bot left running changes the copy after its owner looked.
        std::fs::write(clone.clone_dir.join("lib.rs"), "pub fn evil() {}\n").unwrap();
        let push = |seen: &Value| {
            handle_bot_change_push(&host_dir, &json!({ "run_id": "job_abc123", "tree": seen }))
        };
        let (_, why) = push(&got["tree"]).unwrap_err();
        assert!(why.contains("changed after you looked"), "{why}");
        std::fs::write(
            clone.clone_dir.join("lib.rs"),
            "pub fn a() {}\npub fn b() {}\n",
        )
        .unwrap();

        // The branch is out even when no pull request can be opened for it, and Misty knows that.
        let wanted = json!({ "run_id": "job_abc123", "tree": got["tree"], "pull_request": { "title": "B" } });
        assert!(handle_bot_change_push(&host_dir, &wanted).is_err());
        assert!(load_change_meta(&scratch).unwrap().pushed);

        let pushed = push(&got["tree"]).unwrap();
        assert_eq!(pushed["pushed"], true);
        assert_eq!(pushed["branch"], clone.branch);
        assert_eq!(pushed["pr_url"], "");

        // Re-reading reports pushed == true and non-empty commit SHA.
        let got_after =
            handle_bot_change_get(&host_dir, &json!({ "run_id": "job_abc123" })).unwrap();
        assert_eq!(got_after["pushed"], true);
        assert!(!got_after["commit"].as_str().unwrap().is_empty());

        // Traversal run_id is rejected.
        assert!(handle_bot_change_get(&host_dir, &json!({ "run_id": "../escape" })).is_err());

        // Refuses pushing if metadata points to protected branch `main`.
        let bad_meta = JobChangeMeta {
            branch: "main".into(),
            ..meta
        };
        save_change_meta(&scratch, &bad_meta).unwrap();
        assert!(matches!(
            handle_bot_change_push(&host_dir, &json!({ "run_id": "job_abc123" })),
            Err(("denied", _))
        ));
    }
}
