use std::path::{Component, Path, PathBuf};

use crate::disk;

/// Rejects path traversal, `.git` access, and symlink escapes outside `root`.
pub fn resolve_workspace_path(root: &Path, relative: &str) -> Result<PathBuf, String> {
    const DENIED: &str = "Choose a file in this workspace.";
    if relative.contains('\0') || relative.contains('\\') || relative.contains(':') {
        return Err(DENIED.into());
    }
    let canonical_root = disk::canonicalize(root).map_err(|_| DENIED)?;
    if !canonical_root.is_dir() {
        return Err(DENIED.into());
    }
    let trimmed = relative.trim_start_matches('/');
    if trimmed.is_empty() {
        return Ok(canonical_root);
    }
    let rel = Path::new(trimmed);
    let mut joined = canonical_root.clone();
    for component in rel.components() {
        let Component::Normal(name) = component else {
            return Err(DENIED.into());
        };
        let text = name.to_string_lossy();
        if text.is_empty() || text.eq_ignore_ascii_case(".git") || text.contains([':', '\\']) {
            return Err(DENIED.into());
        }
        joined.push(name);
    }
    if disk::exists(&joined) {
        let real = disk::canonicalize(&joined).map_err(|_| DENIED)?;
        if !real.starts_with(&canonical_root) {
            return Err(DENIED.into());
        }
        Ok(real)
    } else {
        // Walk up to the deepest existing ancestor to ensure no symlink escapes the root.
        let mut cursor = joined.parent();
        while let Some(ancestor) = cursor {
            if disk::exists(ancestor) {
                let real = disk::canonicalize(ancestor).map_err(|_| DENIED)?;
                if !real.starts_with(&canonical_root) {
                    return Err(DENIED.into());
                }
                break;
            }
            cursor = ancestor.parent();
        }
        Ok(joined)
    }
}

/// Validates a repository path. It names one entry and is always passed after `--` as a literal,
/// so spaces, brackets and leading dashes are fine.
pub fn check_git_rel_path(path: &str) -> Result<&str, String> {
    const DENIED: &str = "Select a file inside the repository.";
    if path.is_empty()
        || path.contains(['\0', '\u{fffd}'])
        || (cfg!(windows) && path.contains('\\'))
        || path
            .split('/')
            .any(|part| matches!(part, "" | "." | "..") || part.eq_ignore_ascii_case(".git"))
        || Path::new(path)
            .components()
            .any(|part| !matches!(part, Component::Normal(_)))
    {
        return Err(DENIED.into());
    }
    Ok(path)
}

/// Validates a ref, branch, tag, remote, or revision string before passing it to `git`.
pub fn check_git_ref_arg(value: &str, label: &str) -> Result<String, String> {
    let trimmed = value.trim();
    if trimmed.is_empty()
        || trimmed.starts_with('-')
        || trimmed.contains('\0')
        || trimmed.contains("..")
        || trimmed.contains("@{")
        || trimmed.contains('\\')
        || trimmed.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return Err(format!("Invalid {label}."));
    }
    Ok(trimmed.to_owned())
}

/// A branch or commit as a person reads it: a whole commit hash is cut to its usual length.
pub(crate) fn plain_revision(rev: &str) -> &str {
    let hash = matches!(rev.len(), 40 | 64) && rev.bytes().all(|byte| byte.is_ascii_hexdigit());
    if hash {
        &rev[..7]
    } else {
        rev
    }
}

/// Validates a commit SHA or revision expression (hex SHA, `HEAD`, or ref name).
pub fn check_git_revision(value: &str) -> Result<String, String> {
    let trimmed = value.trim();
    if trimmed.is_empty()
        || trimmed.starts_with('-')
        || trimmed.contains('\0')
        || !trimmed.chars().all(|c| {
            c.is_ascii_alphanumeric() || matches!(c, '^' | '~' | '.' | '-' | '_' | '/' | '@')
        })
    {
        return Err("Invalid Git revision.".into());
    }
    Ok(trimmed.to_owned())
}

/// Whether a path is a folder or something in it.
pub fn within(path: &Path, root: &Path) -> bool {
    #[cfg(windows)]
    {
        let form = |path: &Path| {
            let mut text = dunce::simplified(path)
                .to_string_lossy()
                .replace('/', "\\")
                .to_lowercase();
            while text.ends_with('\\') {
                text.pop();
            }
            text
        };
        let (path, root) = (form(path), form(root));
        !root.is_empty() && (path == root || path.starts_with(&format!("{root}\\")))
    }
    #[cfg(not(windows))]
    {
        path.starts_with(root)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_traversal_and_git_dir() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("src")).unwrap();
        std::fs::write(dir.path().join("src/main.rs"), "fn main() {}").unwrap();
        assert!(resolve_workspace_path(dir.path(), "src/main.rs").is_ok());
        assert!(resolve_workspace_path(dir.path(), "../etc/passwd").is_err());
        assert!(resolve_workspace_path(dir.path(), ".git/config").is_err());
        assert!(resolve_workspace_path(dir.path(), "src/.GIT/HEAD").is_err());
        for path in [
            "",
            "..",
            "/abs",
            "directory/",
            "f/../g",
            ".git/config",
            "./other",
        ] {
            assert!(check_git_rel_path(path).is_err(), "{path}");
        }
        for path in ["file..ts", "-a", "file name", "lib/[ab].js"] {
            assert!(check_git_rel_path(path).is_ok(), "{path}");
        }
        assert!(check_git_ref_arg("-evil", "branch").is_err());
        assert!(check_git_ref_arg("feature/editor", "branch").is_ok());
    }
}
