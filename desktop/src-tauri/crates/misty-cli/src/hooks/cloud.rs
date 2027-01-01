use std::{fs, path::Path};

use anyhow::{bail, Result};

use super::{
    runner,
    secrets::{self, Scan},
};
use crate::process::CommandSpec;

pub const ALL: &[&str] = &["secrets", "go", "cli"];

const SCAN: Scan = Scan {
    config: None,
    unpushed_without_upstream: false,
};

pub fn suite(root: &Path, name: &str) -> Result<()> {
    match name {
        "go" => go(root),
        "cli" => runner::commands(root, super::app::command("cli")),
        "secrets" => secrets::commits(root, &SCAN),
        "staged-secrets" => secrets::staged(root, &SCAN),
        _ => bail!("Unknown suite {name}; misty-cloud has go, cli, secrets and all"),
    }
}

fn go(root: &Path) -> Result<()> {
    let build = std::env::temp_dir().join(format!("misty-metrics-check-{}", std::process::id()));
    let result = runner::commands(
        root,
        [
            CommandSpec::new("go").args(["vet", "./..."]),
            CommandSpec::new("go").args(["test", "-race", "-count=1", "./..."]),
            CommandSpec::new("go")
                .args(["build", "-o"])
                .arg(build.as_os_str())
                .arg("./cmd/misty-metrics"),
        ],
    );
    let _ = fs::remove_file(&build);
    result
}

pub fn suites_for<'a>(paths: impl IntoIterator<Item = &'a str>) -> Vec<&'static str> {
    let go = |path: &str| {
        path.ends_with(".go")
            || matches!(path, "go.mod" | "go.sum")
            || ["internal/", "cmd/"]
                .iter()
                .any(|folder| path.starts_with(folder))
    };
    let (mut runs_go, mut runs_cli) = (false, false);
    for path in paths {
        runs_go |= go(path);
        runs_cli |= super::app::in_command("cli", path) == Some(true);
    }
    [(runs_go, "go"), (runs_cli, "cli")]
        .into_iter()
        .filter_map(|(touched, name)| touched.then_some(name))
        .collect()
}

pub fn pre_commit(root: &Path) -> Result<()> {
    super::require_staged_snapshot(root)?;
    runner::run("staged-secrets", || suite(root, "staged-secrets"))?;
    let staged = super::staged_paths(root)?;
    let suites = suites_for(staged.lines());
    if suites.is_empty() {
        println!("No test suites affected.");
        return Ok(());
    }
    for name in suites {
        runner::run(name, || suite(root, name))?;
    }
    Ok(())
}

pub fn pre_push(root: &Path) -> Result<()> {
    super::require_clean_tree(root, true)?;
    for name in ALL {
        runner::run(name, || suite(root, name))?;
    }
    Ok(())
}
