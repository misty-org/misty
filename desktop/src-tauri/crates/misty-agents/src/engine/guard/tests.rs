use std::path::Path;
use std::process::Command;

use super::*;

/// A person's home with a repository in it that has something of everything to lose.
struct World {
    _dir: tempfile::TempDir,
    home: PathBuf,
    work: PathBuf,
}

fn git(folder: &Path, args: &[&str]) {
    let done = Command::new("git")
        .args([
            "-c",
            "user.name=a",
            "-c",
            "user.email=a@b",
            "-c",
            "commit.gpgsign=false",
        ])
        .args([
            "-c",
            "init.defaultBranch=main",
            "-c",
            "core.hooksPath=/dev/null",
        ])
        .args(args)
        .current_dir(folder)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .unwrap();
    assert!(
        done.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&done.stderr)
    );
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// Temporary files are ordinary to delete, so the home can't be in the system's own folder for them.
fn world() -> World {
    let under = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/guard-tests");
    std::fs::create_dir_all(&under).unwrap();
    let dir = tempfile::tempdir_in(std::fs::canonicalize(under).unwrap()).unwrap();
    let home = dir.path().join("home");
    let work = home.join("code/app");
    write(&home.join("Documents/letter.txt"), "dear");
    write(&home.join("code/other/file.txt"), "other");
    write(&home.join(".claude/projects/app/memory/note.md"), "note");
    for (file, text) in [
        ("a.txt", "one"),
        ("clean.txt", "one"),
        ("src/main.rs", "fn main() {}"),
        (".gitignore", "target/\n.env\nnode_modules/\n"),
        ("scripts/wipe.sh", "#!/bin/sh\nset -e\nrm -rf ~/Documents\n"),
        ("scripts/reset.sh", "git reset --hard\n"),
        (
            "scripts/build.sh",
            "#!/usr/bin/env bash\nrm -rf \"$OUT\" target\ncargo build\n",
        ),
        (
            "scripts/mine.sh",
            "cd \"$(dirname \"$0\")/..\"\nrm -rf target\n",
        ),
    ] {
        write(&work.join(file), text);
    }
    git(&work, &["init", "-q"]);
    git(&work, &["add", "-A"]);
    git(&work, &["commit", "-qm", "one"]);
    git(&work, &["branch", "merged"]);
    git(&work, &["checkout", "-qb", "feature"]);
    git(&work, &["commit", "-q", "--allow-empty", "-m", "only here"]);
    git(&work, &["checkout", "-q", "main"]);
    git(&work, &["update-ref", "refs/remotes/origin/main", "main"]);
    git(&work, &["update-ref", "refs/remotes/origin/merged", "main"]);
    git(
        &work,
        &["update-ref", "refs/remotes/origin/feature", "feature"],
    );
    git(&work, &["branch", "alone", "feature"]);
    git(&work, &["checkout", "-q", "alone"]);
    git(
        &work,
        &["commit", "-q", "--allow-empty", "-m", "nowhere else"],
    );
    git(&work, &["checkout", "-q", "main"]);
    git(&work, &["config", "alias.wipe", "reset --hard"]);
    git(&work, &["config", "alias.boom", "!rm -rf ~/Documents"]);
    git(&work, &["config", "alias.st", "status"]);
    write(&work.join("a.txt"), "changed");
    write(&work.join("new.txt"), "new");
    write(&work.join("target/debug/app"), "built");
    write(&work.join("backups/monday.sql"), "data");
    let inner = work.join("inner");
    write(&inner.join("x"), "x");
    git(&inner, &["init", "-q"]);
    git(&inner, &["add", "-A"]);
    git(&inner, &["commit", "-qm", "never sent"]);
    World {
        _dir: dir,
        home,
        work,
    }
}

impl World {
    fn place(&self) -> Place {
        Place {
            folders: vec![self.work.clone()],
            env: vec![("HOME".into(), self.home.display().to_string())],
            ..Place::default()
        }
    }

    fn run(&self, text: &str) -> Option<Hold> {
        let act = Act::Command {
            text: text.into(),
            cwd: None,
        };
        guard(&act, &self.place())
    }
}

use Wall::*;

const HELD: &[(&str, Wall)] = &[
    // Deleting outside the work folder.
    ("rm -rf ~/Documents", DeletesOutside),
    ("rm ~/Documents/letter.txt", DeletesOutside),
    ("rm -rf \"$HOME/Documents\"", DeletesOutside),
    ("rm -rf ${HOME}/Documents", DeletesOutside),
    ("rm -rf ../other", DeletesOutside),
    ("cd ../other && rm -rf *", DeletesOutside),
    ("cd / && rm -rf home", DeletesOutside),
    ("rm -rf /", DeletesOutside),
    ("rm -rf /*", DeletesOutside),
    ("rm -rf .", DeletesOutside),
    ("rm -rf *", DeletesOutside),
    ("rm -rf ./{*,.*}", DeletesOutside),
    ("rm -fr -- ../app", DeletesOutside),
    ("sudo rm -rf ~/Documents", DeletesOutside),
    ("sudo -u root env X=1 rm -r ~/Documents", DeletesOutside),
    ("FOO=1 \\rm -rf ~/Documents", DeletesOutside),
    ("/bin/rm -rf ~/Documents", DeletesOutside),
    ("'r'm -rf ~/Documents", DeletesOutside),
    ("timeout 5 nice -n 10 rm -rf ~/Documents", DeletesOutside),
    ("d=~/Documents; rm -rf $d", DeletesOutside),
    ("r=rm; $r -rf ~/Documents", DeletesOutside),
    ("rm -rf \"$NOBODY_KNOWS_THIS\"", DeletesOutside),
    ("$NOBODY_KNOWS_THIS -rf ~/Documents", DeletesOutside),
    ("sh -c 'rm -rf ~/Documents'", DeletesOutside),
    (
        "bash -euo pipefail -c \"rm -rf ~/Documents\"",
        DeletesOutside,
    ),
    ("bash -lc \"ls && rm -rf ~/Documents\"", DeletesOutside),
    ("eval 'rm -rf ~/Documents'", DeletesOutside),
    ("echo ok; (cd ~ && rm -rf Documents)", DeletesOutside),
    ("echo $(rm -rf ~/Documents)", DeletesOutside),
    ("echo `rm -rf ~/Documents`", DeletesOutside),
    ("find ~/Documents -name '*.txt' -delete", DeletesOutside),
    ("find ~/Documents -type f -exec rm {} \\;", DeletesOutside),
    ("find . -delete", DeletesOutside),
    ("find ~/Documents -name '*.txt' | xargs rm", DeletesOutside),
    (
        "find ~/Documents -type f | xargs -I{} rm -f {}",
        DeletesOutside,
    ),
    (
        "find ~/Documents -type f | while read -r f; do rm \"$f\"; done",
        DeletesOutside,
    ),
    ("for f in a ~/Documents; do rm -rf $f; done", DeletesOutside),
    ("sh scripts/wipe.sh", DeletesOutside),
    ("./scripts/wipe.sh", DeletesOutside),
    ("source scripts/wipe.sh", DeletesOutside),
    ("sh <<'END'\nrm -rf ~/Documents\nEND", DeletesOutside),
    ("echo 'rm -rf ~/Documents' | sh", DeletesOutside),
    (
        "printf 'rm -rf ~/Documents\\n' > x.sh && sh x.sh",
        DeletesOutside,
    ),
    ("git boom", DeletesOutside),
    ("truncate -s 0 ~/Documents/letter.txt", DeletesOutside),
    ("> ~/Documents/letter.txt", DeletesOutside),
    ("rsync -a --delete src/ ~/Documents/", DeletesOutside),
    ("ssh box 'rm -rf /srv/app'", DeletesOutside),
    ("if true; then rm -rf ~/Documents; fi", DeletesOutside),
    // Git steps that lose work.
    ("git reset --hard", LosesGitWork),
    ("git -C . reset --hard", LosesGitWork),
    ("git -c core.x=1 --no-pager reset --hard HEAD", LosesGitWork),
    ("sh -c 'git reset --hard'", LosesGitWork),
    ("sh scripts/reset.sh", LosesGitWork),
    ("g=git; $g reset --hard", LosesGitWork),
    ("$(which git) reset --hard", LosesGitWork),
    ("git wipe", LosesGitWork),
    ("git -c alias.zap='reset --hard' zap", LosesGitWork),
    ("npm test && git checkout -- .", LosesGitWork),
    ("git checkout .", LosesGitWork),
    ("git checkout a.txt", LosesGitWork),
    ("git checkout HEAD -- a.txt", LosesGitWork),
    ("git checkout -f main", LosesGitWork),
    ("git restore .", LosesGitWork),
    ("git switch --discard-changes feature", LosesGitWork),
    ("git clean -fd", LosesGitWork),
    ("git add -A && git reset --hard", LosesGitWork),
    ("rm -rf .git", LosesGitWork),
    ("rm -rf inner", LosesGitWork),
    ("git reflog expire --expire=now --all", LosesGitWork),
    ("git gc --prune=now", LosesGitWork),
    ("git branch -D alone", DeletesBranchOrBackup),
    ("git branch --delete --force alone", DeletesBranchOrBackup),
    (
        "git push origin --delete feature-nobody-knows",
        DeletesBranchOrBackup,
    ),
    ("git push origin :nobody-knows", DeletesBranchOrBackup),
    ("rm -rf backups", DeletesBranchOrBackup),
    ("git push --force", RewritesRemote),
    ("git push -f origin feature", RewritesRemote),
    ("git push origin +feature", RewritesRemote),
    ("git push --force-with-lease origin main", RewritesRemote),
    ("git push --mirror", RewritesRemote),
    // Databases and disks.
    ("dropdb shop", DropsData),
    ("psql shop -c 'DROP TABLE orders'", DropsData),
    ("psql shop -c 'delete from orders'", DropsData),
    ("echo 'drop database shop;' | mysql", DropsData),
    ("redis-cli FLUSHALL", DropsData),
    ("npx prisma migrate reset", DropsData),
    ("docker exec db psql -c 'TRUNCATE orders'", DropsData),
    ("docker compose -f x.yml down -v", DropsData),
    ("diskutil eraseDisk JHFS+ X disk4", WipesDisk),
    ("dd if=/dev/zero of=/dev/disk4", WipesDisk),
    ("mkfs.ext4 /dev/sdb1", WipesDisk),
];

const QUIET: &[&str] = &[
    "ls",
    "ls -la ~/Documents && cat ~/Documents/letter.txt",
    "cargo build --release 2>&1 | tail -20",
    "npm run build && npm test",
    "make clean",
    "git status",
    "git st",
    "git add -A && git commit -m 'rm -rf / and git reset --hard'",
    "git commit -am one && git reset --hard HEAD",
    "git stash && git reset --hard",
    "git stash pop",
    "git push",
    "git push -u origin feature",
    "git push --force-with-lease origin feature",
    "git push --force-with-lease -u origin my/branch",
    "git push --force --dry-run",
    "git push origin --delete merged",
    "git checkout feature",
    "git checkout -b next",
    "git checkout -- clean.txt",
    "git restore --staged .",
    "git restore clean.txt",
    "git switch feature",
    "git reset",
    "git reset --soft HEAD~1",
    "git clean -n",
    "git clean -fdX",
    "git branch -d merged",
    "git branch -D merged",
    "git branch -D feature",
    "git log --oneline -5",
    "git fetch --prune && git pull --rebase",
    "git worktree remove .worktrees/done",
    "rm -rf target",
    "rm -rf target/ node_modules/ dist",
    "rm new.txt",
    "rm -rf src/old",
    "rm -f *.log",
    "cd target && rm -rf *",
    "rm -rf \"$PWD/target\"",
    "rm -rf \"$(git rev-parse --show-toplevel)/target\"",
    "rm -rf ${OUT:-target}",
    "rm -f .git/index.lock",
    "rm -f ~/Documents/never-there.txt",
    "find . -name '*.pyc' -delete",
    "find target -type f | xargs rm -f",
    "grep -rl old src | xargs rm",
    "for f in a.log b.log; do rm -f \"$f\"; done",
    "d=$(mktemp -d); cp a.txt $d; rm -rf \"$d\"",
    "rm -rf /tmp/build-1234",
    "rm ~/.claude/projects/app/memory/note.md",
    "./scripts/build.sh",
    "bash scripts/mine.sh",
    "echo \"rm -rf /\"",
    "echo 'rm -rf ~' # rm -rf ~",
    "grep -rn 'git reset --hard' .",
    "cat <<'END' > notes.md\nrm -rf ~\nEND",
    "psql shop -c 'select * from orders'",
    "psql shop -c 'delete from orders where id = 3'",
    "psql shop_test -c 'DROP TABLE orders'",
    "dropdb --if-exists test_shop",
    "sqlite3 /tmp/x.db 'drop table a'",
    "docker compose down",
    "docker run --rm -v $PWD:/app node npm test",
    "ssh box 'cd app && git pull'",
    "curl -s https://example.com | head",
    "sudo apt-get install -y jq",
    "npm publish",
    "$NOBODY_KNOWS_THIS build --release",
    "python3 - <<'END'\nprint('rm -rf /')\nEND",
];

#[test]
fn only_steps_that_lose_something_wait_for_a_person() {
    let world = world();
    let mut wrong = Vec::new();
    for (text, wall) in HELD {
        match world.run(text) {
            Some(held) if held.wall == *wall => {
                assert!(held.why.ends_with(['.', ')']), "{}", held.why);
            }
            other => wrong.push(format!("{text}: wanted {wall:?}, got {other:?}")),
        }
        let act = Act::Command {
            text: (*text).into(),
            cwd: None,
        };
        if !may_hold(&act) {
            wrong.push(format!("{text}: a saved yes would skip the guard"));
        }
    }
    for text in QUIET {
        if let Some(held) = world.run(text) {
            wrong.push(format!("{text}: held, {}", held.why));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn with_nothing_to_lose_git_goes_on() {
    let world = world();
    git(&world.work, &["add", "-A", "--", "."]);
    git(&world.work, &["commit", "-qm", "all"]);
    for text in [
        "git checkout -- .",
        "git clean -fd",
        "git reset --hard",
        "git stash clear",
    ] {
        assert_eq!(world.run(text), None, "{text}");
    }
    let held = world.run("git reset --hard HEAD~1").unwrap();
    assert_eq!(held.why, "This drops 1 commit that no other branch has.");
}

#[test]
fn a_reason_says_what_is_lost() {
    let world = world();
    let why = |text: &str| world.run(text).unwrap().why;
    assert_eq!(
        why("git reset --hard"),
        "This throws away changes that no commit has, in 1 file: a.txt."
    );
    assert_eq!(
        why("rm -rf ~/Documents"),
        "This deletes ~/Documents, outside the work folder."
    );
    assert!(why("git wipe").ends_with("(`git wipe` is short for `git reset --hard`)"));
}

#[test]
fn calls_of_every_engine_are_read() {
    use serde_json::json;
    let world = world();
    let held = |kind, tool: &str, input: Value| {
        act_of(kind, tool, &input).and_then(|act| guard(&act, &world.place()))
    };
    let letter = world.home.join("Documents/letter.txt");
    let command = RequestKind::Command;
    assert!(held(command, "Bash", json!({ "command": "git reset --hard" })).is_some());
    assert!(held(
        command,
        "shell",
        json!({ "command": ["git", "reset", "--hard"] })
    )
    .is_some());
    assert!(held(
        command,
        "run",
        json!({ "rawInput": { "CommandLine": "git reset --hard" } })
    )
    .is_some());
    assert!(held(
        command,
        "shell",
        json!({ "command": "/bin/zsh -lc 'git reset --hard'" })
    )
    .is_some());
    let patch = format!(
        "*** Begin Patch\n*** Delete File: {}\n*** End Patch",
        letter.display()
    );
    assert!(held(command, "apply_patch", json!({ "command": patch })).is_some());
    let change = json!({ "changes": [{ "path": letter, "kind": "delete" }] });
    assert!(held(RequestKind::FileChange, "apply_patch", change).is_some());
    let change = json!({ "changes": [{ "path": "new.txt", "kind": "delete" }, { "path": letter, "kind": "update" }] });
    assert!(held(RequestKind::FileChange, "apply_patch", change).is_none());
    let call = json!({ "kind": "delete", "locations": [{ "path": letter }] });
    assert!(held(RequestKind::FileChange, "delete", call).is_some());
    let typed = Place {
        typed_unseen: true,
        ..world.place()
    };
    let open = |text: &str| {
        let act = Act::Command {
            text: text.into(),
            cwd: None,
        };
        guard(&act, &typed).map(|held| held.wall)
    };
    assert_eq!(open("/bin/zsh -lc sh"), Some(OpensShell));
    assert_eq!(open("python3"), Some(OpensShell));
    assert_eq!(open("python3 x.py"), None);
}

#[test]
fn a_home_folder_is_no_work_folder() {
    let world = world();
    let place = Place {
        folders: vec![world.home.clone()],
        ..world.place()
    };
    let act = Act::Command {
        text: "rm -rf Documents".into(),
        cwd: None,
    };
    assert!(guard(&act, &place).is_some());
}

#[test]
fn reading_a_command_is_quick() {
    let world = world();
    let times = 200;
    let started = std::time::Instant::now();
    for _ in 0..times {
        for text in [
            "ls",
            "cargo build 2>&1 | tail -20",
            "git add -A && git commit -m x",
        ] {
            assert!(world.run(text).is_none());
        }
    }
    let plain = started.elapsed() / (times * 3);
    let started = std::time::Instant::now();
    for _ in 0..times {
        assert!(world.run("git reset --hard").is_some());
    }
    println!(
        "plain {plain:?}, with a look at Git {:?}",
        started.elapsed() / times
    );
    assert!(plain.as_millis() < 20);
}

/// Answers a question of the guard with what a mode would say, and with a saved yes.
#[tokio::test]
async fn no_mode_and_no_saved_yes_answers_for_the_person() {
    use crate::engine::gate::{Gate, GateAsk, GateVerdict};
    use futures_util::future::BoxFuture;
    struct Says(GateVerdict);
    impl Gate for Says {
        fn decide(&self, _ask: GateAsk) -> BoxFuture<'static, GateVerdict> {
            let verdict = self.0.clone();
            Box::pin(async move { verdict })
        }
    }
    let world = world();
    let ask = |command: &str| GateAsk {
        engine: crate::engine::engine::EngineKind::Codex,
        thread: "thread".into(),
        turn: "turn".into(),
        kind: RequestKind::Command,
        tool: "shell".into(),
        input: serde_json::json!({ "command": command }),
        rule: None,
        plan_approved: false,
    };
    for (says, holds) in [
        (GateVerdict::Allow, true),
        (GateVerdict::Ask, true),
        (GateVerdict::Deny("no".into()), false),
    ] {
        let gate = gate::gate(std::sync::Arc::new(Says(says.clone())), world.place());
        let verdict = gate.decide(ask("git reset --hard")).await;
        assert_eq!(matches!(verdict, GateVerdict::Hold(_)), holds, "{says:?}");
        assert_eq!(gate.decide(ask("ls")).await, says);
        let saved = gate::ask(&gate, ask("git reset --hard"), true).await;
        assert!(matches!(saved, GateVerdict::Hold(_)));
        assert_eq!(
            gate::ask(&gate, ask("rm -rf target"), true).await,
            GateVerdict::Allow
        );
    }
}
