//! Who last changed each line of a file.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::project::git::Repo;
use crate::project::path::check_git_rel_path;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitBlameLine {
    pub line: u32,
    pub sha: String,
    pub short_sha: String,
    pub author: String,
    pub author_time: i64,
    pub summary: String,
}

/// Returns line-by-line Git blame annotations for a file inside the checkout.
pub fn git_file_blame(root: &Path, relative: &str) -> Result<Vec<GitBlameLine>, String> {
    let rel = check_git_rel_path(relative)?;
    let repo = Repo::read(root)?;
    let out = repo
        .run()
        .args(["blame", "--no-textconv", "--porcelain", "--"])
        .arg(format!("{}{rel}", repo.prefix))
        .run()
        .map_err(|e| e.plain(None))?
        .text();

    let mut lines_out = Vec::new();
    let mut sha = String::new();
    let mut final_line: u32 = 0;
    let mut author = String::new();
    let mut author_time: i64 = 0;
    let mut summary = String::new();
    let mut cache: std::collections::HashMap<String, (String, i64, String)> =
        std::collections::HashMap::new();

    for raw in out.lines() {
        if raw.starts_with('\t') {
            if !sha.is_empty() && final_line > 0 {
                cache.insert(sha.clone(), (author.clone(), author_time, summary.clone()));
                let short_sha = sha.chars().take(7).collect();
                lines_out.push(GitBlameLine {
                    line: final_line,
                    sha: sha.clone(),
                    short_sha,
                    author: author.clone(),
                    author_time,
                    summary: summary.clone(),
                });
            }
            continue;
        }
        let mut parts = raw.split_whitespace();
        if let (Some(first), Some(_orig), Some(final_s)) =
            (parts.next(), parts.next(), parts.next())
        {
            if matches!(first.len(), 40 | 64) && first.chars().all(|c| c.is_ascii_hexdigit()) {
                if let Ok(num) = final_s.parse::<u32>() {
                    sha = first.to_owned();
                    final_line = num;
                    if let Some((a, t, s)) = cache.get(&sha) {
                        author = a.clone();
                        author_time = *t;
                        summary = s.clone();
                    } else {
                        author.clear();
                        author_time = 0;
                        summary.clear();
                    }
                    continue;
                }
            }
        }
        if let Some(rest) = raw.strip_prefix("author ") {
            author = rest.to_owned();
        } else if let Some(rest) = raw.strip_prefix("author-time ") {
            author_time = rest.parse::<i64>().unwrap_or(0);
        } else if let Some(rest) = raw.strip_prefix("summary ") {
            summary = rest.to_owned();
        }
    }
    Ok(lines_out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::test_repo::TestRepo;

    #[test]
    fn blame_names_the_commit_behind_each_line() {
        let repo = TestRepo::new();
        let first = repo.git(&["rev-parse", "HEAD"]);
        let second = repo.commit("file.txt", "line 1\nline 2\n", "add line 2");
        let lines = git_file_blame(repo.path(), "file.txt").unwrap();
        let seen: Vec<_> = lines
            .iter()
            .map(|line| (line.line, line.sha.as_str(), line.summary.as_str()))
            .collect();
        assert_eq!(
            seen,
            [
                (1, first.as_str(), "initial"),
                (2, second.as_str(), "add line 2")
            ]
        );
        assert!(git_file_blame(repo.path(), "../file.txt").is_err());
    }
}
