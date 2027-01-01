use crate::docs::edit::clone::{CloneReport, clone_inline_with_fresh_ids, node_ids_of_inline};
use crate::docs::edit::refused;
use crate::docs::edit::{Operation, Pos};
use crate::docs::model::NodeId;
use crate::docs::model::v1::InlineNode;
use wasm_bindgen::prelude::*;

use crate::docs::wasm::{
    EditResult, HistoryKind, WasmDocument, node_id_msg, object_anchor_any_surface, to_js,
};

pub(crate) const FLOATS_FREELY: &str = refused!(
    "object.floats-not-in-text",
    "This object floats over the page, so it is placed by dragging it anywhere rather \
     than into the text. Set its wrapping to In line with text to move it with the words."
);

pub(crate) const NOT_DIRECTLY_IN_TEXT: &str = refused!(
    "object.move-in-wrapper",
    "This object is part of a link, a field, a content control or a tracked change, \
     so it cannot be dragged out of it on its own."
);

const TARGET_NOT_TEXT: &str = refused!(
    "object.move-target-not-text",
    "That is not a place in the text an object can be moved to. Drop it between words \
     of a paragraph or a table cell."
);

const TARGET_INSIDE_ITSELF: &str = refused!(
    "object.move-into-itself",
    "A text box cannot be moved into its own text. Drop it outside the box."
);

const TARGET_OTHER_STORY: &str = refused!(
    "object.move-other-story",
    "An object can be moved within the text it is in, but not from the body into a \
     header, footer or note, or back. Drop it in the same part of the document."
);

const TARGET_REFUSED: &str = refused!(
    "object.move-target-refused",
    "An object cannot be put at that exact spot, which is inside a link or a field. \
     Drop it just before or after it."
);

const COPY_UNSUPPORTED: &str = refused!(
    "object.copy-unsupported",
    "A chart, diagram, embedded object or group can be moved in the text but not copied \
     by dragging yet. Drag it without the copy key to move it."
);

const COPY_LOSES_LOOK: &str = refused!(
    "object.copy-loses-look",
    "A copy of this object would lose the theme style or chart data it takes its look \
     from, so it can be moved but not copied by dragging yet."
);

#[wasm_bindgen]
impl WasmDocument {
    #[wasm_bindgen(js_name = moveInlineObject)]
    pub fn move_inline_object(
        &mut self,
        node: &str,
        target_node: &str,
        target_offset: u32,
        copy: bool,
    ) -> Result<EditResult, JsValue> {
        self.move_inline_object_inner(node, target_node, target_offset, copy)
            .map_err(to_js)
    }
}

impl WasmDocument {
    pub(crate) fn move_inline_object_inner(
        &mut self,
        node: &str,
        target_node: &str,
        target_offset: u32,
        copy: bool,
    ) -> Result<EditResult, String> {
        let object = node_id_msg(node)?;
        let target = node_id_msg(target_node)?;
        let Some(home) = crate::docs::edit::inline_object_position(&self.document, object) else {
            return Err(self.not_in_text_reason(object).to_owned());
        };
        if floats(home.node) {
            return Err(FLOATS_FREELY.to_owned());
        }
        let (home_paragraph, home_offset) = (home.paragraph, home.offset);
        let carried = home.node.clone();
        if home_paragraph == target && home_offset == target_offset {
            return Ok(EditResult {
                node: target.to_string(),
                offset: target_offset,
                revision: self.revision,
                page_count: self.page_count(),
                dirty: Vec::new(),
                paste_loss: Vec::new(),
                placed_object: String::new(),
                anchor: None,
            });
        }
        let target_surface = crate::docs::edit::surface_of(&self.document, target)
            .filter(|_| crate::docs::edit::find_paragraph_any(&self.document, target).is_some())
            .ok_or_else(|| TARGET_NOT_TEXT.to_owned())?;
        if crate::docs::edit::surface_of(&self.document, home_paragraph) != Some(target_surface) {
            return Err(TARGET_OTHER_STORY.to_owned());
        }
        if node_ids_of_inline(&carried).contains(&target) {
            return Err(TARGET_INSIDE_ITSELF.to_owned());
        }
        let at = Pos::new(target, target_offset);
        let mut report = CloneReport::default();
        let (operations, placed, kind) = if copy {
            let duplicate = self.copy_for_drop(&carried, &mut report)?;
            let placed = duplicate.id();
            (
                vec![Operation::InsertInlineObject {
                    at,
                    node: Box::new(duplicate),
                }],
                Some(placed),
                HistoryKind::ObjectCopy,
            )
        } else {
            (
                vec![
                    Operation::RemoveInlineObject { object },
                    Operation::InsertInlineObject {
                        at,
                        node: Box::new(carried),
                    },
                ],
                None,
                HistoryKind::ObjectMove,
            )
        };
        let mut result = self
            .apply_action_caret_as(operations, at, kind)
            .map_err(|error| {
                if error.starts_with(crate::docs::edit::refusal::MARKER) {
                    error
                } else {
                    TARGET_REFUSED.to_owned()
                }
            })?;
        result.placed_object = placed.map(|id| id.to_string()).unwrap_or_default();
        result.paste_loss = report.kinds().into_iter().map(str::to_owned).collect();
        Ok(result)
    }

    fn not_in_text_reason(&self, object: NodeId) -> &'static str {
        if object_anchor_any_surface(&self.document, object).is_some() {
            FLOATS_FREELY
        } else {
            NOT_DIRECTLY_IN_TEXT
        }
    }

    fn copy_for_drop(
        &mut self,
        original: &InlineNode,
        report: &mut CloneReport,
    ) -> Result<InlineNode, String> {
        if !matches!(original, InlineNode::Drawing(_) | InlineNode::TextBox(_)) {
            return Err(COPY_UNSUPPORTED.to_owned());
        }
        let ids = node_ids_of_inline(original);
        let definitions = self.document.definitions();
        let keyed_look = ids
            .iter()
            .any(|id| definitions.shape_styles.contains_key(id))
            || definitions
                .charts
                .iter()
                .any(|(_, chart)| ids.contains(&chart.object));
        if keyed_look {
            return Err(COPY_LOSES_LOOK.to_owned());
        }
        clone_inline_with_fresh_ids(original, &mut self.edit_ids, report)
            .ok_or_else(|| "id space exhausted".to_owned())
    }
}

fn floats(node: &InlineNode) -> bool {
    match node {
        InlineNode::AnchoredDrawing(_) => true,
        InlineNode::TextBox(text_box) => text_box.anchor.is_some(),
        InlineNode::Group(group) => group.anchor.is_some(),
        _ => false,
    }
}

#[cfg(test)]
#[path = "inline_move_tests.rs"]
mod tests;
