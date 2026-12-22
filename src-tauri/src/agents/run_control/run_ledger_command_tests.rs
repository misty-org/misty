
use serde_json::json;

use super::*;
use crate::agents::run_control::step_pictures::tests::Fixture;

fn settle() {
    let (sender, receiver) = std::sync::mpsc::channel();
    in_order(move || {
        let _ = sender.send(());
    });
    receiver
        .recv_timeout(std::time::Duration::from_secs(10))
        .unwrap();
}

#[test]
fn before_misty_starts_a_run_is_not_recorded() {
    let fixture = Fixture::bare();
    note_start(
        fixture.app.handle(),
        "never",
        &json!({ "account": "me", "conversation_id": "c" }),
    );
    settle();
    assert!(store_if_ready(fixture.app.handle()).is_none());
}
