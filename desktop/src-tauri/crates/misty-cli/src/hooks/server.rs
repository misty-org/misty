use std::path::Path;

use anyhow::{bail, Result};

use super::{
    runner,
    secrets::{self, Scan},
};
use crate::process::{npm, CommandSpec};

pub const ALL: &[&str] = &["secrets", "go", "collab-runtime"];

const COLLAB_RUNTIME: &str = "test/collab";

const COLLAB_PATHS: &[&str] = &[
    "internal/collab/",
    "internal/app/collab_",
    "internal/platform/db/collab_",
    "internal/platform/httpapi/collab_",
    "test/collab/",
];

const SCAN: Scan = Scan {
    config: Some(".gitleaks.toml"),
    unpushed_without_upstream: true,
};

pub fn suite(root: &Path, name: &str) -> Result<()> {
    match name {
        "go" => go_suite(root, None),
        "collab-runtime" => collab_runtime(root),
        "secrets" => secrets::commits(root, &SCAN),
        "staged-secrets" => secrets::staged(root, &SCAN),
        _ => bail!("Unknown suite {name}; misty-server has go, collab-runtime, secrets and all"),
    }
}

fn go_suite(root: &Path, changed: Option<&str>) -> Result<()> {
    crate::checks::go_file_sizes(root)?;
    match changed {
        Some(paths) => match super::server_tests::affected(root, paths.lines())? {
            Some(packages) => super::server_tests::run_only(root, &packages),
            None => super::server_tests::run(root, &[]),
        },
        None => super::server_tests::run(root, &[]),
    }
}

fn collab_runtime(root: &Path) -> Result<()> {
    let suite = root.join(COLLAB_RUNTIME);
    let mut commands = Vec::new();
    if !suite.join("node_modules").is_dir() {
        commands.push(CommandSpec::new(npm()).args(["ci", "--no-audit", "--no-fund"]));
    }
    commands.push(CommandSpec::new(npm()).arg("test"));
    runner::commands(&suite, commands)
}

pub fn suites_for<'a>(paths: impl IntoIterator<Item = &'a str>) -> Vec<&'static str> {
    let mut go = false;
    let mut collab = false;
    for path in paths {
        go |= path.ends_with(".go")
            || matches!(path, "go.mod" | "go.sum")
            || path.starts_with("scripts/");
        collab |= COLLAB_PATHS.iter().any(|folder| path.starts_with(folder))
            || (path.starts_with("internal/platform/db/migrations/") && path.contains("collab"))
            || matches!(path, "go.mod" | "go.sum");
    }
    let mut suites = Vec::new();
    if go {
        suites.push("go");
    }
    if collab {
        suites.push("collab-runtime");
    }
    suites
}

pub fn pre_commit(root: &Path) -> Result<()> {
    super::require_staged_snapshot(root)?;
    secrets::staged(root, &SCAN)?;
    let staged = super::staged_paths(root)?;
    for name in suites_for(staged.lines()) {
        if name == "go" {
            runner::run(name, || go_suite(root, Some(&staged)))?;
        } else {
            runner::run(name, || suite(root, name))?;
        }
    }
    Ok(())
}

pub fn pushed_suites(root: &Path, refs: &str) -> Vec<&'static str> {
    match pushed_paths(root, refs) {
        None => ALL.to_vec(),
        Some(paths) => {
            let mut suites = vec!["secrets"];
            suites.extend(suites_for(paths.lines()));
            suites
        }
    }
}

fn pushed_paths(root: &Path, refs: &str) -> Option<String> {
    let mut paths = String::new();
    for line in refs.lines() {
        let fields: Vec<&str> = line.split_whitespace().collect();
        let [_, local, _, remote] = fields.as_slice() else {
            continue;
        };
        if local.bytes().all(|byte| byte == b'0') {
            continue;
        }
        if remote.bytes().all(|byte| byte == b'0') {
            return None;
        }
        let range = format!("{remote}..{local}");
        match super::git(root, &["diff", "--name-only", &range]) {
            Ok(changed) => paths.push_str(&changed),
            Err(_) => return None,
        }
    }
    Some(paths)
}

pub fn pre_push(root: &Path, refs: &str) -> Result<()> {
    super::check_public_history(root, "scripts/check_public_history.py", refs)?;
    super::require_clean_tree(root, true)?;
    let changed = pushed_paths(root, refs);
    for name in pushed_suites(root, refs) {
        if name == "go" {
            runner::run(name, || go_suite(root, changed.as_deref()))?;
        } else {
            runner::run(name, || suite(root, name))?;
        }
    }
    Ok(())
}
