use tauri::Manager;

use super::bridge::RunNote;
use super::*;

pub(super) fn note(run_id: &str, note: RunNote) {
    noted(run_id, note);
}

fn noted(run_id: &str, note: RunNote) {
    match note {
        RunNote::Session(session) => {
            let Some(run) = live().get(run_id).map(|run| {
                (
                    run.account.clone(),
                    run.conversation.clone(),
                    run.engine.clone(),
                    run.folder.clone(),
                )
            }) else {
                return;
            };
            let Some(app) = APP.get() else {
                return;
            };
            let db = app.state::<MistyRuntime>().environment.store();
            tokio::task::spawn_blocking(move || {
                let (account, conversation, engine, folder) = run;
                if !conversation.is_empty() {
                    let _ = store::keep_run_session(
                        &db,
                        &account,
                        &conversation,
                        &engine,
                        &folder,
                        &session,
                    );
                    crate::engines::thread_turns::clear_pending_resume(&db, &conversation);
                }
            });
        }
        RunNote::Parked => {
            crate::files::agent_ask::run_over(run_id);
            if let Some(app) = APP.get() {
                crate::engines::thread_turns::end(app, run_id);
            }
            if let Some(run) = live().get_mut(run_id) {
                run.parked = true;
            }
        }
        RunNote::Warm => {
            crate::files::agent_ask::run_over(run_id);
            if let Some(app) = APP.get() {
                crate::engines::thread_turns::end(app, run_id);
            }
            if let Some(run) = live().get_mut(run_id) {
                run.parked = true;
                run.warm = true;
            }
            changed();
        }
        RunNote::Resumed => {
            if let Some(run) = live().get_mut(run_id) {
                run.parked = false;
                run.warm = false;
            }
            changed();
            crate::engines::agent_host::begin(run_id);
        }
        RunNote::Ended => {
            crate::engines::agent_host::over(run_id);
            if let Some(run) = live().remove(run_id) {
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
    }
}
