use std::future::Future;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Weak};

use tokio::sync::broadcast::error::RecvError;

use crate::protocol::client::HostClient;
use crate::protocol::endpoint::{Connect, Endpoint};
use crate::protocol::messages::{ClientMessage, HostError, HostEvent, Reply};

pub enum Notice<'a> {
    Event(&'a HostEvent),
    Connected { again: bool },
    Lagged,
}

pub type Notify = Arc<dyn Fn(Notice<'_>) + Send + Sync>;

pub struct Hub {
    endpoint: Arc<Endpoint>,
    notify: Notify,
    connections: AtomicU64,
}

fn in_background<F>(work: F)
where
    F: Future<Output = ()> + Send + 'static,
{
    if let Ok(runtime) = tokio::runtime::Handle::try_current() {
        runtime.spawn(work);
    }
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
                connections: AtomicU64::new(0),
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

    fn connected(self: &Arc<Self>, client: Arc<HostClient>) {
        let again = self.connections.fetch_add(1, Ordering::AcqRel) > 0;
        let mut events = client.events();
        let hub = Arc::downgrade(self);
        in_background(async move {
            loop {
                let received = events.recv().await;
                let Some(hub) = hub.upgrade() else {
                    return;
                };
                match received {
                    Ok(HostEvent::Lagged) | Err(RecvError::Lagged(_)) => {
                        (hub.notify)(Notice::Lagged);
                    }
                    Ok(event) => (hub.notify)(Notice::Event(&event)),
                    Err(RecvError::Closed) => return,
                }
            }
        });
        (self.notify)(Notice::Connected { again });
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicUsize;
    use std::time::Duration;

    use super::*;
    use crate::protocol::messages::{ClientKind, HostFrame, Request, Welcome};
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
}
