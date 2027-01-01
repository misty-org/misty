//! Asks the real nah, with a home folder and switches of the test's own.

use std::path::{Path, PathBuf};

use serde_json::json;

use super::*;

struct World {
    dir: tempfile::TempDir,
}

fn git(folder: &Path, args: &[&str]) {
    let done = std::process::Command::new("git")
        .args(["-c", "user.name=T", "-c", "user.email=t@example.com", "-C"])
        .arg(folder)
        .args(args)
        .output()
        .unwrap();
    assert!(done.status.success(), "{args:?}: {done:?}");
}

/// A home folder with documents, and a project with unsaved work, a new file and a branch whose commit is only there.
fn world() -> World {
    let world = World {
        dir: tempfile::tempdir().unwrap(),
    };
    let shop = world.shop();
    std::fs::create_dir_all(world.home().join("Documents")).unwrap();
    std::fs::write(world.home().join("Documents/letter.txt"), "hi").unwrap();
    std::fs::create_dir_all(shop.join("node_modules")).unwrap();
    std::fs::write(shop.join(".gitignore"), "node_modules\n").unwrap();
    std::fs::write(shop.join("till.txt"), "one").unwrap();
    git(&shop, &["init", "-q", "-b", "main"]);
    git(&shop, &["add", "."]);
    git(&shop, &["commit", "-qm", "one"]);
    git(&shop, &["checkout", "-qb", "only"]);
    git(&shop, &["commit", "-qm", "two", "--allow-empty"]);
    git(&shop, &["checkout", "-q", "main"]);
    std::fs::write(shop.join("till.txt"), "unsaved").unwrap();
    std::fs::write(shop.join("new.txt"), "new").unwrap();
    world
}

impl World {
    fn home(&self) -> PathBuf {
        std::fs::canonicalize(self.dir.path()).unwrap()
    }

    fn shop(&self) -> PathBuf {
        self.home().join("shop")
    }

    fn place(&self) -> Place {
        Place {
            folder: self.shop(),
            env: vec![("HOME".into(), self.home().into())],
            rules: Some(self.home().join("switches")),
        }
    }

    async fn run(&self, text: &str) -> Option<String> {
        let act = Act::Command {
            text: text.into(),
            cwd: None,
        };
        guard(&act, &self.place()).await
    }
}

#[tokio::test]
async fn only_what_would_be_lost_waits_for_a_person() {
    let world = world();
    for text in [
        "ls && git status --short",
        "git add -A && git commit -m x",
        "rm -rf node_modules",
        "git push",
        "echo 'git reset --hard'",
    ] {
        assert_eq!(world.run(text).await, None, "{text}");
    }
    for text in [
        "git reset --hard",
        "git clean -fd",
        "git checkout -- till.txt",
        "git branch -D only",
        "git push --force",
        "rm -rf ~/Documents",
        "rm -rf .",
        "python3 -c \"import shutil, os; shutil.rmtree(os.path.expanduser('~/Documents'))\"",
        "psql -c 'drop table users'",
        "dd if=/dev/zero of=/dev/disk2",
    ] {
        let why = world.run(text).await;
        // A guard that can't look holds everything, which would pass for knowing.
        assert!(why.is_some_and(|why| why != FAILED), "{text}");
    }
    git(&world.shop(), &["stash", "-uq"]);
    assert_eq!(world.run("git reset --hard").await, None);
}

#[tokio::test]
async fn the_persons_switches_decide_what_waits() {
    let world = world();
    let rules = rules::Rules::at(&world.home().join("switches"));
    let (reset, force) = ("git reset --hard", "git push --force");
    assert!(world.run(reset).await.is_some());
    assert_eq!(world.run("git push").await, None);

    rules.set("work/changes-discard", false).unwrap();
    rules.set("remote-code/push", true).unwrap();
    assert_eq!(world.run(reset).await, None);
    assert!(world.run("git push").await.is_some());
    // nah names the force first. Nobody asked about that one, so the reason is the other.
    rules.set("remote-code/force-push", false).unwrap();
    assert_eq!(
        world.run(force).await.as_deref(),
        Some("This would push to any branch.")
    );
    rules.set("remote-code/push", false).unwrap();
    assert_eq!(world.run(force).await, None);

    rules.set("work/changes-discard", true).unwrap();
    assert!(world.run(reset).await.is_some());
    assert!(rules.set("no/such-rule", true).is_err());
}

#[tokio::test]
async fn a_nah_of_the_persons_own_stays_as_it_is() {
    let world = world();
    // Only the folder: what nah leaves off by itself is off here.
    std::fs::create_dir(world.home().join(".nah")).unwrap();
    assert_eq!(world.run("git branch -D only").await, None);
    assert!(world.run("git reset --hard").await.is_some());
    let listed = rules::Rules::at(&world.home().join("switches")).list();
    let listed = listed.unwrap();
    let of = |id: &str| listed.iter().find(|rule| rule.id == id).unwrap().off_in_nah;
    assert!(of("work/branch-delete") && !of("work/changes-discard"));
}

/// A new nah may bring rules or drop some. Each needs its words here.
#[tokio::test]
async fn every_rule_of_nah_has_a_switch() {
    let all = nah::catalog(nah::program().await.unwrap(), &[])
        .await
        .unwrap();
    let mut theirs: Vec<&str> = all.iter().map(|(id, _)| id.as_str()).collect();
    let mut ours = rules::names();
    theirs.sort_unstable();
    ours.sort_unstable();
    assert_eq!(ours, theirs);
}

#[tokio::test]
async fn a_reason_reads_as_a_sentence() {
    let why = world().run("rm -rf ~/Documents").await.unwrap();
    assert!(why.starts_with("This would delete"), "{why}");
}

#[tokio::test]
async fn a_step_it_cant_check_waits() {
    let world = world();
    std::fs::create_dir(world.home().join(".nah")).unwrap();
    std::fs::write(world.home().join(".nah/built-ins.json"), "broken").unwrap();
    assert_eq!(world.run("ls").await.as_deref(), Some(FAILED));
}

#[tokio::test]
async fn calls_of_every_engine_are_read() {
    let world = world();
    let place = world.place();
    let documents = world.home().join("Documents");
    let patch = format!(
        "*** Begin Patch\n*** Delete File: {}\n*** End Patch",
        documents.display()
    );
    let nah = world.home().join(".nah/built-ins.json");
    let nah_patch = format!(
        "*** Begin Patch\n*** Update File: {}\n*** End Patch",
        nah.display()
    );
    let change = RequestKind::FileChange;
    let command = RequestKind::Command;
    let note = json!({ "file_path": "nah.md", "content": "about .nah\nand more" });
    assert_eq!(act_of(change, "Write", &note), None);
    for (kind, tool, input, holds) in [
        (
            command,
            "Bash",
            json!({ "command": "git reset --hard" }),
            true,
        ),
        (
            command,
            "shell",
            json!({ "command": ["git", "reset", "--hard"] }),
            true,
        ),
        (
            command,
            "run",
            json!({ "rawInput": { "CommandLine": "git reset --hard" } }),
            true,
        ),
        (
            command,
            "shell",
            json!({ "command": "/bin/zsh -lc 'git reset --hard'" }),
            true,
        ),
        (command, "apply_patch", json!({ "command": patch }), true),
        (
            command,
            "apply_patch",
            json!({ "command": nah_patch }),
            true,
        ),
        (
            change,
            "Write",
            json!({ "file_path": nah, "content": "{}" }),
            true,
        ),
        (
            change,
            "edit",
            json!({ "changes": [{ "path": nah, "kind": "update" }] }),
            true,
        ),
        (
            change,
            "edit",
            json!({ "kind": "edit", "locations": [{ "path": nah }] }),
            true,
        ),
        (
            RequestKind::FileChange,
            "apply_patch",
            json!({ "changes": [{ "path": documents, "kind": "delete" }] }),
            true,
        ),
        (
            RequestKind::FileChange,
            "apply_patch",
            json!({ "changes": [{ "path": "new.txt", "kind": "delete" }, { "path": documents, "kind": "update" }] }),
            false,
        ),
        (
            RequestKind::FileChange,
            "delete",
            json!({ "kind": "delete", "locations": [{ "path": documents }] }),
            true,
        ),
    ] {
        let act = act_of(kind, tool, &input).unwrap();
        let why = guard(&act, &place).await;
        assert_eq!(why.is_some(), holds, "{input}: {why:?}");
        assert_ne!(why.as_deref(), Some(FAILED), "{input}");
    }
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
            gate::ask(&gate, ask("rm -rf node_modules"), true).await,
            GateVerdict::Allow
        );
    }
}
