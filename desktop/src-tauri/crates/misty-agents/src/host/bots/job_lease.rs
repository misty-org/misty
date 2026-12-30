//! While a Bot's job runs, its computer tells the server so every half minute, whatever started the job. A computer that
//! goes quiet gives its jobs up: the server lets their conversations go on without it, and after the same time the
//! computer stops them itself, so nothing ever runs twice.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::json;

use crate::host::bots::bot_jobs::{ActiveBotJob, MAX_OFFLINE_LEASE};
use crate::host::remote::remote_control::{lock, RemoteControl};
use crate::host::runs::run_family::encoded;

#[cfg(not(test))]
const EVERY: Duration = Duration::from_secs(30);
#[cfg(test)]
const EVERY: Duration = Duration::from_millis(100);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Lease {
    Kept,
    /// The job was stopped, ended or passed on.
    Lost,
    /// The server can't be reached.
    Unknown,
}

impl RemoteControl {
    /// Keeps a job going for as long as it is registered here.
    pub(crate) fn keep_job_alive(self: &Arc<Self>, job: &Arc<Mutex<ActiveBotJob>>) {
        let (bot_id, job_id) = {
            let job = lock(job);
            (job.bot_id.clone(), job.job_id.clone())
        };
        let (this, job) = (Arc::downgrade(self), Arc::downgrade(job));
        self.runtime.spawn(async move {
            loop {
                tokio::time::sleep(EVERY).await;
                let (Some(this), Some(job)) = (this.upgrade(), job.upgrade()) else {
                    break;
                };
                let here = this.active_jobs.get(&job_id);
                if !here.is_some_and(|here| Arc::ptr_eq(&here, &job)) {
                    break;
                }
                let lease = this.renew_lease(&bot_id, &job_id).await;
                let quiet_for = {
                    let mut job = lock(&job);
                    if lease == Lease::Kept {
                        job.last_heartbeat_ok = Instant::now();
                    }
                    job.last_heartbeat_ok.elapsed()
                };
                let why = match lease {
                    Lease::Kept => continue,
                    Lease::Unknown if quiet_for < MAX_OFFLINE_LEASE => continue,
                    Lease::Unknown => "offline_lease_expired",
                    Lease::Lost => "lease_lost",
                };
                // It can have ended while the server was asked.
                if this.active_jobs.get(&job_id).is_some() {
                    tracing::warn!(%job_id, why, "stopping a Bot's job that may not go on here");
                    this.halt_run(&job_id).await;
                }
                break;
            }
        });
    }

    /// Asks the server whether a job may go on here. One that the server gave up while this computer slept is taken up
    /// again, unless its conversation went on without it.
    pub(crate) async fn renew_lease(self: &Arc<Self>, bot_id: &str, job_id: &str) -> Lease {
        let path = format!(
            "/me/bots/{}/jobs/{}/heartbeat",
            encoded(bot_id),
            encoded(job_id)
        );
        for again in [true, false] {
            match self.realtime.call(&path, json!({})).await {
                Ok(_) => return Lease::Kept,
                Err(why) if !matches!(why.status(), Some(403 | 404 | 409)) => break,
                Err(_) if again && self.renew_passes_of(job_id).await => {}
                Err(_) => return Lease::Lost,
            }
        }
        Lease::Unknown
    }
}
