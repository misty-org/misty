use misty_agents::engine::items::{Item, ItemBody, ItemStatus};
use misty_agents::engine::output::{DeltaField, Disposition, ItemDelta, TurnRecord, TurnTerminal};
use misty_agents::engine::ThreadId;

use super::*;

fn words(turn: &str, id: &str, text: &str) -> EngineOutput {
    let mut item = Item::new(
        ItemId::from(id),
        ThreadId::from("chat"),
        TurnId::from(turn),
        0,
        ItemBody::AssistantMessage {
            text: text.into(),
            streaming: false,
        },
    );
    item.status = ItemStatus::Completed;
    EngineOutput::upserted(&item)
}

fn more(id: &str, chunk: &str) -> EngineOutput {
    EngineOutput::ItemDelta(ItemDelta {
        item_id: ItemId::from(id),
        field: DeltaField::Text,
        chunk: chunk.into(),
    })
}

fn turn(id: &str, status: TurnStatus, ended_at_ms: Option<i64>) -> EngineOutput {
    let mut record = TurnRecord::new(ThreadId::from("chat"), TurnId::from(id), None);
    record.status = status;
    record.ended_at_ms = ended_at_ms;
    EngineOutput::TurnUpdated(record)
}

fn over(id: &str, outcome: TerminalOutcome) -> EngineOutput {
    EngineOutput::Terminal(TurnTerminal {
        thread_id: ThreadId::from("chat"),
        turn_id: TurnId::from(id),
        outcome,
        disposition: Disposition::Reusable,
        prompt_dropped: false,
    })
}

fn raw(outputs: &[EngineOutput]) -> Vec<String> {
    outputs
        .iter()
        .map(|output| serde_json::to_string(output).unwrap())
        .collect()
}

fn told(said: &[EngineOutput], run: &str) -> String {
    steps_of(said, run)
        .iter()
        .filter(|step| step.kind == "delta")
        .map(|step| step.data.as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn a_turn_is_told_apart_from_the_others_of_the_same_agent() {
    let raw = raw(&[
        turn("one", TurnStatus::Running, None),
        words("one", "a", "First."),
        turn("one", TurnStatus::Completed, Some(5)),
        over("one", TerminalOutcome::Completed),
        turn("two", TurnStatus::Running, None),
        words("two", "b", "Sec"),
        more("b", "ond"),
        words("two", "b", "Second."),
        turn("two", TurnStatus::Completed, Some(9)),
        over("two", TerminalOutcome::Completed),
    ]);
    for (run, text, at) in [("one", "First.", 5), ("two", "Second.", 9)] {
        let said = said_in(&raw, run);
        assert_eq!(told(&said, run), text);
        assert_eq!(end_in(&said), Some(End::Done));
        assert_eq!(ended_at(&said), Some(at));
    }
    assert!(said_in(&raw, "three").is_empty());
}

#[test]
fn a_turn_that_went_on_after_its_background_work_is_one_turn() {
    let raw = raw(&[
        turn("one", TurnStatus::Running, None),
        words("one", "a", "It runs. "),
        over("one", TerminalOutcome::Completed),
        turn("one+1", TurnStatus::Running, None),
        words("one+1", "b", "It passed."),
        turn("one+1", TurnStatus::Failed, Some(7)),
        over("one+1", TerminalOutcome::Interrupted),
    ]);
    assert_eq!(last_ended(&raw).as_deref(), Some("one"));
    let said = said_in(&raw, "one");
    assert_eq!(told(&said, "one"), "It runs. It passed.");
    assert_eq!(end_in(&said), Some(End::Stopped));
    assert_eq!(ended_at(&said), Some(7));
}

#[test]
fn how_a_turn_ended_is_said_by_its_agent_or_else_by_the_background_program() {
    let cut = said_in(&raw(&[turn("one", TurnStatus::Running, None)]), "one");
    assert_eq!(end_in(&cut), None);
    assert_eq!(end_of("done"), Some(End::Done));
    assert!(matches!(end_of("failed"), Some(End::Failed(_))));
    assert_eq!(end_of("stopped"), Some(End::Stopped));
    // One that only just started has written nothing yet, so it is not over.
    assert_eq!(end_of("running"), None);
    assert_eq!(ended_at(&cut), None);
    let stopped = [over("one", TerminalOutcome::Interrupted)];
    assert_eq!(end_in(&stopped), Some(End::Stopped));
}

#[test]
fn a_window_gets_a_turn_with_whether_it_can_follow_it() {
    let shown = Shown {
        turn: OwnChatTurn {
            run_id: "wake_1".into(),
            state: "running".into(),
            ..OwnChatTurn::default()
        },
        ready: false,
    };
    let shown = serde_json::to_value(shown).unwrap();
    assert_eq!(shown["run_id"], "wake_1");
    assert_eq!(shown["ready"], false);
}
