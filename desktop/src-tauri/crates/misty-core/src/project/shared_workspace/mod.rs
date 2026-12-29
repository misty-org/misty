//! A shared workspace's copy of the project on this computer.
//!
//! People take turns in it, each with an agent on their own computer. Every computer has one checkout for each
//! shared workspace, apart from the person's own projects, on a branch only that workspace uses. The desktop app and
//! `misty-agents` both use this code: the app gets the project and runs its setup, the background program runs turns.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

use crate::project::git_address::{checked_branch, checked_url, repository_name};

pub mod checkout;
pub mod secrets;
pub mod setup;
pub mod suggest;

const FOLDER: &str = "shared_workspaces";
const ABOUT: &str = "about.json";
/// Every shared branch starts with this, so a turn can never land on the branch people release from.
pub const BRANCH_START: &str = "misty/shared/";

/// The turn this computer works on, kept in a workspace's place until the server has its end.
pub const TURN: &str = "turn.json";

/// The name of the agent session a shared turn runs in, for everyone who may answer it.
pub fn turn_session(turn: &str) -> String {
    format!("shared-turn-{turn}")
}

/// One step that gets the project ready: a program and its arguments, never a line for a shell.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetupStep {
    #[serde(default)]
    pub argv: Vec<String>,
}

/// What the server says about a shared workspace, as far as this computer needs it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SharedWorkspace {
    pub id: String,
    #[serde(default, alias = "spaceId")]
    pub space_id: String,
    #[serde(default)]
    pub name: String,
    #[serde(alias = "repoUrl")]
    pub repo_url: String,
    #[serde(alias = "baseBranch")]
    pub base_branch: String,
    pub branch: String,
    #[serde(default)]
    pub setup: Vec<SetupStep>,
    #[serde(default, alias = "setupVersion")]
    pub setup_version: u64,
    #[serde(default, alias = "engineId")]
    pub engine_id: String,
}

impl SharedWorkspace {
    /// Everything here came from the server, so it is checked before Git sees any of it.
    pub fn checked(&self) -> Result<(), String> {
        if self.id.is_empty() || self.id.len() > 128 || self.id.chars().any(char::is_control) {
            return Err("Misty can\u{2019}t open that shared workspace.".into());
        }
        checked_url(&self.repo_url)?;
        self.checked_branches()
    }

    fn checked_branches(&self) -> Result<(), String> {
        checked_branch(&self.base_branch)?;
        checked_branch(&self.branch)?;
        let own = self
            .branch
            .strip_prefix(BRANCH_START)
            .is_some_and(|rest| !rest.is_empty());
        if !own || self.branch == self.base_branch {
            return Err(format!(
                "Misty only saves shared work to a branch that starts with {BRANCH_START}, never to {}.",
                self.branch
            ));
        }
        Ok(())
    }
}

/// Where a shared workspace lives on this computer.
#[derive(Clone, Debug)]
pub struct Place {
    dir: PathBuf,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct About {
    id: String,
    #[serde(default)]
    space_id: String,
    folder: String,
}

/// A shared workspace this computer has the project of.
#[derive(Clone, Debug)]
pub struct Known {
    pub id: String,
    pub space_id: String,
    pub place: Place,
}

impl Place {
    /// `session` is the folder the app and the background program share.
    pub fn of(session: &Path, workspace: &str) -> Self {
        let name = hex::encode(Sha256::digest(workspace.as_bytes()));
        Self {
            dir: session.join(FOLDER).join(&name[..24]),
        }
    }

    /// Every shared workspace this computer has the project of.
    pub fn all(session: &Path) -> Vec<Known> {
        std::fs::read_dir(session.join(FOLDER))
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| {
                let about: About = read_json(&entry.path().join(ABOUT))?;
                let place = Self::of(session, &about.id);
                (place.dir == entry.path() && !about.space_id.is_empty()).then_some(Known {
                    id: about.id,
                    space_id: about.space_id,
                    place,
                })
            })
            .collect()
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn file(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }

    /// Whether an agent of this computer works in the checkout now, or was cut off while it did.
    pub fn in_turn(&self) -> bool {
        self.file(TURN).is_file()
    }

    /// The checkout, once the project was fetched.
    pub fn checkout(&self) -> Option<PathBuf> {
        let about: About = read_json(&self.file(ABOUT))?;
        let folder = self.dir.join(folder_named(&about.folder)?);
        folder.is_dir().then_some(folder)
    }

    /// Where the checkout goes. It has the repository's name, since the file tree shows it.
    fn checkout_for(&self, workspace: &SharedWorkspace) -> PathBuf {
        let name = repository_name(&workspace.repo_url)
            .or_else(|| {
                let raw = workspace.repo_url.trim().trim_end_matches(['/', '\\']);
                let tail = raw.rsplit(['/', '\\']).next()?;
                let stem = tail.strip_suffix(".git").unwrap_or(tail);
                (!stem.starts_with('.')
                    && stem
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-')))
                .then(|| stem.to_owned())
            })
            .and_then(|name| folder_named(&name).map(str::to_owned))
            .unwrap_or_else(|| "project".into());
        self.dir.join(name)
    }

    fn remember(&self, workspace: &SharedWorkspace, checkout: &Path) -> Result<(), String> {
        let folder = checkout
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        save_json(
            &self.file(ABOUT),
            &About {
                id: workspace.id.clone(),
                space_id: workspace.space_id.clone(),
                folder,
            },
        )
    }

    /// Forgets the workspace and the approval, and deletes the files when asked. The caller made sure nothing unsent is
    /// lost.
    pub fn forget(&self, delete: bool) -> Result<(), String> {
        for name in [setup::APPROVAL, ABOUT] {
            let _ = std::fs::remove_file(self.file(name));
        }
        if !delete || !self.dir.exists() {
            return Ok(());
        }
        std::fs::remove_dir_all(&self.dir).map_err(|error| {
            format!("Misty couldn\u{2019}t delete the project\u{2019}s files: {error}")
        })
    }
}

/// A single folder name, never a path.
fn folder_named(name: &str) -> Option<&str> {
    (!matches!(name, "" | "." | "..") && !name.contains(['/', '\\'])).then_some(name)
}

pub fn read_json<T: for<'a> Deserialize<'a>>(path: &Path) -> Option<T> {
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

pub fn save_json<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    let failed = |error: &dyn std::fmt::Display| {
        format!("Misty couldn\u{2019}t keep what it needs for this shared workspace: {error}")
    };
    let folder = path.parent().ok_or_else(|| failed(&"it has no folder"))?;
    std::fs::create_dir_all(folder).map_err(|error| failed(&error))?;
    let mut file = tempfile::NamedTempFile::new_in(folder).map_err(|error| failed(&error))?;
    serde_json::to_writer(&mut file, value).map_err(|error| failed(&error))?;
    file.persist(path).map_err(|error| failed(&error))?;
    Ok(())
}

pub(crate) fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| {
            u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
        })
}

#[cfg(test)]
pub(crate) mod test_team {
    //! A remote and the people who share it, without a network.

    use super::*;
    use crate::project::test_repo::TestRepo;

    pub(crate) struct Team {
        pub(crate) remote: tempfile::TempDir,
        pub(crate) workspace: SharedWorkspace,
    }

    pub(crate) struct Person {
        _session: tempfile::TempDir,
        pub(crate) place: Place,
        pub(crate) root: PathBuf,
    }

    impl Team {
        pub(crate) fn new() -> Self {
            let source = TestRepo::new();
            source.commit(".gitignore", "ignored.txt\n", "ignore");
            let remote = tempfile::tempdir().unwrap();
            let bare = remote.path().join("app.git");
            source.git(&["clone", "-q", "--bare", ".", bare.to_str().unwrap()]);
            let workspace = SharedWorkspace {
                id: "ws-1".into(),
                space_id: "space-1".into(),
                name: "App".into(),
                repo_url: bare.to_string_lossy().into_owned(),
                base_branch: "main".into(),
                branch: "misty/shared/app".into(),
                setup: Vec::new(),
                setup_version: 1,
                engine_id: "claude".into(),
            };
            Self { remote, workspace }
        }

        /// Someone who has the project on their own computer.
        pub(crate) fn person(&self, name: &str) -> Person {
            let session = tempfile::tempdir().unwrap();
            let place = Place::of(session.path(), &self.workspace.id);
            let root = checkout::get_from(&place, &self.workspace).unwrap();
            git(&root, &["config", "user.name", name]);
            git(
                &root,
                &["config", "user.email", &format!("{name}@example.com")],
            );
            Person {
                _session: session,
                place,
                root,
            }
        }

        pub(crate) fn remote_git(&self, args: &[&str]) -> String {
            git(&self.remote.path().join("app.git"), args)
        }
    }

    impl Person {
        pub(crate) fn write(&self, path: &str, text: &str) {
            let full = self.root.join(path);
            std::fs::create_dir_all(full.parent().unwrap()).unwrap();
            std::fs::write(full, text).unwrap();
        }

        pub(crate) fn read(&self, path: &str) -> String {
            std::fs::read_to_string(self.root.join(path)).unwrap()
        }

        pub(crate) fn git(&self, args: &[&str]) -> String {
            git(&self.root, args)
        }
    }

    pub(crate) fn git(dir: &Path, args: &[&str]) -> String {
        let out = std::process::Command::new("git")
            .current_dir(dir)
            .env_remove("GIT_AUTHOR_NAME")
            .env_remove("GIT_AUTHOR_EMAIL")
            .env_remove("GIT_DIR")
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).trim_end().to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn workspace(branch: &str) -> SharedWorkspace {
        SharedWorkspace {
            id: "ws".into(),
            repo_url: "https://github.com/team/app.git".into(),
            base_branch: "main".into(),
            branch: branch.into(),
            ..SharedWorkspace::default()
        }
    }

    #[test]
    fn only_a_shared_branch_is_ever_used() {
        assert!(workspace("misty/shared/app").checked().is_ok());
        for branch in [
            "main",
            "master",
            "release",
            "misty/shared/",
            "misty/shared/../main",
            "-f",
            "+misty/shared/app",
        ] {
            assert!(workspace(branch).checked().is_err(), "{branch}");
        }
        let mut same = workspace("misty/shared/app");
        same.base_branch = "misty/shared/app".into();
        assert!(same.checked().is_err());
        let mut elsewhere = workspace("misty/shared/app");
        elsewhere.repo_url = "/Users/sam/app".into();
        assert!(elsewhere.checked().is_err());
    }

    #[test]
    fn reads_what_the_server_and_the_screen_call_it() {
        let server = serde_json::json!({ "id": "a", "space_id": "s", "repo_url": "u", "base_branch": "main", "branch": "b",
            "setup": [{ "argv": ["pnpm", "install"] }], "setup_version": 3, "engine_id": "codex", "members": [] });
        let screen = serde_json::json!({ "id": "a", "spaceId": "s", "repoUrl": "u", "baseBranch": "main", "branch": "b",
            "setup": [{ "argv": ["pnpm", "install"] }], "setupVersion": 3, "engineId": "codex" });
        let read = |value| serde_json::from_value::<SharedWorkspace>(value).unwrap();
        assert_eq!(read(server), read(screen));
    }

    #[test]
    fn a_workspaces_folder_never_leaves_its_place() {
        let session = tempfile::tempdir().unwrap();
        let place = Place::of(session.path(), "../../elsewhere");
        assert!(place.dir().starts_with(session.path().join(FOLDER)));
        assert!(place.checkout().is_none());
        let about = About {
            id: "a".into(),
            folder: "../..".into(),
            ..About::default()
        };
        save_json(&place.file(ABOUT), &about).unwrap();
        assert!(place.checkout().is_none());
    }

    #[test]
    fn finds_the_workspaces_this_computer_has() {
        let session = tempfile::tempdir().unwrap();
        assert!(Place::all(session.path()).is_empty());
        let about = |id: &str| About {
            id: id.into(),
            space_id: "space".into(),
            folder: "app".into(),
        };
        let place = Place::of(session.path(), "ws-1");
        save_json(&place.file(ABOUT), &about("ws-1")).unwrap();
        // One that says it is another workspace isn't believed.
        save_json(
            &Place::of(session.path(), "ws-2").file(ABOUT),
            &about("ws-1"),
        )
        .unwrap();
        let known = Place::all(session.path());
        assert_eq!(known.len(), 1);
        assert_eq!(
            (known[0].id.as_str(), known[0].space_id.as_str()),
            ("ws-1", "space")
        );
        place.forget(false).unwrap();
        assert!(Place::all(session.path()).is_empty());
    }
}
