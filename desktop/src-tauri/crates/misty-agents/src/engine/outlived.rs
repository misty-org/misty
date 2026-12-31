//! Steps that go on after their turn ended: helpers and commands in the background. They keep their place in the turn
//! that started them, and what becomes of them is told there. A turn that ends never says they are done.

use crate::engine::ids::{derive_item_id, ItemId, NativeRef};
use crate::engine::item_store::ItemStore;
use crate::engine::items::{Item, ItemBody, ItemStatus};
use crate::engine::output::{DeltaField, EngineOutput, ItemDelta};

/// More than any agent runs at once. The oldest is let go first.
const MOST: usize = 200;

#[derive(Debug, Default)]
pub struct Outlived {
    items: Vec<Item>,
}

/// Whether a step can go on without its turn.
pub fn can_outlive(body: &ItemBody) -> bool {
    matches!(body, ItemBody::Subagent { .. } | ItemBody::Command { .. })
}

impl Outlived {
    /// Takes over the open steps that `lives` says go on, with what is still open inside them. Call it right before the
    /// store settles, which then leaves them as they are.
    pub fn take_from(&mut self, store: &mut ItemStore, lives: impl Fn(&Item) -> bool) {
        self.items
            .extend(store.let_go(|item| can_outlive(&item.body) && lives(item)));
        let over = self.items.len().saturating_sub(MOST);
        self.items.drain(..over);
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// How many helpers and commands still go on, without the steps inside them.
    pub fn pending(&self) -> u32 {
        let pending = self
            .items
            .iter()
            .filter(|item| {
                can_outlive(&item.body)
                    && !self
                        .items
                        .iter()
                        .any(|other| Some(&other.id) == item.parent_id.as_ref())
            })
            .count();
        u32::try_from(pending).unwrap_or(u32::MAX)
    }

    pub fn get(&self, id: &ItemId) -> Option<&Item> {
        self.items.iter().find(|item| item.id == *id)
    }

    /// The step the agent knows by this name.
    pub fn named(&self, kind: &str, native: &str) -> Option<&Item> {
        self.items.iter().find(|item| {
            item.kind() == kind && item.native.as_ref().map(NativeRef::id) == Some(native)
        })
    }

    /// Adds a new step inside a helper that goes on. None when the helper isn't here.
    pub fn begin_inside(
        &mut self,
        helper: &ItemId,
        body: ItemBody,
        native: &str,
        title: Option<String>,
        now_ms: i64,
    ) -> Option<EngineOutput> {
        let parent = self.get(helper)?;
        let mut item = Item::new(
            derive_item_id(&parent.turn_id, body.kind(), Some(native), 0),
            parent.thread_id.clone(),
            parent.turn_id.clone(),
            parent.ordinal,
            body,
        );
        if self.get(&item.id).is_some() {
            return None;
        }
        item.parent_id = Some(helper.clone());
        item.native = Some(NativeRef::Strong(native.to_owned()));
        item.title = title;
        item.started_at_ms = Some(now_ms);
        self.items.push(item.clone());
        Some(EngineOutput::ItemUpserted(Box::new(item)))
    }

    /// Changes a step where it stands. One that is over is let go.
    pub fn update(&mut self, id: &ItemId, change: impl FnOnce(&mut Item)) -> Option<EngineOutput> {
        let at = self.items.iter().position(|item| item.id == *id)?;
        change(&mut self.items[at]);
        let item = if self.items[at].status.is_terminal() {
            self.items.remove(at)
        } else {
            self.items[at].clone()
        };
        Some(EngineOutput::ItemUpserted(Box::new(item)))
    }

    /// Adds to a command's output.
    pub fn output(&mut self, id: &ItemId, chunk: &str) -> Option<EngineOutput> {
        let item = self.items.iter_mut().find(|item| item.id == *id)?;
        if chunk.is_empty() {
            return None;
        }
        item.push_output(chunk);
        Some(EngineOutput::ItemDelta(ItemDelta {
            item_id: id.clone(),
            field: DeltaField::Output,
            chunk: chunk.to_owned(),
        }))
    }

    /// Ends a step, and what was still open inside it.
    pub fn complete(&mut self, id: &ItemId, status: ItemStatus, now_ms: i64) -> Vec<EngineOutput> {
        let inside: Vec<ItemId> = self
            .items
            .iter()
            .filter(|item| item.parent_id.as_ref() == Some(id))
            .map(|item| item.id.clone())
            .collect();
        inside
            .iter()
            .chain([id])
            .filter_map(|id| self.update(id, |item| item.finish(status, now_ms)))
            .collect()
    }

    /// Ends all of them, for example because the agent's program closed.
    pub fn settle(&mut self, status: ItemStatus, now_ms: i64) -> Vec<EngineOutput> {
        self.items
            .drain(..)
            .filter_map(|mut item| {
                item.settle(status, now_ms)
                    .then(|| EngineOutput::ItemUpserted(Box::new(item)))
            })
            .collect()
    }
}

#[cfg(test)]
#[path = "outlived_tests.rs"]
mod tests;
