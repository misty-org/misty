//! A Git project that starts on this computer: a new folder, or one the person already added.
use std::path::{Path, PathBuf};

use super::git::Git;

/// A name that can be one new folder on every system.
pub(super) fn checked_name(name: &str) -> Result<&str, String> {
    let name = name.trim();
    let fine = (1..=100).contains(&name.len())
        && !name.starts_with(['.', '-'])
        && !name.ends_with('.')
        && !name
            .chars()
            .any(|c| c.is_control() || r#"/\:*?"<>|"#.contains(c));
    fine.then_some(name)
        .ok_or_else(|| "Choose a name without slashes or special characters.".to_string())
}

fn top(git: &Git, folder: &Path) -> Option<PathBuf> {
    let found = git
        .in_dir(folder)
        .args(["rev-parse", "--show-toplevel"])
        .run()
        .ok()?
        .lines();
    found.first().map(PathBuf::from)
}

fn start(git: &Git, folder: &Path) -> Result<(), String> {
    // The person's own default branch wins. Without one it is `main`.
    let named = git
        .plain()
        .args(["config", "--get", "init.defaultBranch"])
        .ok();
    let mut command = git.plain().args(["init", "--quiet"]);
    if !named {
        command = command.args(["-b", "main"]);
    }
    command
        .arg("--")
        .arg(folder)
        .run()
        .map(drop)
        .map_err(|failure| failure.plain(None))
}

/// Git makes the folder, so the parent the person picked is never opened to Misty.
pub(super) fn create(git: &Git, target: &Path) -> Result<PathBuf, String> {
    if !matches!(target.symlink_metadata(), Err(e) if e.kind() == std::io::ErrorKind::NotFound) {
        return Err(format!(
            "{} is already there. Pick another name or folder.",
            target.display()
        ));
    }
    start(git, target)?;
    top(git, target).ok_or_else(|| "Git didn't set up that folder.".to_string())
}

pub(super) fn init(git: &Git, folder: &Path) -> Result<(), String> {
    match top(git, folder) {
        Some(root) if root == folder => Ok(()),
        Some(root) => Err(format!(
            "This folder is already part of the Git project in {}. Add that folder instead.",
            root.display()
        )),
        None => start(git, folder),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_project_is_a_git_project_and_never_replaces_a_folder() {
        let git = Git::find().unwrap();
        let parent = tempfile::tempdir().unwrap();
        let target = parent.path().join("shop");
        let root = create(&git, &target).unwrap();
        assert!(root.ends_with("shop"));
        assert!(target.join(".git").is_dir());
        assert!(create(&git, &target).unwrap_err().contains("already there"));
    }

    #[test]
    fn a_folder_inside_a_git_project_does_not_get_its_own() {
        let git = Git::find().unwrap();
        let outer = tempfile::tempdir().unwrap();
        let outer = outer.path().canonicalize().unwrap();
        init(&git, &outer).unwrap();
        init(&git, &outer).unwrap();
        let inner = outer.join("inner");
        std::fs::create_dir(&inner).unwrap();
        assert!(init(&git, &inner).unwrap_err().contains("already part"));
        assert!(!inner.join(".git").exists());
    }

    #[test]
    fn names_stay_one_folder() {
        assert_eq!(checked_name(" My shop ").unwrap(), "My shop");
        for name in ["", ".", "..", ".git", "a/b", "a\\b", "-x", "a:b", "x."] {
            assert!(checked_name(name).is_err(), "{name}");
        }
    }
}
