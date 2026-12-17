// Merge preferences and reviewed head pinning adapted from Orca's
// repository-merge-metadata.ts and merge-pr.ts. MIT, see NOTICE.
use super::forge::{detect_forge, run_cli, validate_folder};
use super::write_guard::CheckoutWrite;
use crate::project::person_window;
use serde_json::Value;
use std::path::Path;

pub(super) fn github_checkout(folder: &str) -> Result<&Path, String> {
    let cwd = validate_folder(folder)?;
    if !cwd.is_absolute()
        || !cwd.ancestors().any(|p| p.join(".git").exists())
        || detect_forge(cwd) != "github"
    {
        return Err("Open a local GitHub checkout to review this pull request.".into());
    }
    Ok(cwd)
}

#[tauri::command]
pub async fn repo_pr_merge_options(
    webview: tauri::Webview,
    folder: String,
) -> Result<Value, String> {
    person_window(&webview)?;
    tokio::task::spawn_blocking(move || {
        let cwd = github_checkout(&folder)?;
        // Resolve the repo and host in exactly the same checkout as pr list/merge.
        let raw = run_cli("gh", &["repo","view","--json",
            "viewerDefaultMergeMethod,mergeCommitAllowed,squashMergeAllowed,rebaseMergeAllowed,viewerPermission"], cwd)?;
        serde_json::from_str(&raw).map_err(|_| "Couldn't read merge preferences.".to_owned())
    }).await.map_err(|e| e.to_string())?
}

// Only a verified, explicit non-github.com origin may use the legacy
// enterprise path. Never let gh infer a different repository from defaults.
pub(super) fn enterprise_key(cwd: &Path) -> Result<String, String> {
    let key = git2::Repository::open(cwd)
        .ok()
        .and_then(|repo| {
            let remote = repo.find_remote("origin").ok()?;
            super::remote::remote_key(remote.url()?)
        })
        .ok_or("Review this repository's origin before merging.")?;
    let valid = key.split('/').count() == 3
        && key.split('/').all(|part| {
            !part.is_empty()
                && !part.starts_with(['.', '-'])
                && !part.ends_with('.')
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
        });
    if !valid || key.starts_with("github.com/") || detect_forge(cwd) != "github" {
        return Err("The repository changed. Refresh the pull request.".into());
    }
    Ok(key)
}

fn transition_args<'a>(number: &'a str, action: &str) -> Result<Vec<&'a str>, String> {
    Ok(match action {
        "ready" => vec!["pr", "ready", number],
        "draft" => vec!["pr", "ready", number, "--undo"],
        "close" => vec!["pr", "close", number],
        "reopen" => vec!["pr", "reopen", number],
        "disable-auto" => vec!["pr", "merge", number, "--disable-auto"],
        _ => return Err("Unknown pull request action.".into()),
    })
}

#[tauri::command]
pub async fn repo_pr_transition(
    webview: tauri::Webview,
    folder: String,
    number: u64,
    action: String,
) -> Result<String, String> {
    person_window(&webview)?;
    if action == "disable-auto" {
        use super::forge::tracker::stacks::{single, SingleAction};
        if let Some(receipt) = single(
            &webview,
            None,
            &folder,
            number,
            SingleAction::DisableAuto,
            None,
        )
        .await?
        {
            return Ok(receipt);
        }
    }
    tokio::task::spawn_blocking(move || {
        let cwd = github_checkout(&folder)?;
        let _write = CheckoutWrite::acquire(cwd)?;
        let number = number.to_string();
        let mut args = transition_args(&number, &action)?;
        let key;
        if action == "disable-auto" {
            key = enterprise_key(cwd)?;
            args.extend(["--repo", &key]);
        }
        run_cli("gh", &args, cwd)
    })
    .await
    .map_err(|e| e.to_string())?
}

pub(super) fn merge_args<'a>(
    number: &'a str,
    auto: bool,
    method: Option<&str>,
    head: Option<&'a str>,
) -> Result<Vec<&'a str>, String> {
    let flag = match method.unwrap_or("squash") {
        "squash" => "--squash",
        "merge" => "--merge",
        "rebase" => "--rebase",
        _ => return Err("Unknown merge method.".into()),
    };
    let mut args = vec!["pr", "merge", number, flag];
    if auto {
        args.push("--auto");
    }
    if let Some(sha) = head {
        if !matches!(sha.len(), 40 | 64) || !sha.bytes().all(|x| x.is_ascii_hexdigit()) {
            return Err("Refresh the pull request to verify its latest commit.".into());
        }
        args.extend(["--match-head-commit", sha]);
    } else if method.is_some() {
        return Err("Review the latest commit before merging.".into());
    }
    Ok(args)
}

#[cfg(test)]
mod tests {
    #[test]
    fn ordinary_legacy_gh_actions_require_an_explicit_enterprise_origin() {
        let temp = tempfile::tempdir().unwrap();
        let repo = git2::Repository::init(temp.path()).unwrap();
        assert!(super::enterprise_key(temp.path()).is_err());
        repo.remote("origin", "git@github.com:owner/project.git")
            .unwrap();
        assert!(super::enterprise_key(temp.path()).is_err());
        repo.remote_set_url("origin", "https://git.example.test/owner/project.git")
            .unwrap();
        assert_eq!(
            super::enterprise_key(temp.path()).unwrap(),
            "git.example.test/owner/project"
        );
    }

    use super::*;
    #[test]
    fn preserves_existing_merges_and_pins_reviewed_head() {
        let sha = "9eeb0dbd".repeat(5);
        assert_eq!(
            merge_args("23", false, None, None).unwrap(),
            ["pr", "merge", "23", "--squash"]
        );
        for method in ["merge", "squash", "rebase"] {
            let flag = format!("--{method}");
            assert_eq!(
                merge_args("23", true, Some(method), Some(&sha)).unwrap(),
                [
                    "pr",
                    "merge",
                    "23",
                    flag.as_str(),
                    "--auto",
                    "--match-head-commit",
                    sha.as_str()
                ]
            );
        }
        assert!(merge_args("23", false, Some("--admin"), Some(&sha)).is_err());
        assert!(merge_args("23", false, Some("merge"), None).is_err());
        for bad in ["", "a", "--admin", &"z".repeat(40)] {
            assert!(merge_args("23", false, None, Some(bad)).is_err());
        }
    }
    #[test]
    fn fixed_transitions_never_delete_local_or_remote_branches() {
        assert_eq!(
            transition_args("1", "draft").unwrap(),
            ["pr", "ready", "1", "--undo"]
        );
        assert_eq!(transition_args("1", "close").unwrap(), ["pr", "close", "1"]);
        assert_eq!(
            transition_args("1", "disable-auto").unwrap(),
            ["pr", "merge", "1", "--disable-auto"]
        );
        assert!(transition_args("1", "--delete-branch").is_err());
    }
}
