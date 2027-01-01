use std::{path::Path, time::Instant};

use anyhow::{bail, Result};

use super::{
    runner::{self, Step},
    secrets::{self, Scan},
};
use crate::process::{npm, CommandSpec};
use crate::workspace::CLI;

pub const ALL: &[&str] = &[
    "secrets",
    "scripts",
    "rust-desktop",
    "frontend",
    "runtime",
    "phone",
    "cli",
];
pub const RELEASE: &[&str] = &[
    "secrets",
    "format",
    "frontend",
    "runtime",
    "scripts",
    "size",
    "audit",
    "clippy",
    "rust-desktop",
    "phone",
    "cli",
];

const SCAN: Scan = Scan {
    config: Some(".config/gitleaks.toml"),
    unpushed_without_upstream: true,
};

pub fn suite(root: &Path, name: &str) -> Result<()> {
    match name {
        "frontend" => runner::in_turn(
            root,
            vec![
                Step::new("frontend-typecheck", [npm_run("typecheck")]),
                Step::new("frontend-lint", [npm_run("lint")]),
                Step::new(
                    "frontend-unit",
                    [CommandSpec::new(npm()).arg("test").env("MISTY_SHARED_CPU", "1")],
                ),
            ],
        ),
        "runtime" => runner::commands(
            root,
            [npm_run("typecheck:runtime"), npm_run("test:runtime")],
        ),
        "scripts" => runner::commands(root, [npm_run("test:scripts")]),
        "format" => runner::commands(
            root,
            [
                npm_run("check:format"),
                CommandSpec::new("cargo").args([
                    "fmt",
                    "--manifest-path",
                    "desktop/src-tauri/Cargo.toml",
                    "--all",
                    "--",
                    "--check",
                ]),
            ],
        ),
        "size" => runner::commands(root, [npm_run("check:size")]),
        "audit" => runner::commands(root, [npm_run("audit:production")]),
        "clippy" => runner::commands(
            root,
            [crate::zig::with_zig(CommandSpec::new("cargo").args([
                "clippy",
                "--manifest-path",
                "desktop/src-tauri/Cargo.toml",
                "--all-targets",
            ]))],
        ),
        "release" => release_checks(root),
        "rust-desktop" => runner::in_turn(root, rust_desktop()),
        "phone" => runner::in_turn(root, phone(root)),
        "cli" => runner::commands(root, command(CLI)),
        "secrets" => secrets::commits(root, &SCAN),
        "staged-secrets" => secrets::staged(root, &SCAN),
        _ => bail!("Unknown suite {name}; misty has secrets, format, frontend, runtime, scripts, size, audit, clippy, rust-desktop, phone, cli, all and release"),
    }
}

fn npm_run(script: &str) -> CommandSpec {
    CommandSpec::new(npm()).args(["run", script])
}

fn cargo_test(manifest: &str) -> CommandSpec {
    crate::zig::with_zig(CommandSpec::new("cargo")).args([
        "test",
        "--locked",
        "--quiet",
        "--tests",
        "--manifest-path",
        manifest,
    ])
}

fn rust_desktop() -> Vec<Step> {
    vec![Step::new(
        "desktop-workspace",
        [cargo_test("desktop/src-tauri/Cargo.toml").arg("--workspace")],
    )]
}

/// The `misty` command is a package of its own, so the app's checks don't cover it.
pub(super) fn command(folder: &str) -> [CommandSpec; 3] {
    let manifest = format!("{folder}/Cargo.toml");
    let cargo =
        |first: &str| CommandSpec::new("cargo").args([first, "--manifest-path", manifest.as_str()]);
    [
        cargo("fmt").args(["--", "--check"]),
        cargo("clippy").args(["--all-targets", "--locked", "--", "-D", "warnings"]),
        cargo("test").arg("--locked"),
    ]
}

fn phone(root: &Path) -> Vec<Step> {
    let mut commands = Vec::new();
    if !root.join("mobile/node_modules").is_dir() {
        commands.push(CommandSpec::new(npm()).args([
            "ci",
            "--prefix",
            "mobile",
            "--no-audit",
            "--no-fund",
        ]));
    }
    commands.push(CommandSpec::new(npm()).args(["run", "typecheck", "--prefix", "mobile"]));
    commands.push(CommandSpec::new(npm()).args(["test", "--prefix", "mobile"]));
    vec![Step::new("phone", commands)]
}

/// The TypeScript the desktop and the phone both use.
fn shared(path: &str) -> bool {
    path.starts_with("core/") || path.starts_with("sdk/")
}

/// Whether a change is in the command's own folder, and if so, whether its checks have to run.
pub(super) fn in_command(folder: &str, path: &str) -> Option<bool> {
    let inside = path.strip_prefix(folder)?.strip_prefix('/')?;
    Some(
        inside.starts_with("src/") || matches!(inside, "Cargo.toml" | "Cargo.lock" | "clippy.toml"),
    )
}

pub fn suites_for<'a>(paths: impl IntoIterator<Item = &'a str>) -> Vec<&'static str> {
    let (mut frontend, mut desktop, mut scripts, mut phone) = (false, false, false, false);
    let (mut runtime, mut command) = (false, false);
    for path in paths {
        if let Some(checked) = in_command(CLI, path) {
            command |= checked;
            continue;
        }
        phone |= shared(path) || path.starts_with("mobile/");
        command |= path == "rust-toolchain.toml";
        runtime |= shared(path) || matches!(path, "package.json" | "package-lock.json");
        let configuration = path.starts_with("desktop/src/")
            || shared(path)
            || path.starts_with(".config/")
            || matches!(
                path,
                "desktop/index.html" | "package.json" | "package-lock.json"
            )
            || (path.starts_with("tsconfig") && path.ends_with(".json") && !path.contains('/'));
        if configuration {
            frontend = true;
            scripts = true;
        } else if path.starts_with("scripts/") || path.starts_with("packaging/") {
            scripts = true;
        } else if path.starts_with("desktop/src-tauri/") || path == "rust-toolchain.toml" {
            desktop = true;
        }
    }
    [
        (scripts, "scripts"),
        (desktop, "rust-desktop"),
        (frontend, "frontend"),
        (runtime, "runtime"),
        (phone, "phone"),
        (command, "cli"),
    ]
    .into_iter()
    .filter_map(|(touched, name)| touched.then_some(name))
    .collect()
}

pub fn pre_commit(root: &Path) -> Result<()> {
    let started = Instant::now();
    super::require_staged_snapshot(root)?;
    runner::run("staged-secrets", || suite(root, "staged-secrets"))?;
    let staged = super::staged_paths(root)?;
    let suites = suites_for(staged.lines());
    if suites.is_empty() {
        println!("No test suites affected.");
        return Ok(());
    }
    let limit: u64 = std::env::var("MISTY_COMMIT_SECONDS")
        .ok()
        .and_then(|value| value.trim().parse().ok())
        .unwrap_or(0);
    let remaining = if limit > 0 {
        limit.saturating_sub(started.elapsed().as_secs()).max(1)
    } else {
        0
    };
    runner::sequence(root, remaining, &suites)
}

pub fn release_checks(root: &Path) -> Result<()> {
    runner::every(RELEASE, |name| suite(root, name))
}

pub fn pre_push(root: &Path, refs: &str) -> Result<()> {
    super::check_public_history(root, ".githooks/check_public_history.py", refs)?;
    let pushes_commits = refs.lines().any(|line| {
        line.split_whitespace()
            .nth(1)
            .is_some_and(|sha| !sha.chars().all(|c| c == '0'))
    });
    if !pushes_commits {
        return Ok(());
    }
    super::require_clean_tree(root, true)?;
    release_checks(root)
}
