use std::sync::atomic::AtomicBool;

use serde_json::json;
use tokio::io::{duplex, AsyncWriteExt, DuplexStream};

use super::*;
use crate::engine::gate::AskEverything;
use crate::engine::transport::Spawned;

/// A program that ends when its input closes, unless it is stubborn.
struct Program {
    stubborn: bool,
    killed: Arc<AtomicBool>,
    over: Arc<Notify>,
}

struct Control {
    killed: Arc<AtomicBool>,
    over: Arc<Notify>,
}

impl ProcessControl for Control {
    fn kill(&self) -> BoxFuture<'static, ()> {
        self.killed.store(true, Ordering::SeqCst);
        self.over.notify_one();
        Box::pin(async {})
    }

    fn wait(&self) -> BoxFuture<'static, Option<i32>> {
        Box::pin(async { Some(3) })
    }
}

/// Gives every line back as an answer.
async fn echo(stdin: DuplexStream, mut stdout: DuplexStream, stubborn: bool, over: Arc<Notify>) {
    let mut lines = BufReader::new(stdin).lines();
    let work = async {
        while let Ok(Some(line)) = lines.next_line().await {
            let asked: Value = serde_json::from_str(&line).unwrap();
            if asked["method"] == "ignore" {
                continue;
            }
            let answer = json!({ "id": asked["id"], "result": asked["method"] });
            let _ = stdout
                .write_all(format!("not json\n{answer}\n").as_bytes())
                .await;
        }
        if stubborn {
            std::future::pending::<()>().await;
        }
    };
    tokio::select! {
        () = work => {}
        () = over.notified() => {}
    }
}

impl Spawner for Program {
    fn spawn(&self, _: CommandSpec) -> BoxFuture<'static, io::Result<Spawned>> {
        let (stdin, theirs) = duplex(4096);
        let (ours, stdout) = duplex(4096);
        let over = Arc::clone(&self.over);
        tokio::spawn(echo(theirs, ours, self.stubborn, Arc::clone(&over)));
        let killed = Arc::clone(&self.killed);
        Box::pin(async move {
            Ok(Spawned {
                stdin: Box::new(stdin),
                stdout: Box::new(stdout),
                control: Arc::new(Control { killed, over }),
            })
        })
    }
}

struct Run {
    process: Arc<Process>,
    killed: Arc<AtomicBool>,
    exit: oneshot::Receiver<Option<Option<i32>>>,
}

async fn started(stubborn: bool) -> Run {
    let killed = Arc::new(AtomicBool::new(false));
    let program = Program {
        stubborn,
        killed: Arc::clone(&killed),
        over: Arc::default(),
    };
    let setup = Setup::new(Arc::new(program), Arc::new(AskEverything));
    let wait = Duration::from_millis(50);
    let process: Arc<Process> = Arc::new(Process::new("The agent", setup.spawner, wait));
    let (tell, exit) = oneshot::channel();
    let reading = Arc::clone(&process);
    let start = process.start().await.unwrap();
    start
        .run(CommandSpec::default(), (), |mut output| async move {
            while let Some(answer) = output.json(None).await {
                reading.answer(&answer["id"].to_string(), answer);
            }
            let _ = tell.send(reading.ended(output).await);
        })
        .await
        .unwrap();
    assert!(process.start().await.is_none());
    Run {
        process,
        killed,
        exit,
    }
}

const LONG: Duration = Duration::from_secs(5);

#[tokio::test]
async fn a_process_answers_and_ends_when_its_input_closes() {
    let run = started(false).await;
    let call = run.process.call(json!({ "method": "hello" }), LONG);
    assert_eq!(call.await, Ok(json!("hello")));
    let slow = run
        .process
        .call(json!({ "method": "ignore" }), Duration::from_millis(5));
    assert!(matches!(slow.await, Err(CallError::Timeout(_))));
    run.process.close().await;
    assert!(!run.killed.load(Ordering::SeqCst));
    assert_eq!(run.exit.await, Ok(Some(Some(3))));
    assert!(!run.process.is_running().await);
}

#[tokio::test]
async fn one_that_does_not_end_is_killed_and_nobody_waits_for_it() {
    let run = started(true).await;
    let waiting = run.process.call(json!({ "method": "ignore" }), LONG);
    run.process.close().await;
    assert!(run.killed.load(Ordering::SeqCst));
    let told = "The agent stopped before it answered.".to_owned();
    assert_eq!(waiting.await, Err(CallError::Stopped(told)));
}

#[tokio::test]
async fn a_kill_ends_it_at_once() {
    let run = started(true).await;
    run.process.kill().await;
    assert!(run.killed.load(Ordering::SeqCst));
    assert_eq!(run.exit.await, Ok(Some(Some(3))));
    assert!(run.process.start().await.is_some());
}
