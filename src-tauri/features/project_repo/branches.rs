use std::path::{Path, PathBuf};

use git2::{BranchType, Delta, DiffOptions, Oid, Repository, WorktreeAddOptions};
use rusqlite::{params, OptionalExtension};
use serde::Serialize;

use super::record::{valid_branch_name, valid_username};
use super::sync::REMOTE_PREFIX;

pub const MAIN: &str = crate::known_names::DEFAULT_BRANCH;
const MAX_OUTGOING_FILE: u64 = 50 * 1024 * 1024;

pub fn check_new_branch(username: &str, name: &str, existing: &[String]) -> Result<String, String> {
    let name = name.trim();
    if !valid_username(username) {
        return Err("Your Misty username can't start a branch name.".into());
    }
    if !name.starts_with(&format!("{username}/")) {
        return Err(format!("Your branches start with {username}/."));
    }
    if name == MAIN || !valid_branch_name(name) {
        return Err("Use letters, numbers, dashes, dots and slashes after your name.".into());
    }
    if name.len() > 120 {
        return Err("That branch name is too long.".into());
    }
    let folded = name.to_lowercase();
    if existing.iter().any(|other| other.to_lowercase() == folded) {
        return Err("There's already a branch with that name.".into());
    }
    if existing.iter().any(|other| {
        let other = other.to_lowercase();
        other.starts_with(&format!("{folded}/")) || folded.starts_with(&format!("{other}/"))
    }) {
        return Err("That name would sit inside another branch's name.".into());
    }
    Ok(name.to_owned())
}

pub fn suggest_branch(username: &str, words: &str, existing: &[String]) -> String {
    let mut slug = String::new();
    for c in words.chars().flat_map(char::to_lowercase) {
        if c.is_ascii_alphanumeric() {
            slug.push(c);
        } else if !slug.ends_with('-') && !slug.is_empty() {
            slug.push('-');
        }
        if slug.len() >= 40 {
            break;
        }
    }
    let slug = slug.trim_matches('-');
    let slug = if slug.is_empty() { "work" } else { slug };
    free_name(username, slug, existing)
}

pub fn branch_from_slug(username: &str, slug: &str, existing: &[String]) -> Option<String> {
    let slug = slug.trim();
    let fine = (2..=40).contains(&slug.len())
        && slug.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !slug.starts_with('-')
        && !slug.ends_with('-')
        && !slug.contains("--");
    if !fine {
        return None;
    }
    let name = free_name(username, slug, existing);
    check_new_branch(username, &name, existing).ok()
}

fn free_name(username: &str, slug: &str, existing: &[String]) -> String {
    let base = format!("{username}/{slug}");
    let mut candidate = base.clone();
    let mut n = 2;
    while check_new_branch(username, &candidate, existing).is_err() && n < 1000 {
        candidate = format!("{base}-{n}");
        n += 1;
    }
    candidate
}

pub fn blocked_path(path: &str) -> Option<&'static str> {
    let lower = path.to_lowercase();
    let parts: Vec<&str> = lower.split('/').collect();
    let name = *parts.last().unwrap_or(&"");
    let dir_named = |names: &[&str]| parts[..parts.len().saturating_sub(1)].iter().any(|part| names.contains(part));
    if name == ".env" || (name.starts_with(".env.") && !name.ends_with(".example") && !name.ends_with(".sample")) {
        return Some("a secrets file");
    }
    if [".pem", ".key", ".p12", ".pfx", ".keystore", ".jks"].iter().any(|ext| name.ends_with(ext))
        || ["id_rsa", "id_ed25519", "id_ecdsa", "credentials.json", ".npmrc", ".pypirc", ".netrc"].contains(&name)
    {
        return Some("a key or credentials file");
    }
    if dir_named(&["node_modules", ".venv", "venv", "__pycache__", "vendor", ".gradle", "pods"]) {
        return Some("installed dependencies");
    }
    if dir_named(&["target", "dist", "build", ".next", "out", ".turbo", "coverage", "deriveddata"]) {
        return Some("build output");
    }
    if name == ".ds_store" || name == "thumbs.db" {
        return Some("a system file");
    }
    let media = [
        ".png", ".jpg", ".jpeg", ".gif", ".webp", ".heic", ".psd", ".tif", ".tiff", ".mp4", ".mov", ".mkv", ".webm",
        ".avi", ".mp3", ".wav", ".flac", ".aac", ".m4a", ".zip", ".tar", ".gz", ".7z", ".rar", ".dmg", ".iso", ".pdf",
        ".blend", ".fbx", ".glb", ".exr", ".parquet", ".sqlite", ".db",
    ];
    if media.iter().any(|ext| name.ends_with(ext)) {
        return Some("an asset that belongs in the Project's artifacts");
    }
    None
}

pub fn check_outgoing(repo: &Repository, from: Option<Oid>, to: Oid) -> Result<(), String> {
    let new_tree = repo.find_commit(to).and_then(|commit| commit.tree()).map_err(|error| error.message().to_owned())?;
    let old_tree = match from {
        Some(from) => Some(repo.find_commit(from).and_then(|commit| commit.tree()).map_err(|error| error.message().to_owned())?),
        None => None,
    };
    let mut options = DiffOptions::new();
    options.include_typechange(true);
    let diff = repo
        .diff_tree_to_tree(old_tree.as_ref(), Some(&new_tree), Some(&mut options))
        .map_err(|error| error.message().to_owned())?;
    let mut refused = Vec::new();
    for delta in diff.deltas() {
        if !matches!(delta.status(), Delta::Added | Delta::Modified | Delta::Renamed | Delta::Copied | Delta::Typechange) {
            continue;
        }
        let file = delta.new_file();
        let Some(path) = file.path().and_then(Path::to_str) else { continue };
        if let Some(why) = blocked_path(path) {
            refused.push(format!("{path} ({why})"));
        } else if file.size() > MAX_OUTGOING_FILE {
            refused.push(format!("{path} (over 50 MB)"));
        }
        if refused.len() >= 20 {
            break;
        }
    }
    if refused.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "Misty won't send these with the branch: {}. Take them out of the branch's commits and add them to .gitignore.",
            refused.join(", ")
        ))
    }
}

pub const IGNORE_RULES: [&str; 12] = [
    ".env", ".env.*", "!.env.example", "*.pem", "*.key", "node_modules/", "target/", "dist/", "build/", ".venv/",
    "__pycache__/", ".DS_Store",
];

pub fn gitignore_fixes(current: &str) -> Vec<&'static str> {
    let have: Vec<&str> = current.lines().map(str::trim).filter(|line| !line.is_empty() && !line.starts_with('#')).collect();
    IGNORE_RULES
        .iter()
        .copied()
        .filter(|rule| {
            let bare = rule.trim_matches('/');
            !have.iter().any(|line| line.trim_matches('/') == bare)
        })
        .collect()
}

pub fn propose_gitignore(repo: &Repository, username: &str) -> Result<String, String> {
    let git = |error: git2::Error| error.message().to_owned();
    let existing = existing_branches(repo);
    let branch = check_new_branch(username, &suggest_branch(username, "gitignore", &existing), &existing)?;
    let base = repo
        .find_reference(&format!("{REMOTE_PREFIX}{MAIN}"))
        .or_else(|_| repo.find_reference(&format!("refs/heads/{MAIN}")))
        .and_then(|reference| reference.peel_to_commit())
        .ok();
    let base_tree = base.as_ref().map(|commit| commit.tree()).transpose().map_err(git)?;
    let current = base_tree
        .as_ref()
        .and_then(|tree| tree.get_name(".gitignore").map(|entry| entry.id()))
        .and_then(|id| repo.find_blob(id).ok())
        .map(|blob| String::from_utf8_lossy(blob.content()).into_owned())
        .unwrap_or_default();
    let missing = gitignore_fixes(&current);
    if missing.is_empty() {
        return Err("Main's .gitignore already has every line Misty checks for.".into());
    }
    let mut text = current;
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    for line in missing {
        text.push_str(line);
        text.push('\n');
    }
    let blob = repo.blob(text.as_bytes()).map_err(git)?;
    let mut builder = repo.treebuilder(base_tree.as_ref()).map_err(git)?;
    builder.insert(".gitignore", blob, 0o100644).map_err(git)?;
    let tree = repo.find_tree(builder.write().map_err(git)?).map_err(git)?;
    let signature = repo
        .signature()
        .or_else(|_| git2::Signature::now(username, &format!("{username}@users.misty")))
        .map_err(git)?;
    let parents: Vec<&git2::Commit> = base.iter().collect();
    let commit = repo
        .commit(None, &signature, &signature, "Ignore secrets, dependencies and build output", &tree, &parents)
        .and_then(|id| repo.find_commit(id))
        .map_err(git)?;
    repo.branch(&branch, &commit, false).map_err(git)?;
    Ok(branch)
}

pub fn head_is_main(folder: &Path) -> bool {
    let Ok(repo) = Repository::discover(folder) else { return false };
    let Ok(head) = repo.head() else { return false };
    !head.is_branch() || head.shorthand() == Some(MAIN)
}

#[derive(Serialize, Clone)]
pub struct ChatBranch {
    pub project_id: String,
    pub branch: String,
    pub mode: String,
    pub folder: String,
}

pub fn chat_branch(store: &database::store::Store, account: &str, conversation: &str) -> Option<ChatBranch> {
    let connection = store.connect().ok()?;
    connection
        .query_row(
            "SELECT project_id, branch, mode, folder FROM project_chat_branches WHERE account = ?1 AND conversation = ?2",
            params![account, conversation],
            |row| Ok(ChatBranch { project_id: row.get(0)?, branch: row.get(1)?, mode: row.get(2)?, folder: row.get(3)? }),
        )
        .optional()
        .ok()
        .flatten()
}

pub fn run_folder(store: &database::store::Store, account: &str, conversation: &str) -> Option<Result<PathBuf, String>> {
    let found = chat_branch(store, account, conversation)?;
    let folder = PathBuf::from(&found.folder);
    let repo = match Repository::open(&folder) {
        Ok(repo) => repo,
        Err(_) => return Some(Err("This chat's branch folder is gone.".into())),
    };
    let on = repo.head().ok().filter(|head| head.is_branch()).and_then(|head| head.shorthand().map(str::to_owned));
    Some(match on {
        Some(branch) if branch == MAIN => Err("Nobody works on main. Pick or make a branch of yours for this chat.".into()),
        Some(branch) if branch == found.branch => {
            super::live::watch(account, &found.project_id, &branch, &folder);
            Ok(folder)
        }
        _ => Err(format!("This chat works on {}, but its folder isn't on that branch now.", found.branch)),
    })
}

fn folder_slug(conversation: &str) -> Result<String, String> {
    let fine = !conversation.is_empty()
        && conversation.len() <= 128
        && conversation.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    fine.then(|| conversation.to_owned()).ok_or_else(|| "That chat can't have a folder.".into())
}

pub fn existing_branches(repo: &Repository) -> Vec<String> {
    let mut names = Vec::new();
    if let Ok(references) = repo.references_glob(&format!("{REMOTE_PREFIX}*")) {
        names.extend(references.flatten().filter_map(|reference| reference.name()?.strip_prefix(REMOTE_PREFIX).map(str::to_owned)));
    }
    if let Ok(branches) = repo.branches(Some(BranchType::Local)) {
        names.extend(branches.flatten().filter_map(|(branch, _)| branch.name().ok().flatten().map(str::to_owned)));
    }
    names.sort();
    names.dedup();
    names
}

pub fn start_branch(clone: &Path, worktrees: &Path, conversation: &str, branch: &str, mode: &str, username: &str, existing_ok: bool) -> Result<PathBuf, String> {
    let repo = Repository::open(clone).map_err(|error| error.message().to_owned())?;
    let existing = existing_branches(&repo);
    let mine = existing.iter().any(|name| name == branch);
    if mine && existing_ok {
        if super::record::branch_owner(branch) != Some(username) {
            return Err("You can only work on your own branches.".into());
        }
    } else {
        check_new_branch(username, branch, &existing)?;
    }
    if repo.find_branch(branch, BranchType::Local).is_err() {
        let base = repo
            .find_reference(&format!("{REMOTE_PREFIX}{branch}"))
            .or_else(|_| repo.find_reference(&format!("{REMOTE_PREFIX}{MAIN}")))
            .and_then(|reference| reference.peel_to_commit());
        match base {
            Ok(commit) => {
                repo.branch(branch, &commit, false).map_err(|error| error.message().to_owned())?;
            }
            Err(_) => {
                let signature = git2::Signature::now(username, &format!("{username}@users.misty"))
                    .map_err(|error| error.message().to_owned())?;
                let tree = repo
                    .treebuilder(None)
                    .and_then(|builder| builder.write())
                    .and_then(|id| repo.find_tree(id))
                    .map_err(|error| error.message().to_owned())?;
                let commit = repo
                    .commit(None, &signature, &signature, "Start", &tree, &[])
                    .and_then(|id| repo.find_commit(id))
                    .map_err(|error| error.message().to_owned())?;
                repo.branch(branch, &commit, false).map_err(|error| error.message().to_owned())?;
            }
        }
    }
    let reference = format!("refs/heads/{branch}");
    match mode {
        "direct" => {
            let statuses = repo.statuses(None).map_err(|error| error.message().to_owned())?;
            if statuses.iter().any(|entry| !entry.status().is_ignored() && !entry.status().is_wt_new()) {
                return Err("The clone has changes that aren't committed. Commit them or start this chat in its own worktree.".into());
            }
            let target = repo.revparse_single(&reference).map_err(|error| error.message().to_owned())?;
            repo.checkout_tree(&target, Some(git2::build::CheckoutBuilder::new().safe()))
                .map_err(|error| error.message().to_owned())?;
            repo.set_head(&reference).map_err(|error| error.message().to_owned())?;
            Ok(clone.to_path_buf())
        }
        "worktree" => {
            let slug = folder_slug(conversation)?;
            let path = worktrees.join(&slug);
            if file_access::fs::exists(&path) {
                return Ok(path);
            }
            file_access::fs::create_dir_all(worktrees).map_err(|error| error.to_string())?;
            let found = repo.find_reference(&reference).map_err(|error| error.message().to_owned())?;
            let mut options = WorktreeAddOptions::new();
            options.reference(Some(&found));
            repo.worktree(&slug, &path, Some(&options)).map_err(|error| error.message().to_owned())?;
            Ok(path)
        }
        _ => Err("A chat works directly in the clone or in its own worktree.".into()),
    }
}

fn remote_commit(repo: &Repository, branch: &str) -> Option<Oid> {
    repo.find_reference(&format!("{REMOTE_PREFIX}{branch}")).ok().and_then(|reference| reference.target())
}

fn conflicted(index: &git2::Index) -> String {
    let mut paths: Vec<String> = index
        .conflicts()
        .map(|conflicts| {
            conflicts
                .flatten()
                .filter_map(|conflict| conflict.our.or(conflict.their).map(|entry| String::from_utf8_lossy(&entry.path).into_owned()))
                .collect()
        })
        .unwrap_or_default();
    paths.sort();
    paths.dedup();
    paths.truncate(10);
    paths.join(", ")
}

pub fn merge_main(repo: &Repository, source: &str, who: &str) -> Result<(Option<Oid>, Oid), String> {
    let theirs = remote_commit(repo, source).ok_or("That branch isn't in the Project yet.")?;
    let main = remote_commit(repo, MAIN);
    let next = match main {
        None => theirs,
        Some(main) if main == theirs || repo.graph_descendant_of(theirs, main).unwrap_or(false) => theirs,
        Some(main) if repo.graph_descendant_of(main, theirs).unwrap_or(false) => return Err("main already has everything on that branch.".into()),
        Some(main) => {
            let ours_commit = repo.find_commit(main).map_err(|error| error.message().to_owned())?;
            let theirs_commit = repo.find_commit(theirs).map_err(|error| error.message().to_owned())?;
            let mut index = repo.merge_commits(&ours_commit, &theirs_commit, None).map_err(|error| error.message().to_owned())?;
            if index.has_conflicts() {
                return Err(format!(
                    "The branch and main both change {}. Its owner catches up with main first, then it can merge.",
                    conflicted(&index)
                ));
            }
            let tree_id = index.write_tree_to(repo).map_err(|error| error.message().to_owned())?;
            let tree = repo.find_tree(tree_id).map_err(|error| error.message().to_owned())?;
            let signature = git2::Signature::now(who, &format!("{who}@users.misty")).map_err(|error| error.message().to_owned())?;
            repo.commit(None, &signature, &signature, &format!("Merge {source}"), &tree, &[&ours_commit, &theirs_commit])
                .map_err(|error| error.message().to_owned())?
        }
    };
    repo.reference(&format!("refs/heads/{MAIN}"), next, true, "Merge into main").map_err(|error| error.message().to_owned())?;
    Ok((main, next))
}

#[derive(Serialize, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CaughtUp {
    AlreadyCurrent,
    FastForwarded,
    Merged,
}

pub fn catch_up(repo: &Repository, branch: &str, who: &str, folder: Option<&Path>) -> Result<CaughtUp, String> {
    if branch == MAIN || super::record::branch_owner(branch) != Some(who) {
        return Err("You catch up only your own branches.".into());
    }
    let main = remote_commit(repo, MAIN).ok_or("main has nothing yet.")?;
    let reference_name = format!("refs/heads/{branch}");
    let ours = repo
        .find_reference(&reference_name)
        .ok()
        .and_then(|reference| reference.target())
        .ok_or("That branch isn't on this computer.")?;
    if ours == main || repo.graph_descendant_of(ours, main).unwrap_or(false) {
        return Ok(CaughtUp::AlreadyCurrent);
    }
    if let Some(folder) = folder {
        let work = Repository::open(folder).map_err(|error| error.message().to_owned())?;
        let statuses = work.statuses(None).map_err(|error| error.message().to_owned())?;
        if statuses.iter().any(|entry| !entry.status().is_ignored() && !entry.status().is_wt_new()) {
            return Err("The branch has changes that aren't committed yet. Commit them, then catch up.".into());
        }
    }
    let (next, outcome) = if repo.graph_descendant_of(main, ours).unwrap_or(false) {
        (main, CaughtUp::FastForwarded)
    } else {
        let ours_commit = repo.find_commit(ours).map_err(|error| error.message().to_owned())?;
        let main_commit = repo.find_commit(main).map_err(|error| error.message().to_owned())?;
        let mut index = repo.merge_commits(&ours_commit, &main_commit, None).map_err(|error| error.message().to_owned())?;
        if index.has_conflicts() {
            return Err(format!(
                "main and this branch both change {}. Ask the chat's agent to merge main into the branch, or merge it yourself.",
                conflicted(&index)
            ));
        }
        let tree_id = index.write_tree_to(repo).map_err(|error| error.message().to_owned())?;
        let tree = repo.find_tree(tree_id).map_err(|error| error.message().to_owned())?;
        let signature = git2::Signature::now(who, &format!("{who}@users.misty")).map_err(|error| error.message().to_owned())?;
        let id = repo
            .commit(None, &signature, &signature, "Merge main", &tree, &[&ours_commit, &main_commit])
            .map_err(|error| error.message().to_owned())?;
        (id, CaughtUp::Merged)
    };
    repo.reference(&reference_name, next, true, "Catch up with main").map_err(|error| error.message().to_owned())?;
    if let Some(folder) = folder {
        let work = Repository::open(folder).map_err(|error| error.message().to_owned())?;
        if work.head().ok().and_then(|head| head.shorthand().map(str::to_owned)).as_deref() == Some(branch) {
            work.checkout_head(Some(git2::build::CheckoutBuilder::new().safe())).map_err(|error| error.message().to_owned())?;
        }
    }
    Ok(outcome)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_branch_is_its_persons_own_and_unique() {
        let existing = vec![crate::known_names::DEFAULT_BRANCH.to_string(), "matt/login".to_string(), "ana/b1".to_string()];
        assert_eq!(check_new_branch("matt", "matt/b2", &existing).unwrap(), "matt/b2");
        assert!(check_new_branch("matt", "ana/b2", &existing).is_err());
        assert!(check_new_branch("matt", crate::known_names::DEFAULT_BRANCH, &existing).is_err());
        assert!(check_new_branch("matt", "matt/login", &existing).is_err());
        assert!(check_new_branch("matt", "matt/LOGIN", &existing).is_err());
        assert!(check_new_branch("matt", "matt/login/more", &existing).is_err());
        assert!(check_new_branch("matt", "matt/../ana/x", &existing).is_err());
        assert!(check_new_branch("matt", "matt/x.lock", &existing).is_err());
        assert!(check_new_branch("matt", "matt/", &existing).is_err());
        assert!(check_new_branch("matt", "mattx/b", &existing).is_err());
        assert!(check_new_branch("Matt", "Matt/b", &existing).is_err());
    }

    #[test]
    fn a_suggested_name_is_always_one_that_passes() {
        let existing = vec!["matt/fix-the-login".to_string()];
        let name = suggest_branch("matt", "Fix the login!", &existing);
        assert_eq!(name, "matt/fix-the-login-2");
        assert!(check_new_branch("matt", &name, &existing).is_ok());
        assert_eq!(suggest_branch("matt", "???", &[]), "matt/work");
    }

    #[test]
    fn an_agents_branch_name_is_taken_only_as_a_plain_slug() {
        let existing = vec!["matt/fix-login".to_string()];
        assert_eq!(branch_from_slug("matt", "fix-login", &existing).as_deref(), Some("matt/fix-login-2"));
        assert_eq!(branch_from_slug("matt", "add-dark-mode", &existing).as_deref(), Some("matt/add-dark-mode"));
        for bad in ["ana/fix", "../main", "Fix-Login", "fix login", "-fix", "fix-", "fix--login", "x", "main.lock", "fix\nlogin", &"a".repeat(41)] {
            assert!(branch_from_slug("matt", bad, &existing).is_none(), "{bad}");
        }
        assert!(branch_from_slug("", "fix-login", &existing).is_none());
    }

    #[test]
    fn secrets_dependencies_builds_and_assets_never_go_live() {
        for path in [".env", "app/.env.local", "certs/server.pem", "node_modules/x/index.js", "src-tauri/target/debug/a", "dist/app.js", "art/logo.png", "a/.DS_Store", "id_ed25519"] {
            assert!(blocked_path(path).is_some(), "{path}");
        }
        for path in ["src/main.rs", ".env.example", "README.md", "docs/build-notes.md", "src/targets.ts"] {
            assert!(blocked_path(path).is_none(), "{path}");
        }
    }

    #[test]
    fn the_gitignore_check_proposes_only_what_is_missing() {
        let fixes = gitignore_fixes("# deps\n/node_modules\n.env\ntarget/\n");
        assert!(!fixes.contains(&"node_modules/"));
        assert!(!fixes.contains(&".env"));
        assert!(!fixes.contains(&"target/"));
        assert!(fixes.contains(&"*.pem"));
        assert!(fixes.contains(&"dist/"));
    }

    fn commit(repo: &Repository, files: &[(&str, &[u8])], parent: Option<Oid>) -> Oid {
        let mut index = repo.index().unwrap();
        for (path, bytes) in files {
            let id = repo.blob(bytes).unwrap();
            let entry = git2::IndexEntry {
                ctime: git2::IndexTime::new(0, 0),
                mtime: git2::IndexTime::new(0, 0),
                dev: 0,
                ino: 0,
                mode: 0o100644,
                uid: 0,
                gid: 0,
                file_size: bytes.len() as u32,
                id,
                flags: path.len() as u16,
                flags_extended: 0,
                path: path.as_bytes().to_vec(),
            };
            index.add(&entry).unwrap();
        }
        let tree = repo.find_tree(index.write_tree().unwrap()).unwrap();
        let signature = git2::Signature::now("t", "t@example.com").unwrap();
        let parents: Vec<_> = parent.map(|id| repo.find_commit(id).unwrap()).into_iter().collect();
        let refs: Vec<_> = parents.iter().collect();
        repo.commit(None, &signature, &signature, "c", &tree, &refs).unwrap()
    }

    #[test]
    fn a_push_carrying_a_secret_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let repo = Repository::init(dir.path()).unwrap();
        let first = commit(&repo, &[("src/a.rs", b"fn a() {}")], None);
        assert!(check_outgoing(&repo, None, first).is_ok());
        let second = commit(&repo, &[(".env", b"KEY=1")], Some(first));
        let refused = check_outgoing(&repo, Some(first), second).unwrap_err();
        assert!(refused.contains(".env"));
    }

    #[test]
    fn a_chat_branch_starts_in_its_own_worktree_and_main_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let clone = dir.path().join("clone");
        let repo = Repository::init(&clone).unwrap();
        let first = commit(&repo, &[("README.md", b"hi")], None);
        repo.reference(&format!("{REMOTE_PREFIX}main"), first, true, "test").unwrap();
        let worktrees = dir.path().join("worktrees");
        let path = start_branch(&clone, &worktrees, "conv1", "matt/one", "worktree", "matt", false).unwrap();
        assert!(!head_is_main(&path));
        assert_eq!(Repository::open(&path).unwrap().head().unwrap().shorthand(), Some("matt/one"));
        assert!(start_branch(&clone, &worktrees, "conv2", crate::known_names::DEFAULT_BRANCH, "worktree", "matt", true).is_err());
        assert!(start_branch(&clone, &worktrees, "conv3", "ana/x", "worktree", "matt", false).is_err());
        let direct = start_branch(&clone, &worktrees, "conv4", "matt/two", "direct", "matt", false).unwrap();
        assert_eq!(Repository::open(&direct).unwrap().head().unwrap().shorthand(), Some("matt/two"));
    }

    #[test]
    fn a_branch_merges_into_main_and_its_owner_catches_up() {
        let dir = tempfile::tempdir().unwrap();
        let repo = Repository::init(dir.path()).unwrap();
        let base = commit(&repo, &[("a.txt", b"one")], None);
        repo.reference(&format!("{REMOTE_PREFIX}main"), base, true, "t").unwrap();
        let matt = commit(&repo, &[("m.txt", b"matt")], Some(base));
        repo.reference(&format!("{REMOTE_PREFIX}matt/m"), matt, true, "t").unwrap();
        let ana = commit(&repo, &[("n.txt", b"ana")], Some(base));
        repo.reference(&format!("{REMOTE_PREFIX}ana/n"), ana, true, "t").unwrap();
        repo.reference("refs/heads/ana/n", ana, true, "t").unwrap();

        let (from, first) = merge_main(&repo, "matt/m", "matt").unwrap();
        assert_eq!((from, first), (Some(base), matt));
        repo.reference(&format!("{REMOTE_PREFIX}main"), first, true, "t").unwrap();
        let (_, second) = merge_main(&repo, "ana/n", "matt").unwrap();
        assert_eq!(repo.find_commit(second).unwrap().parent_count(), 2);
        repo.reference(&format!("{REMOTE_PREFIX}main"), second, true, "t").unwrap();
        assert!(merge_main(&repo, "ana/n", "matt").is_err());

        assert!(catch_up(&repo, "ana/n", "matt", None).is_err());
        assert_eq!(catch_up(&repo, "ana/n", "ana", None).unwrap(), CaughtUp::FastForwarded);
        assert_eq!(catch_up(&repo, "ana/n", "ana", None).unwrap(), CaughtUp::AlreadyCurrent);
    }

    #[test]
    fn a_merge_that_collides_is_refused_with_the_files() {
        let dir = tempfile::tempdir().unwrap();
        let repo = Repository::init(dir.path()).unwrap();
        let base = commit(&repo, &[("a.txt", b"one\n")], None);
        let main = commit(&repo, &[("a.txt", b"main\n")], Some(base));
        repo.reference(&format!("{REMOTE_PREFIX}main"), main, true, "t").unwrap();
        let ana = commit(&repo, &[("a.txt", b"ana\n")], Some(base));
        repo.reference(&format!("{REMOTE_PREFIX}ana/n"), ana, true, "t").unwrap();
        let refused = merge_main(&repo, "ana/n", "matt").unwrap_err();
        assert!(refused.contains("a.txt"));
    }

    #[test]
    fn the_gitignore_fix_is_a_commit_on_a_new_branch_of_the_persons_own() {
        let dir = tempfile::tempdir().unwrap();
        let repo = Repository::init(dir.path()).unwrap();
        let base = commit(&repo, &[(".gitignore", b"node_modules/"), ("a.txt", b"one")], None);
        repo.reference(&format!("{REMOTE_PREFIX}main"), base, true, "t").unwrap();
        repo.reference(&format!("{REMOTE_PREFIX}matt/gitignore"), base, true, "t").unwrap();
        let branch = propose_gitignore(&repo, "matt").unwrap();
        assert_eq!(branch, "matt/gitignore-2");
        let fixed = repo.find_branch(&branch, BranchType::Local).unwrap().get().peel_to_commit().unwrap();
        assert_eq!(fixed.parent_id(0).unwrap(), base);
        let tree = fixed.tree().unwrap();
        let text = String::from_utf8(repo.find_blob(tree.get_name(".gitignore").unwrap().id()).unwrap().content().to_vec()).unwrap();
        assert!(text.starts_with("node_modules/\n"));
        assert!(text.lines().any(|line| line == ".env"));
        assert_eq!(text.lines().filter(|line| *line == "node_modules/").count(), 1);
        assert!(tree.get_name("a.txt").is_some());
        assert!(gitignore_fixes(&text).is_empty());
        repo.reference(&format!("{REMOTE_PREFIX}main"), fixed.id(), true, "t").unwrap();
        assert!(propose_gitignore(&repo, "matt").is_err());
        assert!(propose_gitignore(&repo, "").is_err());
    }
}
