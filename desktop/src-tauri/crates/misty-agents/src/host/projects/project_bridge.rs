//! Projects on this computer that the owner's other devices open in Work.
//!
//! It serves two ways in, by the same rules: a device that comes over SSH (`ClientMessage::Project*`), and a device
//! that comes through Misty's server (`remote_projects.rs`). Which folders are open is decided in `ProjectFolders`.
//! A folder on one of the owner's SSH servers is reached from here as well (`ssh_projects.rs`).

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use misty_core::project::{LocalProjectAccess, ProjectAccess, ProjectRequest};

use crate::host::projects::project_folders::{OpenFolder, ProjectFolders, Refusal};
use crate::host::remote::ssh_projects::{is_ssh, SshFolder, SshProjects};

/// The largest file is 1 MiB, and JSON can spell it out in a few times as much.
const MOST_PARTS: usize = 1024;
const MOST_PART: usize = 1024 * 1024;
const MOST_TOGETHER: usize = 8 * 1024 * 1024;
const MOST_WAITING: usize = 32 * 1024 * 1024;
const KEPT_FOR: Duration = Duration::from_secs(120);
/// What fits in one frame between two hosts, with room for how it is wrapped.
const ANSWER_PART: usize = 1024 * 1024;

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

struct Transfer {
    parts: Vec<Option<String>>,
    size: usize,
    updated: Instant,
}

/// Something too large for one message. `owner` is who sends or asks for it, so no one else can.
type TransferKey = (String, String);

pub(crate) struct ProjectBridge {
    pub(crate) folders: Arc<ProjectFolders>,
    incoming: Mutex<HashMap<TransferKey, Transfer>>,
    answers: Mutex<HashMap<TransferKey, (String, Instant)>>,
    /// Projects on SSH servers. Set once when the host starts.
    ssh: OnceLock<Arc<SshProjects>>,
}

impl ProjectBridge {
    pub(crate) fn new(folders: Arc<ProjectFolders>) -> Arc<Self> {
        Arc::new(Self {
            folders,
            incoming: Mutex::default(),
            answers: Mutex::default(),
            ssh: OnceLock::new(),
        })
    }

    pub(crate) fn reach_servers(&self, ssh: Arc<SshProjects>) {
        let _ = self.ssh.set(ssh);
    }

    pub(crate) fn servers_over_ssh(&self) -> Option<&Arc<SshProjects>> {
        self.ssh.get()
    }

    /// Where a project is when its folder is on an SSH server, once it is one the owner opened.
    pub(crate) fn on_server(
        &self,
        root: &Path,
    ) -> Result<Option<(Arc<SshProjects>, SshFolder)>, Refusal> {
        if !is_ssh(root) {
            return Ok(None);
        }
        let at = self.folders.open_on_server(root)?;
        let ssh = self.ssh.get().cloned();
        ssh.map(|ssh| Some((ssh, at)))
            .ok_or_else(|| ("failed", "SSH isn\u{2019}t ready on that computer.".into()))
    }

    pub(crate) fn open_folders(&self) -> Vec<OpenFolder> {
        self.folders.list()
    }

    /// Runs one request in a project. It can take minutes, such as a push, so never call it where others wait.
    pub(crate) fn call(&self, root: &Path, request_json: &str) -> Result<String, Refusal> {
        if let Some((ssh, at)) = self.on_server(root)? {
            return ssh.call(&at, request_json.to_owned());
        }
        let root = self.folders.open(root)?;
        let request: ProjectRequest = serde_json::from_str(request_json).map_err(|_| {
            (
                "unsupported",
                "Update Misty on that computer to do this.".to_owned(),
            )
        })?;
        self.check_paths(&root, &request)?;
        let response = LocalProjectAccess::new(root)
            .with_linked(self.folders.linked())
            .execute(request)
            .map_err(|error| ("failed", error))?;
        serde_json::to_string(&response).map_err(|error| ("failed", error.to_string()))
    }

    /// A worktree is a folder of its own, outside the project, so it has to be open too.
    fn check_paths(&self, root: &Path, request: &ProjectRequest) -> Result<(), Refusal> {
        let ProjectRequest::GitWorktreeAdd { path, .. } = request else {
            return Ok(());
        };
        if self.folders.may_hold(&root.join(path.trim())) {
            Ok(())
        } else {
            Err((
                "folder_not_open",
                "The worktree\u{2019}s folder isn\u{2019}t open to your other devices. Link the folder that holds it on that computer first.".into(),
            ))
        }
    }

    /// Keeps one part of something large until `whole` takes them all. Parts may come in any order.
    pub(crate) fn part(
        &self,
        owner: &str,
        transfer: &str,
        index: usize,
        total: usize,
        chunk: String,
    ) -> Result<(), Refusal> {
        let invalid = || ("invalid", "That part doesn\u{2019}t fit.".to_owned());
        if transfer.is_empty()
            || transfer.len() > 128
            || total == 0
            || total > MOST_PARTS
            || index >= total
            || chunk.len() > MOST_PART
        {
            return Err(invalid());
        }
        let now = Instant::now();
        let mut incoming = lock(&self.incoming);
        incoming.retain(|_, item| now.saturating_duration_since(item.updated) < KEPT_FOR);
        let waiting: usize = incoming.values().map(|item| item.size).sum();
        let item = incoming
            .entry((owner.to_owned(), transfer.to_owned()))
            .or_insert_with(|| Transfer {
                parts: vec![None; total],
                size: 0,
                updated: now,
            });
        if item.parts.len() != total {
            return Err(invalid());
        }
        let before = item.parts[index].as_ref().map_or(0, String::len);
        let size = item.size - before + chunk.len();
        if size > MOST_TOGETHER || waiting + chunk.len() > MOST_WAITING {
            incoming.remove(&(owner.to_owned(), transfer.to_owned()));
            return Err(("too_large", "That is too large to send.".into()));
        }
        item.size = size;
        item.parts[index] = Some(chunk);
        item.updated = now;
        Ok(())
    }

    pub(crate) fn whole(&self, owner: &str, transfer: &str) -> Result<String, Refusal> {
        lock(&self.incoming)
            .remove(&(owner.to_owned(), transfer.to_owned()))
            .and_then(|item| item.parts.into_iter().collect::<Option<Vec<_>>>())
            .map(|parts| parts.concat())
            .ok_or_else(|| ("parts_missing", "Not all of it arrived. Try again.".into()))
    }

    /// An answer that fits one frame, or what to ask for to get it in parts.
    pub(crate) fn answer_for(&self, owner: &str, answer: String) -> String {
        if answer.len() <= ANSWER_PART {
            return answer;
        }
        let parts = split(&answer).count();
        let now = Instant::now();
        let mut answers = lock(&self.answers);
        answers.retain(|_, (_, since)| now.saturating_duration_since(*since) < KEPT_FOR);
        let id = format!("answer-{}-{}", answers.len(), now_nanos());
        answers.insert((owner.to_owned(), id.clone()), (answer, now));
        serde_json::json!({ "inParts": id, "parts": parts }).to_string()
    }

    pub(crate) fn answer_part(
        &self,
        owner: &str,
        id: &str,
        part: usize,
    ) -> Result<String, Refusal> {
        let key = (owner.to_owned(), id.to_owned());
        let mut answers = lock(&self.answers);
        let gone = || {
            (
                "not_found",
                "That answer isn\u{2019}t kept anymore.".to_owned(),
            )
        };
        let (answer, _) = answers.get(&key).ok_or_else(gone)?;
        let text = split(answer).nth(part).ok_or_else(gone)?.to_owned();
        if part + 1 == split(answer).count() {
            answers.remove(&key);
        }
        Ok(text)
    }

    pub(crate) fn stop_all(&self) {
        if let Some(ssh) = self.ssh.get() {
            ssh.stop_all();
        }
    }
}

fn now_nanos() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_nanos())
}

/// Cuts text into parts that each fit one frame, never inside a character.
fn split(text: &str) -> impl Iterator<Item = &str> {
    let mut rest = text;
    std::iter::from_fn(move || {
        if rest.is_empty() {
            return None;
        }
        let mut end = rest.len().min(ANSWER_PART);
        while !rest.is_char_boundary(end) {
            end -= 1;
        }
        let (part, after) = rest.split_at(end);
        rest = after;
        Some(part)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bridge(dir: &Path, open: Vec<std::path::PathBuf>) -> Arc<ProjectBridge> {
        let folders = ProjectFolders::new(dir, None, Box::new(move || open.clone()));
        ProjectBridge::new(folders)
    }

    #[test]
    fn parts_come_together_in_any_order_for_the_device_that_sent_them() {
        let dir = tempfile::tempdir().unwrap();
        let bridge = bridge(dir.path(), Vec::new());
        bridge.part("a", "t", 1, 2, "world".into()).unwrap();
        bridge.part("b", "t", 0, 2, "stolen ".into()).unwrap();
        bridge.part("a", "t", 0, 2, "hello ".into()).unwrap();
        assert_eq!(bridge.whole("b", "t").unwrap_err().0, "parts_missing");
        assert_eq!(bridge.whole("a", "t").unwrap(), "hello world");
        assert_eq!(bridge.whole("a", "t").unwrap_err().0, "parts_missing");
        assert!(bridge
            .part("a", "t", 0, MOST_PARTS + 1, String::new())
            .is_err());
        let part = "x".repeat(MOST_PART);
        let sent: Vec<_> = (0..9)
            .map(|index| bridge.part("a", "big", index, 9, part.clone()))
            .collect();
        assert_eq!(sent.last().unwrap().as_ref().unwrap_err().0, "too_large");
    }

    #[test]
    fn a_large_answer_is_read_in_parts_by_the_one_who_asked() {
        let dir = tempfile::tempdir().unwrap();
        let bridge = bridge(dir.path(), Vec::new());
        let answer = "é".repeat(ANSWER_PART);
        let told: serde_json::Value =
            serde_json::from_str(&bridge.answer_for("a", answer.clone())).unwrap();
        let id = told["inParts"].as_str().unwrap();
        assert!(bridge.answer_part("b", id, 0).is_err());
        let parts = told["parts"].as_u64().unwrap() as usize;
        let read: String = (0..parts)
            .map(|part| bridge.answer_part("a", id, part).unwrap())
            .collect();
        assert_eq!(read, answer);
        assert!(bridge.answer_part("a", id, 0).is_err());
    }

    #[test]
    fn files_and_worktrees_outside_an_open_folder_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        let home = std::fs::canonicalize(dir.path()).unwrap();
        for folder in ["site", "other"] {
            std::fs::create_dir(home.join(folder)).unwrap();
        }
        let bridge = bridge(&home, vec![home.join("site")]);
        let write = r#"{"op":"createFile","relative":"a.txt","content":"hi"}"#;
        bridge.call(&home.join("site"), write).unwrap();
        assert_eq!(
            std::fs::read_to_string(home.join("site/a.txt")).unwrap(),
            "hi"
        );
        assert_eq!(
            bridge.call(&home.join("other"), write).unwrap_err().0,
            "folder_not_open"
        );
        assert_eq!(bridge.call(&home, write).unwrap_err().0, "folder_not_open");
        let tree = format!(
            r#"{{"op":"gitWorktreeAdd","path":{:?},"branch":"b","createBranch":true}}"#,
            home.join("other/tree")
        );
        assert_eq!(
            bridge.call(&home.join("site"), &tree).unwrap_err().0,
            "folder_not_open"
        );
        assert_eq!(
            bridge
                .call(&home.join("site"), r#"{"op":"soon"}"#)
                .unwrap_err()
                .0,
            "unsupported"
        );
    }

    #[test]
    fn linked_projects_share_copies_and_none_moves_with_another() {
        let dir = tempfile::tempdir().unwrap();
        let home = std::fs::canonicalize(dir.path()).unwrap();
        for folder in ["site/group/app", "beside", "closed"] {
            std::fs::create_dir_all(home.join(folder)).unwrap();
            std::fs::write(home.join(folder).join("a.txt"), "hi").unwrap();
        }
        let (site, app) = (home.join("site"), home.join("site/group/app"));
        let bridge = bridge(&home.join("kept"), Vec::new());
        let linked = vec![site.clone(), app.clone(), home.join("beside")];
        bridge.folders.link(linked, None).unwrap();
        let ask = |request: serde_json::Value| bridge.call(&site, &request.to_string());
        let copy = |from: &str| {
            ask(serde_json::json!({ "op": "copyItem", "from": home.join(from), "to": "" }))
        };
        copy("beside/a.txt").unwrap();
        assert!(site.join("a.txt").exists());
        assert!(copy("closed/a.txt").is_err());

        let rename = || {
            let list = ask(serde_json::json!({ "op": "listDir", "relative": "" })).unwrap();
            let list: serde_json::Value = serde_json::from_str(&list).unwrap();
            let group = list["data"].as_array().unwrap().iter();
            let group = group.clone().find(|item| item["name"] == "group").unwrap();
            ask(serde_json::json!({ "op": "changeItems", "change": {
                "action": "rename", "relative": "group", "name": "other",
                "expected": group["mutationRevision"],
            }}))
        };
        assert!(rename().is_err());
        assert!(app.exists());
        // Only the project inside was in the way.
        bridge.folders.link(vec![site.clone()], None).unwrap();
        rename().unwrap();
        assert!(site.join("other/app").exists());
    }
}
