use std::path::{Path, PathBuf};

use storage::store::Store;
use ::files::fs;
use rusqlite::{params, OptionalExtension};

use super::clones::{self, Checked};
use super::git::{Git, Run, FETCH};
use super::remote;

const SYNC_DIR: &str = ".misty-sync";
const OUTPUTS: &str = crate::engines::chat_folder::OUTPUTS;
const EXCLUDED: [&str; 2] = ["/.misty-sync/", "/outputs/"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ThreadWorktree {
    pub thread: String,
    pub folder: PathBuf,
    pub clone: PathBuf,
    pub admin: PathBuf,
    pub remote_key: String,
    pub base: String,
}

impl ThreadWorktree {
    pub(crate) fn git<'a>(&self, git: &'a Git) -> Run<'a> {
        git.in_worktree(&self.admin, &self.folder)
    }
}

fn io_failed(error: std::io::Error) -> String {
    format!("Misty couldn't set up the thread's folder: {error}")
}

fn db_failed(error: rusqlite::Error) -> String {
    format!("Misty couldn't keep track of the thread's folder: {error}")
}

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|since| since.as_millis() as i64)
        .unwrap_or(0)
}

pub(super) fn owner_of(db: &Store, thread: &str) -> Result<(String, PathBuf), String> {
    let folder = crate::engines::chat_folder::thread_folder(db, thread)?;
    let owner = crate::engines::chat_folder::chat_of_folder(db, &folder)
        .ok_or("That thread can't have a folder.")?;
    Ok((owner, folder))
}

pub(crate) fn recorded(
    db: &Store,
    account: &str,
    thread: &str,
) -> Result<Option<ThreadWorktree>, String> {
    let (owner, _) = owner_of(db, thread)?;
    let connection = db.connect().map_err(db_failed)?;
    connection
        .query_row(
            "SELECT folder, clone, admin, remote_key, base FROM repository_worktrees WHERE account = ?1 AND thread = ?2",
            params![account, owner],
            |row| {
                Ok(ThreadWorktree {
                    thread: owner.clone(),
                    folder: PathBuf::from(row.get::<_, String>(0)?),
                    clone: PathBuf::from(row.get::<_, String>(1)?),
                    admin: PathBuf::from(row.get::<_, String>(2)?),
                    remote_key: row.get(3)?,
                    base: row.get(4)?,
                })
            },
        )
        .optional()
        .map_err(db_failed)
}

// A comparison may launch only in the detached checkout made for this exact
// local conversation, never an ordinary chat folder or its side-chat parent.
pub(crate) fn comparison_folder(
    db: &Store,
    account: &str,
    thread: &str,
    base: &str,
) -> Result<PathBuf, String> {
    let refused = "The comparison worktree changed. Check its folder and start again.";
    let base = remote::checked_commit(base)?;
    let tree = recorded(db, account, thread)?.ok_or(refused)?;
    let dot_git = tree.folder.join(".git");
    if tree.thread != thread
        || tree.base != base
        || tree.folder != crate::engines::chat_folder::thread_folder(db, thread)?
        || !clones::list(db, account)?.iter().any(|link| {
            link.remote_key == tree.remote_key && same_place(Path::new(&link.path), &tree.clone)
        })
        || !fs::symlink_metadata(&tree.folder).is_ok_and(|m| m.file_type().is_dir())
        || !fs::symlink_metadata(&dot_git).is_ok_and(|m| m.file_type().is_file())
        || !fs::symlink_metadata(&tree.admin).is_ok_and(|m| m.file_type().is_dir())
        || !tree.admin.parent().is_some_and(|parent| {
            same_place(parent, &tree.clone.join(".git").join("worktrees"))
        })
        || !fs::read_to_string(&dot_git).is_ok_and(|text| {
            text.trim_end() == format!("gitdir: {}", tree.admin.to_string_lossy())
        })
        || !fs::read_to_string(tree.admin.join("HEAD")).is_ok_and(|head| head.trim() == base)
    {
        return Err(refused.into());
    }
    Ok(tree.folder)
}

fn record(db: &Store, account: &str, worktree: &ThreadWorktree) -> Result<(), String> {
    db.connect()
        .map_err(db_failed)?
        .execute(
            "INSERT INTO repository_worktrees (account, thread, remote_key, clone, admin, folder, base, added_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT (account, thread) DO UPDATE SET remote_key = excluded.remote_key, clone = excluded.clone,
                 admin = excluded.admin, folder = excluded.folder, base = excluded.base",
            params![
                account,
                worktree.thread,
                worktree.remote_key,
                worktree.clone.to_string_lossy(),
                worktree.admin.to_string_lossy(),
                worktree.folder.to_string_lossy(),
                worktree.base,
                now()
            ],
        )
        .map(drop)
        .map_err(db_failed)
}

fn unrecord(db: &Store, account: &str, thread: &str) -> Result<(), String> {
    db.connect()
        .map_err(db_failed)?
        .execute(
            "DELETE FROM repository_worktrees WHERE account = ?1 AND thread = ?2",
            params![account, thread],
        )
        .map(drop)
        .map_err(db_failed)
}

pub(crate) fn has_commit(git: &Git, root: &Path, commit: &str) -> bool {
    git.in_dir(root)
        .args(["cat-file", "-e", &format!("{commit}^{{commit}}")])
        .ok()
}

pub(crate) fn fetch_commit(
    git: &Git,
    checked: &Checked,
    commit: &str,
    reaching: &str,
) -> Result<(), String> {
    if has_commit(git, &checked.root, commit) {
        return Ok(());
    }
    let by_commit = git
        .in_dir(&checked.root)
        .network()
        .timeout(FETCH)
        .args([
            "fetch",
            "--no-tags",
            "--no-recurse-submodules",
            &checked.remote,
            commit,
        ])
        .run();
    if by_commit.is_ok() && has_commit(git, &checked.root, commit) {
        return Ok(());
    }
    git.in_dir(&checked.root)
        .network()
        .timeout(FETCH)
        .args([
            "fetch",
            "--no-tags",
            "--no-recurse-submodules",
            &checked.remote,
        ])
        .run()
        .map_err(|failure| failure.plain(Some(reaching)))?;
    if has_commit(git, &checked.root, commit) {
        Ok(())
    } else {
        Err(format!(
            "This thread starts from a commit that isn't on {reaching} yet."
        ))
    }
}

fn only_misty_files(folder: &Path) -> Result<bool, String> {
    if !fs::exists(folder) {
        return Ok(true);
    }
    for entry in fs::read_dir(folder).map_err(io_failed)? {
        let name = entry.map_err(io_failed)?.file_name();
        if name != SYNC_DIR && name != OUTPUTS {
            return Ok(false);
        }
    }
    Ok(true)
}

fn set_aside(folder: &Path) -> Result<Option<PathBuf>, String> {
    if !fs::exists(folder) {
        return Ok(None);
    }
    let name = folder
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("thread");
    let aside = folder.with_file_name(format!("{name}.aside-{}", uuid::Uuid::new_v4().simple()));
    fs::rename(folder, &aside).map_err(io_failed)?;
    Ok(Some(aside))
}

fn merge_back(from: &Path, into: &Path) -> Result<bool, String> {
    let mut whole = true;
    for entry in fs::read_dir(from).map_err(io_failed)? {
        let entry = entry.map_err(io_failed)?;
        let source = entry.path();
        let target = into.join(entry.file_name());
        let source_dir = fs::symlink_metadata(&source).is_ok_and(|meta| meta.file_type().is_dir());
        match fs::symlink_metadata(&target) {
            Err(_) => fs::rename(&source, &target).map_err(io_failed)?,
            Ok(meta) if meta.file_type().is_dir() && source_dir => {
                if merge_back(&source, &target)? {
                    let _ = fs::remove_dir(&source);
                } else {
                    whole = false;
                }
            }
            Ok(_) => whole = false,
        }
    }
    Ok(whole)
}

fn bring_back(aside: Option<PathBuf>, folder: &Path) -> Result<(), String> {
    let Some(aside) = aside else {
        return Ok(());
    };
    if !fs::exists(folder) {
        return fs::rename(&aside, folder).map_err(io_failed);
    }
    if merge_back(&aside, folder)? {
        let _ = fs::remove_dir(&aside);
    }
    Ok(())
}

fn exclude_misty_folders(common: &Path) -> Result<(), String> {
    let info = common.join("info");
    if !fs::is_dir(&info) {
        fs::create_dir(&info).map_err(io_failed)?;
    }
    let file = info.join("exclude");
    let current = fs::read_to_string(&file).unwrap_or_default();
    let missing: Vec<&str> = EXCLUDED
        .iter()
        .copied()
        .filter(|line| !current.lines().any(|have| have.trim() == *line))
        .collect();
    if missing.is_empty() {
        return Ok(());
    }
    let mut next = current;
    if !next.is_empty() && !next.ends_with('\n') {
        next.push('\n');
    }
    for line in missing {
        next.push_str(line);
        next.push('\n');
    }
    fs::write(&file, next).map_err(io_failed)
}

pub(super) fn same_place(left: &Path, right: &Path) -> bool {
    match (fs::canonicalize(left), fs::canonicalize(right)) {
        (Ok(left), Ok(right)) => left == right,
        _ => false,
    }
}

fn admin_of(git: &Git, folder: &Path, common: &Path) -> Result<PathBuf, String> {
    let admin = git
        .in_dir(folder)
        .args(["rev-parse", "--path-format=absolute", "--git-dir"])
        .run()
        .map_err(|failure| failure.plain(None))?
        .text();
    let admin = PathBuf::from(admin);
    let home = common.join("worktrees");
    if admin
        .parent()
        .is_some_and(|parent| same_place(parent, &home))
    {
        Ok(admin)
    } else {
        Err("Git put the thread's folder somewhere Misty didn't expect.".into())
    }
}

pub(crate) fn repair_git_file(worktree: &ThreadWorktree) {
    let file = worktree.folder.join(".git");
    let wanted = format!("gitdir: {}\n", worktree.admin.to_string_lossy());
    let is_file = fs::symlink_metadata(&file).is_ok_and(|meta| meta.file_type().is_file());
    let missing = fs::symlink_metadata(&file).is_err();
    if (is_file && fs::read_to_string(&file).ok().as_deref() != Some(wanted.as_str())) || missing {
        let _ = fs::write(&file, wanted);
    }
}

fn locked_down(folder: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(folder, std::fs::Permissions::from_mode(0o700));
    }
    let _ = fs::create_dir_all(folder.join(OUTPUTS));
}

pub(crate) fn ensure(
    db: &Store,
    git: &Git,
    account: &str,
    thread: &str,
    url: &str,
    base: &str,
    protected: &[PathBuf],
) -> Result<ThreadWorktree, String> {
    let url = remote::checked_url(url)?;
    let remote_key =
        remote::remote_key(&url).ok_or("That isn't a repository address Misty can use.")?;
    let base = remote::checked_commit(base)?.to_owned();
    let checked = clones::checked_clone(db, git, account, &remote_key, protected)?
        .ok_or("Set up the repository on this device first.")?;
    let (owner, folder) = owner_of(db, thread)?;
    if let Some(existing) = recorded(db, account, &owner)? {
        if existing.remote_key != remote_key || !same_place(&existing.clone, &checked.root) {
            return Err("This thread's folder belongs to another copy of the repository.".into());
        }
        if fs::is_dir(&existing.admin) && fs::is_dir(&existing.folder) {
            repair_git_file(&existing);
            if existing
                .git(git)
                .args(["rev-parse", "--verify", "HEAD"])
                .ok()
            {
                locked_down(&existing.folder);
                return Ok(existing);
            }
        }
        forget_thread(db, account, &owner)?;
    }
    let reaching = remote::host_of(&url).unwrap_or_else(|| "the repository".into());
    fetch_commit(git, &checked, &base, &reaching)?;
    create(db, git, account, owner, checked, remote_key, base, folder)
}

// Worker assignments share the detached checkout code but may never fetch.
pub(super) fn create(
    db: &Store,
    git: &Git,
    account: &str,
    owner: String,
    checked: Checked,
    remote_key: String,
    base: String,
    folder: PathBuf,
) -> Result<ThreadWorktree, String> {
    if !only_misty_files(&folder)? {
        return Err(
            "The thread's folder already holds files, so Misty can't put the repository there."
                .into(),
        );
    }
    let aside = set_aside(&folder)?;
    let added = git
        .in_dir(&checked.root)
        .args([
            "worktree",
            "add",
            "--detach",
            "--lock",
            "--reason",
            "Misty thread",
            "--",
        ])
        .arg(&folder)
        .arg(&base)
        .run();
    if let Err(failure) = added {
        let _ = bring_back(aside, &folder);
        return Err(failure.plain(None));
    }
    let admin = match admin_of(git, &folder, &checked.common) {
        Ok(admin) => admin,
        Err(error) => {
            let _ = remove_worktree(git, &checked.root, &folder);
            let _ = bring_back(aside, &folder);
            return Err(error);
        }
    };
    bring_back(aside, &folder)?;
    exclude_misty_folders(&checked.common)?;
    let worktree = ThreadWorktree {
        thread: owner,
        folder,
        clone: checked.root,
        admin,
        remote_key,
        base,
    };
    record(db, account, &worktree)?;
    locked_down(&worktree.folder);
    Ok(worktree)
}

fn remove_worktree(git: &Git, root: &Path, folder: &Path) -> Result<(), String> {
    let _ = git
        .in_dir(root)
        .args(["worktree", "unlock", "--"])
        .arg(folder)
        .run();
    git.in_dir(root)
        .args(["worktree", "remove", "--force", "--force", "--"])
        .arg(folder)
        .run()
        .map(drop)
        .map_err(|failure| failure.plain(None))
}

pub(crate) fn forget_thread(db: &Store, account: &str, thread: &str) -> Result<(), String> {
    let Some(worktree) = recorded(db, account, thread)? else {
        return Ok(());
    };
    if crate::engines::chat_folder::chat_of_folder(db, &worktree.folder).as_deref()
        != Some(worktree.thread.as_str())
    {
        return unrecord(db, account, &worktree.thread);
    }
    if let Some(git) = Git::find() {
        let _ = clones::checked_clone(db, &git, account, &worktree.remote_key, &[]);
        if fs::is_dir(&worktree.admin) {
            if !fs::exists(&worktree.folder) {
                let _ = fs::create_dir_all(&worktree.folder);
            }
            repair_git_file(&worktree);
            let _ = remove_worktree(&git, &worktree.clone, &worktree.folder);
        }
    }
    unrecord(db, account, &worktree.thread)
}

pub(crate) fn tidy(db: &Store) {
    let Ok(connection) = db.connect() else {
        return;
    };
    let Ok(mut statement) =
        connection.prepare("SELECT account, thread, folder FROM repository_worktrees")
    else {
        return;
    };
    let rows: Vec<(String, String, String)> = statement
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
        .map(|rows| rows.flatten().collect())
        .unwrap_or_default();
    drop(statement);
    drop(connection);
    for (account, thread, folder) in rows {
        if !fs::exists(Path::new(&folder)) {
            let _ = forget_thread(db, &account, &thread);
        }
    }
}
