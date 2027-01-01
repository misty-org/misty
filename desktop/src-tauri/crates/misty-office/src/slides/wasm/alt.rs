use crate::slides::model::shape::ObjectId;
use crate::slides::transaction::{Operation, TxnError};

use crate::slides::wasm::{BridgeError, Viewer};

pub const MAX_ALT_TEXT_CHARS: usize = 4096;

impl Viewer {
    pub fn alt_text(&self, index: usize, node: u32) -> Result<String, BridgeError> {
        let part = self.slide_ordinal(index)?;
        let id = ObjectId { part, node };
        let shape = self
            .deck
            .parts()
            .get(part)
            .and_then(|p| p.node(id))
            .ok_or(TxnError::NoSuchObject(id))?;
        Ok(shape
            .non_visual
            .as_ref()
            .and_then(|n| n.descr.clone())
            .unwrap_or_default())
    }

    pub fn set_alt_text(
        &mut self,
        index: usize,
        node: u32,
        text: &str,
    ) -> Result<bool, BridgeError> {
        let part = self.slide_ordinal(index)?;
        let id = ObjectId { part, node };
        let shape = self
            .deck
            .parts()
            .get(part)
            .and_then(|p| p.node(id))
            .ok_or(TxnError::NoSuchObject(id))?;
        let mut nv = shape.non_visual.clone().ok_or(BridgeError::CannotDelete)?;
        let clean: String = text
            .chars()
            .filter(|c| !c.is_control() || *c == '\n')
            .take(MAX_ALT_TEXT_CHARS)
            .collect();
        let clean = clean.trim();
        let descr = (!clean.is_empty()).then(|| clean.to_owned());
        if nv.descr == descr {
            return Ok(false);
        }
        nv.descr = descr;
        self.typing = None;
        let changed = self.history.apply(
            self.deck.parts_mut(),
            Operation::SetNonVisual {
                node: id,
                non_visual: Some(Box::new(nv)),
            },
        )?;
        Ok(changed)
    }
}
