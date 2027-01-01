use crate::slides::model::shape::ObjectId;
use crate::slides::transaction::{Operation, TxnError};

use crate::slides::wasm::{BridgeError, Viewer};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Order {
    Front,
    Forward,
    Backward,
    Back,
}

impl Order {
    pub fn from_code(code: u32) -> Option<Self> {
        Some(match code {
            0 => Self::Front,
            1 => Self::Forward,
            2 => Self::Backward,
            3 => Self::Back,
            _ => return None,
        })
    }
}

impl Viewer {
    pub fn reorder(&mut self, index: usize, node: u32, order: Order) -> Result<bool, BridgeError> {
        let ordinal = self.slide_ordinal(index)?;
        let id = ObjectId {
            part: ordinal,
            node,
        };
        let tree = self
            .deck
            .parts()
            .get(ordinal)
            .and_then(|p| p.shape_tree())
            .ok_or(TxnError::NoSuchObject(id))?;
        let from = tree
            .children
            .iter()
            .position(|c| c.id == id)
            .ok_or(BridgeError::BadArgument)?;
        let last = tree.children.len().saturating_sub(1);
        let to = match order {
            Order::Front => last,
            Order::Forward => from.saturating_add(1).min(last),
            Order::Backward => from.saturating_sub(1),
            Order::Back => 0,
        };
        if to == from {
            return Ok(false);
        }
        let parent = tree.id;
        let shape = tree
            .children
            .get(from)
            .cloned()
            .ok_or(BridgeError::BadArgument)?;
        let changed = self.history.apply(
            self.deck.parts_mut(),
            Operation::Batch(vec![
                Operation::DeleteNode { node: id },
                Operation::InsertNode {
                    parent,
                    index: to,
                    node: Box::new(shape),
                },
            ]),
        )?;
        self.reports.remove(&index);
        Ok(changed)
    }

    pub fn flip(&mut self, index: usize, node: u32, horizontal: bool) -> Result<bool, BridgeError> {
        let ordinal = self.slide_ordinal(index)?;
        let id = ObjectId {
            part: ordinal,
            node,
        };
        let parts = self.deck.parts();
        let shape = parts
            .get(ordinal)
            .and_then(|p| p.node(id))
            .ok_or(TxnError::NoSuchObject(id))?;
        let mut t = match shape.transform {
            Some(t) => t,
            None => {
                let b = self
                    .shapes(index)?
                    .into_iter()
                    .find(|b| b.node == node)
                    .ok_or(TxnError::NoSuchObject(id))?;
                let op = self.transform_op(index, node, (b.x, b.y, b.cx, b.cy), b.rotation)?;
                match op {
                    Operation::SetTransform {
                        transform: Some(t), ..
                    } => t,
                    _ => return Err(BridgeError::BadArgument),
                }
            }
        };
        let flag = if horizontal {
            &mut t.flip_h
        } else {
            &mut t.flip_v
        };
        *flag = if *flag == Some(true) {
            None
        } else {
            Some(true)
        };
        let changed = self.history.apply(
            self.deck.parts_mut(),
            Operation::SetTransform {
                node: id,
                transform: Some(t),
            },
        )?;
        self.reports.remove(&index);
        Ok(changed)
    }
}
