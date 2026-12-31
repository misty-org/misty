use super::Outlived;
use crate::engine::ids::{NativeRef, ThreadId, TurnId};
use crate::engine::item_store::ItemStore;
use crate::engine::items::{ItemBody, ItemStatus};
use crate::engine::output::EngineOutput;

fn helper(name: &str) -> ItemBody {
    ItemBody::Subagent {
        subagent_id: name.into(),
        prompt: String::new(),
        progress: None,
        result: None,
    }
}

#[test]
fn a_helper_that_goes_on_is_not_settled_with_its_turn() {
    let mut store = ItemStore::new(ThreadId::from("t"), TurnId::from("r"));
    let (kept, _) = store.begin(helper("a"), Some(NativeRef::Strong("a".into())), None, 1);
    let (inside, _) = store.begin(
        ItemBody::Tool {
            name: "Read".into(),
            server: None,
            input: serde_json::Value::Null,
            output: None,
            pictures: Vec::new(),
        },
        None,
        Some(kept.clone()),
        1,
    );
    let (other, _) = store.begin(helper("b"), Some(NativeRef::Strong("b".into())), None, 1);
    let mut outlived = Outlived::default();
    outlived.take_from(&mut store, |item| item.id == kept);
    let settled = store.settle(ItemStatus::Completed, 2);
    assert_eq!(settled.len(), 1);
    assert!(matches!(&settled[0], EngineOutput::ItemUpserted(item) if item.id == other));
    assert_eq!(outlived.pending(), 1);
    assert_eq!(outlived.named("subagent", "a").unwrap().id, kept);

    let ended = outlived.complete(&kept, ItemStatus::Failed, 3);
    let ids: Vec<_> = ended
        .iter()
        .filter_map(|out| match out {
            EngineOutput::ItemUpserted(item) => {
                Some((&item.id, item.status, item.turn_id.as_str()))
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        ids,
        [
            (&inside, ItemStatus::Failed, "r"),
            (&kept, ItemStatus::Failed, "r")
        ]
    );
    assert!(outlived.is_empty());
}
