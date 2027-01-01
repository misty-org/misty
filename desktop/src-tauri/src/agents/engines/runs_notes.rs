use tauri::Manager;

use super::bridge::RunNote;
use super::*;

pub(super) fn note(run_id: &str, note: RunNote) {
    match note {
        RunNote::Session => {
            // The host keeps the session itself. What this app had waiting for it is used up.
            let conversation = live().get(run_id).map(|run| run.conversation.clone());
            let (Some(conversation), Some(app)) = (conversation, APP.get()) else {
                return;
            };
            if conversation.is_empty() {
                return;
            }
            let db = app.state::<MistyRuntime>().environment.store();
            tauri::async_runtime::spawn_blocking(move || {
                crate::engines::thread_turns::clear_pending_resume(&db, &conversation);
            });
        }
        RunNote::Parked => turn_over(run_id, false),
        RunNote::Warm => {
            turn_over(run_id, true);
            changed();
        }
        RunNote::Resumed => {
            if let Some(run) = live().get_mut(run_id) {
                run.parked = false;
                run.warm = false;
            }
            changed();
        }
        RunNote::Ended => ended(run_id),
    }
}

/// The turn is over, and its agent's program is still open.
fn turn_over(run_id: &str, warm: bool) {
    crate::files::agent_ask::run_over(run_id);
    if let Some(app) = APP.get() {
        crate::engines::thread_turns::end(app, run_id);
    }
    if let Some(run) = live().get_mut(run_id) {
        run.parked = true;
        run.warm = warm;
    }
}

fn ended(run_id: &str) {
    let run = live().remove(run_id);
    if let Some(run) = run {
        for image in run.images {
            let _ = misty_core::files::fs::remove_file(image);
        }
        if run.conversation.is_empty() {
            if let Some(app) = APP.get() {
                let db = app.state::<MistyRuntime>().environment.store();
                crate::engines::chat_folder::end_run(&db, run_id);
            }
        }
    }
    if let Some(app) = APP.get() {
        crate::engines::thread_turns::end(app, run_id);
    }
    STOPPED
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .remove(run_id);
    #[cfg(any(target_os = "macos", windows))]
    crate::buddy::release(run_id);
    crate::files::agent_ask::run_over(run_id);
    crate::agents::run_control::take_over::release(run_id);
    changed();
}
