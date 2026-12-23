use std::time::Duration;

use jobs::{
    Job, JobContext, JobError, JobFuture, JobId, Jobs, Kinds, Outcome, Priority, Status, Unit,
};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
struct Steps {
    to: u64,
    at: u64,
    fail_at: Option<u64>,
}

impl Job for Steps {
    const KIND: &'static str = "steps";

    fn label(&self) -> String {
        format!("{} steps", self.to)
    }

    fn run<'a>(&'a mut self, cx: &'a JobContext) -> JobFuture<'a> {
        Box::pin(async move {
            cx.set_total(self.to, Unit::Bytes);
            while self.at < self.to {
                cx.check()?;
                if Some(self.at) == self.fail_at {
                    return Err(JobError::failed("step went wrong"));
                }
                self.at += 1;
                cx.advance(1, Some("step"));
                cx.checkpoint(&*self)?;
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            Ok(serde_json::json!({ "at": self.at }))
        })
    }
}

#[derive(Serialize, Deserialize)]
struct Fleeting;

impl Job for Fleeting {
    const KIND: &'static str = "fleeting";

    fn label(&self) -> String {
        "Fleeting".into()
    }

    fn keep_record(&self) -> bool {
        false
    }

    fn run<'a>(&'a mut self, _: &'a JobContext) -> JobFuture<'a> {
        Box::pin(async move { Ok(serde_json::json!("gone")) })
    }
}

fn kinds() -> Kinds {
    let mut kinds = Kinds::new();
    kinds.add::<Steps>().add::<Fleeting>();
    kinds
}

fn steps(to: u64) -> Steps {
    Steps {
        to,
        at: 0,
        fail_at: None,
    }
}

async fn reaches(jobs: &Jobs, id: JobId, want: Status) {
    for _ in 0..600 {
        if jobs.get(id).unwrap().map(|row| row.status) == Some(want) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    panic!("job never reached {want:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_queued_job_pauses_resumes_and_cancels_without_running() {
    let jobs = Jobs::in_memory(kinds(), tokio::runtime::Handle::current(), 1).unwrap();
    jobs.start().unwrap();
    let mut events = jobs.subscribe();
    let busy = jobs.dispatch(steps(10_000)).unwrap();
    reaches(&jobs, busy, Status::Running).await;
    let waiting = jobs.dispatch(steps(3)).unwrap();
    let other = jobs.dispatch(steps(3)).unwrap();
    assert_eq!(jobs.get(waiting).unwrap().unwrap().status, Status::Queued);
    jobs.pause(waiting).unwrap();
    assert_eq!(jobs.get(waiting).unwrap().unwrap().status, Status::Paused);
    assert!(matches!(jobs.pause(waiting), Err(JobError::NotFound)));
    assert!(matches!(jobs.resume(busy), Err(JobError::NotResumable)));
    assert!(matches!(jobs.resume(JobId::new()), Err(JobError::NotFound)));
    assert!(matches!(jobs.pause(JobId::new()), Err(JobError::NotFound)));
    jobs.cancel(other).unwrap();
    assert_eq!(jobs.wait(other).await, Outcome::Cancelled);
    jobs.cancel(other).unwrap();
    jobs.resume(waiting).unwrap();
    assert_eq!(jobs.get(waiting).unwrap().unwrap().status, Status::Queued);
    jobs.cancel(busy).unwrap();
    assert_eq!(jobs.wait(busy).await, Outcome::Cancelled);
    assert_eq!(
        jobs.wait(waiting).await,
        Outcome::Completed(serde_json::json!({ "at": 3 }))
    );
    let paused = jobs.dispatch(steps(5)).unwrap();
    jobs.pause(paused).unwrap_or(());
    jobs.cancel(paused).unwrap();
    assert_eq!(jobs.wait(paused).await, Outcome::Cancelled);
    let mut seen = Vec::new();
    while let Ok(event) = events.try_recv() {
        seen.push(event.status);
    }
    assert!(seen.contains(&Status::Paused));
    assert!(seen.contains(&Status::Cancelled));
    assert!(seen.contains(&Status::Completed));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_failing_job_records_why_and_finished_rows_can_be_cleared() {
    let jobs = Jobs::in_memory(kinds(), tokio::runtime::Handle::current(), 2).unwrap();
    jobs.start().unwrap();
    let failing = jobs
        .dispatch(Steps {
            to: 10,
            at: 0,
            fail_at: Some(2),
        })
        .unwrap();
    assert_eq!(
        jobs.wait(failing).await,
        Outcome::Failed("step went wrong".into())
    );
    let row = jobs.get(failing).unwrap().unwrap();
    assert_eq!(row.status, Status::Failed);
    assert_eq!(row.error.as_deref(), Some("step went wrong"));
    assert_eq!(
        jobs.wait(failing).await,
        Outcome::Failed("step went wrong".into())
    );
    let done = jobs.dispatch(steps(1)).unwrap();
    jobs.wait(done).await;
    let fleeting = jobs.dispatch(Fleeting).unwrap();
    assert_eq!(
        jobs.wait(fleeting).await,
        Outcome::Completed(serde_json::json!("gone"))
    );
    assert!(jobs.get(fleeting).unwrap().is_none());
    assert_eq!(
        jobs.wait(fleeting).await,
        Outcome::Completed(serde_json::Value::Null)
    );
    let listed = jobs.list(10).unwrap();
    assert!(listed
        .iter()
        .any(|row| row.id == done && row.kind == "steps"));
    let shown = serde_json::to_value(&listed[0]).unwrap();
    assert!(shown.get("state").is_none() && shown.get("createdAt").is_some());
    jobs.clear_finished().unwrap();
    assert!(jobs.list(10).unwrap().is_empty());
    assert!(jobs.cancel(done).is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn work_run_now_answers_its_caller_through_the_queue() {
    let jobs = Jobs::in_memory(kinds(), tokio::runtime::Handle::current(), 1).unwrap();
    jobs.start().unwrap();
    let answer = jobs
        .run_now("quick", "Quick work", Priority::High, |cx| {
            cx.set_total(2, Unit::Items);
            cx.advance(2, None);
            Ok(cx.progress().done * 21)
        })
        .await
        .unwrap();
    assert_eq!(answer, 42);
    let failed: Result<u8, String> = jobs
        .run_now("quick", "Quick failure", Priority::Low, |_| {
            Err("could not".into())
        })
        .await;
    assert_eq!(failed.unwrap_err(), "could not");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_paused_job_stays_paused_across_a_restart_and_resumes_from_its_state() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("jobs.db");
    let id = {
        let jobs = Jobs::open(&path, kinds(), tokio::runtime::Handle::current()).unwrap();
        jobs.start().unwrap();
        let id = jobs.dispatch(steps(400)).unwrap();
        reaches(&jobs, id, Status::Running).await;
        tokio::time::sleep(Duration::from_millis(30)).await;
        jobs.pause(id).unwrap();
        reaches(&jobs, id, Status::Paused).await;
        jobs.shutdown().await;
        id
    };
    let jobs = Jobs::open(&path, kinds(), tokio::runtime::Handle::current()).unwrap();
    jobs.start().unwrap();
    let row = jobs.get(id).unwrap().unwrap();
    assert_eq!(row.status, Status::Paused);
    let kept = row.progress.unwrap();
    assert!(kept.done > 0 && kept.total == 400);
    jobs.resume(id).unwrap();
    assert_eq!(
        jobs.wait(id).await,
        Outcome::Completed(serde_json::json!({ "at": 400 }))
    );
    drop(jobs);

    let mut unknown = Kinds::new();
    unknown.add::<Fleeting>();
    let jobs = Jobs::open(&path, unknown, tokio::runtime::Handle::current()).unwrap();
    jobs.start().unwrap();
    assert_eq!(jobs.get(id).unwrap().unwrap().status, Status::Completed);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_queued_job_of_a_kind_no_longer_known_fails_at_the_next_start() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("jobs.db");
    let (held, queued) = {
        let jobs = Jobs::open(&path, kinds(), tokio::runtime::Handle::current()).unwrap();
        jobs.start().unwrap();
        let held = jobs.dispatch(steps(10_000)).unwrap();
        reaches(&jobs, held, Status::Running).await;
        jobs.pause(held).unwrap();
        reaches(&jobs, held, Status::Paused).await;
        let queued = jobs.dispatch(steps(10_000)).unwrap();
        reaches(&jobs, queued, Status::Running).await;
        jobs.shutdown().await;
        (held, queued)
    };
    let mut other = Kinds::new();
    other.add::<Fleeting>();
    let jobs = Jobs::open(&path, other, tokio::runtime::Handle::current()).unwrap();
    jobs.start().unwrap();
    for id in [held, queued] {
        let row = jobs.get(id).unwrap().unwrap();
        assert_eq!(row.status, Status::Failed);
        assert!(row.error.is_some());
    }
    assert!(matches!(jobs.resume(held), Err(JobError::NotResumable)));
}

static ABANDONED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

#[derive(Serialize, Deserialize)]
struct Messy {
    left: bool,
}

impl Job for Messy {
    const KIND: &'static str = "messy";

    fn label(&self) -> String {
        "Messy".into()
    }

    fn run<'a>(&'a mut self, cx: &'a JobContext) -> JobFuture<'a> {
        Box::pin(async move {
            self.left = true;
            loop {
                cx.check()?;
                tokio::time::sleep(Duration::from_millis(2)).await;
            }
        })
    }

    fn abandon(&mut self) {
        assert!(self.left, "its saved state came back with it");
        ABANDONED.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn cancelling_a_paused_job_lets_it_clear_what_it_left() {
    let mut kinds = Kinds::new();
    kinds.add::<Messy>();
    let jobs = Jobs::in_memory(kinds, tokio::runtime::Handle::current(), 1).unwrap();
    jobs.start().unwrap();
    let id = jobs.dispatch(Messy { left: false }).unwrap();
    reaches(&jobs, id, Status::Running).await;
    tokio::time::sleep(Duration::from_millis(20)).await;
    jobs.pause(id).unwrap();
    reaches(&jobs, id, Status::Paused).await;
    jobs.cancel(id).unwrap();
    assert_eq!(jobs.wait(id).await, Outcome::Cancelled);
    assert_eq!(ABANDONED.load(std::sync::atomic::Ordering::SeqCst), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn waiting_for_a_quick_job_always_hears_how_it_ended() {
    let jobs = Jobs::in_memory(kinds(), tokio::runtime::Handle::current(), 4).unwrap();
    jobs.start().unwrap();
    let mut events = jobs.subscribe();
    for round in 0..300 {
        let id = JobId::new();
        assert_eq!(jobs.dispatch_as(id, steps(0)).unwrap(), id);
        assert_eq!(
            jobs.wait(id).await,
            Outcome::Completed(serde_json::json!({ "at": 0 }))
        );
        if round == 0 {
            let first = events.recv().await.unwrap();
            assert_eq!((first.id, first.status), (id, Status::Queued));
        }
    }
}
