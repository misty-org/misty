//! T3 SourceControlRepositoryService.publishRepository (MIT © 2026 T3 Tools Inc.).
//! Add the first remote without replacing any existing one. Publish only the
//! reviewed tip from a disposable bare repository, never run Git in the checkout.
use super::{valid_remote, valid_slug};
use crate::repository::{git::Git, remote::checked_branch};
use git2::{BranchType, ErrorCode, Oid, Repository, RepositoryOpenFlags};
use std::{fs, path::Path, time::Duration};

#[cfg(test)]
mod tests;

const INVALID: &str = "Choose the root of a Git checkout with its own .git directory.";
const BRANCH: &str = "Switch to a local branch before publishing.";
const EXISTING: &str = "This checkout already has a remote. Review its Git settings.";
const CHANGED: &str = "The branch or remote changed. Review the repository again.";
const FAILED: &str = "Couldn’t confirm the push. Check the new repository before trying again.";

fn open(root: &Path) -> Result<Repository, String> {
    // An external worktree's common config and objects need their own grant.
    let dot = root.join(".git");
    let (admin, common) =
        crate::project::maintenance::directories(root, &|p| p == root || p == dot)?
            .ok_or(INVALID)?;
    if admin != dot || common != dot {
        return Err(INVALID.into());
    }
    let repo = Repository::open_ext(
        root,
        RepositoryOpenFlags::NO_SEARCH,
        std::iter::empty::<&Path>(),
    )
    .map_err(|_| INVALID)?;
    if repo
        .workdir()
        .and_then(|p| p.canonicalize().ok())
        .as_deref()
        != Some(root)
        || repo.path().canonicalize().ok().as_ref() != Some(&dot)
        || repo.commondir().canonicalize().ok().as_ref() != Some(&dot)
    {
        return Err(INVALID.into());
    }
    Ok(repo)
}

fn current(repo: &Repository) -> Result<(String, Option<String>), String> {
    let head = repo.find_reference("HEAD").map_err(|_| BRANCH)?;
    let target = head.symbolic_target().ok_or(BRANCH)?;
    let branch = checked_branch(target.strip_prefix("refs/heads/").ok_or(BRANCH)?)?;
    if !git2::Reference::is_valid_name(target) || branch == "HEAD" {
        return Err(BRANCH.into());
    }
    let oid = match repo.find_reference(target) {
        Ok(reference) => {
            let oid = reference.target().ok_or(BRANCH)?;
            repo.find_commit(oid).map_err(|_| BRANCH)?;
            Some(oid.to_string())
        }
        Err(err) if err.code() == ErrorCode::NotFound => None,
        Err(_) => return Err(BRANCH.into()),
    };
    Ok((branch.to_owned(), oid))
}

fn empty(repo: &Repository) -> Result<(), String> {
    // git_remote_list omits an incomplete [remote] section without a URL.
    let config = repo.config().map_err(|_| INVALID)?;
    let mut entries = config.entries(Some(r"^remote\.")).map_err(|_| INVALID)?;
    if entries.next().is_some() || !repo.remotes().map_err(|_| INVALID)?.is_empty() {
        return Err(EXISTING.into());
    }
    Ok(())
}

pub(super) fn inspect(root: &Path) -> Result<(String, Option<String>), String> {
    let repo = open(root)?;
    empty(&repo)?;
    current(&repo)
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Transport {
    Github,
    Gitlab,
    Ssh,
}

fn destination(name: &str, url: &str) -> Result<Transport, String> {
    if !valid_remote(name) {
        return Err(CHANGED.into());
    }
    let (kind, slug) = if let Some(s) = url.strip_prefix("https://github.com/") {
        (Transport::Github, s)
    } else if let Some(s) = url.strip_prefix("https://gitlab.com/") {
        (Transport::Gitlab, s)
    } else if let Some(s) = url
        .strip_prefix("git@github.com:")
        .or_else(|| url.strip_prefix("git@gitlab.com:"))
    {
        (Transport::Ssh, s)
    } else {
        return Err(CHANGED.into());
    };
    let (user, project) = slug
        .strip_suffix(".git")
        .and_then(|s| s.split_once('/'))
        .ok_or(CHANGED)?;
    if !valid_slug(user) || !valid_slug(project) {
        return Err(CHANGED.into());
    }
    Ok(kind)
}

// Reject URL rewrites affecting this destination even though the transfer is
// isolated. Otherwise future ordinary pushes could silently use a different URL.
fn check_remote(repo: &Repository, name: &str, url: &str, attached: bool) -> Result<(), String> {
    let config = repo.config().map_err(|_| INVALID)?;
    let mut entries = config.entries(None).map_err(|_| INVALID)?;
    let url_key = format!("remote.{name}.url");
    let fetch_key = format!("remote.{name}.fetch");
    let fetch = format!("+refs/heads/*:refs/remotes/{name}/*");
    let mut seen = (false, false);
    while let Some(entry) = entries.next() {
        let entry = entry.map_err(|_| INVALID)?;
        let key = entry.name().ok_or(INVALID)?;
        if key.starts_with("url.")
            && (key.ends_with(".insteadof") || key.ends_with(".pushinsteadof"))
            && url.starts_with(entry.value().ok_or(INVALID)?)
        {
            return Err(CHANGED.into());
        }
        if !key.starts_with("remote.") {
            continue;
        }
        if attached && !seen.0 && key == url_key && entry.value() == Some(url) {
            seen.0 = true;
        } else if attached && !seen.1 && key == fetch_key && entry.value() == Some(fetch.as_str()) {
            seen.1 = true;
        } else {
            return Err(CHANGED.into());
        }
    }
    if attached {
        let remote = repo.find_remote(name).map_err(|_| CHANGED)?;
        if seen != (true, true) || remote.url() != Some(url) || remote.pushurl().is_some() {
            return Err(CHANGED.into());
        }
    }
    Ok(())
}

pub(super) fn attach(
    root: &Path,
    branch: &str,
    head: Option<&str>,
    remote_name: &str,
    remote_url: &str,
) -> Result<(), String> {
    destination(remote_name, remote_url)?;
    let repo = open(root)?;
    empty(&repo)?;
    let (local, oid) = current(&repo)?;
    if local != branch || oid.as_deref() != head {
        return Err(CHANGED.into());
    }
    check_remote(&repo, remote_name, remote_url, false)?;
    repo.remote(remote_name, remote_url).map_err(|_| CHANGED)?;
    check_remote(&repo, remote_name, remote_url, true)
}

fn reviewed(
    root: &Path,
    branch: &str,
    head: &str,
    name: &str,
    url: &str,
) -> Result<Repository, String> {
    let repo = open(root)?;
    let (local, oid) = current(&repo)?;
    if local != branch || oid.as_deref() != Some(head) {
        return Err(CHANGED.into());
    }
    check_remote(&repo, name, url, true)?;
    Ok(repo)
}

fn stage(git: &Git, repo: &Repository) -> Result<tempfile::TempDir, String> {
    let temp = tempfile::tempdir().map_err(|_| FAILED)?;
    git.in_dir(temp.path())
        .args(["init", "--bare", "--quiet", "--template="])
        .run()
        .map_err(|_| FAILED)?;
    // Only borrow immutable objects, never copy config, refs, tags, hooks,
    // replacement objects, a user-controlled push refspec or an index.
    let objects = repo.commondir().join("objects");
    let path = crate::project::workspace_spelling(&objects)
        .to_str()
        .ok_or(INVALID)?;
    if !objects.is_dir() || path.contains(['\r', '\n']) {
        return Err(INVALID.into());
    }
    let info = temp.path().join("objects/info");
    fs::create_dir_all(&info).map_err(|_| FAILED)?;
    fs::write(info.join("alternates"), format!("{path}\n")).map_err(|_| FAILED)?;
    Ok(temp)
}

fn push_args(kind: Transport, branch: &str, head: &str, url: &str) -> Vec<String> {
    let mut args = vec![
        "-c",
        "protocol.allow=never",
        "-c",
        "http.followRedirects=false",
        "-c",
        "credential.helper=",
    ];
    match kind {
        Transport::Github => args.extend([
            "-c",
            "protocol.https.allow=always",
            "-c",
            "credential.https://github.com.helper=!gh auth git-credential",
        ]),
        Transport::Gitlab => args.extend([
            "-c",
            "protocol.https.allow=always",
            "-c",
            "credential.https://gitlab.com.helper=!glab auth git-credential",
        ]),
        Transport::Ssh => args.extend(["-c", "protocol.ssh.allow=always"]),
    }
    args.extend([
        "push",
        "--quiet",
        "--no-verify",
        "--no-follow-tags",
        "--recurse-submodules=no",
        "--",
        url,
    ]);
    let mut args: Vec<String> = args.into_iter().map(str::to_owned).collect();
    args.push(format!("{head}:refs/heads/{branch}"));
    args
}

// Upstream setup is best-effort after publication. Never replace existing
// tracking metadata, even if it points to the name of the newly added remote.
fn track(root: &Path, branch: &str, head: &str, name: &str, url: &str) -> Result<(), String> {
    let repo = reviewed(root, branch, head, name, url)?;
    let config = repo.config().map_err(|_| INVALID)?;
    for key in ["remote", "merge", "pushremote"] {
        if !matches!(config.get_entry(&format!("branch.{branch}.{key}")),Err(e) if e.code() == ErrorCode::NotFound)
        {
            return Err(CHANGED.into());
        }
    }
    let short = format!("{name}/{branch}");
    if !matches!(repo.find_branch(&short, BranchType::Local), Err(e) if e.code() == ErrorCode::NotFound)
    {
        return Err(CHANGED.into());
    }
    let reference = format!("refs/remotes/{short}");
    for path in [reference.clone(), format!("logs/{reference}")] {
        let mut dir = repo.commondir().to_owned();
        for part in path.split('/') {
            dir.push(part);
            match fs::symlink_metadata(&dir) {
                Ok(m) if m.is_dir() => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => break,
                _ => return Err(CHANGED.into()),
            }
        }
    }
    let oid = Oid::from_str(head).map_err(|_| CHANGED)?;
    repo.reference(&reference, oid, false, "Publish branch")
        .map_err(|_| CHANGED)?;
    let mut local = repo
        .find_branch(branch, BranchType::Local)
        .map_err(|_| CHANGED)?;
    local
        .set_upstream(Some(&short))
        .map_err(|_| CHANGED.to_owned())
}

pub(super) fn push(
    root: &Path,
    branch: &str,
    head: &str,
    remote_name: &str,
    remote_url: &str,
) -> Result<(), String> {
    let kind = destination(remote_name, remote_url)?;
    let repo = reviewed(root, branch, head, remote_name, remote_url)?;
    let git = Git::find().ok_or(FAILED)?.isolated();
    let dir = stage(&git, &repo)?;
    let args = push_args(kind, branch, head, remote_url);
    reviewed(root, branch, head, remote_name, remote_url)?;
    git.in_dir(dir.path())
        .network()
        .timeout(Duration::from_secs(120))
        .args(args)
        .run()
        .map_err(|_| FAILED)?;
    let _ = track(root, branch, head, remote_name, remote_url);
    Ok(())
}
