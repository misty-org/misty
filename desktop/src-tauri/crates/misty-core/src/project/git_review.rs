//! Everything a review shows of a checkout: its uncommitted changes with new files, or its whole branch.

use std::io::Read as _;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::project::git::{nul_list, Repo};
use crate::project::git_ops::{base_tree, DIFF_FLAGS};
use crate::project::path::check_git_ref_arg;

const MOST_NEW_FILES: usize = 50;
const LARGEST_NEW_FILE: u64 = 256 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitReview {
    /// What the changes are compared with.
    pub label: String,
    /// The branch this repository's work goes into.
    pub base: String,
    pub patch: String,
}

fn default_base(repo: &Repo) -> String {
    repo.ask(["symbolic-ref", "--short", "refs/remotes/origin/HEAD"])
        .and_then(|name| name.strip_prefix("origin/").map(str::to_owned))
        .unwrap_or_else(|| "main".into())
}

/// A patch for a file Git doesn't know yet. Nothing for a link, a large file or one that isn't text.
fn new_file(repo: &Repo, relative: &str) -> Option<String> {
    if relative.contains(['\r', '\n']) {
        return None;
    }
    let path = repo.top.join(relative);
    let meta = std::fs::symlink_metadata(&path).ok()?;
    if !meta.is_file() || meta.len() > LARGEST_NEW_FILE {
        return None;
    }
    let mut text = String::new();
    std::fs::File::open(&path)
        .ok()?
        .take(LARGEST_NEW_FILE)
        .read_to_string(&mut text)
        .ok()?;
    if text.contains('\0') {
        return None;
    }
    let mut patch = format!(
        "diff --git a/{relative} b/{relative}\nnew file mode 100644\n--- /dev/null\n+++ b/{relative}\n@@ -0,0 +1,{} @@\n",
        text.lines().count()
    );
    for line in text.lines() {
        patch.push('+');
        patch.push_str(line);
        patch.push('\n');
    }
    Some(patch)
}

/// `staged`, `unstaged`, `base` for the whole branch, or everything uncommitted.
pub fn git_review(root: &Path, scope: &str, base: Option<&str>) -> Result<GitReview, String> {
    let repo = Repo::read(root)?;
    let default = default_base(&repo);
    let diff = |against: &[&str]| {
        repo.run()
            .arg("diff")
            .args(DIFF_FLAGS)
            .args(against)
            .arg("--")
            .run()
            .map(|out| out.raw())
            .map_err(|e| e.plain(None))
    };
    let (label, mut patch, new_files) = match scope {
        "staged" => ("staged".to_owned(), diff(&["--cached"])?, false),
        "unstaged" => ("unstaged".to_owned(), diff(&[])?, true),
        "base" => {
            let asked = base.map(str::trim).filter(|name| !name.is_empty());
            let base = check_git_ref_arg(asked.unwrap_or(&default), "branch name")?;
            let patch = diff(&[&format!("{base}...HEAD")])
                .or_else(|_| diff(&[&format!("origin/{base}...HEAD")]))
                .map_err(|why| format!("Couldn't compare this branch with {base}. {why}"))?;
            (base, patch, false)
        }
        _ => (
            "working tree".to_owned(),
            diff(&[&base_tree(&repo)?])?,
            true,
        ),
    };
    if new_files {
        let listed = repo
            .run()
            .args(["ls-files", "--others", "--exclude-standard", "-z"])
            .run()
            .map(|out| nul_list(&out.raw()))
            .unwrap_or_default();
        for relative in listed.iter().take(MOST_NEW_FILES) {
            patch.extend(new_file(&repo, relative));
        }
    }
    Ok(GitReview {
        label,
        base: default,
        patch,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::test_repo::TestRepo;

    #[test]
    fn a_review_shows_new_files_and_a_whole_branch() {
        let repo = TestRepo::new();
        repo.git(&["switch", "-q", "-c", "topic"]);
        repo.commit("file.txt", "line 1\nline 2\n", "second");
        std::fs::write(repo.path().join("new.txt"), "fresh\n").unwrap();
        let all = git_review(repo.path(), "all", None).unwrap();
        assert!(all
            .patch
            .contains("+++ b/new.txt\n@@ -0,0 +1,1 @@\n+fresh\n"));
        assert!(!all.patch.contains("line 2"));
        let branch = git_review(repo.path(), "base", None).unwrap();
        assert_eq!(
            (branch.label.as_str(), branch.base.as_str()),
            ("main", "main")
        );
        assert!(branch.patch.contains("+line 2\n") && !branch.patch.contains("fresh"));
        assert!(git_review(repo.path(), "base", Some("--output=x")).is_err());
    }
}
