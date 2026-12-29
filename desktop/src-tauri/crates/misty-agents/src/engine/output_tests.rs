use serde_json::json;

use super::*;

#[test]
fn failure_messages_are_redacted_and_capped() {
    let failure = Failure::new(
        FailureClass::ProviderError,
        &format!("bad key sk-secret123 {}", "x".repeat(5000)),
    );
    assert!(!failure.message.contains("sk-secret123"));
    assert_eq!(failure.message.chars().count(), FAILURE_MESSAGE_CAP);
}

#[test]
fn usage_limits_carry_their_reset_time() {
    let failure = Failure::usage_limit("You hit your limit", Some(1_700_000_000_000));
    assert_eq!(failure.class, FailureClass::UsageLimit);
    assert_eq!(failure.retryable, Some(true));
    assert_eq!(failure.reset_at_ms, Some(1_700_000_000_000));
    let failure = failure.with_code("rate_limit");
    assert_eq!(failure.code.as_deref(), Some("rate_limit"));
}

#[test]
fn outputs_serialize_with_type_and_data() {
    let delta = EngineOutput::ItemDelta(ItemDelta {
        item_id: ItemId::from("i"),
        field: DeltaField::Text,
        chunk: "he".into(),
    });
    assert_eq!(
        serde_json::to_value(&delta).unwrap(),
        json!({ "type": "item_delta", "data": { "itemId": "i", "field": "text", "chunk": "he" } })
    );
    let steer = EngineOutput::SteerUpdated {
        message_item: ItemId::from("m"),
        status: SteerStatus::Completed,
    };
    assert_eq!(
        serde_json::to_value(&steer).unwrap(),
        json!({ "type": "steer_updated", "data": { "messageItem": "m", "status": "completed" } })
    );
}

#[test]
fn a_terminal_round_trips_with_its_failure() {
    let terminal = EngineOutput::Terminal(TurnTerminal {
        thread_id: ThreadId::from("th"),
        turn_id: TurnId::from("t"),
        outcome: TerminalOutcome::Failed {
            failure: Failure::new(FailureClass::TransportError, "pipe closed"),
        },
        disposition: Disposition::Broken,
        prompt_dropped: false,
    });
    let value = serde_json::to_value(&terminal).unwrap();
    assert_eq!(value["data"]["outcome"], "failed");
    assert_eq!(value["data"]["failure"]["class"], "transport_error");
    assert_eq!(value["data"]["disposition"], "broken");
    let back: EngineOutput = serde_json::from_value(value).unwrap();
    assert_eq!(back, terminal);
}

#[test]
fn outcomes_map_to_statuses() {
    assert_eq!(
        TerminalOutcome::Completed.turn_status(),
        TurnStatus::Completed
    );
    assert_eq!(
        TerminalOutcome::Interrupted.item_status(),
        crate::engine::items::ItemStatus::Interrupted
    );
    assert!(TurnStatus::Failed.is_terminal());
    assert!(!TurnStatus::Waiting.is_terminal());
}

#[test]
fn a_new_turn_record_starts() {
    let record = TurnRecord::new(ThreadId::from("th"), TurnId::from("t"), Some("ana".into()));
    assert_eq!(record.status, TurnStatus::Starting);
    let value = serde_json::to_value(&record).unwrap();
    assert_eq!(value["sender"], "ana");
    assert_eq!(value["native"], json!({ "turnId": null, "messageIds": [] }));
}
