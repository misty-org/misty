use super::*;

fn url() -> Url {
    Url::parse("https://files.example/report.pdf").unwrap()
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

