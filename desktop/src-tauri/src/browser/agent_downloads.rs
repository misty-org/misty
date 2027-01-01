//! What was downloaded on an agent's page, so a click can say what it brought.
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
    if add(session, record) && record.state == DownloadState::Completed {
        finish(session, &record.id);
    }
}

/// Returns whether the download still has to be finished.
fn add(session: &mut BrowserSession, record: &DownloadRecord) -> bool {
    if !session
        .downloads
        .iter()
        .any(|item| item.download_id == record.id)
    {
        session.downloads.push(BrowserDownload {
            download_id: record.id.clone(),
            tab_id: record.tab_id.clone(),
            url: record.url.clone(),
            path: record.destination_path.to_string_lossy().into_owned(),
            state: "requested".to_owned(),
            success: false,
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

fn finish(session: &mut BrowserSession, id: &str) {
    if let Some(item) = session
        .downloads
        .iter_mut()
        .find(|item| item.download_id == id && item.state == "requested")
    {
        item.state = "finished".to_owned();
        item.success = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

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

    #[test]
    fn a_download_is_kept_once_and_finishes_once() {
        let mut session = BrowserSession::default();
        assert!(add(&mut session, &record("one", DownloadState::InProgress)));
        assert!(add(&mut session, &record("one", DownloadState::Completed)));
        finish(&mut session, "one");
        assert!(!add(&mut session, &record("one", DownloadState::Completed)));
        let [item] = &session.downloads[..] else {
            panic!("one download is kept once");
        };
        assert_eq!(item.state, "finished");
        assert!(item.success);
    }

    #[test]
    fn a_stopped_download_says_so() {
        let mut session = BrowserSession::default();
        assert!(!add(
            &mut session,
            &record("one", DownloadState::Interrupted)
        ));
        assert_eq!(session.downloads[0].state, "failed");
        assert!(session.downloads[0].error.is_some());
    }
}
