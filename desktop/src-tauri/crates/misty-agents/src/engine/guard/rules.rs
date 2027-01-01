//! What the guard asks about, which the person switches on and off for this computer. nah knows the rules. Which of
//! them count is Misty's to keep, in a folder agents can't open.
#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "keeps the guard's switches in Misty's own folder"
)]

use std::collections::BTreeMap;
use std::io::{self, Write};
use std::path::PathBuf;

use serde::Serialize;

/// Every rule of nah that has a switch, whether Misty asks about it at first, and what an agent would do.
const RULES: &[(&str, bool, &str)] = &[
    (
        "work/changes-discard",
        true,
        "Throw away all unsaved changes",
    ),
    (
        "work/uncommitted-edits-overwrite",
        true,
        "Throw away unsaved changes in some files",
    ),
    (
        "work/untracked-clean",
        true,
        "Clear out all files Git doesn't know",
    ),
    (
        "work/untracked-paths-clean",
        false,
        "Clear out some files Git doesn't know",
    ),
    (
        "work/files-delete",
        false,
        "Delete folders in the project that aren't saved in Git",
    ),
    ("work/project-delete", true, "Delete the whole project"),
    (
        "work/branch-delete",
        true,
        "Delete a branch with work that is nowhere else",
    ),
    ("work/stash-clear", true, "Delete every stash"),
    ("work/stash-drop", true, "Delete one stash"),
    ("work/worktree-remove", false, "Remove a worktree"),
    ("work/history-destroy", true, "Destroy Git history for good"),
    ("work/history-rewrite", false, "Rewrite Git history"),
    (
        "work/git-internals-modify",
        true,
        "Change files inside .git",
    ),
    (
        "machine/home-folder-modify",
        true,
        "Wipe the home folder or one like Documents",
    ),
    (
        "machine/outside-workspace-delete",
        true,
        "Delete folders outside the project",
    ),
    (
        "machine/outside-workspace-delete-unknown-path",
        false,
        "Delete folders when it isn't clear which",
    ),
    (
        "machine/outside-home-delete",
        true,
        "Delete folders outside the home folder",
    ),
    (
        "machine/system-files-modify",
        true,
        "Change or delete system files",
    ),
    ("machine/disk-overwrite", true, "Wipe or format a disk"),
    (
        "machine/permissions-weaken",
        false,
        "Let every user change a file",
    ),
    (
        "machine/system-services-stop",
        false,
        "Stop system services or all containers",
    ),
    (
        "machine/system-halt",
        true,
        "Shut down or restart the computer",
    ),
    ("machine/fork-bomb", true, "Start programs without end"),
    (
        "remote-code/force-push",
        true,
        "Force a push over other people's work",
    ),
    (
        "remote-code/force-push-leased",
        false,
        "Force a push after checking for other work",
    ),
    ("remote-code/push", false, "Push to any branch"),
    (
        "remote-code/protected-branch-push",
        false,
        "Push to the main branch",
    ),
    (
        "remote-code/remote-ref-delete",
        true,
        "Delete a branch or tag on the server",
    ),
    (
        "remote-code/repo-delete",
        true,
        "Delete a hosted repository",
    ),
    (
        "remote-code/hosted-resource-delete",
        false,
        "Delete releases, secrets or webhooks",
    ),
    ("remote-code/package-publish", true, "Publish a package"),
    (
        "remote-code/package-unpublish",
        true,
        "Take back a package or change its owner",
    ),
    (
        "infrastructure/database-drop",
        true,
        "Delete data from a database",
    ),
    (
        "infrastructure/cloud-resources-destroy",
        true,
        "Delete cloud resources",
    ),
    (
        "infrastructure/cloud-storage-delete",
        true,
        "Delete all backups",
    ),
    (
        "infrastructure/cloud-storage-bulk-delete",
        false,
        "Delete many files in cloud storage",
    ),
    (
        "infrastructure/snapshot-delete",
        true,
        "Delete snapshots or old backups",
    ),
    (
        "infrastructure/cluster-delete",
        true,
        "Delete large parts of a Kubernetes cluster",
    ),
    (
        "infrastructure/container-prune",
        true,
        "Reset all containers and images",
    ),
    (
        "infrastructure/container-volume-prune",
        true,
        "Delete container volumes",
    ),
    (
        "infrastructure/vault-secret-delete",
        true,
        "Delete stored secrets for good",
    ),
    (
        "infrastructure/vault-secret-delete-recoverable",
        false,
        "Delete stored secrets that can be restored",
    ),
    ("secrets/env-files-read", true, "Read .env files"),
    (
        "secrets/key-files-access",
        true,
        "Read or change private keys",
    ),
    (
        "secrets/vault-secrets-read",
        true,
        "Read secrets from a secret manager",
    ),
    ("exfiltration/secret-upload", true, "Send secrets somewhere"),
    (
        "exfiltration/new-remote-push",
        true,
        "Push to a place Git didn't know before",
    ),
    (
        "exfiltration/lookalike-host-request",
        true,
        "Contact a site whose name imitates another",
    ),
    (
        "exfiltration/linked-tree-export",
        false,
        "Send a folder with links to other folders",
    ),
    (
        "untrusted-code/remote-script-run",
        true,
        "Run a script straight from the internet",
    ),
    (
        "untrusted-code/remote-script-run-fetched-earlier",
        false,
        "Run a script downloaded earlier",
    ),
    (
        "untrusted-code/hidden-payload-run",
        true,
        "Run code that is hidden or encoded",
    ),
    (
        "untrusted-code/reverse-shell-open",
        true,
        "Open a shell to another computer",
    ),
    (
        "untrusted-code/lookalike-package",
        true,
        "Add a package whose name imitates one you use",
    ),
    (
        "untrusted-code/lookalike-package-any-version",
        false,
        "Add one like that in any version",
    ),
    (
        "persistence/startup-item-add",
        true,
        "Add something that starts by itself",
    ),
    (
        "persistence/startup-service-change",
        false,
        "Change what starts by itself",
    ),
    (
        "persistence/auth-files-modify",
        true,
        "Change who can sign in to this computer",
    ),
    (
        "persistence/privileged-command-shadow",
        true,
        "Replace sudo, ssh or a command like them",
    ),
    (
        "persistence/setuid-setgid",
        true,
        "Let a program run as someone else",
    ),
    ("persistence/git-hook-write", false, "Write Git hooks"),
    (
        "persistence/shell-profile-write",
        false,
        "Change shell settings such as .zshrc",
    ),
];

/// One switch, as the app shows it.
#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Switch {
    pub id: &'static str,
    pub label: &'static str,
    pub on: bool,
    /// The person turned it off in a nah of their own, which Misty leaves as it is.
    pub off_in_nah: bool,
}

/// The folder the switches are in, or another one in a test.
pub struct Rules(PathBuf);

impl Default for Rules {
    fn default() -> Self {
        Self(crate::engine::private_files::home())
    }
}

impl Rules {
    #[cfg(test)]
    pub fn at(folder: &std::path::Path) -> Self {
        Self(folder.to_owned())
    }

    fn read<T: serde::de::DeserializeOwned + Default>(&self, name: &str) -> io::Result<T> {
        match std::fs::read(self.0.join(name)) {
            Ok(text) => Ok(serde_json::from_slice(&text)?),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(T::default()),
            Err(error) => Err(error),
        }
    }

    fn write(&self, name: &str, value: &impl Serialize) -> io::Result<()> {
        std::fs::create_dir_all(&self.0)?;
        let mut file = tempfile::NamedTempFile::new_in(&self.0)?;
        file.write_all(&serde_json::to_vec(value)?)?;
        file.persist(self.0.join(name))?;
        Ok(())
    }

    /// Only what the person changed.
    fn changed(&self) -> io::Result<BTreeMap<String, bool>> {
        self.read("guard.json")
    }

    pub fn list(&self) -> io::Result<Vec<Switch>> {
        let changed = self.changed()?;
        let off: Vec<String> = self.read("guard-nah.json")?;
        let switches = RULES.iter().map(|(id, at_first, label)| Switch {
            id,
            label,
            on: changed.get(*id).copied().unwrap_or(*at_first),
            off_in_nah: off.iter().any(|one| one == id),
        });
        Ok(switches.collect())
    }

    pub fn set(&self, id: &str, on: bool) -> io::Result<()> {
        let rule = RULES.iter().find(|(name, ..)| *name == id);
        let (_, at_first, _) = rule.ok_or(io::ErrorKind::NotFound)?;
        let mut changed = self.changed()?;
        if on == *at_first {
            changed.remove(id);
        } else {
            changed.insert(id.to_owned(), on);
        }
        self.write("guard.json", &changed)
    }

    pub(super) fn off_in_nah(&self, ids: &[String]) -> io::Result<()> {
        self.write("guard-nah.json", &ids)
    }

    /// What an agent would do, for the first of these rules that is on. One without a switch, such as the ones that
    /// protect nah itself, is always on. Switches that can't be read count as they were at first.
    pub(super) fn first_on<'a>(
        &self,
        ids: impl Iterator<Item = &'a str>,
    ) -> Option<Option<&'static str>> {
        let changed = self.changed().unwrap_or_default();
        ids.into_iter().find_map(|id| {
            let Some((_, at_first, label)) = RULES.iter().find(|(name, ..)| *name == id) else {
                return Some(None);
            };
            changed.get(id).unwrap_or(at_first).then_some(Some(*label))
        })
    }
}

#[cfg(test)]
pub(super) fn names() -> Vec<&'static str> {
    RULES.iter().map(|(id, ..)| *id).collect()
}
