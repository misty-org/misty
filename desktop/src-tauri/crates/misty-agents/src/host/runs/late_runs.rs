//! A person's own chat doesn't wait for a slow server. Its agent starts, and only what needs the server waits: Misty's
//! tools, and saying how the run ended.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::sync::watch;
use tokio::task::JoinHandle;

use crate::host::remote::remote_control::{lock, RemoteControl};
use crate::host::runs::run_family::{NewRun, NoRun, RunGrant};

/// How long the agent waits before it starts without the answer. A server that is well answers sooner.
const START_WAIT: Duration = Duration::from_millis(500);

pub(crate) type Answer = JoinHandle<Result<RunGrant, NoRun>>;

#[derive(Default)]
pub(crate) struct LateRuns(Mutex<HashMap<String, watch::Receiver<()>>>);

impl LateRuns {
    /// Waits until the server's answer for this run was taken in. Most runs have it from the start.
    pub(crate) async fn answered(&self, run_id: &str) {
        let waits = lock(&self.0).get(run_id).cloned();
        if let Some(mut waits) = waits {
            // It ends when the sender is dropped.
            while waits.changed().await.is_ok() {}
        }
    }
}

impl RemoteControl {
    /// Begins the run of a person's own chat. With an `Answer`, the server hasn't said yet what the run is given.
    pub(super) async fn begin_own_chat_run(
        self: &Arc<Self>,
        run: NewRun,
    ) -> Result<(RunGrant, Option<Answer>), NoRun> {
        let meanwhile = run.without_server();
        let this = Arc::clone(self);
        let mut asked = tokio::spawn(async move { this.begin_run(run).await });
        match tokio::time::timeout(START_WAIT, &mut asked).await {
            Ok(Ok(begun)) => begun.map(|granted| (granted, None)),
            Ok(Err(_)) => Ok((meanwhile, None)),
            Err(_) => Ok((meanwhile, Some(asked))),
        }
    }

    /// Takes the answer in once it comes. A run that the server refuses ends, and its person reads why.
    pub(in crate::host) fn take_answer_later(
        self: &Arc<Self>,
        run_token: String,
        run_id: String,
        answer: Answer,
    ) {
        let (taken, waits) = watch::channel(());
        lock(&self.late_runs.0).insert(run_id.clone(), waits);
        let this = Arc::clone(self);
        tokio::spawn(async move {
            let refused = match answer.await {
                Ok(Ok(granted)) => {
                    this.agent_runs.hold_to(&run_id, &granted.spaces);
                    this.mcp_server.take_grant(&run_token, &run_id, granted);
                    None
                }
                Ok(Err(refused)) => Some(refused),
                Err(error) => {
                    tracing::warn!(%run_id, %error, "a run goes on without the server");
                    None
                }
            };
            lock(&this.late_runs.0).remove(&run_id);
            drop(taken);
            if let Some((code, why)) = refused {
                this.end_refused_turn(&run_id, code, &why).await;
            }
        });
    }
}
