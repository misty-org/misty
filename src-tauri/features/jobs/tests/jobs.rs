use std::time::Duration;

use jobs::{Job, JobContext, JobFuture, JobId, Jobs, Kinds, Outcome, Priority, Status, Unit};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
struct Count {
    to: u64,
    at: u64,
    key: Option<String>,
}

impl Job for Count {
    const KIND: &'static str = "count";

    fn label(&self) -> String {
        format!("Counting to {}", self.to)
    }

    fn dedup_key(&self) -> Option<String> {
        self.key.clone()
    }

    fn run<'a>(&'a mut self, cx: &'a JobContext) -> JobFuture<'a> {
        Box::pin(async move {
            cx.set_total(self.to, Unit::Items);
            while self.at < self.to {
                cx.check()?;
                self.at += 1;
                cx.advance(1, None);
                cx.checkpoint(&*self)?;
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            Ok(serde_json::json!({ "counted": self.at }))
        })
    }
}

#[derive(Serialize, Deserialize)]
struct Once {
    started: bool,
}

impl Job for Once {
    const KIND: &'static str = "once";
    const RESUMABLE: bool = false;

    fn label(&self) -> String {
        "Once".into()
    }

    fn run<'a>(&'a mut self, cx: &'a JobContext) -> JobFuture<'a> {
        Box::pin(async move {
            self.started = true;
            cx.checkpoint(&*self)?;
            loop {
                cx.check()?;
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
    }
}

#[derive(Serialize, Deserialize)]
struct Background {
    steps: u64,
}

impl Job for Background {
    const KIND: &'static str = "background";

    fn label(&self) -> String {
        "Background".into()
    }

    fn priority(&self) -> Priority {
        Priority::Low
    }

    fn run<'a>(&'a mut self, cx: &'a JobContext) -> JobFuture<'a> {
        Box::pin(async move {
            loop {
                cx.check()?;
                self.steps += 1;
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
    }
}

fn kinds() -> Kinds {
    let mut kinds = Kinds::new();
    kinds.add::<Count>().add::<Once>().add::<Background>();
    kinds
}

fn count(to: u64) -> Count {
    Count {
        to,
        at: 0,
        key: None,
    }
}

async fn status_of(jobs: &Jobs, id: JobId, want: Status) {
    for _ in 0..400 {
        if jobs.get(id).unwrap().map(|row| row.status) == Some(want) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    panic!("job never reached {want:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_job_runs_to_its_output() {
    let jobs = Jobs::in_memory(kinds(), tokio::runtime::Handle::current(), 2).unwrap();
    jobs.start().unwrap();
    let id = jobs.dispatch(count(3)).unwrap();
    let outcome = jobs.wait(id).await;
    assert_eq!(
        outcome,
        Outcome::Completed(serde_json::json!({ "counted": 3 }))
    );
    assert_eq!(jobs.get(id).unwrap().unwrap().status, Status::Completed);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_same_work_is_dispatched_once() {
    let jobs = Jobs::in_memory(kinds(), tokio::runtime::Handle::current(), 2).unwrap();
    jobs.start().unwrap();
    let keyed = |key: &str| Count {
        to: 50,
        at: 0,
        key: Some(key.into()),
    };
    let first = jobs.dispatch(keyed("a")).unwrap();
    let again = jobs.dispatch(keyed("a")).unwrap();
    let other = jobs.dispatch(keyed("b")).unwrap();
    assert_eq!(first, again);
    assert_ne!(first, other);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_paused_job_resumes_where_it_stopped() {
    let jobs = Jobs::in_memory(kinds(), tokio::runtime::Handle::current(), 2).unwrap();
    jobs.start().unwrap();
    let id = jobs.dispatch(count(200)).unwrap();
    status_of(&jobs, id, Status::Running).await;
    tokio::time::sleep(Duration::from_millis(30)).await;
    jobs.pause(id).unwrap();
    status_of(&jobs, id, Status::Paused).await;
    let paused_at = jobs.get(id).unwrap().unwrap().progress.unwrap().done;
    assert!(paused_at > 0);
    jobs.resume(id).unwrap();
    let outcome = jobs.wait(id).await;
    assert_eq!(
        outcome,
        Outcome::Completed(serde_json::json!({ "counted": 200 }))
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_cancelled_job_ends_cancelled() {
    let jobs = Jobs::in_memory(kinds(), tokio::runtime::Handle::current(), 2).unwrap();
    jobs.start().unwrap();
    let id = jobs.dispatch(count(10_000)).unwrap();
    status_of(&jobs, id, Status::Running).await;
    jobs.cancel(id).unwrap();
    assert_eq!(jobs.wait(id).await, Outcome::Cancelled);
}

#[tokio::test(flavor = "multi_thread")]
async fn after_a_restart_resumable_work_continues_and_the_rest_fails() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("jobs.db");
    let (counted, once) = {
        let jobs = Jobs::open(&path, kinds(), tokio::runtime::Handle::current()).unwrap();
        jobs.start().unwrap();
        let counted = jobs.dispatch(count(10_000)).unwrap();
        let once = jobs.dispatch(Once { started: false }).unwrap();
        status_of(&jobs, counted, Status::Running).await;
        status_of(&jobs, once, Status::Running).await;
        tokio::time::sleep(Duration::from_millis(30)).await;
        jobs.shutdown().await;
        (counted, once)
    };
    let jobs = Jobs::open(&path, kinds(), tokio::runtime::Handle::current()).unwrap();
    jobs.start().unwrap();
    let row = jobs.get(once).unwrap().unwrap();
    assert_eq!(row.status, Status::Failed);
    status_of(&jobs, counted, Status::Running).await;
    let resumed = jobs.get(counted).unwrap().unwrap().progress.unwrap().done;
    assert!(resumed > 0);
    jobs.cancel(counted).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn urgent_work_makes_background_work_yield() {
    let jobs = Jobs::in_memory(kinds(), tokio::runtime::Handle::current(), 1).unwrap();
    jobs.start().unwrap();
    let background = jobs.dispatch(Background { steps: 0 }).unwrap();
    status_of(&jobs, background, Status::Running).await;
    let urgent = jobs.dispatch(count(3)).unwrap();
    assert!(matches!(
        jobs.wait(urgent).await,
        Outcome::Completed(_)
    ));
    status_of(&jobs, background, Status::Running).await;
    jobs.cancel(background).unwrap();
}
