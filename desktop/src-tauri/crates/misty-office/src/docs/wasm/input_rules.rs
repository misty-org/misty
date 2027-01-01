use crate::docs::edit::refused;
use crate::docs::edit::{Operation, Pos, Range as EditRange, paragraph_properties};
use crate::docs::model::NodeId;
use crate::docs::model::v1::NumberingRef;
use wasm_bindgen::prelude::*;

use crate::docs::wasm::{EditResult, HistoryKind, WasmDocument, node_id, to_js};

#[wasm_bindgen]
impl WasmDocument {
    #[wasm_bindgen(js_name = autoFormatList)]
    pub fn auto_format_list(
        &mut self,
        node: &str,
        marker_bytes: u32,
        caret_offset: u32,
        kind: &str,
    ) -> Result<EditResult, JsValue> {
        let nid = node_id(node)?;
        self.auto_format_list_in(nid, marker_bytes, caret_offset, kind == "numbered")
            .map_err(to_js)
    }
}

impl WasmDocument {
    pub(crate) fn auto_format_list_in(
        &mut self,
        nid: NodeId,
        marker_bytes: u32,
        caret_offset: u32,
        numbered: bool,
    ) -> Result<EditResult, String> {
        let refuse = || -> String {
            refused!(
                "autoformat.list-not-here",
                "This paragraph cannot become a list automatically."
            )
            .into()
        };
        if self.track_revisions() {
            return Err(refuse());
        }
        let Some(properties) = paragraph_properties(&self.document, nid) else {
            return Err(refuse());
        };
        if properties.numbering.is_some() {
            return Err(refuse());
        }
        let text = self.paragraph_text(nid);
        let marker = marker_bytes as usize;
        if marker == 0
            || marker > text.len()
            || !text.is_char_boundary(marker)
            || caret_offset < marker_bytes
            || caret_offset as usize > text.len()
        {
            return Err(refuse());
        }
        let last = text[..marker]
            .char_indices()
            .next_back()
            .map_or(0, |(index, _)| index) as u32;
        let mut ops = vec![Operation::DeleteText {
            range: EditRange {
                start: Pos::new(nid, last),
                end: Pos::new(nid, marker_bytes),
            },
        }];
        if last > 0 {
            ops.push(Operation::DeleteText {
                range: EditRange {
                    start: Pos::new(nid, 0),
                    end: Pos::new(nid, last),
                },
            });
        }
        let (instance, mut install) = self.ensure_list(numbered)?;
        ops.append(&mut install);
        let mut list_item = properties;
        list_item.numbering = Some(NumberingRef { instance, level: 0 });
        ops.push(Operation::SetParagraphProperties {
            node: nid,
            properties: Box::new(list_item),
        });
        self.apply_action_caret_as(
            ops,
            Pos::new(nid, caret_offset - marker_bytes),
            HistoryKind::AutoFormat,
        )
    }
}
