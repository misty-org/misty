//! Orca worker-worktree-creation and worker-start-authority. MIT © 2026 Lovecast Inc.
//! The tool request names a linked repo and a local branch. These selectors
//! never grant access by themselves. A matching pending approval is consumed once.
use super::tool_policy::RunFacts;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, PoisonError};

pub(crate) const INVALID:&str="Choose a linked local repository and a short local branch name for a detached worker. A different repository requires a top-level worktree.";
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Selection {
    pub(crate) repo: Option<String>,
    pub(crate) branch: String,
    placement: String,
}

fn plain_path(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 255
        && !value.contains("..")
        && value.split('/').all(|part| {
            !part.is_empty()
                && !part.starts_with(['.', '-'])
                && !part.ends_with('.')
                && !part.ends_with(".lock")
                && part
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
        })
}

fn repo_key(value: &str) -> bool {
    plain_path(value)
        && value == value.to_ascii_lowercase()
        && !value.ends_with(".git")
        && match value.split_once('/') {
            Some(("github.com", path)) => path.matches('/').count() == 1,
            Some(("gitlab.com", path)) => path.contains('/'),
            _ => false,
        }
}

impl Selection {
    fn parse(value: &Value, keys: [&str; 3]) -> Result<Option<Self>, &'static str> {
        let [worktree, repo, branch] = keys;
        if value.get(repo).is_none() && value.get(branch).is_none() {
            return Ok(None);
        }
        let placement = value[worktree].as_str().ok_or(INVALID)?;
        let branch = value[branch].as_str().ok_or(INVALID)?;
        if !matches!(placement, "new-child" | "new-top-level")
            || !plain_path(branch)
            || branch == "HEAD"
            || branch.starts_with("refs/")
        {
            return Err(INVALID);
        }
        let repo = match value.get(repo) {
            None => None,
            Some(Value::String(key)) if placement == "new-top-level" && repo_key(key) => {
                Some(key.to_owned())
            }
            _ => return Err(INVALID),
        };
        Ok(Some(Self {
            repo,
            branch: branch.into(),
            placement: placement.into(),
        }))
    }
    pub(crate) fn requested(value: &Value) -> Result<Option<Self>, &'static str> {
        Self::parse(value, ["worktree", "repo", "baseBranch"])
    }
    pub(crate) fn launched(value: &Value) -> Result<Option<Self>, &'static str> {
        Self::parse(
            value,
            ["worker_worktree", "worker_repo", "worker_base_branch"],
        )
    }
    pub(super) fn prompt(&self) -> String {
        let repo = self.repo.as_deref().unwrap_or("the current repository");
        format!("Start a supervised worker from branch {} in {}? It can read the selected code and return results to this conversation. A separate local checkout will remain.",self.branch,repo)
    }
}

struct Grant {
    run: String,
    account: String,
    engine: Option<String>,
    target: Selection,
}
static GRANTS: LazyLock<Mutex<HashMap<String, Grant>>> = LazyLock::new(Default::default);
pub(super) struct Pending(String);
impl Drop for Pending {
    fn drop(&mut self) {
        GRANTS
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&self.0);
    }
}

// Created by the native tool host after tool_gate admits the reviewed call.
// Cancellation, expiry, renderer failure and a normal reply all drop it.
pub(super) fn pending(id: &str, facts: &RunFacts, name: &str, input: &Value) -> Option<Pending> {
    if name != "agent.orchestration"
        || !matches!(input["action"].as_str(), Some("worker-start" | "dispatch"))
        || !facts.parent_run_id.is_empty()
        || facts.run_id.is_empty()
        || facts.account.is_empty()
    {
        return None;
    }
    let target = Selection::requested(input).ok()??;
    let engine = match input.get("engine") {
        None => None,
        Some(v) => Some(v.as_str()?.to_owned()),
    };
    GRANTS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(
            id.into(),
            Grant {
                run: facts.run_id.clone(),
                account: facts.account.clone(),
                engine,
                target,
            },
        );
    Some(Pending(id.into()))
}

#[cfg(desktop)]
pub(crate) fn consume(
    parent_id: &str,
    account: &str,
    parent_engine: &str,
    engine: &str,
    target: &Selection,
) -> bool {
    let mut grants = GRANTS.lock().unwrap_or_else(PoisonError::into_inner);
    let id = grants.iter().find_map(|(id, g)| {
        (g.run == parent_id
            && g.account == account
            && g.engine.as_deref().unwrap_or(parent_engine) == engine
            && &g.target == target)
            .then(|| id.clone())
    });
    id.and_then(|id| grants.remove(&id)).is_some()
}

#[cfg(all(test, desktop))]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn only_local_branches_and_linked_keys_are_selectors() {
        let mut task = json!({"worktree":"new-top-level","baseBranch":"release/test-2","repo":"gitlab.com/team/sub/app"});
        assert!(Selection::requested(&task).unwrap().is_some());
        for bad in [
            "",
            "..",
            "a/../b",
            "/etc",
            "--flag",
            "topic.lock",
            "foo/.git",
            "HEAD",
            "refs/tags/test",
            "x@{1}",
            "b~2",
            "main\n",
        ] {
            task["baseBranch"] = json!(bad);
            assert!(Selection::requested(&task).is_err());
        }
        task["baseBranch"] = json!("trunk");
        for bad in [
            "https://github.com/acme/app",
            "github.com/acme/name.git",
            "github.com/acme/repo/other",
            "gitlab.com/a/../b",
            "gitlab.com/-a/b",
            "github.com/Test/app",
            "user@github.com/acme/app",
        ] {
            task["repo"] = json!(bad);
            assert!(Selection::requested(&task).is_err());
        }
        task["repo"] = json!("github.com/team/app");
        task["worktree"] = json!("new-child");
        assert!(Selection::requested(&task).is_err());
        task["worktree"] = json!("new-top-level");
        task.as_object_mut().unwrap().remove("baseBranch");
        assert!(Selection::requested(&task).is_err());
    }
    #[test]
    fn a_review_only_covers_one_launch_before_the_tool_returns() {
        let facts = RunFacts {
            run_id: "run-selector".into(),
            account: "owner".into(),
            ..Default::default()
        };
        let input = json!({"action":"worker-start","worktree":"new-top-level","engine":"claude","repo":"github.com/acme/app","baseBranch":"trunk"});
        let target = Selection::requested(&input).unwrap().unwrap();
        let take = || consume(&facts.run_id, "owner", "codex", "claude", &target);
        let grant = pending("review", &facts, "agent.orchestration", &input).unwrap();
        assert!(!consume(&facts.run_id, "other", "codex", "claude", &target));
        assert!(!consume(&facts.run_id, "owner", "codex", "codex", &target));
        assert!(!consume(
            &facts.run_id,
            "owner",
            "codex",
            "claude",
            &Selection {
                branch: "dev".into(),
                ..target.clone()
            }
        ));
        assert!(take());
        assert!(!take());
        drop(grant);
        drop(pending("cancel", &facts, "agent.orchestration", &input));
        assert!(!take());
    }
}
