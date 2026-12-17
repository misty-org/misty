use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use super::forge::{repo_pr_list, run_cli, validate_folder, ForgePullRequest};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrStackNode {
    pub branch: String,
    pub parent_branch: String,
    pub depth: u32,
    pub pr_number: Option<u64>,
    pub pr_title: Option<String>,
    pub pr_url: Option<String>,
    pub pr_state: Option<String>,
    pub ahead: u32,
    pub behind: u32,
    pub needs_restack: bool,
    pub is_current: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrStackEdge {
    pub from: String,
    pub to: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrStackGraph {
    pub base_branch: String,
    pub current_branch: String,
    pub nodes: Vec<PrStackNode>,
    pub edges: Vec<PrStackEdge>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrStackRestackResult {
    pub restacked: Vec<String>,
    pub skipped: Vec<String>,
    pub conflict_branch: Option<String>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrStackPushEntry {
    pub branch: String,
    pub ok: bool,
    pub detail: String,
}

fn ahead_behind(cwd: &std::path::Path, base: &str, head: &str) -> (u32, u32) {
    let range = format!("{base}...{head}");
    let Ok(out) = run_cli("git", &["rev-list", "--left-right", "--count", &range], cwd) else {
        return (0, 0);
    };
    let parts: Vec<&str> = out.split_whitespace().collect();
    if parts.len() == 2 {
        let behind = parts[0].parse::<u32>().unwrap_or(0);
        let ahead = parts[1].parse::<u32>().unwrap_or(0);
        (ahead, behind)
    } else {
        (0, 0)
    }
}

fn topological_order(nodes: &[PrStackNode], base_branch: &str) -> Vec<PrStackNode> {
    let mut by_parent: HashMap<String, Vec<PrStackNode>> = HashMap::new();
    for node in nodes {
        by_parent
            .entry(node.parent_branch.clone())
            .or_default()
            .push(node.clone());
    }
    let mut ordered = Vec::with_capacity(nodes.len());
    let mut visited = HashSet::new();
    let mut queue = std::collections::VecDeque::new();
    queue.push_back((base_branch.to_owned(), 0u32));

    while let Some((parent, depth)) = queue.pop_front() {
        if let Some(children) = by_parent.remove(&parent) {
            for mut child in children {
                if !visited.insert(child.branch.clone()) {
                    continue;
                }
                child.depth = depth;
                let branch = child.branch.clone();
                ordered.push(child);
                queue.push_back((branch, depth + 1));
            }
        }
    }
    for (_, remaining) in by_parent {
        for child in remaining {
            if visited.insert(child.branch.clone()) {
                ordered.push(child);
            }
        }
    }
    ordered
}

#[tauri::command]
pub async fn repo_pr_stack_graph(folder: String) -> Result<PrStackGraph, String> {
    let prs: Vec<ForgePullRequest> = repo_pr_list(folder.clone(), None).await.unwrap_or_default();

    tokio::task::spawn_blocking(move || {
        let cwd = validate_folder(&folder)?;
        let current_branch = run_cli("git", &["rev-parse", "--abbrev-ref", "HEAD"], cwd)
            .unwrap_or_default()
            .trim()
            .to_owned();
        let base_branch = run_cli(
            "git",
            &["symbolic-ref", "--short", "refs/remotes/origin/HEAD"],
            cwd,
        )
        .ok()
        .and_then(|s| s.trim().strip_prefix("origin/").map(str::to_owned))
        .unwrap_or_else(|| crate::config::known_names::DEFAULT_GIT_BRANCH.to_owned());

        let local_branches: Vec<String> = run_cli(
            "git",
            &["for-each-ref", "--format=%(refname:short)", "refs/heads"],
            cwd,
        )
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect();

        let local_set: HashSet<&str> = local_branches.iter().map(String::as_str).collect();
        let mut pr_by_head: HashMap<String, ForgePullRequest> = HashMap::new();
        for pr in prs {
            if !pr.head_ref.is_empty() {
                pr_by_head.insert(pr.head_ref.clone(), pr);
            }
        }

        let mut raw_nodes = Vec::new();
        let mut edges = Vec::new();
        let mut seen = HashSet::new();

        // First include all open PR branches
        for (head, pr) in &pr_by_head {
            if head == &base_branch {
                continue;
            }
            seen.insert(head.clone());
            let parent = if pr.base_ref.is_empty() {
                base_branch.clone()
            } else {
                pr.base_ref.clone()
            };
            let (ahead, behind) = if local_set.contains(head.as_str()) {
                ahead_behind(cwd, &parent, head)
            } else {
                (0, 0)
            };
            edges.push(PrStackEdge {
                from: parent.clone(),
                to: head.clone(),
            });
            raw_nodes.push(PrStackNode {
                branch: head.clone(),
                parent_branch: parent,
                depth: 0,
                pr_number: Some(pr.number),
                pr_title: Some(pr.title.clone()),
                pr_url: Some(pr.url.clone()),
                pr_state: Some(pr.state.clone()),
                ahead,
                behind,
                needs_restack: behind > 0,
                is_current: head == &current_branch,
            });
        }

        // Also include local feature branches not yet having a PR
        for branch in &local_branches {
            if branch == &base_branch || seen.contains(branch) {
                continue;
            }
            let (ahead, behind) = ahead_behind(cwd, &base_branch, branch);
            if ahead == 0 && branch != &current_branch {
                continue;
            }
            edges.push(PrStackEdge {
                from: base_branch.clone(),
                to: branch.clone(),
            });
            raw_nodes.push(PrStackNode {
                branch: branch.clone(),
                parent_branch: base_branch.clone(),
                depth: 0,
                pr_number: None,
                pr_title: None,
                pr_url: None,
                pr_state: None,
                ahead,
                behind,
                needs_restack: behind > 0,
                is_current: branch == &current_branch,
            });
        }

        let nodes = topological_order(&raw_nodes, &base_branch);
        Ok(PrStackGraph {
            base_branch,
            current_branch,
            nodes,
            edges,
        })
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn repo_pr_stack_restack(
    folder: String,
    base_branch: Option<String>,
) -> Result<PrStackRestackResult, String> {
    let graph = repo_pr_stack_graph(folder.clone()).await?;

    tokio::task::spawn_blocking(move || {
        let cwd = validate_folder(&folder)?;
        let status = run_cli("git", &["status", "--porcelain"], cwd)?;
        if !status.trim().is_empty() {
            return Err("Commit or stash uncommitted changes before restacking.".into());
        }

        let original_branch = graph.current_branch.clone();
        let root_base = base_branch
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&graph.base_branch);

        let mut restacked = Vec::new();
        let mut skipped = Vec::new();

        for node in &graph.nodes {
            if !node.needs_restack {
                skipped.push(node.branch.clone());
                continue;
            }
            let parent = if node.parent_branch.is_empty() {
                root_base
            } else {
                node.parent_branch.as_str()
            };
            if let Err(err) = run_cli("git", &["rebase", parent, &node.branch], cwd) {
                let _ = run_cli("git", &["rebase", "--abort"], cwd);
                if !original_branch.is_empty() && original_branch != "HEAD" {
                    let _ = run_cli("git", &["checkout", &original_branch], cwd);
                }
                return Ok(PrStackRestackResult {
                    restacked,
                    skipped,
                    conflict_branch: Some(node.branch.clone()),
                    message: format!("Rebase conflict on `{}`: {err}", node.branch),
                });
            }
            restacked.push(node.branch.clone());
        }

        if !original_branch.is_empty() && original_branch != "HEAD" {
            let _ = run_cli("git", &["checkout", &original_branch], cwd);
        }

        let message = if restacked.is_empty() {
            "Stack is already up to date.".to_owned()
        } else {
            format!("Restacked {} branch(es).", restacked.len())
        };
        Ok(PrStackRestackResult {
            restacked,
            skipped,
            conflict_branch: None,
            message,
        })
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn repo_pr_stack_push(
    folder: String,
    branches: Vec<String>,
    force_with_lease: Option<bool>,
) -> Result<Vec<PrStackPushEntry>, String> {
    tokio::task::spawn_blocking(move || {
        let cwd = validate_folder(&folder)?;
        let use_lease = force_with_lease.unwrap_or(true);
        let mut results = Vec::with_capacity(branches.len());

        for branch in branches {
            let clean = branch.trim();
            if clean.is_empty() || clean.starts_with('-') {
                results.push(PrStackPushEntry {
                    branch,
                    ok: false,
                    detail: "Invalid branch name.".into(),
                });
                continue;
            }
            let push_res = if use_lease {
                run_cli(
                    "git",
                    &["push", "--force-with-lease", "-u", "origin", clean],
                    cwd,
                )
            } else {
                run_cli("git", &["push", "-u", "origin", clean], cwd)
            };
            match push_res {
                Ok(out) => results.push(PrStackPushEntry {
                    branch: clean.to_owned(),
                    ok: true,
                    detail: if out.trim().is_empty() {
                        "Pushed".to_owned()
                    } else {
                        out.trim().to_owned()
                    },
                }),
                Err(err) => results.push(PrStackPushEntry {
                    branch: clean.to_owned(),
                    ok: false,
                    detail: err,
                }),
            }
        }
        Ok(results)
    })
    .await
    .map_err(|err| err.to_string())?
}
