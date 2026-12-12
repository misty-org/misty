// Adapted from T3 Code (MIT, Copyright (c) 2026 T3 Tools Inc.), packages/provider-core/src/server/IdAllocator.ts and its provider text delta coalescing. Changed by Misty.
use std::collections::HashMap;

use crate::ids::{derive_item_id, ItemId, NativeRef, ThreadId, TurnId};
use crate::items::{Item, ItemBody, ItemStatus};
use crate::output::{DeltaField, EngineOutput, ItemDelta};

pub const STREAMING_UPSERT_EVERY_MS: i64 = 250;

pub struct ItemStore {
    thread: ThreadId,
    turn: TurnId,
    items: Vec<Item>,
    index: HashMap<ItemId, usize>,
    natives: HashMap<(String, String), ItemId>,
    last_upsert_ms: HashMap<ItemId, i64>,
    next_ordinal: u32,
}

impl ItemStore {
    pub fn new(thread: ThreadId, turn: TurnId) -> Self {
        Self {
            thread,
            turn,
            items: Vec::new(),
            index: HashMap::new(),
            natives: HashMap::new(),
            last_upsert_ms: HashMap::new(),
            next_ordinal: 0,
        }
    }

    pub fn thread(&self) -> &ThreadId {
        &self.thread
    }

    pub fn turn(&self) -> &TurnId {
        &self.turn
    }

    pub fn items(&self) -> &[Item] {
        &self.items
    }

    pub fn get(&self, id: &ItemId) -> Option<&Item> {
        self.index.get(id).map(|at| &self.items[*at])
    }

    pub fn id_for_native(&self, kind: &str, native: &str) -> Option<&ItemId> {
        self.natives.get(&(kind.to_owned(), native.to_owned()))
    }

    pub fn begin(
        &mut self,
        body: ItemBody,
        native: Option<NativeRef>,
        parent: Option<ItemId>,
        now_ms: i64,
    ) -> (ItemId, Option<EngineOutput>) {
        let kind = body.kind();
        if let Some(native) = &native {
            if let Some(id) = self.id_for_native(kind, native.id()) {
                return (id.clone(), None);
            }
        }
        let ordinal = self.next_ordinal;
        self.next_ordinal += 1;
        let id = derive_item_id(
            &self.turn,
            kind,
            native.as_ref().map(NativeRef::id),
            ordinal,
        );
        if let Some(at) = self.index.get(&id) {
            return (self.items[*at].id.clone(), None);
        }
        let mut item = Item::new(
            id.clone(),
            self.thread.clone(),
            self.turn.clone(),
            ordinal,
            body,
        );
        item.started_at_ms = Some(now_ms);
        item.parent_id = parent;
        if let Some(native) = native {
            self.natives
                .insert((kind.to_owned(), native.id().to_owned()), id.clone());
            item.native = Some(native);
        }
        self.index.insert(id.clone(), self.items.len());
        self.items.push(item);
        let output = self.emit(&id, now_ms);
        (id, output)
    }

    pub fn update(
        &mut self,
        id: &ItemId,
        now_ms: i64,
        change: impl FnOnce(&mut Item),
    ) -> Option<EngineOutput> {
        let at = *self.index.get(id)?;
        change(&mut self.items[at]);
        self.emit(id, now_ms)
    }

    pub fn complete(
        &mut self,
        id: &ItemId,
        status: ItemStatus,
        now_ms: i64,
    ) -> Option<EngineOutput> {
        self.update(id, now_ms, |item| item.finish(status, now_ms))
    }

    pub fn delta(
        &mut self,
        id: &ItemId,
        field: DeltaField,
        chunk: &str,
        now_ms: i64,
    ) -> Vec<EngineOutput> {
        let Some(at) = self.index.get(id).copied() else {
            return Vec::new();
        };
        if chunk.is_empty() {
            return Vec::new();
        }
        self.items[at].push_text(chunk);
        let mut out = vec![EngineOutput::ItemDelta(ItemDelta {
            item_id: id.clone(),
            field,
            chunk: chunk.to_owned(),
        })];
        let due = self
            .last_upsert_ms
            .get(id)
            .is_none_or(|last| now_ms - last >= STREAMING_UPSERT_EVERY_MS);
        if due {
            out.extend(self.emit(id, now_ms));
        }
        out
    }

    pub fn settle(&mut self, outcome: ItemStatus, now_ms: i64) -> Vec<EngineOutput> {
        let mut changed = Vec::new();
        for item in &mut self.items {
            if item.settle(outcome, now_ms) {
                changed.push(item.id.clone());
            }
        }
        changed
            .iter()
            .filter_map(|id| self.emit(id, now_ms))
            .collect()
    }

    pub fn open_requests(&self) -> impl Iterator<Item = &Item> {
        self.items
            .iter()
            .filter(|item| item.body.is_request() && !item.status.is_terminal())
    }

    fn emit(&mut self, id: &ItemId, now_ms: i64) -> Option<EngineOutput> {
        let item = self.get(id)?.clone();
        self.last_upsert_ms.insert(id.clone(), now_ms);
        Some(EngineOutput::ItemUpserted(Box::new(item)))
    }
}

pub fn coalesce_batch(outputs: Vec<EngineOutput>) -> Vec<EngineOutput> {
    let mut last_upsert: HashMap<ItemId, usize> = HashMap::new();
    for (at, output) in outputs.iter().enumerate() {
        if let EngineOutput::ItemUpserted(item) = output {
            last_upsert.insert(item.id.clone(), at);
        }
    }
    let mut result: Vec<EngineOutput> = Vec::with_capacity(outputs.len());
    for (at, output) in outputs.into_iter().enumerate() {
        match output {
            EngineOutput::ItemUpserted(item) => {
                if last_upsert.get(&item.id) == Some(&at) {
                    result.push(EngineOutput::ItemUpserted(item));
                }
            }
            EngineOutput::ItemDelta(delta) => {
                if last_upsert
                    .get(&delta.item_id)
                    .is_some_and(|upsert_at| *upsert_at > at)
                {
                    continue;
                }
                if let Some(EngineOutput::ItemDelta(previous)) = result.last_mut() {
                    if previous.item_id == delta.item_id && previous.field == delta.field {
                        previous.chunk.push_str(&delta.chunk);
                        continue;
                    }
                }
                result.push(EngineOutput::ItemDelta(delta));
            }
            other => result.push(other),
        }
    }
    result
}

#[cfg(test)]
#[path = "item_store_tests.rs"]
mod tests;
