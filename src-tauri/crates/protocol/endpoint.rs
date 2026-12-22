// Parts copied from Herdr (https://github.com/herdrdev/herdr, src/client/endpoint/supervisor.rs, commit fc0f99a5):
// the reconnect ladder (`retry_delay` and its delays), licensed under the Apache License, Version 2.0.
// Changed by Misty: one endpoint per account that reconnects when its host connection closes, with no
// heartbeat, since a local socket says at once when its peer is gone. See NOTICE.

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use tokio::sync::{watch, Mutex};

use crate::client::HostClient;
use crate::messages::HostError;

const INITIAL_RETRY_DELAY: Duration = Duration::from_millis(500);
const MAX_RETRY_DELAY: Duration = Duration::from_secs(120);
const STABLE_CONNECTION: Duration = Duration::from_secs(5);

pub fn retry_delay(attempt: u32) -> Duration {
    INITIAL_RETRY_DELAY
        .saturating_mul(
            1_u32
                .checked_shl(attempt.saturating_sub(1).min(8))
                .unwrap_or(u32::MAX),
        )
        .min(MAX_RETRY_DELAY)
}

pub type Connecting = Pin<Box<dyn Future<Output = Result<HostClient, HostError>> + Send>>;
pub type Connect = Arc<dyn Fn() -> Connecting + Send + Sync>;
pub type OnConnect = Arc<dyn Fn(Arc<HostClient>) + Send + Sync>;

pub struct Endpoint {
    connect: Connect,
    on_connect: OnConnect,
    current: Mutex<Option<Arc<HostClient>>>,
    connected: watch::Sender<Option<Arc<HostClient>>>,
    closed: AtomicBool,
    rapid_disconnects: AtomicU32,
}

impl Endpoint {
    pub fn new(connect: Connect, on_connect: OnConnect) -> Arc<Self> {
        Arc::new(Self {
            connect,
            on_connect,
            current: Mutex::new(None),
            connected: watch::Sender::new(None),
            closed: AtomicBool::new(false),
            rapid_disconnects: AtomicU32::new(0),
        })
    }

    pub fn watch(&self) -> watch::Receiver<Option<Arc<HostClient>>> {
        self.connected.subscribe()
    }

    pub fn closing(&self) {
        self.closed.store(true, Ordering::SeqCst);
    }

    pub async fn close(&self) {
        self.closed.store(true, Ordering::SeqCst);
        self.current.lock().await.take();
        self.connected.send_replace(None);
    }

    pub fn is_closed(&self) -> bool {
        self.closed.load(Ordering::SeqCst)
    }

    pub async fn client(self: &Arc<Self>) -> Result<Arc<HostClient>, HostError> {
        let mut current = self.current.lock().await;
        if self.is_closed() {
            return Err(HostError::Gone);
        }
        if let Some(client) = current.as_ref().filter(|client| !client.is_closed()) {
            return Ok(client.clone());
        }
        let client = Arc::new((self.connect)().await?);
        let connected_at = Instant::now();
        *current = Some(client.clone());
        drop(current);
        self.connected.send_replace(Some(client.clone()));
        (self.on_connect)(client.clone());
        self.keep(client.clone(), connected_at);
        Ok(client)
    }

    fn keep(self: &Arc<Self>, client: Arc<HostClient>, connected_at: Instant) {
        let endpoint = Arc::downgrade(self);
        tokio::spawn(async move {
            client.closed().await;
            drop(client);
            let mut attempt = {
                let Some(endpoint) = endpoint.upgrade() else {
                    return;
                };
                if endpoint.is_closed() {
                    return;
                }
                endpoint.connected.send_replace(None);
                if connected_at.elapsed() >= STABLE_CONNECTION {
                    endpoint.rapid_disconnects.store(0, Ordering::SeqCst);
                    0_u32
                } else {
                    endpoint
                        .rapid_disconnects
                        .fetch_add(1, Ordering::SeqCst)
                        .saturating_add(1)
                }
            };
            if attempt > 0 {
                tokio::time::sleep(retry_delay(attempt)).await;
            }
            loop {
                let Some(endpoint) = endpoint.upgrade() else {
                    return;
                };
                if endpoint.is_closed() {
                    return;
                }
                endpoint.connected.send_replace(None);
                if endpoint.client().await.is_ok() || endpoint.is_closed() {
                    return;
                }
                drop(endpoint);
                attempt = attempt.saturating_add(1);
                tokio::time::sleep(retry_delay(attempt)).await;
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_closed_endpoint_never_connects_again() {
        let attempts = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counted = attempts.clone();
        let endpoint = Endpoint::new(
            Arc::new(move || {
                counted.fetch_add(1, Ordering::SeqCst);
                Box::pin(async { Err(HostError::Failed("no host here".into())) })
            }),
            Arc::new(|_| {}),
        );
        assert!(matches!(endpoint.client().await, Err(HostError::Failed(_))));
        assert_eq!(attempts.load(Ordering::SeqCst), 1);
        endpoint.close().await;
        assert!(endpoint.is_closed());
        assert!(matches!(endpoint.client().await, Err(HostError::Gone)));
        assert_eq!(attempts.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn retry_delay_doubles_up_to_two_minutes() {
        assert_eq!(retry_delay(1), Duration::from_millis(500));
        assert_eq!(retry_delay(2), Duration::from_secs(1));
        assert_eq!(retry_delay(3), Duration::from_secs(2));
        assert_eq!(retry_delay(9), Duration::from_secs(120));
        assert_eq!(retry_delay(40), Duration::from_secs(120));
    }
}
