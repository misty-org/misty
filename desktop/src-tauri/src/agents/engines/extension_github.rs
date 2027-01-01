//! Reads an extension repository from GitHub, a few plain text files at most.

use super::*;

pub(super) fn valid_segment(value: &str) -> bool {
    !value.is_empty()
        && !value.starts_with('-')
        && !value.starts_with('.')
        && value != ".."
        && value.len() <= 100
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.')
}

pub fn parse_github_repo_url(raw: &str) -> Result<(String, String, String), String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Enter a GitHub repository URL (for example, github.com/owner/repo).".into());
    }
    let normalized = if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        trimmed.to_owned()
    } else if trimmed.starts_with("github.com/") {
        format!("https://{trimmed}")
    } else if !trimmed.contains("://") && trimmed.split('/').count() == 2 {
        format!("https://github.com/{trimmed}")
    } else {
        return Err("Only public GitHub repository URLs are supported.".into());
    };

    let parsed = url::Url::parse(&normalized)
        .map_err(|_| "That GitHub repository URL could not be parsed.".to_owned())?;
    if parsed.scheme() != "https"
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.host_str().map(str::to_ascii_lowercase).as_deref() != Some("github.com")
    {
        return Err("Only https://github.com/owner/repo URLs are supported.".into());
    }

    let parts: Vec<&str> = parsed
        .path_segments()
        .map(|segs| segs.filter(|s| !s.is_empty()).collect())
        .unwrap_or_default();
    if parts.len() < 2 {
        return Err("Include both the owner and repository name (github.com/owner/repo).".into());
    }
    let owner = parts[0];
    let repo = parts[1].strip_suffix(".git").unwrap_or(parts[1]);
    if !valid_segment(owner) || !valid_segment(repo) {
        return Err("That GitHub owner or repository name contains unsupported characters.".into());
    }
    Ok((
        owner.to_owned(),
        repo.to_owned(),
        format!("https://github.com/{owner}/{repo}"),
    ))
}

pub(super) fn is_unsafe_path(path: &str) -> bool {
    path.is_empty()
        || path.starts_with('/')
        || path.starts_with('-')
        || path.contains('\\')
        || path.split('/').any(|seg| seg == "..")
}

pub(super) fn is_binary_path(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    BINARY_EXTENSIONS.iter().any(|ext| lower.ends_with(ext))
}

pub(super) fn is_interesting_text(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    if MANIFEST_CANDIDATES
        .iter()
        .any(|candidate| lower == candidate.to_ascii_lowercase())
    {
        return true;
    }
    if lower.ends_with("skill.md") {
        return true;
    }
    lower.ends_with(".sh")
        || lower.ends_with(".bash")
        || lower.ends_with(".zsh")
        || lower.ends_with(".ps1")
        || lower.ends_with(".bat")
        || lower.ends_with(".cmd")
}

pub(super) fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    format!("{:x}", hasher.finalize())
}

pub(super) async fn fetch_raw_file(
    http: &reqwest::Client,
    owner: &str,
    repo: &str,
    commit_sha: &str,
    path: &str,
) -> Result<Option<FetchedRepoFile>, String> {
    if is_unsafe_path(path) {
        return Ok(Some(FetchedRepoFile {
            path: path.to_owned(),
            content: None,
            is_binary: false,
            sha256: None,
        }));
    }
    let url = format!("https://raw.githubusercontent.com/{owner}/{repo}/{commit_sha}/{path}");
    let resp = http
        .get(url)
        .send()
        .await
        .map_err(|_| "Could not reach raw.githubusercontent.com.".to_owned())?;
    if resp.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    if !resp.status().is_success() {
        return Err(format!(
            "GitHub returned HTTP {} for {path}.",
            resp.status().as_u16()
        ));
    }
    let bytes = resp
        .bytes()
        .await
        .map_err(|_| format!("Could not read {path} from GitHub."))?;
    if bytes.len() > MAX_FILE_BYTES {
        return Err(format!("{path} exceeds the 256 KB extension file limit."));
    }
    let hash = sha256_hex(&bytes);
    match std::str::from_utf8(&bytes) {
        Ok(text) => Ok(Some(FetchedRepoFile {
            path: path.to_owned(),
            content: Some(text.to_owned()),
            is_binary: false,
            sha256: Some(hash),
        })),
        Err(_) => Ok(Some(FetchedRepoFile {
            path: path.to_owned(),
            content: None,
            is_binary: true,
            sha256: Some(hash),
        })),
    }
}

pub(super) async fn fetch_github_repo_inner(repo_url: &str) -> Result<FetchedGitHubRepo, String> {
    let (owner, repo, canonical_url) = parse_github_repo_url(repo_url)?;
    let http = crate::config::support::http_client()
        .map_err(|_| "Could not initialize HTTP client.".to_owned())?;

    let meta: RepoMeta = http
        .get(format!("https://api.github.com/repos/{owner}/{repo}"))
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|_| "Could not reach GitHub API.".to_owned())?
        .error_for_status()
        .map_err(|e| {
            format!(
                "Could not load repository {owner}/{repo} from GitHub ({}).",
                e.status().map(|s| s.as_u16()).unwrap_or(0)
            )
        })?
        .json()
        .await
        .map_err(|_| "GitHub returned an unexpected repository response.".to_owned())?;

    let commit: CommitMeta = http
        .get(format!(
            "https://api.github.com/repos/{owner}/{repo}/commits/{}",
            meta.default_branch
        ))
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|_| "Could not resolve repository commit SHA.".to_owned())?
        .error_for_status()
        .map_err(|_| "Could not resolve repository default branch.".to_owned())?
        .json()
        .await
        .map_err(|_| "GitHub returned an unexpected commit response.".to_owned())?;

    let tree: TreeResponse = http
        .get(format!(
            "https://api.github.com/repos/{owner}/{repo}/git/trees/{}?recursive=1",
            commit.sha
        ))
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|_| "Could not list repository files.".to_owned())?
        .error_for_status()
        .map_err(|_| "Could not read repository tree from GitHub.".to_owned())?
        .json()
        .await
        .map_err(|_| "GitHub returned an unexpected file tree response.".to_owned())?;

    let mut files = Vec::new();
    let mut fetched_count = 0usize;
    let mut truncated = tree.truncated;
    let mut digest_hasher = Sha256::new();
    digest_hasher.update(commit.sha.as_bytes());

    for entry in &tree.tree {
        if entry.entry_type != "blob" {
            continue;
        }
        if is_unsafe_path(&entry.path) {
            files.push(FetchedRepoFile {
                path: entry.path.clone(),
                content: None,
                is_binary: false,
                sha256: None,
            });
            continue;
        }
        if is_binary_path(&entry.path) {
            files.push(FetchedRepoFile {
                path: entry.path.clone(),
                content: None,
                is_binary: true,
                sha256: None,
            });
            continue;
        }
        if !is_interesting_text(&entry.path) {
            continue;
        }
        if entry.size.unwrap_or(0) > MAX_FILE_BYTES {
            truncated = true;
            continue;
        }
        if fetched_count >= MAX_TREE_SCAN_FILES {
            truncated = true;
            break;
        }
        fetched_count += 1;
        if let Some(file) = fetch_raw_file(&http, &owner, &repo, &commit.sha, &entry.path).await? {
            if let Some(hash) = &file.sha256 {
                digest_hasher.update(file.path.as_bytes());
                digest_hasher.update(hash.as_bytes());
            }
            files.push(file);
        }
    }

    Ok(FetchedGitHubRepo {
        repo_url: canonical_url,
        owner,
        repo,
        default_branch: meta.default_branch,
        commit_sha: commit.sha,
        description: meta.description,
        files,
        truncated,
        digest_sha256: format!("{:x}", digest_hasher.finalize()),
    })
}
