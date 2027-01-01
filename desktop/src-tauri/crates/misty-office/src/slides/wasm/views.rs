use crate::slides::model::shape::{ObjectId, PlaceholderType};
use crate::slides::transaction::Operation;

use crate::slides::wasm::{BridgeError, Viewer};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OutlineSlide {
    pub part: u32,
    pub title: Option<u32>,
    pub body: Option<u32>,
}

impl Viewer {
    pub fn outline(&self, index: usize) -> Result<OutlineSlide, BridgeError> {
        let part = self.slide_ordinal(index)?;
        let mut out = OutlineSlide {
            part,
            title: None,
            body: None,
        };
        let Some(tree) = self.deck.parts().get(part).and_then(|p| p.shape_tree()) else {
            return Ok(out);
        };
        for node in tree.descendants() {
            let Some(ph) = node.placeholder() else {
                continue;
            };
            if node.text_body.is_none() {
                continue;
            }
            match ph.placeholder_type {
                Some(PlaceholderType::Title | PlaceholderType::CtrTitle) => {
                    out.title.get_or_insert(node.id.node);
                }
                None
                | Some(PlaceholderType::Body | PlaceholderType::SubTitle | PlaceholderType::Obj) => {
                    out.body.get_or_insert(node.id.node);
                }
                _ => {}
            }
        }
        Ok(out)
    }

    pub fn reset_slide(&mut self, index: usize) -> Result<bool, BridgeError> {
        let part = self.slide_ordinal(index)?;
        let Some(tree) = self.deck.parts().get(part).and_then(|p| p.shape_tree()) else {
            return Ok(false);
        };
        let mut ops = Vec::new();
        for node in tree.descendants().filter(|n| n.placeholder().is_some()) {
            if node.transform.is_some() {
                ops.push(Operation::SetTransform {
                    node: node.id,
                    transform: None,
                });
            }
            if node.properties != crate::slides::model::drawing::ShapeProperties::default()
                || node.style.is_some()
            {
                ops.push(Operation::SetLook {
                    node: node.id,
                    properties: Box::new(crate::slides::model::drawing::ShapeProperties::default()),
                    style: None,
                });
            }
        }
        if ops.is_empty() {
            return Ok(false);
        }
        self.edit(Operation::Batch(ops), false)
    }

    pub fn replace_text(&mut self, object: ObjectId, text: &str) -> Result<bool, BridgeError> {
        let length = self.text_length(object)?;
        let mut ops = Vec::with_capacity(2);
        if length > 0 {
            ops.push(Operation::DeleteRange {
                object,
                start: 0,
                end: length,
            });
        }
        if !text.is_empty() {
            ops.push(Operation::InsertText {
                object,
                at: 0,
                text: text.to_owned(),
            });
        }
        if ops.is_empty() {
            return Ok(false);
        }
        self.edit(Operation::Batch(ops), false)
    }
}
