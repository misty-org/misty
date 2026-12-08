use super::*;
use crate::agents::run_control::step_pictures::tests::Fixture;

#[test]
fn a_run_notice_is_due_once_per_run_and_kind() {
    let fixture = Fixture::new();
    let app = fixture.handle();
    let window = fixture.window("window-7601", "me");
    let due = |run: &str, kind: &str, route: &str| run_notice_due(&app, &window, run, kind, route);
    assert_eq!(
        due("notice-run", "said-hi", "/agents?c=1").unwrap_err(),
        "That isn't something a notice says."
    );
    assert_eq!(
        due("notice-run", "finished", "https://example.com").unwrap_err(),
        "A notice opens a chat."
    );
    assert!(due("notice-run", "finished", "/agents?c=1").unwrap());
    assert!(!due("notice-run", "finished", "/agents?c=1").unwrap());
    assert!(due("notice-run", "failed", "/agents?c=1").unwrap());
    assert!(due("notice-run", "needs-you", "/agents?c=1").unwrap());
}

#[test]
fn only_the_runs_own_profile_window_asks_for_its_notice() {
    let fixture = Fixture::new();
    let app = fixture.handle();
    assert_eq!(
        run_notice_due(
            &app,
            &fixture.window("settings", ""),
            "r",
            "finished",
            "/agents?c=1"
        )
        .unwrap_err(),
        "Only a profile's window can run agents."
    );
}

#[test]
fn a_message_notice_opens_a_chat_once() {
    let fixture = Fixture::new();
    let app = fixture.handle();
    assert_eq!(
        message_notice_due(&app, &fixture.window("settings", ""), "m1", "/spaces/s").unwrap_err(),
        "Only the main workspace can send notices"
    );
    let window = fixture.window("window-7602", "me");
    assert_eq!(
        message_notice_due(&app, &window, "notice-m1", "/agents?c=1").unwrap_err(),
        "A notice opens a chat."
    );
    assert!(message_notice_due(&app, &window, "notice-m1", "/spaces/s/c").unwrap());
    assert!(!message_notice_due(&app, &window, "notice-m1", "/spaces/s/c").unwrap());
    assert_eq!(
        message_notice_due(&app, &window, "notice-m2", "/dms/d").unwrap_err(),
        "A notice opens a chat."
    );
}
