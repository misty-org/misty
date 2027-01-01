use std::{fs, path::Path};

use anyhow::{bail, Result};
use walkdir::WalkDir;

use crate::{
    process::{npm, CommandSpec},
    workspace::Workspace,
};

pub fn release(workspace: &Workspace) -> Result<()> {
    workspace.validate()?;
    crate::hooks::app_release_checks(&workspace.misty)
}

pub fn all(workspace: &Workspace) -> Result<()> {
    app(workspace)?;
    server(workspace)?;
    website(workspace)?;
    cli(workspace)
}

pub fn app(workspace: &Workspace) -> Result<()> {
    workspace.validate()?;
    CommandSpec::new(npm())
        .args(["run", "check"])
        .run(&workspace.misty)?;
    CommandSpec::new("cargo")
        .args([
            "fmt",
            "--manifest-path",
            "desktop/src-tauri/Cargo.toml",
            "--all",
            "--",
            "--check",
        ])
        .run(&workspace.misty)?;
    crate::zig::with_zig(CommandSpec::new("cargo"))
        .args([
            "clippy",
            "--manifest-path",
            "desktop/src-tauri/Cargo.toml",
            "--all-targets",
        ])
        .run(&workspace.misty)?;
    for name in ["rust-desktop", "phone"] {
        crate::hooks::Repo::App.run(&workspace.misty, name)?;
    }
    Ok(())
}

pub fn server(workspace: &Workspace) -> Result<()> {
    workspace.validate()?;
    workspace.require_server()?;
    let formatted = CommandSpec::new("gofmt")
        .args(["-l", "."])
        .capture(&workspace.server)?;
    if !formatted.trim().is_empty() {
        bail!("Go formatting is required:\n{}", formatted.trim());
    }
    CommandSpec::new("go")
        .args(["vet", "./..."])
        .run(&workspace.server)?;

    #[cfg(windows)]
    {
        go_file_sizes(&workspace.server)?;
        CommandSpec::new("go")
            .args(["test", "-p", "1", "./...", "-count=1"])
            .run(&workspace.server)?;
    }
    #[cfg(not(windows))]
    for name in ["go", "collab-runtime"] {
        crate::hooks::Repo::Server.run(&workspace.server, name)?;
    }
    Ok(())
}

pub fn coverage(workspace: &Workspace) -> Result<()> {
    workspace.validate()?;
    let mut reports = Vec::new();
    for repo in [
        workspace.misty.clone(),
        workspace.ui(),
        workspace.website.clone(),
    ] {
        if repo.join("package.json").is_file() {
            CommandSpec::new(npm())
                .args(["run", "test:coverage"])
                .run(&repo)?;
            reports.push(repo.join("coverage/index.html"));
        }
    }
    if workspace.server.join("go.mod").is_file() {
        let folder = workspace.server.join("coverage");
        fs::create_dir_all(&folder)?;
        crate::hooks::run_server_go_tests(
            &workspace.server,
            &[
                "-coverprofile=coverage/go.out".into(),
                "-coverpkg=./internal/...".into(),
                "./...".into(),
            ],
        )?;
        CommandSpec::new("go")
            .args([
                "tool",
                "cover",
                "-html=coverage/go.out",
                "-o",
                "coverage/index.html",
            ])
            .run(&workspace.server)?;
        let summary = CommandSpec::new("go")
            .args(["tool", "cover", "-func=coverage/go.out"])
            .capture(&workspace.server)?;
        if let Some(total) = summary.lines().last() {
            println!(
                "misty-server {}",
                total.split_whitespace().collect::<Vec<_>>().join(" ")
            );
        }
        reports.push(folder.join("index.html"));
    }
    if CommandSpec::new("cargo")
        .args(["llvm-cov", "--version"])
        .succeeds(&workspace.misty)
    {
        CommandSpec::new("cargo")
            .args([
                "llvm-cov",
                "--locked",
                "--workspace",
                "--no-fail-fast",
                "--ignore-filename-regex",
                "/vendor/",
                "--manifest-path",
                "desktop/src-tauri/Cargo.toml",
                "--html",
                "--output-dir",
                "coverage/rust",
            ])
            .run(&workspace.misty)?;
        reports.push(workspace.misty.join("coverage/rust/html/index.html"));
    } else {
        println!("Rust coverage needs cargo-llvm-cov: cargo install --locked cargo-llvm-cov");
    }
    for report in reports {
        println!("{}", report.display());
    }
    Ok(())
}

pub fn website(workspace: &Workspace) -> Result<()> {
    workspace.validate()?;
    for script in ["typecheck", "lint", "test", "build"] {
        CommandSpec::new(npm())
            .args(["run", script])
            .run(&workspace.website)?;
    }
    crate::hooks::Repo::Website.run(&workspace.website, "e2e")
}

pub fn features(workspace: &Workspace) -> Result<()> {
    if !workspace.features.is_dir() {
        bail!("features directory is missing");
    }
    CommandSpec::new(npm())
        .args(["test", "--", "desktop/src/features"])
        .run(&workspace.misty)
}

pub fn cli(workspace: &Workspace) -> Result<()> {
    workspace.validate()?;
    CommandSpec::new("cargo")
        .args(["fmt", "--all", "--", "--check"])
        .run(&workspace.cli)?;
    CommandSpec::new("cargo")
        .args(["clippy", "--all-targets", "--", "-D", "warnings"])
        .run(&workspace.cli)?;
    CommandSpec::new("cargo")
        .args(["test", "--all-targets", "--locked"])
        .run(&workspace.cli)
}

const GO_FILE_HARD_MAX: usize = 500;
const GO_FILE_PREFERRED_MAX: usize = 300;

pub fn go_file_sizes(server: &Path) -> Result<()> {
    let report = measure_go_files(server)?;
    for line in &report.lines {
        println!("{line}");
    }
    if report.lines.is_empty() {
        println!("All handwritten Go files are at most {GO_FILE_PREFERRED_MAX} lines.");
    }
    if report.failed {
        bail!("Go files exceed {GO_FILE_HARD_MAX} lines");
    }
    Ok(())
}

struct GoFileReport {
    lines: Vec<String>,
    failed: bool,
}

fn measure_go_files(server: &Path) -> Result<GoFileReport> {
    let mut report = GoFileReport {
        lines: Vec::new(),
        failed: false,
    };
    let skipped = |name: &str| matches!(name, ".git" | "vendor" | "node_modules");
    let mut files: Vec<_> = WalkDir::new(server)
        .into_iter()
        .filter_entry(|entry| !skipped(&entry.file_name().to_string_lossy()))
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "go"))
        .map(|entry| entry.into_path())
        .collect();
    files.sort();
    for path in files {
        let text = fs::read_to_string(&path)?;
        let generated = text
            .lines()
            .take(10)
            .any(|line| line.starts_with("// Code generated ") && line.ends_with(" DO NOT EDIT."));
        if generated {
            continue;
        }
        let count = text.lines().count();
        let name = path.strip_prefix(server).unwrap_or(&path).display();
        if count > GO_FILE_HARD_MAX {
            report.lines.push(format!(
                "ERROR {count:>4} lines  {name} (hard maximum: {GO_FILE_HARD_MAX})"
            ));
            report.failed = true;
        } else if count > GO_FILE_PREFERRED_MAX {
            report.lines.push(format!(
                "REPORT {count:>3} lines  {name} (preferred maximum: {GO_FILE_PREFERRED_MAX})"
            ));
        }
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_lines(path: &Path, count: usize, header: &str) {
        let body = "x
"
        .repeat(count);
        fs::write(path, format!("{header}{body}")).unwrap();
    }

    #[test]
    fn go_file_sizes_flags_oversized_handwritten_files_only() {
        let dir = tempfile::tempdir().unwrap();
        write_lines(&dir.path().join("small.go"), 10, "");
        write_lines(&dir.path().join("medium.go"), 350, "");
        write_lines(&dir.path().join("large.go"), 600, "");
        write_lines(
            &dir.path().join("generated.go"),
            600,
            "// Code generated by tool. DO NOT EDIT.
",
        );
        fs::create_dir(dir.path().join("vendor")).unwrap();
        write_lines(&dir.path().join("vendor/skipped.go"), 600, "");

        let report = measure_go_files(dir.path()).unwrap();

        assert!(report.failed);
        assert_eq!(report.lines.len(), 2);
        assert!(report.lines[0].contains("large.go"));
        assert!(report.lines[1].contains("medium.go"));
    }
}
