use super::*;
use crate::engine::approvals::RequestKind;
use crate::engine::ids::RequestId;
use crate::engine::output::SteerStatus;

fn store() -> ItemStore {
    ItemStore::new(ThreadId::from("th"), TurnId::from("t1"))
}

fn text() -> ItemBody {
    ItemBody::AssistantMessage {
        text: String::new(),
        streaming: true,
    }
}

fn command(name: &str) -> ItemBody {
    ItemBody::Command {
        command: name.into(),
        cwd: None,
        output: None,
        output_truncated: false,
        exit_code: None,
        failed_output: false,
    }
}

fn upserted_text(output: &EngineOutput) -> Option<String> {
    match output.item()?.body.clone() {
        ItemBody::AssistantMessage { text, .. } => Some(text),
        _ => None,
    }
}

#[test]
fn items_get_ordinals_in_order_of_first_appearance() {
    let mut store = store();
    let (a, out) = store.begin(text(), None, None, 0);
    assert!(out.is_some());
    let (b, _) = store.begin(
        command("ls"),
        Some(NativeRef::Strong("toolu_1".into())),
        None,
        1,
    );
    assert_eq!(store.get(&a).unwrap().ordinal, 0);
    assert_eq!(store.get(&b).unwrap().ordinal, 1);
    assert_eq!(b.as_str(), "item:t1:command:toolu_1");
    assert_eq!(store.get(&b).unwrap().started_at_ms, Some(1));
    assert_eq!(store.items().len(), 2);
}

#[test]
fn the_same_native_id_upserts_one_item() {
    let mut store = store();
    let native = || Some(NativeRef::Strong("call_9".into()));
    let (first, _) = store.begin(command("ls"), native(), None, 0);
    let (again, out) = store.begin(command("ls"), native(), None, 1);
    assert_eq!(first, again);
    assert!(out.is_none());
    assert_eq!(store.items().len(), 1);
    assert_eq!(store.id_for_native("command", "call_9"), Some(&first));
    assert_eq!(store.id_for_native("tool", "call_9"), None);
}

#[test]
fn deltas_stream_and_upserts_are_throttled() {
    let mut store = store();
    let (id, _) = store.begin(text(), None, None, 0);
    let out = store.delta(&id, DeltaField::Text, "Hel", 10);
    assert_eq!(out.len(), 1);
    let out = store.delta(&id, DeltaField::Text, "lo", 300);
    assert_eq!(out.len(), 2);
    assert_eq!(upserted_text(&out[1]).as_deref(), Some("Hello"));
    assert!(store.delta(&id, DeltaField::Text, "", 900).is_empty());
    let done = store.complete(&id, ItemStatus::Completed, 400).unwrap();
    let item = done.item().unwrap();
    assert_eq!(item.status, ItemStatus::Completed);
    assert_eq!(item.completed_at_ms, Some(400));
    assert_eq!(
        item.body,
        ItemBody::AssistantMessage {
            text: "Hello".into(),
            streaming: false
        }
    );
    assert!(store
        .delta(&ItemId::from("missing"), DeltaField::Text, "x", 1)
        .is_empty());
}

#[test]
fn command_output_deltas_land_in_the_item() {
    let mut store = store();
    let (id, _) = store.begin(command("ls"), None, None, 0);
    store.delta(&id, DeltaField::Output, "a\n", 1);
    store.delta(&id, DeltaField::Output, "b\n", 2);
    let ItemBody::Command { output, .. } = &store.get(&id).unwrap().body else {
        unreachable!()
    };
    assert_eq!(output.as_deref(), Some("a\nb\n"));
}

#[test]
fn settling_closes_every_open_item_and_cancels_requests() {
    let mut store = store();
    let (done, _) = store.begin(text(), None, None, 0);
    store.complete(&done, ItemStatus::Completed, 1);
    let (running, _) = store.begin(command("sleep 9"), None, None, 2);
    let (asked, _) = store.begin(
        ItemBody::ApprovalRequest {
            request_id: RequestId::from("r"),
            kind: RequestKind::Command,
            prompt: "Run?".into(),
            reason: None,
            options: vec![],
            target_item: Some(running.clone()),
            action: None,
            answer: None,
        },
        None,
        None,
        3,
    );
    assert_eq!(store.open_requests().count(), 1);
    let out = store.settle(ItemStatus::Interrupted, 9);
    assert_eq!(out.len(), 2);
    assert_eq!(store.get(&done).unwrap().status, ItemStatus::Completed);
    assert_eq!(store.get(&running).unwrap().status, ItemStatus::Interrupted);
    assert_eq!(store.get(&asked).unwrap().status, ItemStatus::Cancelled);
    assert_eq!(store.open_requests().count(), 0);
    assert!(store.settle(ItemStatus::Failed, 10).is_empty());
}

#[test]
fn children_keep_their_parent() {
    let mut store = store();
    let (parent, _) = store.begin(
        ItemBody::Subagent {
            subagent_id: "s".into(),
            prompt: "look".into(),
            progress: None,
            result: None,
        },
        Some(NativeRef::Strong("task_1".into())),
        None,
        0,
    );
    let (child, _) = store.begin(command("ls"), None, Some(parent.clone()), 1);
    assert_eq!(store.get(&child).unwrap().parent_id, Some(parent));
}

#[test]
fn a_batch_keeps_only_each_item_last_state() {
    let mut store = store();
    let (id, first) = store.begin(text(), None, None, 0);
    let mut batch = vec![first.unwrap()];
    batch.extend(store.delta(&id, DeltaField::Text, "a", 1));
    batch.extend(store.delta(&id, DeltaField::Text, "b", 2));
    batch.extend(store.complete(&id, ItemStatus::Completed, 3));
    batch.extend(store.delta(&id, DeltaField::Text, "c", 4));
    batch.extend(store.delta(&id, DeltaField::Text, "d", 5));
    batch.push(EngineOutput::SteerUpdated {
        message_item: ItemId::from("m"),
        status: SteerStatus::Pending,
    });
    let coalesced = coalesce_batch(batch);
    assert_eq!(coalesced.len(), 3);
    assert_eq!(upserted_text(&coalesced[0]).as_deref(), Some("ab"));
    match &coalesced[1] {
        EngineOutput::ItemDelta(delta) => assert_eq!(delta.chunk, "cd"),
        other => panic!("{other:?}"),
    }
    assert!(matches!(coalesced[2], EngineOutput::SteerUpdated { .. }));
}

#[test]
fn deltas_of_different_fields_are_not_merged() {
    let delta = |field, chunk: &str| {
        EngineOutput::ItemDelta(ItemDelta {
            item_id: ItemId::from("i"),
            field,
            chunk: chunk.into(),
        })
    };
    let coalesced = coalesce_batch(vec![
        delta(DeltaField::Text, "a"),
        delta(DeltaField::Reasoning, "b"),
        delta(DeltaField::Reasoning, "c"),
    ]);
    assert_eq!(coalesced.len(), 2);
}
