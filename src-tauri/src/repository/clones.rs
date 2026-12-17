use std::path::{Component, Path, PathBuf};

use storage::store::Store;
use rusqlite::{params, OptionalExtension};
use serde::Serialize;

use super::git::{Git, CLONE, NO_GIT};
use super::remote;

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RepositoryClone {
    pub remote_key: String,
    pub path: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Checked {
    pub root: PathBuf,
    pub common: PathBuf,
    pub remote: String,
}

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|since| since.as_millis() as i64)
        .unwrap_or(0)
}

fn db_failed(error: rusqlite::Error) -> String {
    format!("Misty couldn't keep track of your copy of the repository: {error}")
}

pub(crate) fn full_path(path: &Path) -> Result<PathBuf, String> {
    let fine = path.is_absolute()
        && !path
            .components()
            .any(|part| matches!(part, Component::ParentDir));
    fine.then(|| path.to_path_buf())
        .ok_or_else(|| "That folder can't be a copy of the repository.".to_string())
}

fn same(left: &Path, right: &Path) -> bool {
    let plain = |path: &Path| -> PathBuf {
        let text = path.to_string_lossy();
        let text = text
            .strip_prefix(r"\\?\")
            .unwrap_or(&text)
            .trim_end_matches(['/', '\\'])
            .to_owned();
        if cfg!(windows) {
            PathBuf::from(text.replace('/', "\\").to_lowercase())
        } else {
            PathBuf::from(text)
        }
    };
    plain(left) == plain(right)
}

fn within(path: &Path, root: &Path) -> bool {
    let (path, root) = (
        path.to_string_lossy().to_lowercase(),
        root.to_string_lossy().to_lowercase(),
    );
    let root = root.trim_end_matches(['/', '\\']);
    path == root || path.starts_with(&format!("{root}/")) || path.starts_with(&format!("{root}\\"))
}

pub(crate) fn inspect(
    git: &Git,
    path: &Path,
    remote_key: &str,
    protected: &[PathBuf],
) -> Result<Checked, String> {
    let path = full_path(path)?;
    let found = git
        .in_dir(&path)
        .args([
            "rev-parse",
            "--path-format=absolute",
            "--show-toplevel",
            "--git-dir",
            "--git-common-dir",
            "--is-bare-repository",
            "--show-prefix",
        ])
        .run()
        .map_err(|failure| {
            if failure.stderr().contains("--path-format") {
                "Misty needs Git 2.31 or newer.".to_string()
            } else {
                failure.plain(None)
            }
        })?
        .lines();
    let [root, git_dir, common, bare, ..] = found.as_slice() else {
        return Err("That folder isn't a Git repository.".into());
    };
    let prefix = found.get(4).map(String::as_str).unwrap_or("");
    if bare == "true" {
        return Err("That repository has no files checked out.".into());
    }
    if !prefix.is_empty() {
        return Err("Pick the repository's own top folder.".into());
    }
    let (root, git_dir, common) = (
        PathBuf::from(root),
        PathBuf::from(git_dir),
        PathBuf::from(common),
    );
    let own_dir = common.file_name().is_some_and(|name| name == ".git")
        && common.parent().is_some_and(|parent| same(parent, &root));
    if !same(&git_dir, &common) || !own_dir {
        return Err("Pick a repository you cloned, not a worktree of another one.".into());
    }
    if protected
        .iter()
        .any(|folder| within(&root, folder) || within(folder, &root))
    {
        return Err("Misty keeps its own data there, so that folder can't be your copy.".into());
    }
    let filters = git
        .in_dir(&root)
        .args([
            "config",
            "--show-scope",
            "--get-regexp",
            r"^filter\..*\.(clean|smudge|process)$",
        ])
        .run();
    if let Ok(filters) = filters {
        let own = filters
            .lines()
            .iter()
            .filter_map(|line| line.split_whitespace().next().map(str::to_owned))
            .any(|scope| scope != "global" && scope != "system");
        if own {
            return Err("Misty won't use that repository: it sets Git filters of its own.".into());
        }
    }
    let remotes = git
        .in_dir(&root)
        .args(["config", "--get-regexp", r"^remote\..*\.url$"])
        .run()
        .map(|output| output.lines())
        .unwrap_or_default();
    let remote = remotes
        .iter()
        .filter_map(|line| line.split_once(' '))
        .find(|(_, url)| remote::remote_key(url).as_deref() == Some(remote_key))
        .and_then(|(name, _)| {
            name.strip_prefix("remote.")?
                .strip_suffix(".url")
                .map(str::to_owned)
        })
        .ok_or_else(|| "That folder is a copy of another repository.".to_string())?;
    if remote.starts_with('-') || remote.is_empty() {
        return Err("That folder is a copy of another repository.".into());
    }
    Ok(Checked {
        root,
        common,
        remote,
    })
}

pub(crate) fn allow(checked: &Checked) {
    ::files::allow_repository_clone(&checked.root, &checked.common);
}

pub(crate) fn lookup(
    db: &Store,
    account: &str,
    remote_key: &str,
) -> Result<Option<PathBuf>, String> {
    let connection = db.connect().map_err(db_failed)?;
    connection
        .query_row(
            "SELECT path FROM repository_clones WHERE account = ?1 AND remote_key = ?2",
            params![account, remote_key],
            |row| row.get::<_, String>(0),
        )
        .optional()
        .map(|path| path.map(PathBuf::from))
        .map_err(db_failed)
}

pub(crate) fn list(db: &Store, account: &str) -> Result<Vec<RepositoryClone>, String> {
    let connection = db.connect().map_err(db_failed)?;
    let mut statement = connection
        .prepare(
            "SELECT remote_key, path FROM repository_clones WHERE account = ?1 ORDER BY remote_key",
        )
        .map_err(db_failed)?;
    let rows = statement
        .query_map(params![account], |row| {
            Ok(RepositoryClone {
                remote_key: row.get(0)?,
                path: row.get(1)?,
            })
        })
        .map_err(db_failed)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(db_failed)
}

fn record(db: &Store, account: &str, remote_key: &str, root: &Path) -> Result<(), String> {
    db.connect()
        .map_err(db_failed)?
        .execute(
            "INSERT INTO repository_clones (account, remote_key, path, added_at) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (account, remote_key) DO UPDATE SET path = excluded.path, added_at = excluded.added_at",
            params![account, remote_key, root.to_string_lossy(), now()],
        )
        .map(drop)
        .map_err(db_failed)
}

pub(crate) fn forget(db: &Store, account: &str, remote_key: &str) -> Result<(), String> {
    db.connect()
        .map_err(db_failed)?
        .execute(
            "DELETE FROM repository_clones WHERE account = ?1 AND remote_key = ?2",
            params![account, remote_key],
        )
        .map(drop)
        .map_err(db_failed)
}

pub(crate) fn checked_clone(
    db: &Store,
    git: &Git,
    account: &str,
    remote_key: &str,
    protected: &[PathBuf],
) -> Result<Option<Checked>, String> {
    let Some(path) = lookup(db, account, remote_key)? else {
        return Ok(None);
    };
    let checked = inspect(git, &path, remote_key, protected)?;
    allow(&checked);
    Ok(Some(checked))
}

pub(crate) fn link(
    db: &Store,
    git: &Git,
    account: &str,
    url: &str,
    path: &Path,
    protected: &[PathBuf],
) -> Result<RepositoryClone, String> {
    let url = remote::checked_url(url)?;
    let key = remote::remote_key(&url).ok_or("That isn't a repository address Misty can use.")?;
    let checked = inspect(git, path, &key, protected)?;
    allow(&checked);
    record(db, account, &key, &checked.root)?;
    Ok(RepositoryClone {
        remote_key: key,
        path: checked.root.to_string_lossy().into_owned(),
    })
}

pub(crate) fn clone_into(
    db: &Store,
    git: &Git,
    account: &str,
    url: &str,
    parent: &Path,
    protected: &[PathBuf],
) -> Result<RepositoryClone, String> {
    let target = clone_to(git, url, parent, protected, false)?;
    link(db, git, account, url, &target, protected)
}

// Project clone attempts only own a fresh child directory. Never remove
// anything on retry, even if the previous attempt failed after checkout.
pub(super) fn clone_to(
    git: &Git,
    url: &str,
    parent: &Path,
    protected: &[PathBuf],
    fresh: bool,
) -> Result<PathBuf, String> {
    let url = remote::checked_url(url)?;
    let name =
        remote::repository_name(&url).ok_or("Misty can't name a folder after that repository.")?;
    let target = full_path(parent)?.join(name);
    if protected
        .iter()
        .any(|folder| within(&target, folder) || within(folder, &target))
    {
        return Err(
            "Misty keeps its own data there, so the repository can't go in that folder.".into(),
        );
    }
    let reaching = remote::host_of(&url);
    let mut command = git.plain().network().timeout(CLONE);
    if fresh {
        // Only stat the exact new child under the parent the person just picked.
        // The parent itself must never become a persistent folder grant.
        if !matches!(target.symlink_metadata(), Err(e) if e.kind() == std::io::ErrorKind::NotFound) {
            return Err("Choose another parent folder. This folder already exists.".into());
        }
        command = command.args([
            "-c", "protocol.allow=never", "-c", "protocol.https.allow=always",
            "-c", "protocol.ssh.allow=always", "-c", "http.followRedirects=false",
        ]);
    }
    command
        .args([
            "clone",
            "--no-recurse-submodules",
            "--origin",
            "origin",
            "--",
        ])
        .arg(&url)
        .arg(&target)
        .run()
        .map_err(|failure| {
            if failure
                .stderr()
                .contains("already exists and is not an empty directory")
            {
                format!(
                    "{} is already there. Pick another folder.",
                    target.display()
                )
            } else {
                failure.plain(reaching.as_deref())
            }
        })?;
    Ok(target)
}

pub(super) fn remember_project(
    db: &Store,
    account: &str,
    remote_key: &str,
    checked: Checked,
) -> Result<RepositoryClone, String> {
    let path = checked.root.to_str().ok_or("Choose a folder with a readable name.")?;
    let changed = db.connect().map_err(db_failed)?.execute(
        "INSERT INTO repository_clones (account, remote_key, path, added_at) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT (account, remote_key) DO NOTHING",
        params![account, remote_key, path, now()],
    ).map_err(db_failed)?;
    if changed == 0 && lookup(db, account, remote_key)?.as_deref() != Some(checked.root.as_path()) {
        return Err("Another copy is already linked to this account. Choose that copy.".into());
    }
    allow(&checked);
    Ok(RepositoryClone { remote_key: remote_key.into(), path: path.into() })
}

pub(crate) fn allow_all(db: &Store) {
    let Some(git) = Git::find() else {
        return;
    };
    let Ok(connection) = db.connect() else {
        return;
    };
    let Ok(mut statement) = connection.prepare("SELECT remote_key, path FROM repository_clones")
    else {
        return;
    };
    let rows: Vec<(String, String)> = statement
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .map(|rows| rows.flatten().collect())
        .unwrap_or_default();
    for (key, path) in rows {
        if let Ok(checked) = inspect(&git, Path::new(&path), &key, &[]) {
            allow(&checked);
        }
    }
}

pub(crate) fn require_git() -> Result<Git, String> {
    Git::find().ok_or_else(|| NO_GIT.to_string())
}
