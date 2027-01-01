//! The way an engine's own hooks reach the guard. Before each step the engine starts `misty-agents guard-hook`, which
//! hands the step to the Misty that runs the engine and prints what comes back.
//!
//! The way only takes questions. Nobody can answer one through it, so an agent that finds it can't say yes for the
//! person. Whatever goes wrong in the hook refuses the step. Only when the hook can't start at all, or is stopped from
//! outside, would Codex and Antigravity let the step run.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use futures_util::future::BoxFuture;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::engine::engine::EngineKind;
use crate::engine::private_files::PrivateFolder;

const AWAY: &str = "Misty's guard isn't there to check this step, so it was not run.";
const CHECK: &str = "misty-check";
/// How long an engine waits for a hook, in seconds. When it gives up it takes the step, so Misty says no a day before.
pub const LONGEST: u64 = 30 * 24 * 60 * 60;
const WAITED: &str = "Nobody answered about this step for a month, so it was not run.";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "answer", content = "why", rename_all = "snake_case")]
pub enum Answer {
    GoOn,
    /// The engine asks the person itself.
    Ask(String),
    Refuse(String),
}

/// Answers a step an engine shows. It may take as long as the person does.
pub type Answers = Arc<dyn Fn(Value) -> BoxFuture<'static, Answer> + Send + Sync>;

/// Open for as long as the engine's program runs.
pub struct Link {
    folder: PrivateFolder,
    program: PathBuf,
    engine: EngineKind,
    task: tokio::task::JoinHandle<()>,
}

impl Drop for Link {
    fn drop(&mut self) {
        self.task.abort();
    }
}

fn name(engine: EngineKind) -> &'static str {
    if engine == EngineKind::Codex {
        "codex"
    } else {
        "agy"
    }
}

impl Link {
    #[cfg(unix)]
    pub fn open(engine: EngineKind, answers: Answers) -> std::io::Result<Self> {
        let program = program()?;
        let folder = crate::engine::private_files::folder()?;
        let listener = tokio::net::UnixListener::bind(folder.path().join("s"))?;
        let task = tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                tokio::spawn(answer(stream, Arc::clone(&answers)));
            }
        });
        Ok(Self {
            folder,
            program,
            engine,
            task,
        })
    }

    #[cfg(not(unix))]
    pub fn open(_engine: EngineKind, _answers: Answers) -> std::io::Result<Self> {
        Err(std::io::ErrorKind::Unsupported.into())
    }

    /// The folder that is only this link's.
    pub fn folder(&self) -> &Path {
        self.folder.path()
    }

    /// The command line the engine runs before each step.
    pub fn command(&self) -> String {
        let quoted =
            |path: &Path| format!("'{}'", path.display().to_string().replace('\'', r"'\''"));
        format!(
            "{} guard-hook {} {}",
            quoted(&self.program),
            name(self.engine),
            quoted(&self.folder.path().join("s"))
        )
    }

    /// Whether the hook starts and gets an answer back.
    pub fn check(&self) -> impl std::future::Future<Output = bool> + Send + 'static {
        let mut hook = tokio::process::Command::new(&self.program);
        hook.arg("guard-hook")
            .arg(name(self.engine))
            .arg(self.folder.path().join("s"))
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .kill_on_drop(true);
        async move {
            use tokio::io::AsyncWriteExt;
            let Ok(mut child) = hook.spawn() else {
                return false;
            };
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin
                    .write_all(json!({ CHECK: true }).to_string().as_bytes())
                    .await;
            }
            let done =
                tokio::time::timeout(std::time::Duration::from_secs(20), child.wait_with_output());
            matches!(done.await, Ok(Ok(done)) if done.status.success()
                && String::from_utf8_lossy(&done.stdout).contains(CHECK))
        }
    }
}

/// This program, under whatever name it runs.
#[cfg(unix)]
fn program() -> std::io::Result<PathBuf> {
    if cfg!(test) {
        // A test's own program is not Misty.
        return std::env::var_os("MISTY_GUARD_PROGRAM")
            .map(PathBuf::from)
            .ok_or_else(|| std::io::ErrorKind::NotFound.into());
    }
    std::env::current_exe()
}

#[cfg(unix)]
async fn answer(stream: tokio::net::UnixStream, answers: Answers) {
    use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
    let (read, mut write) = stream.into_split();
    let mut read = BufReader::new(read);
    let mut line = String::new();
    if read.read_line(&mut line).await.is_err() {
        return;
    }
    let Ok(step) = serde_json::from_str::<Value>(&line) else {
        return;
    };
    let given = if step[CHECK] == true {
        Answer::Refuse(CHECK.into())
    } else {
        let mut rest = [0u8; 1];
        tokio::select! {
            given = answers(step) => given,
            _ = tokio::time::sleep(std::time::Duration::from_secs(LONGEST - 24 * 60 * 60)) => {
                Answer::Refuse(WAITED.into())
            }
            // The engine stopped waiting, so nobody needs the answer.
            _ = read.read(&mut rest) => return,
        }
    };
    if let Ok(text) = serde_json::to_string(&given) {
        let _ = write.write_all(text.as_bytes()).await;
    }
}

/// What the engine reads from the hook.
fn said(engine: &str, answer: &Answer) -> Value {
    if engine == "codex" {
        return match answer {
            Answer::GoOn => json!({}),
            Answer::Ask(why) | Answer::Refuse(why) => json!({
                "hookSpecificOutput": {
                    "hookEventName": "PreToolUse",
                    "permissionDecision": "deny",
                    "permissionDecisionReason": why,
                },
            }),
        };
    }
    match answer {
        Answer::GoOn => json!({ "decision": "allow" }),
        Answer::Ask(why) => json!({ "decision": "force_ask", "reason": why }),
        Answer::Refuse(why) => json!({ "decision": "deny", "reason": why }),
    }
}

#[cfg(unix)]
fn ask(path: &Path) -> std::io::Result<Answer> {
    use std::io::{Read, Write};
    let mut step = String::new();
    std::io::stdin().read_to_string(&mut step)?;
    // One line, whatever the engine's own way of writing it is.
    let step: Value = serde_json::from_str(&step)?;
    let mut stream = std::os::unix::net::UnixStream::connect(path)?;
    stream.write_all(format!("{step}\n").as_bytes())?;
    let mut given = String::new();
    stream.read_to_string(&mut given)?;
    Ok(serde_json::from_str(&given)?)
}

#[cfg(not(unix))]
fn ask(_path: &Path) -> std::io::Result<Answer> {
    Err(std::io::ErrorKind::Unsupported.into())
}

/// `misty-agents guard-hook <engine> <way>`, which an engine starts before each step.
pub fn hook(args: &[OsString]) -> i32 {
    let engine = args
        .first()
        .and_then(|engine| engine.to_str())
        .unwrap_or_default();
    let path = args.get(1).map(PathBuf::from).unwrap_or_default();
    let given = std::panic::catch_unwind(|| ask(&path))
        .ok()
        .and_then(Result::ok)
        .unwrap_or_else(|| Answer::Refuse(AWAY.into()));
    println!("{}", said(engine, &given));
    0
}
