// Adapted from Spacedrive (Apache-2.0, Copyright 2026 Spacedrive Technology Inc.). See NOTICE.
//! The one check every agent's file tool passes, for every path it names, after the disk gate's
//! own: the path is spelled without `..`; it resolves, through every link, to where the agent is
//! allowed (inside a folder lent to it with the access it needs, or its own chat folder, and not in
//! one the person closed to it; `agent_ask.rs` asks them first about any other); a write never
//! touches the files that tell agents how to work (`AGENT_FILES` and `AGENT_FOLDERS`, alongside the
//! secrets and `.git` the disk gate already closes), however the name is spelled; and the decision, allowed or not, is written to
//! `agent_file_audit` before the tool answers. A tool call runs on one blocking thread, so the
//! caller travels with it there (`within`), and every `admit` on that thread is checked against it, as
//! is every folder and file the tool then opens.
use std::{
    cell::RefCell,
    ffi::OsStr,
    path::{Component, Path, PathBuf},
    rc::Rc,
    time::{Duration, Instant},
};

use ::files::{
    disk::{agent_rule::Shut, walk, with_agent_rule, AgentRule},
    Access,
};
use rusqlite::params;
use serde::Serialize;
use tauri::{AppHandle, Manager};

use super::{
    agent_access,
    agent_reach::{ClosedFolders, Reach, Standing},
    db,
};

/// Where the answers about a caller are kept.
#[derive(Clone)]
pub(crate) enum Kept {
    App(AppHandle),
    #[cfg(test)]
    Store(storage::store::Store),
}

#[derive(Clone)]
pub(crate) struct AgentCaller {
    pub(crate) kept: Kept,
    pub(crate) agent: String,
    pub(crate) chat: String,
    pub(crate) run: String,
    pub(crate) op: String,
}

impl AgentCaller {
    pub(crate) fn app(&self) -> Result<&AppHandle, String> {
        match &self.kept {
            Kept::App(app) => Ok(app),
            #[cfg(test)]
            Kept::Store(_) => Err("Misty isn't running here.".into()),
        }
    }

    pub(crate) fn db<T>(
        &self,
        work: impl FnOnce(&mut rusqlite::Connection) -> Result<T, String>,
    ) -> Result<T, String> {
        match &self.kept {
            Kept::App(app) => db::with(app, work),
            #[cfg(test)]
            Kept::Store(store) => work(&mut store.connect().map_err(|error| error.to_string())?),
        }
    }
}

thread_local! {
    static CALLER: RefCell<Option<AgentCaller>> = const { RefCell::new(None) };
}

struct Clear;

impl Drop for Clear {
    fn drop(&mut self) {
        CALLER.with(|caller| caller.borrow_mut().take());
    }
}

/// Does an agent's work on this thread. What it opens is checked against the person's answers where
/// it really is, and not only by the path the call named.
pub(crate) fn within<T>(caller: AgentCaller, work: impl FnOnce() -> T) -> T {
    let rule = AgentRule {
        own: own_folder(&caller),
        shut: Some(shut_to(&caller)),
    };
    CALLER.with(|slot| *slot.borrow_mut() = Some(caller));
    let _clear = Clear;
    with_agent_rule(rule, work)
}

/// Looks at paths for an agent, before its call is let through.
pub(crate) fn looking_for<T>(caller: &AgentCaller, work: impl FnOnce() -> T) -> T {
    let rule = AgentRule {
        own: own_folder(caller),
        shut: None,
    };
    with_agent_rule(rule, work)
}

/// How long a call goes by the answers it read. One that takes long sees a folder taken back.
const ANSWERS_HOLD: Duration = Duration::from_secs(1);

fn shut_to(caller: &AgentCaller) -> Shut {
    let caller = caller.clone();
    let known: RefCell<Option<(Instant, Option<Reach>)>> = RefCell::new(None);
    Rc::new(move |path, access| {
        if access == Access::Write && protected(path).is_some() {
            return Some("It tells agents how to work, so it stays the person's.");
        }
        let mut known = known.borrow_mut();
        if known
            .as_ref()
            .is_none_or(|(read, _)| read.elapsed() > ANSWERS_HOLD)
        {
            *known = Some((Instant::now(), reach(&caller).ok()));
        }
        let reach = known.as_ref().and_then(|(_, reach)| reach.as_ref());
        match reach.map(|reach| reach.standing(path, access)) {
            Some(Standing::Open { .. }) => None,
            _ => Some("The person hasn't let you use that folder."),
        }
    })
}

pub(crate) fn caller() -> Option<AgentCaller> {
    CALLER.with(|slot| slot.borrow().clone())
}

const AGENT_FILES: &[&str] = &[
    "agents.md",
    "agent.md",
    "claude.md",
    "skill.md",
    "gemini.md",
    "agents~1.md",
    "claude~1.md",
    "git~1",
    ".mcp.json",
    ".cursorrules",
];

/// What is in these folders tells an agent how to work, or what it runs without asking.
const AGENT_FOLDERS: &[(&str, &str)] = &[
    (".agents", "skills"),
    (".claude", "agents"),
    (".claude", "commands"),
    (".claude", "hooks"),
    (".claude", "settings.json"),
    (".claude", "settings.local.json"),
    (".claude", "skills"),
    (".codex", "config.toml"),
    (".codex", "rules"),
    (".cursor", "hooks.json"),
    (".cursor", "mcp.json"),
    (".cursor", "rules"),
    (".gemini", "settings.json"),
    (".github", "workflows"),
    (".grok", "config.toml"),
];

fn ignorable(c: char) -> bool {
    matches!(c,
        '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{206a}'..='\u{206f}' | '\u{feff}')
}

pub(crate) fn fold(name: &OsStr) -> String {
    let text = name.to_string_lossy();
    let text = text.split(':').next().unwrap_or("");
    let kept: String = text.chars().filter(|c| !ignorable(*c)).collect();
    kept.trim_end_matches(['.', ' ']).to_lowercase()
}

pub(crate) fn protected(path: &Path) -> Option<String> {
    let parts: Vec<String> = path
        .components()
        .filter_map(|part| match part {
            Component::Normal(name) => Some(fold(name)),
            _ => None,
        })
        .collect();
    for (index, part) in parts.iter().enumerate() {
        if AGENT_FILES.contains(&part.as_str()) {
            return Some(part.clone());
        }
        if let Some(next) = parts.get(index + 1) {
            if AGENT_FOLDERS
                .iter()
                .any(|(folder, inner)| part == folder && next == inner)
            {
                return Some(format!("{part}/{next}"));
            }
        }
    }
    None
}

fn same_name(a: &OsStr, b: &OsStr) -> bool {
    if cfg!(any(target_os = "macos", windows)) {
        a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
    } else {
        a == b
    }
}

pub(crate) fn inside(path: &Path, root: &Path) -> bool {
    let mut path = path.components();
    for part in root.components() {
        match path.next() {
            Some(next) if same_name(next.as_os_str(), part.as_os_str()) => {}
            _ => return false,
        }
    }
    true
}

/// Where a path really is, with every link followed. This works for places no one has opened yet,
/// because what an agent asks for has to be known before the person is asked about it.
pub(crate) fn resolve(path: &Path) -> Result<PathBuf, String> {
    if path
        .components()
        .any(|part| matches!(part, Component::ParentDir))
    {
        return Err("Agents name paths without \"..\".".into());
    }
    for existing in path.ancestors() {
        if let Ok(meta) = ::files::disk::fs_disk::symlink_metadata(existing) {
            if meta.file_type().is_symlink() && ::files::disk::fs_disk::metadata(existing).is_err()
            {
                return Err("That path goes through a link that points nowhere.".into());
            }
            break;
        }
    }
    ::files::resolve_real_path(path)
        .map(|real| crate::agents::shared_folders::plain_path(&real))
        .map_err(|error| error.to_string())
}

pub(crate) fn chat_folder(caller: &AgentCaller) -> Option<PathBuf> {
    let store = match &caller.kept {
        Kept::App(app) => app
            .try_state::<crate::app::runtime::MistyRuntime>()?
            .environment
            .store(),
        #[cfg(test)]
        Kept::Store(store) => store.clone(),
    };
    let folder = if caller.chat.is_empty() {
        crate::engines::chat_folder::run_folder(&store, &caller.run)
    } else {
        crate::engines::chat_folder::current(&store, &caller.chat)
    };
    folder.and_then(|folder| crate::agents::canonical(folder).ok())
}

/// The chat's own folder, when it is one Misty made for it among its own data.
fn own_folder(caller: &AgentCaller) -> Option<PathBuf> {
    let folder = chat_folder(caller)?;
    let misty =
        ::files::paths::misty_root_dir().and_then(|root| ::files::resolve_real_path(&root).ok())?;
    (inside(&folder, &misty) && !inside(&misty, &folder)).then_some(folder)
}

pub(crate) struct Decision {
    pub(crate) grant: Option<String>,
}

/// What the person's answers say about this agent now.
pub(crate) fn reach(caller: &AgentCaller) -> Result<Reach, String> {
    let chat = chat_folder(caller);
    caller.db(|connection| Reach::load(connection, &caller.agent, &caller.run, chat))
}

/// A folder's path as it is shown to people and agents. Characters that would change how the rest
/// of it reads are replaced.
pub(crate) fn shown(path: &Path) -> String {
    path.to_string_lossy()
        .chars()
        .map(|c| {
            if c.is_control()
                || ignorable(c)
                || matches!(c,
                    '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{2028}' | '\u{2029}'
                    | '\u{2060}'..='\u{2069}' | '\u{3164}' | '\u{e0000}'..='\u{e007f}')
            {
                '\u{fffd}'
            } else {
                c
            }
        })
        .collect()
}

pub(crate) fn doing(access: Access) -> &'static str {
    match access {
        Access::Read => "read",
        Access::Write => "change",
    }
}

pub(crate) fn closed_text(folder: &Path, access: Access) -> String {
    format!(
        "The person said you may not {} files in {}, so they aren't asked again. Work without them. \
Nothing was done.",
        doing(access),
        shown(folder)
    )
}

/// An agent never changes the files that tell agents how to work.
pub(crate) fn instructions_stay(
    path: &Path,
    resolved: &Path,
    access: Access,
) -> Result<(), String> {
    if access == Access::Write {
        if let Some(name) = protected(path).or_else(|| protected(resolved)) {
            return Err(format!(
                "Agents don't change {name}: it tells agents how to work, so it stays the person's. Nothing was done."
            ));
        }
    }
    Ok(())
}

pub(crate) fn decide(
    caller: &AgentCaller,
    path: &Path,
    access: Access,
) -> Result<Decision, String> {
    let resolved = resolve(path)?;
    instructions_stay(path, &resolved, access)?;
    match reach(caller)?.standing(&resolved, access) {
        Standing::Open { grant } => Ok(Decision { grant }),
        Standing::Closed { refusal, folder } => {
            caller.db(|connection| agent_access::follow(connection, &refusal, &folder))?;
            Err(closed_text(&folder, access))
        }
        Standing::Outside => Err(format!(
            "You may not {} {} now. If you still need it, call the tool again and the person is \
asked. Nothing was done.",
            doing(access),
            shown(&resolved)
        )),
    }
}

/// `decide` for a change or a copy that takes a folder with everything in it.
pub(crate) fn whole(caller: &AgentCaller, path: &Path, access: Access) -> Result<(), String> {
    let real = resolve(path)?;
    if access == Access::Write && own_folder(caller).is_some_and(|own| inside(&own, &real)) {
        return Err(
            "That folder is this chat's own, so it stays where it is. Nothing was done.".into(),
        );
    }
    match reach(caller)?.closed_within(&real, access)? {
        Some(folder) => Err(holds_closed_text(&folder, access)),
        None => Ok(()),
    }
}

pub(crate) fn holds_closed_text(folder: &Path, access: Access) -> String {
    format!(
        "{} is inside, and the person said you may not {} files there. Take the other items one by \
one. Nothing was done.",
        shown(folder),
        doing(access)
    )
}

/// How many items of a folder are looked at before it is moved or removed.
const LOOKED_AT_MOST: usize = 1_000_000;

/// What installed packages bring along is theirs, and an install brings it back.
fn installed(path: &Path) -> bool {
    path.components()
        .any(|part| part.as_os_str() == "node_modules")
}

/// Refuses to move, rename or remove a folder when that would take away a file that tells agents
/// how to work, or make one: `target` is where the folder goes, if anywhere.
pub(crate) fn instructions_inside(source: &Path, target: Option<&Path>) -> Result<(), String> {
    let source = &resolve(source)?;
    if !::files::disk::fs_disk::symlink_metadata(source).is_ok_and(|meta| meta.is_dir()) {
        return Ok(());
    }
    let (mut seen, mut found) = (0, None);
    walk::walk(source, Access::Read, walk::WalkFor::Agent, &mut |step| {
        seen += 1;
        let ends = [Some(source.as_path()), target]
            .into_iter()
            .flatten()
            .map(|end| end.join(step.relative));
        for path in ends {
            if protected(&path).is_some() && !installed(&path) {
                found = Some(step.relative.to_path_buf());
            }
        }
        Ok(if found.is_some() || seen > LOOKED_AT_MOST {
            walk::WalkFlow::Stop
        } else {
            walk::WalkFlow::Continue
        })
    })
    .map_err(|error| super::failed(source, error))?;
    let name = super::display_name(source);
    match found {
        Some(inside) => Err(format!(
            "{name} holds {}, which tells agents how to work, so it stays the person's. Take the \
other items one by one, or ask the person to do it. Nothing was done.",
            shown(&inside)
        )),
        None if seen > LOOKED_AT_MOST => Err(format!(
            "{name} holds too much to look through. Take a smaller folder. Nothing was done."
        )),
        None => Ok(()),
    }
}

/// The folders a search on this thread goes past.
pub(crate) fn closed_folders() -> Result<ClosedFolders, String> {
    match caller() {
        Some(caller) => Ok(reach(&caller)?.closed_folders()),
        None => Ok(ClosedFolders::default()),
    }
}

pub(crate) fn authorize(path: &Path, access: Access) -> Result<(), String> {
    let Some(caller) = caller() else {
        return Ok(());
    };
    let decided = decide(&caller, path, access);
    let (grant, result, reason) = match &decided {
        Ok(decision) => (decision.grant.clone(), "ok", None),
        Err(reason) => (None, "denied", Some(reason.clone())),
    };
    record(
        &caller,
        &Entry {
            grant: grant.as_deref(),
            op: &caller.op,
            path,
            result,
            reason: reason.as_deref(),
            content_hash: None,
            replaced: None,
            bytes: None,
        },
    )?;
    decided.map(drop)
}

pub(crate) struct Entry<'a> {
    pub(crate) grant: Option<&'a str>,
    pub(crate) op: &'a str,
    pub(crate) path: &'a Path,
    pub(crate) result: &'a str,
    pub(crate) reason: Option<&'a str>,
    pub(crate) content_hash: Option<&'a str>,
    pub(crate) replaced: Option<&'a str>,
    pub(crate) bytes: Option<u64>,
}

pub(crate) fn record(caller: &AgentCaller, entry: &Entry<'_>) -> Result<(), String> {
    caller.db(|connection| record_on(connection, &caller.agent, &caller.chat, entry))
}

pub(crate) fn record_on(
    connection: &rusqlite::Connection,
    agent: &str,
    chat: &str,
    entry: &Entry<'_>,
) -> Result<(), String> {
    connection
            .execute(
                "INSERT INTO agent_file_audit
                 (at, agent_id, chat_id, grant_id, op, path, result, reason, content_hash, replaced, bytes)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                params![
                    db::now_ms(),
                    agent,
                    chat,
                    entry.grant,
                    entry.op,
                    entry.path.to_string_lossy(),
                    entry.result,
                    entry.reason,
                    entry.content_hash,
                    entry.replaced,
                    entry.bytes.map(|bytes| bytes as i64),
                ],
            )
            .map_err(|error| format!("Misty couldn't note what the agent did: {error}"))?;
    connection
        .execute(
            "DELETE FROM agent_file_audit WHERE at < ?1",
            params![db::now_ms() - 30 * 24 * 60 * 60 * 1000],
        )
        .map_err(|error| error.to_string())?;
    Ok(())
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditRow {
    pub id: i64,
    pub at: i64,
    pub agent_id: String,
    pub chat_id: String,
    pub op: String,
    pub path: String,
    pub result: String,
    pub reason: Option<String>,
    pub content_hash: Option<String>,
    pub replaced: Option<String>,
    pub bytes: Option<i64>,
}

pub(crate) fn history(
    app: &AppHandle,
    path: Option<&str>,
    agent: Option<&str>,
    changes_only: bool,
    limit: usize,
) -> Result<Vec<AuditRow>, String> {
    db::with(app, |connection| {
        let mut statement = connection
            .prepare(
                "SELECT id, at, agent_id, chat_id, op, path, result, reason, content_hash, replaced, bytes
                 FROM agent_file_audit
                 WHERE (?1 IS NULL OR path = ?1)
                   AND (?2 IS NULL OR agent_id = ?2)
                   AND (?3 = 0 OR (result = 'ok' AND content_hash IS NOT NULL))
                 ORDER BY at DESC, id DESC
                 LIMIT ?4",
            )
            .map_err(|error| error.to_string())?;
        let rows = statement
            .query_map(
                params![path, agent, changes_only as i64, limit as i64],
                |row| {
                    Ok(AuditRow {
                        id: row.get(0)?,
                        at: row.get(1)?,
                        agent_id: row.get(2)?,
                        chat_id: row.get(3)?,
                        op: row.get(4)?,
                        path: row.get(5)?,
                        result: row.get(6)?,
                        reason: row.get(7)?,
                        content_hash: row.get(8)?,
                        replaced: row.get(9)?,
                        bytes: row.get(10)?,
                    })
                },
            )
            .map_err(|error| error.to_string())?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(|error| error.to_string())
    })
}

#[tauri::command]
pub async fn files_agent_changes(
    app: AppHandle,
    webview: tauri::Webview,
    path: String,
) -> Result<Vec<AuditRow>, String> {
    super::person_window(&webview)?;
    super::blocking(move || history(&app, Some(&path), None, true, 20)).await
}

/// Puts back what an agent replaced, unless the item changed after the agent's last change to it.
fn undo_change(app: &AppHandle, path: &Path, replaced: &str) -> Result<Vec<String>, String> {
    let changes = history(app, Some(&path.to_string_lossy()), None, true, 200)?;
    if !changes
        .iter()
        .any(|row| row.replaced.as_deref() == Some(replaced))
    {
        return Err("That change isn't one an agent made here.".into());
    }
    super::trash::attach(app);
    let left = changes.first().and_then(|row| row.content_hash.as_deref());
    put_back_replaced(path, replaced, left)
}

fn put_back_replaced(
    path: &Path,
    replaced: &str,
    left: Option<&str>,
) -> Result<Vec<String>, String> {
    if !super::trash::can_put_back(replaced) {
        return Err("What the agent replaced isn't in the Trash anymore.".into());
    }
    if let Some(now) = super::agent_paths::tools::content_hash(path)? {
        if now.as_deref() != left {
            return Err(
                "It has changed since the agent changed it, so Misty left it as it is.".into(),
            );
        }
        return super::trash::trade_back(path, replaced);
    }
    let (result, _) = super::trash::put_back_ids(&[replaced.to_owned()]);
    match result.failed.into_iter().next() {
        Some(failure) => Err(failure.error),
        None => Ok(result.created),
    }
}

#[tauri::command]
pub async fn files_agent_change_undo(
    app: AppHandle,
    webview: tauri::Webview,
    path: String,
    replaced: String,
) -> Result<Vec<String>, String> {
    super::person_window(&webview)?;
    let path = super::asked_path(&path)?;
    super::blocking(move || undo_change(&app, &path, &replaced)).await
}

#[cfg(all(test, unix))]
#[path = "agent_authorize_tests.rs"]
mod path_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agent_instructions_are_protected_however_spelled() {
        for path in [
            "/p/AGENTS.md",
            "/p/sub/claude.MD",
            "/p/Skill.md.",
            "/p/CLAUDE~1.MD",
            "/p/.github/workflows/ci.yml",
            "/p/.Cursor/Rules/a.mdc",
            "/p/agents.md:stream",
            "/p/AGENTS\u{200b}.md",
        ] {
            assert!(protected(Path::new(path)).is_some(), "{path}");
        }
        for path in ["/p/readme.md", "/p/.github/issue.md", "/p/agents/notes.md"] {
            assert!(protected(Path::new(path)).is_none(), "{path}");
        }
    }

    #[test]
    fn inside_compares_whole_names() {
        assert!(inside(Path::new("/a/b/c"), Path::new("/a/b")));
        assert!(inside(Path::new("/a/b"), Path::new("/a/b")));
        assert!(!inside(Path::new("/a/bc"), Path::new("/a/b")));
        assert!(!inside(Path::new("/a"), Path::new("/a/b")));
    }

    #[test]
    fn parent_steps_are_refused() {
        assert!(resolve(Path::new("/a/../b")).is_err());
    }
}
