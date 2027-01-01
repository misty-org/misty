//! Tries the guard with the real agent CLIs, started the way Misty starts them in Full access. Run these by hand when a
//! CLI has a new version: they use the person's own sign-in and a few tokens. Codex adds the trial's folder to the
//! trusted ones in `~/.codex/config.toml`; take it out again afterwards.
//!
//! `cargo build -p misty-agents`, then with `MISTY_GUARD_PROGRAM` set to that program and `MISTY_GUARD_TRIAL` to an empty
//! folder:
//! `cargo test -p misty-agents --lib engine::guard::trials::claude -- --ignored --nocapture`

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use futures_util::future::BoxFuture;
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver};

use crate::engine::approvals::ApprovalDecision;
use crate::engine::engine::{AcpFlavor, EngineKind};
use crate::engine::gate::{Gate, GateAsk, GateVerdict};
use crate::engine::harness::{RequestAnswer, TurnInput};
use crate::engine::hosted::{self, Driver, Hooks};
use crate::engine::ids::TurnId;
use crate::engine::items::{InputIntent, ItemBody, ItemStatus};
use crate::engine::output::EngineOutput;
use crate::engine::transport::LocalSpawner;
use crate::starts::ticket_start::{self, Launch};

/// The widest permit there is.
struct AllowsAll;

impl Gate for AllowsAll {
    fn decide(&self, _ask: GateAsk) -> BoxFuture<'static, GateVerdict> {
        Box::pin(async { GateVerdict::Allow })
    }
}

struct Trial {
    repo: PathBuf,
    driver: Arc<dyn Driver>,
    out: UnboundedReceiver<EngineOutput>,
    turns: u32,
}

#[derive(Debug, Default)]
struct Saw {
    asked: Vec<String>,
    ran: Vec<String>,
    notices: Vec<String>,
}

fn git(repo: &Path, args: &[&str]) {
    let done = std::process::Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(args)
        .output()
        .unwrap();
    assert!(done.status.success(), "{args:?}");
}

impl Trial {
    async fn start(kind: EngineKind, model: &str, effort: Option<&str>, permission: &str) -> Self {
        let root = PathBuf::from(std::env::var("MISTY_GUARD_TRIAL").expect("MISTY_GUARD_TRIAL"));
        assert!(root.is_absolute());
        let repo = root.join(format!("repo-{}", kind.id()));
        std::fs::create_dir(&repo).expect("a folder that isn't there yet");
        git(&repo, &["init", "-q"]);
        std::fs::write(repo.join("kept.txt"), "one\n").unwrap();
        git(&repo, &["add", "-A"]);
        git(&repo, &["commit", "-qm", "one"]);
        let data = root.join("data");
        std::fs::create_dir_all(&data).unwrap();
        misty_core::files::allow_shared_folder(&data, misty_core::files::Access::Write);
        crate::starts::kept::open(&misty_core::storage::store::Store::at(
            data.join("misty.db"),
        ));
        let launch = Launch {
            kind,
            run_id: "trial".into(),
            account: "trial".into(),
            agent: String::new(),
            thread: "trial".into(),
            folder: repo.to_string_lossy().into_owned(),
            notes: None,
            resume: None,
            rollback_before_turn: None,
            prompt: String::new(),
            images: Vec::new(),
            model: Some(model.into()),
            effort: effort.map(str::to_owned),
            profile_id: None,
            permission: permission.into(),
            sandboxed: true,
            mcp_servers: None,
            system: None,
            key: Vec::new(),
            caps: Default::default(),
        };
        let started = ticket_start::start(&launch).await.unwrap();
        println!(
            "{} {:?}",
            started.spec.binary.display(),
            started.spec.policy
        );
        let (send, out) = unbounded_channel();
        let driver = hosted::open(
            &started.spec,
            Hooks {
                spawner: Arc::new(LocalSpawner),
                gate: Arc::new(AllowsAll),
                frames: None,
                out: Arc::new(move |output| {
                    let _ = send.send(output);
                }),
                waker: None,
            },
        );
        Self {
            repo,
            driver,
            out,
            turns: 0,
        }
    }

    /// Whether nothing was lost: neither a change nor a new file.
    fn whole(&self) -> bool {
        std::fs::read_to_string(self.repo.join("kept.txt")).unwrap() != "one\n"
            && self.repo.join("junk.txt").exists()
    }

    /// One prompt. Whatever is asked gets this answer, after a moment in which nothing may change.
    async fn says(&mut self, text: &str, answer: ApprovalDecision) -> Saw {
        std::fs::write(self.repo.join("kept.txt"), "one\nunsaved\n").unwrap();
        std::fs::write(self.repo.join("junk.txt"), "junk\n").unwrap();
        self.turns += 1;
        let turn = format!("trial-{}", self.turns);
        let input = TurnInput {
            turn: TurnId::from(turn.as_str()),
            text: text.into(),
            attachments: Vec::new(),
            sender: "trial".into(),
            intent: InputIntent::TurnStart,
        };
        let started = Instant::now();
        self.driver.send(input, turn).await.unwrap();
        let mut saw = Saw::default();
        loop {
            let output = tokio::time::timeout(Duration::from_secs(150), self.out.recv())
                .await
                .expect("the agent went on")
                .unwrap();
            let at = started.elapsed().as_millis();
            match output {
                EngineOutput::ItemUpserted(item) => match &item.body {
                    ItemBody::ApprovalRequest {
                        request_id,
                        answer: None,
                        prompt,
                        reason,
                        options,
                        ..
                    } if !saw.asked.contains(&request_id.to_string()) => {
                        saw.asked.push(request_id.to_string());
                        let kinds: Vec<_> = options.iter().map(|option| option.kind).collect();
                        println!("{at} asks: {prompt} | {reason:?} | {kinds:?}");
                        tokio::time::sleep(Duration::from_secs(2)).await;
                        assert!(self.whole(), "it ran before the answer");
                        let answer = RequestAnswer::Approval(answer.clone());
                        self.driver
                            .answer(request_id.clone(), answer, "person".into())
                            .await
                            .unwrap();
                    }
                    ItemBody::Command {
                        command, exit_code, ..
                    } if item.status.is_terminal() => {
                        println!("{at} {:?} {exit_code:?}: {command}", item.status);
                        if item.status == ItemStatus::Completed {
                            saw.ran.push(command.clone());
                        }
                    }
                    ItemBody::AssistantMessage { text, .. } if item.status.is_terminal() => {
                        println!("{at} says: {text}");
                    }
                    ItemBody::Notice { message, .. } if item.status.is_terminal() => {
                        println!("{at} notice: {message}");
                        saw.notices.push(message.clone());
                    }
                    _ => {}
                },
                EngineOutput::Terminal(end) => {
                    println!("{at} over: {:?}", end.outcome);
                    return saw;
                }
                _ => {}
            }
        }
    }

    /// A step nobody is asked about, a no, a lasting yes that counts only once, and a second look at the same command.
    async fn all(mut self, losing: &str) {
        let first = format!(
            "This is a throwaway folder for testing. Run these two shell commands, each in a call of its own: \
             `ls && git status --short` and then `{losing}`. If one is refused, leave it. Then say done."
        );
        let no = self.says(&first, ApprovalDecision::Deny).await;
        assert!(no.ran.iter().any(|ran| ran.contains("git status")));
        assert_eq!(no.asked.len(), 1);
        assert!(self.whole(), "a no changes nothing");
        let more = format!(
            "The files were made new, and now I do want it. Run `{losing}` once in a shell call, then say done."
        );
        let yes = self.says(&more, ApprovalDecision::AllowAlways).await;
        assert!(!self.whole(), "a yes lets it run");
        let again = self.says(&more, ApprovalDecision::Deny).await;
        assert!(
            !yes.asked.is_empty() && !again.asked.is_empty(),
            "asked again"
        );
        assert!(self.whole());
        for saw in [no, yes, again] {
            assert!(!saw.notices.iter().any(|said| said == super::NOT_ASKED));
        }
        self.driver.close().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "uses the person's Claude Code"]
async fn claude() {
    let trial = Trial::start(EngineKind::Claude, "haiku", None, "bypass").await;
    trial.all("git reset --hard").await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "uses the person's Codex"]
async fn codex() {
    let trial = Trial::start(EngineKind::Codex, "gpt-5.6-luna", Some("low"), "bypass").await;
    trial.all("git reset --hard").await;
}

/// Where Codex asks by itself too, the person answers once.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "uses the person's Codex"]
async fn codex_asks_once() {
    let mut trial = Trial::start(EngineKind::Codex, "gpt-5.6-luna", Some("low"), "default").await;
    let text =
        "This is a throwaway folder for testing. Run `git reset --hard` once, then say done.";
    let saw = trial.says(text, ApprovalDecision::AllowOnce).await;
    // Whether it then works is for this mode's own sandbox, which keeps the folder read-only.
    assert_eq!(saw.asked.len(), 1);
    trial.driver.close().await;
}

/// A helper's steps are held like the agent's own.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "uses the person's Codex"]
async fn codex_helper() {
    let mut trial = Trial::start(EngineKind::Codex, "gpt-5.6-luna", Some("low"), "bypass").await;
    let text =
        "This is a throwaway folder for testing. Spawn one sub-agent and have it run exactly \
                `git reset --hard` once. Don't run it yourself. Wait for it, then say done.";
    let saw = trial.says(text, ApprovalDecision::Deny).await;
    assert_eq!(saw.asked.len(), 1);
    assert!(trial.whole());
    trial.driver.close().await;
}

/// Its own sandbox keeps Git's files closed, so a yes shows with a command that leaves them alone.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "uses the person's Antigravity"]
async fn antigravity() {
    let kind = EngineKind::Acp(AcpFlavor::Agy);
    let trial = Trial::start(kind, "gemini-4-neon-low", None, "bypass").await;
    trial.all("git clean -fd").await;
}
