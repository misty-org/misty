//! A small repository for tests, driven by plain Git rather than the code under test.

use std::path::Path;
use std::process::Command;

pub(crate) struct TestRepo(tempfile::TempDir);

impl TestRepo {
    /// A repository on `main` with one commit of `file.txt`.
    pub(crate) fn new() -> Self {
        let repo = Self::at(tempfile::tempdir().unwrap());
        repo.git(&["init", "-q", "-b", "main"]);
        repo.commit("file.txt", "line 1\n", "initial");
        repo
    }

    pub(crate) fn at(dir: tempfile::TempDir) -> Self {
        Self(dir)
    }

    pub(crate) fn path(&self) -> &Path {
        self.0.path()
    }

    pub(crate) fn try_git(&self, args: &[&str]) -> Result<String, String> {
        for (key, value) in [
            ("user.name", "Tester"),
            ("user.email", "tester@example.com"),
            ("commit.gpgsign", "false"),
        ] {
            if self.path().join(".git").exists() {
                let _ = Command::new("git")
                    .current_dir(self.path())
                    .args(["config", key, value])
                    .status();
            }
        }
        // A commit hook hands down the author of the commit being made, which would replace Tester.
        let out = Command::new("git")
            .current_dir(self.path())
            .env_remove("GIT_AUTHOR_NAME")
            .env_remove("GIT_AUTHOR_EMAIL")
            .env_remove("GIT_AUTHOR_DATE")
            .args(args)
            .output()
            .unwrap();
        if out.status.success() {
            Ok(String::from_utf8_lossy(&out.stdout).trim_end().to_owned())
        } else {
            Err(String::from_utf8_lossy(&out.stderr).into_owned())
        }
    }

    pub(crate) fn git(&self, args: &[&str]) -> String {
        self.try_git(args)
            .unwrap_or_else(|err| panic!("git {args:?}: {err}"))
    }

    pub(crate) fn write(&self, path: &str, text: &str) {
        let full = self.path().join(path);
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        std::fs::write(full, text).unwrap();
    }

    pub(crate) fn read(&self, path: &str) -> String {
        std::fs::read_to_string(self.path().join(path)).unwrap()
    }

    pub(crate) fn commit(&self, path: &str, text: &str, message: &str) -> String {
        self.write(path, text);
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "-m", message]);
        self.git(&["rev-parse", "HEAD"])
    }

    pub(crate) fn hook(&self, name: &str, script: &str) {
        let path = self.path().join(".git/hooks").join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
    }
}
