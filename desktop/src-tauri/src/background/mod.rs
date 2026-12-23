//! Misty's one queue of background work (the `jobs` crate): copies, moves and the longer work Files
//! does. It opens at launch from `<shared>/jobs/jobs.db`, picks up what a quit left
//! unfinished, tells every window about each change on `jobs://event`, and on quit asks running
//! work that can resume to save where it got to.
use std::sync::OnceLock;

use jobs::{JobId, JobRow, Jobs, Kinds};
use tauri::{AppHandle, Emitter};
use tokio::sync::broadcast::error::RecvError;

pub const EVENT: &str = "jobs://event";

const LISTED: usize = 200;

static JOBS: OnceLock<Jobs> = OnceLock::new();

pub fn jobs() -> Result<&'static Jobs, String> {
    JOBS.get()
        .ok_or_else(|| "Misty's background work hasn't started yet.".to_owned())
}

fn kinds() -> Kinds {
    let mut kinds = Kinds::new();
    crate::files::jobs::register(&mut kinds);
    sources::register_jobs(&mut kinds);
    kinds
}

pub fn start(app: &AppHandle) {
    let Some(dir) = ::files::paths::misty_shared_dir("jobs") else {
        eprintln!("Misty couldn't find its data folder for background work.");
        return;
    };
    if let Err(error) = ::files::fs::create_dir_all(&dir) {
        eprintln!("Misty couldn't make its background work folder: {error}");
        return;
    }
    let runtime = tauri::async_runtime::handle().inner().clone();
    let jobs = match Jobs::open(&dir.join("jobs.db"), kinds(), runtime) {
        Ok(jobs) => jobs,
        Err(error) => {
            eprintln!("Misty couldn't open its background work: {error}");
            return;
        }
    };
    let mut events = jobs.subscribe();
    let emitter = app.clone();
    tauri::async_runtime::spawn(async move {
        loop {
            match events.recv().await {
                Ok(event) => {
                    let _ = emitter.emit(EVENT, &event);
                }
                Err(RecvError::Lagged(_)) => continue,
                Err(RecvError::Closed) => break,
            }
        }
    });
    if JOBS.set(jobs.clone()).is_err() {
        return;
    }
    crate::files::trash::attach(app);
    let left = crate::files::unfinished::left_over();
    std::thread::spawn(move || {
        crate::files::unfinished::clear_left_over(left);
        crate::files::remote::there::fetch::clear_old();
    });
    crate::files::jobs::forward(app, &jobs);
    sources::index::attach_queue(&jobs);
    if let Err(error) = jobs.start() {
        eprintln!("Misty couldn't pick up its background work: {error}");
    }
}

/// The app's queue for tests of work that is started through it.
#[cfg(test)]
pub(crate) fn start_for_tests() -> &'static Jobs {
    JOBS.get_or_init(|| {
        let runtime = Box::leak(Box::new(tokio::runtime::Runtime::new().unwrap()));
        let jobs = Jobs::in_memory(kinds(), runtime.handle().clone(), 4).unwrap();
        jobs.start().unwrap();
        jobs
    })
}

pub fn shutdown() {
    crate::files::remote::leave();
    if let Ok(jobs) = jobs() {
        tauri::async_runtime::block_on(jobs.shutdown());
    }
    crate::files::remote::there::fetch::clear();
}

fn job_id(id: &str) -> Result<JobId, String> {
    JobId::parse(id).ok_or_else(|| "That isn't a job Misty knows.".to_owned())
}

#[tauri::command]
pub async fn jobs_list(webview: tauri::Webview) -> Result<Vec<JobRow>, String> {
    crate::project::person_window(&webview)?;
    jobs()?.list(LISTED).map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn jobs_pause(webview: tauri::Webview, id: String) -> Result<(), String> {
    crate::project::person_window(&webview)?;
    let (queue, id) = (jobs()?, job_id(&id)?);
    let kind = queue.get(id).ok().flatten().map(|row| row.kind);
    if kind.is_some_and(|kind| !crate::files::jobs::can_pause(&kind)) {
        return Err("A copy to or from another device can't be paused. You can stop it.".into());
    }
    queue.pause(id).map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn jobs_resume(webview: tauri::Webview, id: String) -> Result<(), String> {
    crate::project::person_window(&webview)?;
    jobs()?
        .resume(job_id(&id)?)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn jobs_cancel(webview: tauri::Webview, id: String) -> Result<(), String> {
    crate::project::person_window(&webview)?;
    let id = job_id(&id)?;
    // A paused copy clears what it had made so far, which may take a while.
    crate::files::blocking(move || jobs()?.cancel(id).map_err(|error| error.to_string())).await
}

#[tauri::command]
pub async fn jobs_clear_finished(webview: tauri::Webview) -> Result<(), String> {
    crate::project::person_window(&webview)?;
    jobs()?.clear_finished().map_err(|error| error.to_string())
}
