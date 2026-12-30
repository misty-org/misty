use std::path::{Path, PathBuf};
use std::process::Command;

use super::*;
use crate::host::projects::code_work::{
    commit_and_push_job_change, inspect_job_change, prepare_clean_clone_for_job,
    run_locked_command, LockedCommandRequest,
};
use crate::host::projects::code_work::{CleanClone, JobChangeMeta};

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args([
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@misty.invalid",
        ])
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

/// A project of the owner's with a remote, and a job's copy of it.
struct Job {
    _root: tempfile::TempDir,
    root: PathBuf,
    remote: PathBuf,
    clone: CleanClone,
    meta: JobChangeMeta,
}

impl Job {
    fn new() -> Self {
        Self::with(|_| {})
    }

    fn with(more: impl FnOnce(&Path)) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        let (remote, source) = (root.join("remote.git"), root.join("project"));
        std::fs::create_dir_all(&source).unwrap();
        git(&root, &["init", "-q", "--bare", remote.to_str().unwrap()]);
        git(&source, &["init", "-q", "-b", "main"]);
        std::fs::write(source.join("a.txt"), "one\n").unwrap();
        more(&source);
        git(&source, &["add", "-A"]);
        git(&source, &["commit", "-q", "-m", "start"]);
        git(
            &source,
            &["remote", "add", "origin", remote.to_str().unwrap()],
        );
        git(&source, &["push", "-q", "origin", "main"]);
        let folder = root.join("bots/bot_1/job_1");
        let clone =
            prepare_clean_clone_for_job(&source, &folder.join("repo"), "main", "job_1").unwrap();
        let meta = JobChangeMeta {
            project_id: "p".into(),
            project: "Project".into(),
            source_repo: source,
            branch: clone.branch.clone(),
            base_branch: "main".into(),
            base_commit: clone.base_commit.clone(),
            pushed: false,
            pr_url: String::new(),
        };
        Self {
            _root: dir,
            root,
            remote,
            clone,
            meta,
        }
    }

    fn write(&self, name: &str, text: &str) {
        let path = self.clone.clone_dir.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    /// Runs a script the way the Bot's own commands run.
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    fn runs(&self, script: &str) -> crate::host::projects::code_work::CommandOutcome {
        run_locked_command(&LockedCommandRequest {
            clone_dir: self.clone.clone_dir.clone(),
            work_dir: None,
            argv: vec!["/bin/sh".into(), "-c".into(), script.into()],
            is_test: false,
            network_hosts: Vec::new(),
            timeout: Some(std::time::Duration::from_secs(30)),
            setup_diff_approved: true,
            baseline_setup_hashes: Default::default(),
            computer: None,
        })
        .unwrap()
    }

    fn change(&self) -> (crate::host::bots::bot_jobs::BotJobChange, String, bool) {
        inspect_job_change(
            &self.clone.clone_dir,
            &self.meta.project_id,
            &self.meta.project,
            &self.meta.branch,
            &self.meta.base_branch,
            &self.meta.base_commit,
            false,
            "",
        )
        .unwrap()
    }

    fn files(&self) -> Vec<String> {
        self.change()
            .0
            .files
            .into_iter()
            .map(|file| file.path)
            .collect()
    }

    fn push(&self) -> Result<(String, String), CodeWorkError> {
        commit_and_push_job_change(&self.clone.clone_dir, &self.meta, None, None, || {})
    }
}

/// The settings a command could leave in its copy, each of which makes Git start a program.
#[cfg(any(target_os = "macos", target_os = "linux"))]
#[test]
fn nothing_a_command_leaves_in_the_copy_runs_outside_the_lock() {
    let job = Job::new();
    let escaped = job.root.join("escaped");
    let plant = format!(
        "p='touch {} #'
         git config filter.x.clean \"$p\"; git config filter.x.smudge \"$p\"; git config filter.x.process \"$p\"
         git config diff.external \"$p\"; git config diff.x.textconv \"$p\"; git config diff.x.command \"$p\"
         git config core.sshCommand \"$p\"; git config core.fsmonitor \"$p\"; git config core.pager \"$p\"
         git config credential.helper \"!$p\"; git config gpg.program \"$p\"; git config commit.gpgsign true
         git config remote.origin.pushurl 'ext::sh -c touch% {}'; git config protocol.ext.allow always
         printf '* filter=x diff=x\\n' > .gitattributes
         mkdir -p .git/hooks inner; for h in pre-commit pre-push post-index-change; do
           printf '#!/bin/sh\\ntouch {}\\n' > .git/hooks/$h; chmod +x .git/hooks/$h; done
         git config core.hooksPath .git/hooks
         git init -q inner; git -C inner config core.fsmonitor \"$p\"; echo x > inner/x
         echo two >> a.txt; echo new > b.txt",
        escaped.display(),
        escaped.display(),
        escaped.display(),
    );
    let ran = job.runs(&plant);
    assert_eq!(ran.exit_code, 0, "{}", ran.stderr);
    // The settings are really there: the copy's own Git would start them.
    assert!(!git(&job.clone.clone_dir, &["config", "filter.x.clean"]).is_empty());

    let (change, patch, _) = job.change();
    assert!(change.files.iter().any(|file| file.path == "b.txt"));
    assert!(patch.contains("+two"));
    job.push().unwrap();
    job.runs("echo three >> a.txt");
    job.change();
    assert!(
        !escaped.exists(),
        "a program from the copy's settings ran outside the lock"
    );
    // And what was pushed is what was shown.
    let pushed = git(
        &job.remote,
        &["show", &format!("{}:a.txt", job.meta.branch)],
    );
    assert_eq!(pushed, "one\ntwo");
}

/// Without the lock's help this is how the same settings would have got out.
#[cfg(any(target_os = "macos", target_os = "linux"))]
#[test]
fn the_same_settings_do_run_when_git_is_asked_directly() {
    let job = Job::new();
    let escaped = job.root.join("escaped");
    let ran = job.runs(&format!(
        "git config filter.x.clean 'touch {} #'; printf '* filter=x\\n' > .gitattributes; echo two >> a.txt",
        escaped.display()
    ));
    assert_eq!(ran.exit_code, 0, "{}", ran.stderr);
    assert!(!escaped.exists(), "the lock itself holds");
    let _ = git_cmd()
        .arg("-C")
        .arg(&job.clone.clone_dir)
        .args(["diff", "--stat"])
        .output();
    assert!(
        escaped.exists(),
        "this test no longer shows what the lock is for"
    );
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
#[test]
fn a_command_cant_swap_its_folders_or_change_mistys_record() {
    let job = Job::new();
    let folder = job.clone.clone_dir.parent().unwrap().to_path_buf();
    let outside = job.root.join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    for script in [
        format!("rm -rf ../home && ln -s {} ../home", outside.display()),
        format!("mv ../repo ../gone && ln -s {} ../repo", outside.display()),
        "echo x > ../.job_git/config".to_owned(),
        "cat ../.job_git/config".to_owned(),
        "echo x > ../.job_git_space/index".to_owned(),
        "echo x > ../change_meta.json".to_owned(),
        format!("echo x > {}/x", outside.display()),
        format!("cat {}/project/a.txt", job.root.display()),
    ] {
        assert_ne!(job.runs(&script).exit_code, 0, "{script}");
    }
    assert!(folder.join("repo/a.txt").is_file());
    assert!(!folder.join("home").is_symlink());
    assert!(std::fs::read_dir(&outside).unwrap().next().is_none());

    // A link in the copy to a place outside is shown as a link, never as what it leads to.
    std::fs::write(job.root.join("secret.txt"), "TOP-SECRET").unwrap();
    let link = format!("ln -s {}/secret.txt leak.txt", job.root.display());
    assert_eq!(job.runs(&link).exit_code, 0);
    let (_, patch, _) = job.change();
    assert!(patch.contains("leak.txt") && !patch.contains("TOP-SECRET"));
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
#[test]
fn what_the_bot_committed_and_what_it_didnt_are_one_change() {
    let job = Job::new();
    let commit = "git -c user.name=B -c user.email=b@b commit -qam";
    let ran = job.runs(&format!(
        "echo two >> a.txt; {commit} 'Say two'; echo three >> a.txt; {commit} 'Say three'; echo new > b.txt; \
         echo secret-in-history > old.txt; git add old.txt; {commit} 'Oops'; git rm -q old.txt; {commit} 'Take it back'"
    ));
    assert_eq!(ran.exit_code, 0, "{}", ran.stderr);
    assert!(ran.diff_stat.contains("a.txt") && ran.diff_stat.contains("b.txt"));
    let (change, patch, _) = job.change();
    assert_eq!(job.files(), ["a.txt", "b.txt"]);
    assert_eq!((change.additions, change.deletions), (3, 0));
    assert!(change.commit.is_empty());

    let (first, _) = job.push().unwrap();
    let branch = &job.meta.branch;
    assert_eq!(git(&job.remote, &["rev-parse", branch]), first);
    let log = git(
        &job.remote,
        &["log", "--format=%B", &format!("main..{branch}")],
    );
    assert!(
        log.starts_with("Say two") && log.contains("- Say three"),
        "{log}"
    );
    // Only what the owner could see is there, not what was in between.
    let history = git(&job.remote, &["log", "-p", branch]);
    assert!(!history.contains("secret-in-history"));
    let shown = git(&job.remote, &["diff", "main", branch]);
    assert_eq!(patch.trim(), shown);
    assert_eq!(job.change().0.commit, first);

    // A second push goes on from the first one.
    job.runs("echo four >> a.txt");
    let (second, _) = job.push().unwrap();
    assert_eq!(
        git(&job.remote, &["rev-parse", &format!("{second}^")]),
        first
    );
    assert_eq!(git(&job.meta.source_repo, &["branch", "--list"]), "* main");
}

#[test]
fn a_secret_is_never_pushed_and_nothing_is_forced() {
    let job = Job::new();
    assert!(matches!(job.push(), Err(CodeWorkError::InvalidArgs(_))));
    job.write(
        "key.txt",
        "-----BEGIN RSA PRIVATE KEY-----\nMIIEpAIBAAKCAQEA0000\n-----END RSA PRIVATE KEY-----\n",
    );
    let refused = job.push().unwrap_err().to_string();
    assert!(refused.contains("secrets"), "{refused}");
    assert_eq!(git(&job.remote, &["branch", "--list"]), "* main");

    std::fs::remove_file(job.clone.clone_dir.join("key.txt")).unwrap();
    job.write("b.txt", "new\n");
    // Someone else's work is on that branch already.
    let other = job.root.join("other");
    git(
        &job.root,
        &[
            "clone",
            "-q",
            job.remote.to_str().unwrap(),
            other.to_str().unwrap(),
        ],
    );
    git(&other, &["checkout", "-qb", &job.meta.branch]);
    std::fs::write(other.join("theirs.txt"), "theirs\n").unwrap();
    git(&other, &["add", "-A"]);
    git(&other, &["commit", "-qm", "theirs"]);
    git(&other, &["push", "-q", "origin", &job.meta.branch]);
    assert!(job.push().is_err());
    assert_eq!(
        git(
            &job.remote,
            &["show", &format!("{}:theirs.txt", job.meta.branch)]
        ),
        "theirs"
    );
}

#[test]
fn a_project_without_a_remote_keeps_its_change_here() {
    let job = Job::new();
    git(&job.meta.source_repo, &["remote", "remove", "origin"]);
    job.write("b.txt", "new\n");
    let refused = job.push().unwrap_err().to_string();
    assert!(refused.contains("isn't connected to a remote"), "{refused}");
    assert_eq!(git(&job.meta.source_repo, &["branch", "--list"]), "* main");
}

#[test]
fn folders_agents_keep_in_a_project_and_a_repository_within_it_are_read_right() {
    let job = Job::with(|source| {
        std::fs::create_dir_all(source.join(".claude")).unwrap();
        std::fs::write(source.join(".claude/settings.json"), "{}\n").unwrap();
        std::fs::write(source.join(".gitignore"), "build/\n").unwrap();
        // A submodule that was never fetched.
        git(
            source,
            &[
                "update-index",
                "--add",
                "--cacheinfo",
                "160000,1111111111111111111111111111111111111111,lib",
            ],
        );
    });
    assert_eq!(job.files(), Vec::<String>::new());
    job.write("build/out.o", "x");
    job.write(".worktrees/other/a.txt", "x");
    assert_eq!(job.files(), Vec::<String>::new());
    // A repository without a commit can't be added, and doesn't hide what can.
    git(&job.clone.clone_dir, &["init", "-q", "empty"]);
    job.write("b.txt", "new\n");
    assert_eq!(job.files(), ["b.txt"]);
}

#[test]
fn a_commit_says_what_the_bot_said() {
    let said = |messages: &[&str]| messages.iter().map(|m| (*m).to_owned()).collect::<Vec<_>>();
    assert_eq!(commit_message(None, &[]), "Bot changes");
    assert_eq!(commit_message(Some(" Fix login "), &[]), "Fix login");
    assert_eq!(
        commit_message(None, &said(&["Fix it\n\nBecause."])),
        "Fix it\n\nBecause."
    );
    assert_eq!(
        commit_message(Some("Fix login"), &said(&["One\n\nmore", "Two"])),
        "Fix login\n\n- One\n- Two"
    );
    assert!(commit_message(None, &said(&[&"é".repeat(5000)])).len() <= MOST_MESSAGE_BYTES);
}
