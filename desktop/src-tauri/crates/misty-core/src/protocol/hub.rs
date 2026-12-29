use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError, Weak};

use tokio::sync::broadcast::error::RecvError;

use crate::protocol::client::HostClient;
use crate::protocol::endpoint::{Connect, Endpoint};
use crate::protocol::messages::{ClientMessage, HostError, HostEvent, Reply};
use crate::protocol::process::{HostChild, Proc, SpawnRequest};

pub enum Notice<'a> {
    Event(&'a HostEvent),
    Connected { again: bool },
    Lagged,
}

pub type Notify = Arc<dyn Fn(Notice<'_>) + Send + Sync>;

pub struct Hub {
    endpoint: Arc<Endpoint>,
    notify: Notify,
    processes: Mutex<HashMap<String, Arc<Proc>>>,
    connections: AtomicU64,
    next: AtomicU64,
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Hub {
    pub fn new(connect: Connect, notify: Notify) -> Arc<Self> {
        Arc::new_cyclic(|hub: &Weak<Hub>| {
            let hub = hub.clone();
            let endpoint = Endpoint::new(
                connect,
                Arc::new(move |client| {
                    if let Some(hub) = hub.upgrade() {
                        hub.connected(client);
                    }
                }),
            );
            Self {
                endpoint,
                notify,
                processes: Mutex::new(HashMap::new()),
                connections: AtomicU64::new(0),
                next: AtomicU64::new(1),
            }
        })
    }

    pub async fn client(&self) -> Result<Arc<HostClient>, HostError> {
        self.endpoint.client().await
    }

    pub async fn close(&self) {
        self.endpoint.close().await;
    }

    pub async fn close_after(&self, last: Vec<ClientMessage>) -> Vec<Result<Reply, HostError>> {
        let client = self.endpoint.client().await;
        self.endpoint.closing();
        let mut answers = Vec::with_capacity(last.len());
        for body in last {
            answers.push(match &client {
                Ok(client) => client.request(body).await,
                Err(error) => Err(error.clone()),
            });
        }
        self.endpoint.close().await;
        answers
    }

    pub async fn request(&self, body: ClientMessage) -> Result<Reply, HostError> {
        self.client().await?.request(body).await
    }

    pub async fn spawn(self: &Arc<Self>, request: SpawnRequest) -> Result<HostChild, HostError> {
        let key = format!(
            "{}.{}.{}",
            std::process::id(),
            self.next.fetch_add(1, Ordering::Relaxed),
            request.run_id
        );
        let (proc, chunks) = Proc::new(key.clone(), request.stdin_piped());
        let proc = Arc::new(proc);
        lock(&self.processes).insert(key.clone(), proc.clone());
        let spawned = async {
            let client = self.client().await?;
            client.request(request.message(key.clone())).await
        }
        .await;
        match spawned {
            Ok(Reply::Spawned { pid }) => Ok(HostChild::new(
                self,
                proc,
                chunks,
                pid,
                request.kill_on_drop,
            )),
            Ok(other) => {
                lock(&self.processes).remove(&key);
                Err(HostError::Failed(format!(
                    "the host answered a spawn with {other:?}"
                )))
            }
            Err(error) => {
                lock(&self.processes).remove(&key);
                Err(error)
            }
        }
    }

    pub(crate) fn forget(self: &Arc<Self>, key: &str) {
        lock(&self.processes).remove(key);
        let hub = self.clone();
        let key = key.to_owned();
        crate::protocol::process::in_background(async move {
            if let Ok(client) = hub.client().await {
                let _ = client
                    .request(ClientMessage::ProcessForget { process: key })
                    .await;
            }
        });
    }

    pub(crate) fn recover(self: &Arc<Self>, proc: Arc<Proc>) {
        let hub = self.clone();
        crate::protocol::process::in_background(async move {
            let (stdout_from, stderr_from) = proc.expected();
            let answer = match hub.client().await {
                Ok(client) => {
                    client
                        .request(ClientMessage::ProcessAttach {
                            process: proc.key().to_owned(),
                            stdout_from,
                            stderr_from,
                        })
                        .await
                }
                Err(error) => Err(error),
            };
            match answer {
                Err(HostError::NotFound(why)) => proc.lost(&why),
                _ => proc.recovered(),
            }
        });
    }

    fn connected(self: &Arc<Self>, client: Arc<HostClient>) {
        let again = self.connections.fetch_add(1, Ordering::AcqRel) > 0;
        let mut events = client.events();
        let hub = Arc::downgrade(self);
        crate::protocol::process::in_background(async move {
            loop {
                let received = events.recv().await;
                let Some(hub) = hub.upgrade() else {
                    return;
                };
                match received {
                    Ok(HostEvent::Lagged) => {
                        hub.recover_all();
                        (hub.notify)(Notice::Lagged);
                    }
                    Ok(event) => {
                        if !hub.route(&event) {
                            (hub.notify)(Notice::Event(&event));
                        }
                    }
                    Err(RecvError::Lagged(_)) => {
                        hub.recover_all();
                        (hub.notify)(Notice::Lagged);
                    }
                    Err(RecvError::Closed) => return,
                }
            }
        });
        if again {
            self.recover_all();
        }
        (self.notify)(Notice::Connected { again });
    }

    fn recover_all(self: &Arc<Self>) {
        let live: Vec<Arc<Proc>> = lock(&self.processes).values().cloned().collect();
        for proc in live {
            if proc.begin_recovery() {
                self.recover(proc);
            }
        }
    }

    fn route(self: &Arc<Self>, event: &HostEvent) -> bool {
        match event {
            HostEvent::ProcessOutput {
                process,
                stream,
                offset,
                bytes,
            } => {
                let proc = lock(&self.processes).get(process).cloned();
                if let Some(proc) = proc {
                    proc.output(self, *stream, *offset, bytes);
                }
                true
            }
            HostEvent::ProcessExited {
                process,
                exit,
                stdout_len,
                stderr_len,
            } => {
                let proc = lock(&self.processes).get(process).cloned();
                if let Some(proc) = proc {
                    proc.exited(self, *exit, *stdout_len, *stderr_len);
                }
                true
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicUsize;
    use std::time::Duration;

    use super::*;
    use crate::protocol::messages::{
        ClientKind, CommandSpec, HostFrame, ProcessExit, Request, StdinMode, Stream, Welcome,
    };
    use crate::protocol::wire::{read_message_async, write_message_async, MAX_FRAME};

    async fn host_that_leaves_after_stop(mut stream: tokio::io::DuplexStream) {
        while let Ok(request) = read_message_async::<_, Request>(&mut stream, MAX_FRAME).await {
            let leaving = matches!(request.body, ClientMessage::Stop { .. });
            let result = match request.body {
                ClientMessage::Hello { protocol, .. } => Ok(Reply::Welcome(Welcome {
                    protocol,
                    host_version: "test".into(),
                    session: "s".into(),
                    pid: 1,
                    started_at_ms: 0,
                })),
                _ => Ok(Reply::Done),
            };
            let frame = HostFrame::Reply {
                req: request.req,
                result,
            };
            if write_message_async(&mut stream, &frame).await.is_err() || leaving {
                return;
            }
        }
    }

    #[tokio::test]
    async fn a_hub_closed_after_its_last_words_never_starts_the_host_again() {
        let connects = Arc::new(AtomicUsize::new(0));
        let counted = connects.clone();
        let hub = Hub::new(
            Arc::new(move || {
                counted.fetch_add(1, Ordering::SeqCst);
                Box::pin(async {
                    let (ours, theirs) = tokio::io::duplex(64 * 1024);
                    tokio::spawn(host_that_leaves_after_stop(theirs));
                    HostClient::over(ours, "test", ClientKind::App).await
                })
            }),
            Arc::new(|_| {}),
        );
        let client = hub.client().await.unwrap();
        assert_eq!(connects.load(Ordering::SeqCst), 1);
        let answers = hub
            .close_after(vec![
                ClientMessage::Info,
                ClientMessage::Stop {
                    runs: crate::protocol::messages::StopRuns::End,
                },
            ])
            .await;
        assert!(answers
            .iter()
            .all(|answer| matches!(answer, Ok(Reply::Done))));
        tokio::time::timeout(Duration::from_secs(5), client.closed())
            .await
            .unwrap();
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert_eq!(connects.load(Ordering::SeqCst), 1);
        assert!(matches!(hub.client().await, Err(HostError::Gone)));
    }

    async fn host_whose_process_ends_before_the_spawn_answer(
        mut stream: tokio::io::DuplexStream,
        routed: Arc<tokio::sync::Notify>,
    ) {
        while let Ok(request) = read_message_async::<_, Request>(&mut stream, MAX_FRAME).await {
            let result = match request.body {
                ClientMessage::Hello { protocol, .. } => Ok(Reply::Welcome(Welcome {
                    protocol,
                    host_version: "test".into(),
                    session: "s".into(),
                    pid: 1,
                    started_at_ms: 0,
                })),
                ClientMessage::ProcessSpawn { process, .. } => {
                    let output = |stream, offset, bytes: &[u8]| HostEvent::ProcessOutput {
                        process: process.clone(),
                        stream,
                        offset,
                        bytes: bytes.to_vec(),
                    };
                    for event in [
                        output(Stream::Stdout, 0, b"first "),
                        output(Stream::Stderr, 0, b"warning"),
                        output(Stream::Stdout, 6, b"second"),
                        HostEvent::ProcessExited {
                            process: process.clone(),
                            exit: ProcessExit {
                                code: Some(3),
                                signal: None,
                            },
                            stdout_len: 12,
                            stderr_len: 7,
                        },
                        // Not about a process, so the hub announces it once it has routed the rest.
                        HostEvent::RunsChanged {
                            running: 0,
                            waiting: 0,
                        },
                    ] {
                        write_message_async(&mut stream, &HostFrame::Event(event))
                            .await
                            .unwrap();
                    }
                    routed.notified().await;
                    Ok(Reply::Spawned { pid: 7 })
                }
                _ => Ok(Reply::Done),
            };
            let frame = HostFrame::Reply {
                req: request.req,
                result,
            };
            if write_message_async(&mut stream, &frame).await.is_err() {
                return;
            }
        }
    }

    #[tokio::test]
    async fn output_and_exit_that_beat_the_spawn_answer_are_kept() {
        use tokio::io::AsyncReadExt as _;

        let routed = Arc::new(tokio::sync::Notify::new());
        let for_host = routed.clone();
        let hub = Hub::new(
            Arc::new(move || {
                let routed = for_host.clone();
                Box::pin(async move {
                    let (ours, theirs) = tokio::io::duplex(64 * 1024);
                    tokio::spawn(host_whose_process_ends_before_the_spawn_answer(
                        theirs, routed,
                    ));
                    HostClient::over(ours, "test", ClientKind::App).await
                })
            }),
            Arc::new(move |notice| {
                if let Notice::Event(HostEvent::RunsChanged { .. }) = notice {
                    routed.notify_one();
                }
            }),
        );
        tokio::time::timeout(Duration::from_secs(5), async {
            let mut child = hub
                .spawn(SpawnRequest {
                    run_id: "run".into(),
                    account: "account".into(),
                    spec: CommandSpec {
                        program: "test".into(),
                        args: Vec::new(),
                        env: Vec::new(),
                        cwd: None,
                        process_group: false,
                        windows_hide_console: false,
                        windows_kill_on_close: false,
                    },
                    stdin: StdinMode::Null,
                    kill_on_drop: false,
                    grants: Vec::new(),
                })
                .await
                .unwrap();
            let (mut stdout, mut stderr) = (String::new(), String::new());
            let mut out = child.stdout.take().unwrap();
            let mut err = child.stderr.take().unwrap();
            out.read_to_string(&mut stdout).await.unwrap();
            err.read_to_string(&mut stderr).await.unwrap();
            assert_eq!(
                (stdout.as_str(), stderr.as_str()),
                ("first second", "warning")
            );
            assert_eq!(child.wait().await.unwrap().code(), Some(3));
        })
        .await
        .unwrap();
    }
}
