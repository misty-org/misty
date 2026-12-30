use std::ffi::OsString;
use std::io;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::Arc;

use futures_util::future::BoxFuture;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::{oneshot, watch};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CommandSpec {
    pub program: PathBuf,
    pub args: Vec<OsString>,
    pub env: Vec<(OsString, OsString)>,
    pub cwd: PathBuf,
}

impl CommandSpec {
    pub fn arg(&mut self, arg: impl Into<OsString>) -> &mut Self {
        self.args.push(arg.into());
        self
    }

    #[cfg(test)]
    pub(crate) fn args_text(&self) -> Vec<String> {
        self.args
            .iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect()
    }
}

pub type Stdin = Box<dyn AsyncWrite + Send + Unpin>;
pub type Stdout = Box<dyn AsyncRead + Send + Unpin>;

pub trait ProcessControl: Send + Sync {
    fn kill(&self) -> BoxFuture<'static, ()>;
    fn wait(&self) -> BoxFuture<'static, Option<i32>>;
}

pub struct Spawned {
    pub stdin: Stdin,
    pub stdout: Stdout,
    pub control: Arc<dyn ProcessControl>,
}

pub trait Spawner: Send + Sync {
    fn spawn(&self, spec: CommandSpec) -> BoxFuture<'static, io::Result<Spawned>>;
}

#[derive(Clone, Copy, Debug, Default)]
pub struct LocalSpawner;

struct LocalControl {
    kill: std::sync::Mutex<Option<oneshot::Sender<()>>>,
    exit: watch::Receiver<Option<Option<i32>>>,
}

impl LocalControl {
    pub fn watch(mut child: tokio::process::Child) -> Self {
        let (kill, killed) = oneshot::channel::<()>();
        let (tell, exit) = watch::channel(None);
        tokio::spawn(async move {
            let status = tokio::select! {
                status = child.wait() => status,
                _ = killed => {
                    let _ = child.start_kill();
                    child.wait().await
                }
            };
            let _ = tell.send(Some(status.ok().and_then(|status| status.code())));
        });
        Self {
            kill: std::sync::Mutex::new(Some(kill)),
            exit,
        }
    }
}

pub async fn wait_exit(mut exit: watch::Receiver<Option<Option<i32>>>) -> Option<i32> {
    loop {
        if let Some(code) = *exit.borrow_and_update() {
            return code;
        }
        if exit.changed().await.is_err() {
            return None;
        }
    }
}

impl ProcessControl for LocalControl {
    fn kill(&self) -> BoxFuture<'static, ()> {
        let sender = self
            .kill
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .take();
        let exit = self.exit.clone();
        Box::pin(async move {
            if let Some(sender) = sender {
                let _ = sender.send(());
            }
            wait_exit(exit).await;
        })
    }

    fn wait(&self) -> BoxFuture<'static, Option<i32>> {
        Box::pin(wait_exit(self.exit.clone()))
    }
}

impl Spawner for LocalSpawner {
    fn spawn(&self, spec: CommandSpec) -> BoxFuture<'static, io::Result<Spawned>> {
        Box::pin(async move {
            let mut command = tokio::process::Command::new(&spec.program);
            command
                .args(&spec.args)
                .env_clear()
                .envs(spec.env.iter().map(|(key, value)| (key, value)))
                .current_dir(&spec.cwd)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .kill_on_drop(true);
            // Without this, each agent opens an empty console window.
            #[cfg(windows)]
            command.creation_flags(0x0800_0000);
            let mut child = command.spawn()?;
            let stdin = child
                .stdin
                .take()
                .ok_or_else(|| io::Error::other("the engine has no input pipe"))?;
            let stdout = child
                .stdout
                .take()
                .ok_or_else(|| io::Error::other("the engine has no output pipe"))?;
            Ok(Spawned {
                stdin: Box::new(stdin),
                stdout: Box::new(stdout),
                control: Arc::new(LocalControl::watch(child)),
            })
        })
    }
}
