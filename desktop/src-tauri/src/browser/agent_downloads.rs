//! What an agent downloaded on its page, so it can wait for the file and use it again.
use crate::browser::agent_pages::task_files;
use crate::browser::*;
use misty_cef::downloads::{DownloadRecord, DownloadState};

const KEPT: usize = 100;

/// Copies one of Chromium's downloads to the agent page it came from.
pub(in crate::browser) fn note(app: &AppHandle, record: &DownloadRecord) {
    if !is_agent_page(&record.tab_id) {
        return;
    }
    let Some(state) = app.try_state::<BrowserSessionState>() else {
        return;
    };
    let Ok(mut sessions) = state.sessions.lock() else {
        return;
    };
    let Some(session) = sessions.get_mut(&record.tab_id) else {
        return;
    };
    // Reading a finished file to know it again takes a moment, so it happens elsewhere.
    if !add(session, record) || record.state != DownloadState::Completed {
        return;
    }
    let (app, record) = (app.clone(), record.clone());
    tauri::async_runtime::spawn_blocking(move || {
        let file = task_files::fingerprint(&record.destination_path).ok();
        if let Ok(mut sessions) = app.state::<BrowserSessionState>().sessions.lock() {
            if let Some(session) = sessions.get_mut(&record.tab_id) {
                finish(session, &record.id, file);
            }
        }
    });
}

/// Returns whether the download still has to be finished.
fn add(session: &mut BrowserSession, record: &DownloadRecord) -> bool {
    if !session
        .downloads
        .iter()
        .any(|item| item.download_id == record.id)
    {
        let asked = session
            .pending_agent_download
            .take()
            .filter(|asked| asked.expires_at > Utc::now());
        session.downloads.push(BrowserDownload {
            download_id: record.id.clone(),
            tab_id: record.tab_id.clone(),
            url: record.url.clone(),
            path: record.destination_path.to_string_lossy().into_owned(),
            state: "requested".to_owned(),
            success: false,
            initiator: if asked.is_some() { "agent" } else { "human" }.to_owned(),
            agent_id: asked.as_ref().map(|asked| asked.agent_id.clone()),
            grant_id: asked.as_ref().map(|asked| asked.grant_id.clone()),
            task_id: asked.and_then(|asked| asked.task_id),
            file: None,
            error: None,
        });
        if session.downloads.len() > KEPT {
            session.downloads.remove(0);
        }
    }
    let Some(item) = session
        .downloads
        .iter_mut()
        .find(|item| item.download_id == record.id && item.state == "requested")
    else {
        return false;
    };
    if matches!(
        record.state,
        DownloadState::Cancelled | DownloadState::Interrupted
    ) {
        item.state = "failed".to_owned();
        item.error = Some("The download stopped before it finished.".to_owned());
        return false;
    }
    true
}

fn finish(session: &mut BrowserSession, id: &str, file: Option<task_files::DownloadFile>) {
    if let Some(item) = session
        .downloads
        .iter_mut()
        .find(|item| item.download_id == id && item.state == "requested")
    {
        item.state = "finished".to_owned();
        item.success = true;
        item.file = file;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(id: &str, state: DownloadState) -> DownloadRecord {
        DownloadRecord {
            id: id.to_owned(),
            tab_id: "agent-1".to_owned(),
            profile_id: String::new(),
            url: "https://files.example/report.pdf".to_owned(),
            suggested_name: "report.pdf".to_owned(),
            destination_path: "/tmp/report.pdf".into(),
            mime_type: "application/pdf".to_owned(),
            received_bytes: 0,
            total_bytes: None,
            percent_complete: 0,
            state,
            started_at: Utc::now(),
            updated_at: Utc::now(),
            task_id: None,
            agent_id: None,
        }
    }

    fn asking() -> BrowserSession {
        BrowserSession {
            pending_agent_download: Some(PendingAgentDownload {
                grant_id: "grant".to_owned(),
                agent_id: "agent".to_owned(),
                task_id: Some("task".to_owned()),
                expires_at: Utc::now() + chrono::Duration::seconds(30),
            }),
            ..Default::default()
        }
    }

    #[test]
    fn a_download_belongs_to_the_agent_that_asked_and_finishes_once() {
        let mut session = asking();
        assert!(add(&mut session, &record("one", DownloadState::InProgress)));
        assert!(add(&mut session, &record("one", DownloadState::Completed)));
        finish(&mut session, "one", None);
        assert!(!add(&mut session, &record("one", DownloadState::Completed)));
        let [item] = &session.downloads[..] else {
            panic!("one download is kept once");
        };
        assert_eq!(item.state, "finished");
        assert!(item.success);
        assert_eq!(item.initiator, "agent");
        assert_eq!(item.task_id.as_deref(), Some("task"));
    }

    #[test]
    fn a_download_nobody_asked_for_and_a_stopped_one_say_so() {
        let mut session = asking();
        assert!(!add(
            &mut session,
            &record("one", DownloadState::Interrupted)
        ));
        assert_eq!(session.downloads[0].state, "failed");
        assert!(session.downloads[0].error.is_some());
        add(&mut session, &record("two", DownloadState::InProgress));
        assert_eq!(session.downloads[1].initiator, "human");
        assert!(session.downloads[1].task_id.is_none());
    }
}
