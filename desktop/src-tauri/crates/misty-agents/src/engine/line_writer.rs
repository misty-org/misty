//! The lines on their way to an agent's process, in the order they were sent.

use std::fmt::Display;
use std::future::Future;
use std::sync::Mutex;

use tokio::io::{AsyncWrite, AsyncWriteExt};
use tokio::sync::{mpsc, oneshot};
use tokio::task::AbortHandle;

use super::lock;
use super::transport::Stdin;

struct Line {
    text: String,
    done: oneshot::Sender<Result<(), String>>,
}

struct Pipe {
    lines: mpsc::UnboundedSender<Line>,
    task: AbortHandle,
}

/// The one way into a running process. A line is taken at once, so lines keep their order, and a
/// process that stopped reading holds up only its own lines and never a stop.
pub struct LineWriter {
    agent: &'static str,
    pipe: Mutex<Option<Pipe>>,
}

impl LineWriter {
    /// `agent` is the name people know it by.
    pub fn new(agent: &'static str) -> Self {
        Self {
            agent,
            pipe: Mutex::new(None),
        }
    }

    /// Starts writing to a new process.
    pub fn open(&self, stdin: Stdin) {
        let (lines, queue) = mpsc::unbounded_channel();
        let task = tokio::spawn(write_lines(stdin, queue)).abort_handle();
        let old = lock(&self.pipe).replace(Pipe { lines, task });
        if let Some(old) = old {
            old.task.abort();
        }
    }

    /// Takes a line. What comes back tells when it was written, and may be dropped.
    pub fn send(
        &self,
        line: impl Display,
    ) -> impl Future<Output = Result<(), String>> + Send + 'static {
        let (done, written) = oneshot::channel();
        let line = Line {
            text: format!("{line}\n"),
            done,
        };
        let taken = lock(&self.pipe)
            .as_ref()
            .is_some_and(|pipe| pipe.lines.send(line).is_ok());
        let agent = self.agent;
        async move {
            if !taken {
                return Err(format!("{agent} is not running."));
            }
            written
                .await
                .unwrap_or_else(|_| Err(format!("{agent} stopped before it read this.")))
        }
    }

    /// Closes the process's input after the lines already taken.
    pub fn close(&self) {
        lock(&self.pipe).take();
    }

    /// Gives up on the lines that wait, for a process that is being killed.
    pub fn abandon(&self) {
        if let Some(pipe) = lock(&self.pipe).take() {
            pipe.task.abort();
        }
    }
}

async fn write_lines(mut stdin: Stdin, mut queue: mpsc::UnboundedReceiver<Line>) {
    while let Some(line) = queue.recv().await {
        let written = write_line(&mut stdin, &line.text).await;
        let _ = line.done.send(written.map_err(|error| error.to_string()));
    }
}

async fn write_line(
    stdin: &mut (impl AsyncWrite + Unpin + ?Sized),
    text: &str,
) -> std::io::Result<()> {
    stdin.write_all(text.as_bytes()).await?;
    stdin.flush().await
}

#[cfg(test)]
#[path = "line_writer_tests.rs"]
mod tests;
