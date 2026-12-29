//! Misty's one queue of background work (the `jobs` crate): copies, moves and the longer work Files
//! does. It opens at launch from `<shared>/jobs/jobs.db`, picks up what a quit left
//! unfinished, tells every window about each change on `jobs://event`, and on quit asks running
//! work that can resume to save where it got to.
use std::sync::OnceLock;

use misty_core::jobs::{JobId, JobRow, Jobs, Kinds};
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
    misty_core::sources::register_jobs(&mut kinds);
    kinds
}

pub fn start(app: &AppHandle) {
    let Some(dir) = misty_core::files::paths::misty_shared_dir("jobs") else {
        eprintln!("Misty couldn't find its data folder for background work.");
        return;
    };
    if let Err(error) = misty_core::files::fs::create_dir_all(&dir) {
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
    });
    crate::files::jobs::forward(app, &jobs);
    misty_core::sources::index::attach_queue(&jobs);
    if let Err(error) = jobs.start() {
        eprintln!("Misty couldn't pick up its background work: {error}");
    }
}

pub fn shutdown() {
    if let Ok(jobs) = jobs() {
        tauri::async_runtime::block_on(jobs.shutdown());
    }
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
    jobs()?
        .pause(job_id(&id)?)
        .map_err(|error| error.to_string())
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
