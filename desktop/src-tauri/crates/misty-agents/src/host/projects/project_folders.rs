//! Which folders on this computer its owner's other devices may open.
//!
//! A folder is open when the owner linked it in Misty here or allowed it with `misty-agents host folder allow`, and
//! then everything in it is too. The folder an agent works in is open by itself, without what is around it. A
//! terminal opens nothing. Misty's own files are never open, and neither is a folder that holds them.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use serde::{Deserialize, Serialize};

use crate::host::remote::ssh_projects::{real_addresses, SshFolder};

const FILE: &str = "project_folders.json";
const MOST_LINKED: usize = 512;

/// What a refused folder is answered with. The first part is a code the app knows.
pub(crate) type Refusal = (&'static str, String);

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
struct Kept {
    /// What the owner linked in Misty on this computer.
    #[serde(default)]
    linked: BTreeSet<PathBuf>,
    /// The same on the owner's SSH servers, as addresses. Each server decides for itself too.
    #[serde(default)]
    ssh: BTreeSet<String>,
    /// The folder each workspace in Work opens on this computer, by the workspace's ID.
    #[serde(default)]
    workspaces: BTreeMap<String, PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct OpenFolder {
    pub path: String,
    pub name: String,
    /// Whether the folders in it are open too.
    pub whole: bool,
}

type AgentFolders = Box<dyn Fn() -> Vec<PathBuf> + Send + Sync>;

pub(crate) struct ProjectFolders {
    path: PathBuf,
    kept: Mutex<Kept>,
    environment: Option<PathBuf>,
    agent_folders: AgentFolders,
    /// Folders with Misty's own files.
    own: Vec<PathBuf>,
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn own_folders() -> Vec<PathBuf> {
    let homes = ["MISTY_DATA_ROOT", "HOME", "USERPROFILE"];
    let mut own: Vec<PathBuf> = homes
        .iter()
        .filter_map(std::env::var_os)
        .map(|home| PathBuf::from(home).join(".misty"))
        .collect();
    own.dedup();
    own
}

fn clean(raw: &Path) -> bool {
    raw.is_absolute()
        && !raw
            .components()
            .any(|component| matches!(component, Component::ParentDir))
}

fn real_folder(raw: &Path) -> Option<PathBuf> {
    clean(raw)
        .then(|| std::fs::canonicalize(raw).ok())
        .flatten()
        .filter(|path| path.is_dir())
}

/// Where a folder that may not exist yet would really be made. The part that exists is resolved as the system does it.
fn real_place(raw: &Path) -> Option<PathBuf> {
    if !raw.is_absolute() {
        return None;
    }
    let mut there = raw;
    let mut missing = Vec::new();
    loop {
        if let Ok(real) = std::fs::canonicalize(there) {
            let place = missing
                .iter()
                .rev()
                .fold(real.clone(), |at, name| at.join(name));
            return real.is_dir().then_some(place);
        }
        // A link to something that isn't there could lead anywhere.
        if std::fs::symlink_metadata(there).is_ok() {
            return None;
        }
        missing.push(there.file_name()?);
        there = there.parent()?;
    }
}

fn not_open(path: &Path) -> Refusal {
    (
        "folder_not_open",
        format!(
            "{} isn\u{2019}t open to your other devices. Link it in Misty on that computer, or run `misty-agents host folder allow` there.",
            path.display()
        ),
    )
}

impl ProjectFolders {
    pub(crate) fn new(
        dir: &Path,
        environment: Option<PathBuf>,
        agent_folders: AgentFolders,
    ) -> Arc<Self> {
        Self::with_own(dir, environment, agent_folders, own_folders())
    }

    fn with_own(
        dir: &Path,
        environment: Option<PathBuf>,
        agent_folders: AgentFolders,
        own: Vec<PathBuf>,
    ) -> Arc<Self> {
        let path = dir.join(FILE);
        Arc::new(Self {
            kept: Mutex::new(
                crate::host::terminal::persist::io::load_json(&path).unwrap_or_default(),
            ),
            path,
            environment,
            agent_folders,
            own,
        })
    }

    fn change(&self, change: impl FnOnce(&mut Kept)) -> Result<(), String> {
        let mut kept = lock(&self.kept);
        let mut next = kept.clone();
        change(&mut next);
        crate::host::terminal::persist::io::save_json_to_path(&self.path, &next)
            .map_err(|error| format!("couldn\u{2019}t keep the folders: {error}"))?;
        *kept = next;
        Ok(())
    }

    /// Takes the folders linked in Misty here, in place of the ones before.
    pub(crate) fn link(
        &self,
        folders: Vec<PathBuf>,
        ssh: Option<Vec<String>>,
    ) -> Result<(), String> {
        let linked: BTreeSet<PathBuf> = folders
            .iter()
            .take(MOST_LINKED)
            .filter_map(|folder| real_folder(folder))
            .collect();
        let mut ssh = ssh.map_or_else(|| self.on_servers(), real_addresses);
        while ssh.len() > MOST_LINKED {
            ssh.pop_last();
        }
        {
            let kept = lock(&self.kept);
            if kept.linked == linked && kept.ssh == ssh {
                return Ok(());
            }
        }
        self.change(|kept| {
            kept.linked = linked;
            kept.ssh = ssh;
        })
    }

    /// Takes which workspace opens which folder here. It only says where a chat belongs, and opens nothing.
    pub(crate) fn place(&self, workspaces: BTreeMap<String, PathBuf>) -> Result<(), String> {
        let workspaces: BTreeMap<String, PathBuf> = workspaces
            .into_iter()
            .filter(|(id, _)| !id.is_empty() && id.len() <= 128)
            .filter_map(|(id, folder)| Some((id, real_folder(&folder)?)))
            .take(MOST_LINKED)
            .collect();
        if lock(&self.kept).workspaces == workspaces {
            return Ok(());
        }
        self.change(|kept| kept.workspaces = workspaces)
    }

    /// The workspace a folder belongs to: the one that opens it, or else the closest folder around it.
    pub(crate) fn workspace_of(&self, folder: &Path) -> Option<String> {
        let folder = real_folder(folder)?;
        let kept = lock(&self.kept);
        kept.workspaces
            .iter()
            .filter(|(_, root)| folder.starts_with(root))
            // The first one wins when two open the same folder.
            .rev()
            .max_by_key(|(_, root)| root.components().count())
            .map(|(id, _)| id.clone())
    }

    /// The addresses of the folders on SSH servers that the owner opened in Misty here.
    pub(crate) fn on_servers(&self) -> BTreeSet<String> {
        lock(&self.kept).ssh.clone()
    }

    /// A folder on an SSH server, when it is one the owner opened here or lies in one.
    pub(crate) fn open_on_server(&self, raw: &Path) -> Result<SshFolder, Refusal> {
        let asked = SshFolder::parse(raw)
            .ok_or_else(|| ("denied", "Choose a folder by its full path.".to_owned()))?;
        let open = lock(&self.kept)
            .ssh
            .iter()
            .filter_map(|kept| SshFolder::parse(Path::new(kept)))
            .any(|kept| asked.inside(&kept));
        if open {
            Ok(asked)
        } else {
            Err((
                "folder_not_open",
                format!(
                    "This folder on {} isn\u{2019}t open to your other devices. Open it in Misty on that computer first.",
                    asked.server
                ),
            ))
        }
    }

    fn holds_own_files(&self, folder: &Path) -> bool {
        self.own.iter().any(|own| {
            let own = std::fs::canonicalize(own).unwrap_or_else(|_| own.clone());
            own.starts_with(folder) || folder.starts_with(&own)
        })
    }

    /// Folders that are open with everything in them.
    fn whole(&self) -> BTreeSet<PathBuf> {
        let mut whole = lock(&self.kept).linked.clone();
        let allowed = self
            .environment
            .as_ref()
            .and_then(|path| std::fs::read_to_string(path).ok())
            .and_then(|raw| crate::host::environment::parse_environment_toml(&raw).ok())
            .map(|parsed| parsed.sandbox.allowed_folders)
            .unwrap_or_default();
        whole.extend(
            allowed
                .iter()
                .filter_map(|folder| real_folder(Path::new(folder))),
        );
        whole
    }

    /// Projects of their own. Something may be copied into one, and none moves along with another.
    pub(crate) fn linked(&self) -> Vec<PathBuf> {
        self.whole()
            .into_iter()
            .filter(|folder| !self.holds_own_files(folder))
            .collect()
    }

    /// The folders the owner linked in Misty here, each by itself.
    pub(crate) fn workspaces(&self) -> BTreeSet<PathBuf> {
        let linked = lock(&self.kept).linked.clone();
        linked
            .into_iter()
            .filter(|folder| !self.holds_own_files(folder))
            .collect()
    }

    /// Whether a folder is still linked. It reads no disk, so a terminal's output can ask each time.
    pub(crate) fn still_linked(&self, folder: &Path) -> bool {
        lock(&self.kept).linked.contains(folder)
    }

    fn single(&self) -> BTreeSet<PathBuf> {
        (self.agent_folders)()
            .iter()
            .filter_map(|folder| real_folder(folder))
            .collect()
    }

    /// The real folder of a project that is open to the owner's other devices.
    pub(crate) fn open(&self, raw: &Path) -> Result<PathBuf, Refusal> {
        if !clean(raw) {
            return Err(("denied", "Choose a folder by its full path.".into()));
        }
        // Whether a closed folder exists is not told.
        let Some(folder) = real_folder(raw) else {
            return Err(if self.may_be_in_open(raw) {
                (
                    "not_found",
                    format!("{} isn\u{2019}t there anymore.", raw.display()),
                )
            } else {
                not_open(raw)
            });
        };
        if self.holds_own_files(&folder) {
            return Err((
                "folder_not_open",
                "That folder holds Misty\u{2019}s own files. Choose a project\u{2019}s folder."
                    .into(),
            ));
        }
        if self.whole().iter().any(|open| folder.starts_with(open))
            || self.single().contains(&folder)
        {
            Ok(folder)
        } else {
            Err(not_open(raw))
        }
    }

    fn may_be_in_open(&self, raw: &Path) -> bool {
        self.whole().iter().any(|open| raw.starts_with(open)) || self.single().contains(raw)
    }

    /// Whether a folder that may not exist yet lies in one that is open with everything in it.
    pub(crate) fn may_hold(&self, folder: &Path) -> bool {
        real_place(folder).is_some_and(|real| {
            !self.holds_own_files(&real) && self.whole().iter().any(|open| real.starts_with(open))
        })
    }

    pub(crate) fn list(&self) -> Vec<OpenFolder> {
        let whole = self.whole();
        let entry = |path: &PathBuf, whole: bool| {
            Some(OpenFolder {
                path: path.to_str()?.to_owned(),
                name: path.file_name()?.to_str()?.to_owned(),
                whole,
            })
        };
        let mut open: Vec<OpenFolder> = whole
            .iter()
            .filter(|path| !self.holds_own_files(path))
            .filter_map(|path| entry(path, true))
            .collect();
        open.extend(
            self.single()
                .iter()
                .filter(|path| !self.holds_own_files(path))
                .filter(|path| !whole.iter().any(|open| path.starts_with(open)))
                .filter_map(|path| entry(path, false)),
        );
        open
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixture {
        _home: tempfile::TempDir,
        home: PathBuf,
        folders: Arc<ProjectFolders>,
    }

    fn fixture(agent: &[&str], allowed: &[&str]) -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let home = std::fs::canonicalize(dir.path()).unwrap();
        for folder in ["work/site/src", "work/api", "other/secret", ".misty/shared"] {
            std::fs::create_dir_all(home.join(folder)).unwrap();
        }
        let environment = home.join("environment.toml");
        let list: Vec<String> = allowed
            .iter()
            .map(|folder| format!("{:?}", home.join(folder)))
            .collect();
        std::fs::write(
            &environment,
            format!(
                "schema = 1\n[device]\nid = \"d\"\nname = \"T\"\nkind = \"local\"\n[sandbox]\nallowed_folders = [{}]\n",
                list.join(", ")
            ),
        )
        .unwrap();
        let agent: Vec<PathBuf> = agent.iter().map(|folder| home.join(folder)).collect();
        let folders = ProjectFolders::with_own(
            &home,
            Some(environment),
            Box::new(move || agent.clone()),
            vec![home.join(".misty")],
        );
        Fixture {
            _home: dir,
            home,
            folders,
        }
    }

    #[test]
    fn an_agents_folder_is_open_by_itself_and_an_allowed_one_with_what_it_holds() {
        let f = fixture(&["work/site"], &["work/api"]);
        std::fs::create_dir_all(f.home.join("work/api/inner")).unwrap();
        let code = |folder: &str| {
            f.folders
                .open(&f.home.join(folder))
                .map_err(|(code, _)| code)
        };
        assert!(code("work/site").is_ok());
        assert_eq!(code("work/site/src"), Err("folder_not_open"));
        assert_eq!(code("work"), Err("folder_not_open"));
        assert!(code("work/api/inner").is_ok());
        assert_eq!(code("work/api/gone"), Err("not_found"));
        assert_eq!(code("other/gone"), Err("folder_not_open"));
        assert_eq!(code("work/api/../../other/secret"), Err("denied"));
        assert_eq!(
            f.folders.open(Path::new("work/site")).unwrap_err().0,
            "denied"
        );
        let named: Vec<_> = f
            .folders
            .list()
            .into_iter()
            .map(|open| (open.name, open.whole))
            .collect();
        assert_eq!(named, [("api".into(), true), ("site".into(), false)]);
    }

    #[test]
    fn mistys_own_files_stay_closed_whatever_the_owner_allowed() {
        let f = fixture(&[".misty/shared"], &["", ".misty"]);
        for folder in ["", ".misty", ".misty/shared"] {
            assert!(f.folders.open(&f.home.join(folder)).is_err(), "{folder}");
        }
        assert!(f.folders.open(&f.home.join("work/site")).is_ok());
        assert!(f.folders.list().is_empty());
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(f.home.join(".misty"), f.home.join("work/link")).unwrap();
            assert!(f.folders.open(&f.home.join("work/link")).is_err());
        }
    }

    #[test]
    fn only_linked_folders_themselves_are_workspaces() {
        let f = fixture(&["other/secret"], &["work/api"]);
        assert!(f.folders.workspaces().is_empty());
        let site = f.home.join("work/site");
        f.folders
            .link(vec![site.clone(), f.home.clone()], None)
            .unwrap();
        // The home folder holds Misty's own files, so it is none.
        assert_eq!(f.folders.workspaces(), BTreeSet::from([site.clone()]));
        assert!(f.folders.still_linked(&site));
        assert!(!f.folders.still_linked(&site.join("src")));
        f.folders.link(Vec::new(), None).unwrap();
        assert!(!f.folders.still_linked(&site));
    }

    #[test]
    fn a_folder_belongs_to_the_workspace_that_opens_it() {
        let f = fixture(&[], &[]);
        let (site, api) = (f.home.join("work/site"), f.home.join("work/api"));
        assert_eq!(f.folders.workspace_of(&site), None);
        let named = [
            ("local-b", site.clone()),
            ("local-a", site.clone()),
            ("local-c", site.join("src")),
            ("local-gone", f.home.join("nowhere")),
            ("", api.clone()),
        ];
        let named = named.map(|(id, folder)| (id.to_owned(), folder));
        f.folders.place(named.into()).unwrap();
        let of = |folder: &Path| f.folders.workspace_of(folder);
        assert_eq!(of(&site).as_deref(), Some("local-a"));
        assert_eq!(of(&site.join("src")).as_deref(), Some("local-c"));
        assert_eq!(of(&api), None);
        // It says where a chat belongs, and opens nothing.
        assert!(f.folders.open(&site).is_err());
        assert!(f.folders.workspaces().is_empty());
    }

    #[test]
    fn a_folder_with_mistys_own_files_is_no_project_to_copy_from() {
        let f = fixture(&["work/site"], &["", ".misty", "work/api"]);
        assert_eq!(f.folders.linked(), [f.home.join("work/api")]);
    }

    #[test]
    fn linked_folders_are_kept_and_taken_back() {
        let f = fixture(&[], &[]);
        let site = f.home.join("work/site");
        assert!(f.folders.open(&site).is_err());
        f.folders
            .link(vec![site.clone(), "relative".into()], None)
            .unwrap();
        assert!(f.folders.open(&site.join("src")).is_ok());
        assert!(f.folders.may_hold(&site.join("new")));
        assert!(f.folders.may_hold(&site.join("not/there/yet")));
        assert!(f.folders.may_hold(&site.join("src/../new")));
        assert!(!f.folders.may_hold(&site.join("not/there/../../../new")));
        assert!(!f.folders.may_hold(&f.home.join("work/new")));
        assert!(!f.folders.may_hold(&site.join("../new")));
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(f.home.join("nowhere"), site.join("lost")).unwrap();
            assert!(!f.folders.may_hold(&site.join("lost")));
            assert!(!f.folders.may_hold(&site.join("lost/new")));
        }
        let again = ProjectFolders::with_own(&f.home, None, Box::new(Vec::new), Vec::new());
        assert!(again.open(&site).is_ok());
        f.folders.link(Vec::new(), None).unwrap();
        assert!(f.folders.open(&site).is_err());
    }

    #[test]
    fn a_folder_on_a_server_opens_with_what_it_holds_and_nothing_beside_it() {
        let f = fixture(&[], &[]);
        let ssh = [
            "ssh:box:/srv/site",
            "ssh:my%20box:/srv",
            "ssh:box:srv",
            "/srv",
        ];
        f.folders
            .link(Vec::new(), Some(ssh.map(str::to_owned).to_vec()))
            .unwrap();
        f.folders.link(Vec::new(), None).unwrap();
        assert_eq!(f.folders.on_servers().len(), 2);
        let code = |raw: &str| {
            f.folders
                .open_on_server(Path::new(raw))
                .map(|folder| folder.server)
                .map_err(|(code, _)| code)
        };
        assert_eq!(code("ssh:box:/srv/site/src"), Ok("box".into()));
        assert_eq!(code("ssh:my%20box:/srv/a"), Ok("my box".into()));
        assert_eq!(code("ssh:box:/srv/site-two"), Err("folder_not_open"));
        assert_eq!(code("ssh:other:/srv/site"), Err("folder_not_open"));
        assert_eq!(code("ssh:box:/srv/site/../x"), Err("denied"));
        let again = ProjectFolders::with_own(&f.home, None, Box::new(Vec::new), Vec::new());
        assert!(again.open_on_server(Path::new("ssh:box:/srv/site")).is_ok());
    }
}
