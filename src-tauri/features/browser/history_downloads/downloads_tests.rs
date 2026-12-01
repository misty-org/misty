use super::super::download_names::{reserve_download_path, sanitize_download_name};
use super::*;

fn state_with_pending(expires_in: chrono::Duration) -> BrowserSessionState {
    let state = BrowserSessionState::default();
    state.sessions.lock().unwrap().insert(
        "tab".to_owned(),
        crate::browser::session::BrowserSession {
            pending_agent_download: Some(crate::browser::session::PendingAgentDownload {
                grant_id: "grant".to_owned(),
                agent_id: "agent".to_owned(),
                task_id: Some("task".to_owned()),
                expires_at: Utc::now() + expires_in,
                popup_id: None,
            }),
            ..Default::default()
        },
    );
    state
}

fn url() -> Url {
    Url::parse("https://files.example/report.pdf").unwrap()
}

#[test]
fn a_download_an_agent_asked_for_is_its_own() {
    let state = state_with_pending(chrono::Duration::minutes(1));
    let record = requested_download(&state, "tab", &url(), Path::new("/tmp/report.pdf"));
    assert_eq!(record.initiator, "agent");
    assert_eq!(record.agent_id.as_deref(), Some("agent"));
    assert_eq!(record.grant_id.as_deref(), Some("grant"));
    assert_eq!(record.task_id.as_deref(), Some("task"));
    assert_eq!(record.state, "requested");
    let next = requested_download(&state, "tab", &url(), Path::new("/tmp/report (1).pdf"));
    assert_eq!(next.initiator, "human");
}

#[test]
fn an_expired_agent_request_leaves_the_download_to_the_person() {
    let state = state_with_pending(chrono::Duration::minutes(-1));
    let record = requested_download(&state, "tab", &url(), Path::new("/tmp/report.pdf"));
    assert_eq!(record.initiator, "human");
    assert!(record.agent_id.is_none());
    assert!(state.sessions.lock().unwrap()["tab"]
        .pending_agent_download
        .is_none());
}

#[test]
fn a_tab_keeps_only_its_latest_downloads() {
    let state = BrowserSessionState::default();
    let first = requested_download(&state, "tab", &url(), Path::new("/tmp/first.pdf"));
    for index in 0..MAX_DOWNLOAD_HISTORY {
        requested_download(
            &state,
            "tab",
            &url(),
            Path::new(&format!("/tmp/{index}.pdf")),
        );
    }
    let sessions = state.sessions.lock().unwrap();
    let downloads = &sessions["tab"].downloads;
    assert_eq!(downloads.len(), MAX_DOWNLOAD_HISTORY);
    assert!(downloads
        .iter()
        .all(|item| item.download_id != first.download_id));
}

#[test]
fn a_download_with_no_file_on_disk_has_failed_and_frees_its_name() {
    let directory = tempfile::tempdir().unwrap();
    let state = BrowserSessionState::default();
    let path = reserve_download_path(&state, directory.path(), "report.pdf");
    let requested = requested_download(&state, "tab", &url(), &path);
    let finished = finish_download(&state, "tab", &url(), Some(&path), true);
    assert!(!finished.success);
    assert_eq!(finished.state, "failed");
    assert_eq!(finished.download_id, requested.download_id);
    assert!(finished
        .error
        .as_deref()
        .unwrap()
        .contains("download failed"));
    assert!(!state.reserved_downloads.lock().unwrap().contains(&path));
    assert_eq!(
        reserve_download_path(&state, directory.path(), "report.pdf"),
        path
    );
}

#[test]
fn a_finish_nobody_asked_for_is_recorded_as_the_person_s_failure() {
    let state = BrowserSessionState::default();
    let finished = finish_download(&state, "elsewhere", &url(), None, true);
    assert!(!finished.success);
    assert_eq!(finished.initiator, "human");
    assert!(finished.path.is_empty());
    assert!(finished.error.is_some());
}

#[test]
fn a_reported_failure_stays_a_failure_even_with_the_file_there() {
    let directory = tempfile::tempdir().unwrap();
    let state = BrowserSessionState::default();
    let path = directory.path().join("report.pdf");
    std::fs::write(&path, b"pdf").unwrap();
    requested_download(&state, "tab", &url(), &path);
    let finished = finish_download(&state, "tab", &url(), None, false);
    assert!(!finished.success);
    assert!(finished.file.is_none());
}

#[test]
fn names_without_an_extension_are_numbered_too() {
    let directory = tempfile::tempdir().unwrap();
    std::fs::write(directory.path().join("notes"), b"x").unwrap();
    let state = BrowserSessionState::default();
    let next = reserve_download_path(&state, directory.path(), "notes");
    assert_eq!(next.file_name().unwrap(), "notes (1)");
}

#[test]
fn long_and_hidden_names_are_tidied() {
    assert_eq!(
        sanitize_download_name(&"a".repeat(300)).chars().count(),
        180
    );
    assert_eq!(sanitize_download_name("...bashrc"), "bashrc");
    assert_eq!(sanitize_download_name("tab\there.txt"), "tabhere.txt");
    assert_eq!(sanitize_download_name(".."), "download");
}
