//! Alt Text (`PAR-44`, Shape Format > Alt Text and the right-click menu): a shape's
//! description for screen readers, `cNvPr/@descr`, as PowerPoint's Alt Text pane
//! writes it.
//! One `SetNonVisual`, one undo step, on any shape, a group's child too. An empty
//! description removes `@descr`: absent stays absent.

use misty_slides_model::shape::ObjectId;
use misty_slides_transaction::{Operation, TxnError};

use crate::{BridgeError, Viewer};

/// The most characters of alt text kept; the rest are cut, as a pasted essay is not a
/// description. PowerPoint's pane sets no limit it states.
pub const MAX_ALT_TEXT_CHARS: usize = 4096;

impl Viewer {
    /// Shape `node` of slide `index`'s alt text, `@descr`; empty when it has none.
    ///
    /// # Errors
    ///
    /// `SLIDES-TXN-0001` for no such shape.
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

    /// Give shape `node` of slide `index` this alt text: one undo step. Control
    /// characters but line breaks are dropped and the text cut at
    /// `MAX_ALT_TEXT_CHARS`; empty removes it. `false` when nothing changed.
    ///
    /// # Errors
    ///
    /// `SLIDES-TXN-0001` for no such shape; `SLIDES-WSM-0004` for one without `cNvPr`.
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
