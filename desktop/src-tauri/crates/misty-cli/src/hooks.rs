use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};

use anyhow::{bail, Context, Result};
use clap::{Args, Subcommand};

use crate::{process::CommandSpec, workspace::Workspace};

mod app;
mod cloud;
mod commit_message;
mod postgres;
mod runner;
mod secrets;
mod server;
mod server_tests;

pub use server_tests::run as run_server_go_tests;
pub use server_tests::verify_commit as verify_server_commit;
#[cfg(test)]
mod tests;
mod ui;
mod website;

pub use runner::Failed;
pub(crate) use server_tests::run as run_isolated_server_tests;

#[derive(Debug, Args)]
pub struct Hook {
    #[command(subcommand)]
    pub command: HookCommand,
}

#[derive(Debug, Subcommand)]
pub enum HookCommand {
    /// Install pre-commit and pre-push into every checkout with checks, and commit-msg into every checkout.
    Install,
    /// What git runs before a commit: the suites the staged changes touch.
    PreCommit,
    /// What git runs on a commit's message: its subject must follow Conventional Commits.
    CommitMsg { file: PathBuf },
    /// What git runs before a push; git passes the pushed refs on stdin.
    PrePush {
        remote: Option<String>,
        url: Option<String>,
    },
    /// Run suites by name in the repository around the current folder, e.g. `frontend` or `all`.
    Run {
        #[arg(required = true)]
        suites: Vec<String>,
    },
    /// Print the suites a list of changed paths (one per line on stdin) would run.
    Plan,
}

/// The repositories that have hooks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Repo {
    App,
    Server,
    Cloud,
    Website,
    Ui,
}

impl Repo {
    pub fn detect(root: &Path) -> Result<Self> {
        if root.join("desktop/src-tauri/tauri.conf.json").is_file() {
            Ok(Self::App)
        } else if root.join("cmd/misty-server").is_dir() {
            Ok(Self::Server)
        } else if root.join("cmd/misty-cloud/main.go").is_file() {
            Ok(Self::Cloud)
        } else if root.join("vite.config.ts").is_file() && root.join("index.html").is_file() {
            Ok(Self::Website)
        } else if root.join("DESIGN.md").is_file() && root.join("desktop/src/index.ts").is_file() {
            Ok(Self::Ui)
        } else {
            bail!(
                "{} is not misty, misty-server, misty-cloud, misty-website or misty-ui",
                root.display()
            )
        }
    }

    /// Runs one named suite in this process.
    pub fn suite(self, root: &Path, name: &str) -> Result<()> {
        match self {
            Self::App => app::suite(root, name),
            Self::Server => server::suite(root, name),
            Self::Cloud => cloud::suite(root, name),
            Self::Website => website::suite(root, name),
            Self::Ui => ui::suite(root, name),
        }
    }

    /// Runs one named suite in this process, framed by its name and how long it took.
    pub fn run(self, root: &Path, name: &str) -> Result<()> {
        runner::run(name, || self.suite(root, name))
    }

    /// The suites `misty dev hook run all` stands for.
    fn expand(self, name: &str) -> Vec<&str> {
        match (self, name) {
            (Self::App, "all") => app::ALL.to_vec(),
            (Self::Server, "all") => server::ALL.to_vec(),
            (Self::Cloud, "all") => cloud::ALL.to_vec(),
            (Self::Website, "all") => website::ALL.to_vec(),
            (Self::Ui, "all") => ui::ALL.to_vec(),
            _ => vec![name],
        }
    }
}

pub fn dispatch(workspace: &Workspace, command: HookCommand) -> Result<()> {
    if let HookCommand::Install = command {
        return install(workspace);
    }
    if let HookCommand::CommitMsg { file } = &command {
        return commit_message::check_file(file);
    }
    for name in [
        "GIT_DIR",
        "GIT_WORK_TREE",
        "GIT_INDEX_FILE",
        "GIT_PREFIX",
        "GIT_COMMON_DIR",
        // The guard holds what it can't check, and it trusts no git that was pointed elsewhere.
        "GIT_EXEC_PATH",
        "GIT_OBJECT_DIRECTORY",
        "GIT_ALTERNATE_OBJECT_DIRECTORIES",
        "GIT_AUTHOR_NAME",
        "GIT_AUTHOR_EMAIL",
        "GIT_AUTHOR_DATE",
    ] {
        std::env::remove_var(name);
    }
    let root = toplevel(&std::env::current_dir()?)?;
    let repo = Repo::detect(&root)?;
    if matches!(
        command,
        HookCommand::PreCommit | HookCommand::PrePush { .. }
    ) {
        remember_passes(&root, matches!(command, HookCommand::PreCommit));
    }
    let result = match command {
        HookCommand::Install | HookCommand::CommitMsg { .. } => unreachable!(),
        HookCommand::PreCommit => match repo {
            Repo::App => app::pre_commit(&root),
            Repo::Server => server::pre_commit(&root),
            Repo::Cloud => cloud::pre_commit(&root),
            Repo::Website => website::pre_commit(&root),
            Repo::Ui => ui::pre_commit(&root),
        },
        HookCommand::PrePush { .. } => {
            let mut refs = String::new();
            std::io::stdin().read_to_string(&mut refs)?;
            match repo {
                Repo::App => app::pre_push(&root, &refs),
                Repo::Server => server::pre_push(&root, &refs),
                Repo::Cloud => cloud::pre_push(&root),
                Repo::Website => website::pre_push(&root),
                Repo::Ui => ui::pre_push(&root),
            }
        }
        HookCommand::Run { suites } => {
            let names: Vec<&str> = suites.iter().flat_map(|name| repo.expand(name)).collect();
            if let [name] = names.as_slice() {
                repo.run(&root, name)
            } else {
                runner::sequence(&root, 0, &names)
            }
        }
        HookCommand::Plan => {
            let mut paths = String::new();
            std::io::stdin().read_to_string(&mut paths)?;
            let suites = match repo {
                Repo::App => app::suites_for(paths.lines()),
                Repo::Server => server::suites_for(paths.lines()),
                Repo::Cloud => cloud::suites_for(paths.lines()),
                Repo::Website => website::suites_for(paths.lines()),
                Repo::Ui => ui::suites_for(paths.lines()),
            };
            for suite in suites {
                println!("{suite}");
            }
            Ok(())
        }
    };
    if result.is_err() {
        eprintln!("Fix it, or skip once with --no-verify.");
    }
    result
}

fn install(workspace: &Workspace) -> Result<()> {
    let (program, before) = crate::myself::program()?;
    let checked = [
        workspace.misty.clone(),
        workspace.server.clone(),
        workspace.cloud.clone(),
        workspace.website.clone(),
        workspace.ui(),
    ];
    let mut checkouts: Vec<PathBuf> = checked.to_vec();
    if let Ok(entries) = fs::read_dir(&workspace.root) {
        let mut others: Vec<PathBuf> = entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.join(".git").exists() && !checkouts.contains(path))
            .collect();
        others.sort();
        checkouts.extend(others);
    }
    let mut installed = 0;
    for checkout in &checkouts {
        if !checkout.join(".git").exists() {
            continue;
        }
        let _ = CommandSpec::new("git")
            .args(["config", "--local", "--unset", "core.hooksPath"])
            .succeeds(checkout);
        let hooks = CommandSpec::new("git")
            .args(["rev-parse", "--git-path", "hooks"])
            .capture(checkout)?;
        let hooks = checkout.join(hooks.trim());
        fs::create_dir_all(&hooks)?;
        let mut names = vec![("commit-msg", " \"$1\"")];
        if checked.contains(checkout) {
            names.extend([("pre-commit", ""), ("pre-push", " \"$@\"")]);
        }
        for (hook, arguments) in &names {
            let path = hooks.join(hook);
            fs::write(&path, hook_script(&program, before, hook, arguments))?;
            make_executable(&path)?;
        }
        let listed: Vec<&str> = names.iter().map(|(hook, _)| *hook).collect();
        println!("Installed {} in {}", listed.join(", "), checkout.display());
        installed += 1;
    }
    if installed == 0 {
        bail!("No checkouts found beside {}", workspace.misty.display());
    }
    Ok(())
}

fn hook_script(program: &Path, before: &[&str], hook: &str, arguments: &str) -> String {
    let before: String = before.iter().map(|word| format!(" {word}")).collect();
    format!(
        "#!/bin/sh\n# Installed by `misty dev hook install`; the checks live in misty's misty-cli crate.\nexec '{}'{before} hook {hook}{arguments}\n",
        program.display().to_string().replace('\'', "'\\''")
    )
}

#[cfg(unix)]
fn make_executable(path: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o755))?;
    Ok(())
}

#[cfg(not(unix))]
fn make_executable(_: &Path) -> Result<()> {
    Ok(())
}

pub fn toplevel(directory: &Path) -> Result<PathBuf> {
    let root = CommandSpec::new("git")
        .args(["rev-parse", "--show-toplevel"])
        .capture(directory)
        .context("not inside a git checkout")?;
    Ok(PathBuf::from(root.trim()))
}

/// Every check a release runs on the app, each one run even after another fails, then every failure named.
pub fn app_release_checks(root: &Path) -> Result<()> {
    remember_passes(root, false);
    app::release_checks(root)
}

pub(crate) fn git(root: &Path, arguments: &[&str]) -> Result<String> {
    CommandSpec::new("git").args(arguments).capture(root)
}

fn tested_tree(root: &Path, staged: bool) -> Option<String> {
    let clean = CommandSpec::new("git")
        .args(["diff", "--quiet"])
        .succeeds(root)
        && git(root, &["ls-files", "--others", "--exclude-standard"])
            .ok()?
            .trim()
            .is_empty();
    if !clean {
        return None;
    }
    let tree = if staged {
        git(root, &["write-tree"]).ok()?
    } else {
        if !CommandSpec::new("git")
            .args(["diff", "--cached", "--quiet"])
            .succeeds(root)
        {
            return None;
        }
        git(root, &["rev-parse", "HEAD^{tree}"]).ok()?
    };
    Some(tree.trim().to_owned())
}

fn remember_passes(root: &Path, staged: bool) {
    let Some(tree) = tested_tree(root, staged) else {
        return;
    };
    let Ok(folder) = git(root, &["rev-parse", "--git-path", "misty/passed"]) else {
        return;
    };
    let folder = PathBuf::from(folder.trim());
    let folder = if folder.is_absolute() {
        folder
    } else {
        root.join(folder)
    };
    runner::remember_passes(folder, tree);
}

/// The paths a commit would add, change, rename or delete.
fn staged_paths(root: &Path) -> Result<String> {
    git(
        root,
        &["diff", "--cached", "--name-only", "--diff-filter=ACMRD"],
    )
}

/// Tests run on the working tree, so before a commit it must hold exactly what is staged.
fn require_staged_snapshot(root: &Path) -> Result<()> {
    let unstaged = !CommandSpec::new("git")
        .args(["diff", "--quiet"])
        .succeeds(root);
    if unstaged
        || !git(root, &["ls-files", "--others", "--exclude-standard"])?
            .trim()
            .is_empty()
    {
        bail!("Stage or stash outstanding files before committing so tests match the staged snapshot.");
    }
    Ok(())
}

/// Before a push, the working tree must match what is being pushed.
fn require_clean_tree(root: &Path, untracked: bool) -> Result<()> {
    let changed = !CommandSpec::new("git")
        .args(["diff", "--quiet"])
        .succeeds(root)
        || !CommandSpec::new("git")
            .args(["diff", "--cached", "--quiet"])
            .succeeds(root);
    let stray = untracked
        && !git(root, &["ls-files", "--others", "--exclude-standard"])?
            .trim()
            .is_empty();
    if changed || stray {
        bail!(
            "Commit or discard local changes before pushing; checks must run on the pushed commit."
        );
    }
    Ok(())
}

/// Refuses pushes that would publish history the public repository must not contain.
fn check_public_history(root: &Path, script: &str, refs: &str) -> Result<()> {
    for line in refs.lines() {
        let mut fields = line.split_whitespace();
        let (Some(_), Some(local_sha)) = (fields.next(), fields.next()) else {
            continue;
        };
        if local_sha.chars().all(|c| c == '0') {
            continue;
        }
        CommandSpec::new("python3")
            .arg(root.join(script).as_os_str())
            .arg(local_sha)
            .run(root)?;
    }
    Ok(())
}
