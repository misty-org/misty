use std::str::FromStr;

use crate::docs::command::notes::{self as lowering, NoteConversion, NoteScope};
use crate::docs::edit::{Pos, inline_text_len};
use crate::docs::model::NodeId;
use crate::docs::model::v1::{
    BlockNode, InlineNode, NoteKind, NoteNumberRestart, NotePosition, NoteProperties, NumberFormat,
    ReviewProjection,
};
use serde::Serialize;
use wasm_bindgen::prelude::*;

use crate::docs::wasm::{EditResult, HistoryKind, WasmDocument, body_section_of, to_js};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct NoteSettingsJson {
    position: NotePosition,
    number_format: NumberFormat,
    start: i32,
    restart: NoteNumberRestart,
    sections: usize,
}

fn kind_of(token: &str) -> Result<NoteKind, String> {
    match token {
        "footnote" => Ok(NoteKind::Footnote),
        "endnote" => Ok(NoteKind::Endnote),
        _ => Err(format!("\u{201c}{token}\u{201d} isn't a kind of note.")),
    }
}

const fn kind_token(kind: NoteKind) -> &'static str {
    match kind {
        NoteKind::Footnote => "footnote",
        NoteKind::Endnote => "endnote",
    }
}

const fn position_applies(kind: NoteKind, position: NotePosition) -> bool {
    matches!(
        (kind, position),
        (
            NoteKind::Footnote,
            NotePosition::PageBottom | NotePosition::BeneathText
        ) | (
            NoteKind::Endnote,
            NotePosition::SectionEnd | NotePosition::DocumentEnd
        )
    )
}

fn resolve(
    own: Option<&NoteProperties>,
    defaults: &NoteProperties,
    kind: NoteKind,
) -> NoteSettingsJson {
    let layers = || own.into_iter().chain(std::iter::once(defaults));
    NoteSettingsJson {
        position: layers()
            .find_map(|props| {
                props
                    .position
                    .filter(|position| position_applies(kind, *position))
            })
            .unwrap_or(match kind {
                NoteKind::Footnote => NotePosition::PageBottom,
                NoteKind::Endnote => NotePosition::DocumentEnd,
            }),
        number_format: layers()
            .find_map(|props| props.number_format.clone())
            .unwrap_or(NumberFormat::Decimal),
        start: layers().find_map(|props| props.number_start).unwrap_or(1),
        restart: layers()
            .find_map(|props| props.number_restart)
            .unwrap_or(NoteNumberRestart::Continuous),
        sections: 0,
    }
}

fn references(blocks: &[BlockNode], out: &mut Vec<(NoteKind, NodeId, u32)>) {
    fn inlines(
        items: &[InlineNode],
        paragraph: NodeId,
        offset: &mut u32,
        out: &mut Vec<(NoteKind, NodeId, u32)>,
    ) {
        for inline in items {
            match inline {
                InlineNode::NoteReference(reference) => {
                    out.push((reference.kind, paragraph, *offset))
                }
                InlineNode::Hyperlink(link) => inlines(&link.inlines, paragraph, offset, out),
                InlineNode::Sdt(sdt) => inlines(&sdt.inlines, paragraph, offset, out),
                InlineNode::Revision(revision)
                    if revision
                        .kind
                        .contributes_to(ReviewProjection::FinalWithMarkup) =>
                {
                    inlines(&revision.inlines, paragraph, offset, out);
                }
                other => *offset += inline_text_len(other),
            }
        }
    }
    for block in blocks {
        match block {
            BlockNode::Paragraph(paragraph) => {
                inlines(&paragraph.inlines, paragraph.id, &mut 0, out)
            }
            BlockNode::Table(table) => {
                for row in &table.rows {
                    for cell in &row.cells {
                        references(&cell.blocks, out);
                    }
                }
            }
            BlockNode::Sdt(sdt) => references(&sdt.blocks, out),
            BlockNode::AltChunk(_) => {}
        }
    }
}

fn paragraphs(blocks: &[BlockNode], out: &mut Vec<NodeId>) {
    for block in blocks {
        match block {
            BlockNode::Paragraph(paragraph) => out.push(paragraph.id),
            BlockNode::Table(table) => {
                for row in &table.rows {
                    for cell in &row.cells {
                        paragraphs(&cell.blocks, out);
                    }
                }
            }
            BlockNode::Sdt(sdt) => paragraphs(&sdt.blocks, out),
            BlockNode::AltChunk(_) => {}
        }
    }
}

fn parse_node(node: &str) -> Result<NodeId, String> {
    NodeId::from_str(node).map_err(|_| "invalid node id".to_owned())
}

#[wasm_bindgen]
impl WasmDocument {
    #[wasm_bindgen(js_name = noteSettings)]
    pub fn note_settings(&self, kind: &str, node: &str) -> Result<String, JsValue> {
        self.note_settings_inner(kind, node).map_err(to_js)
    }

    #[wasm_bindgen(js_name = setNoteSettings)]
    pub fn set_note_settings(
        &mut self,
        kind: &str,
        node: &str,
        scope: &str,
        properties_json: &str,
    ) -> Result<EditResult, JsValue> {
        self.set_note_settings_inner(kind, node, scope, properties_json)
            .map_err(to_js)
    }

    #[wasm_bindgen(js_name = adjacentNote)]
    pub fn adjacent_note(
        &self,
        kind: &str,
        node: &str,
        offset: u32,
        forward: bool,
    ) -> Result<String, JsValue> {
        self.adjacent_note_inner(kind, node, offset, forward)
            .map_err(to_js)
    }

    #[wasm_bindgen(js_name = convertNotes)]
    pub fn convert_notes(
        &mut self,
        conversion: &str,
        start_node: Option<String>,
        start_offset: u32,
        end_node: Option<String>,
        end_offset: u32,
    ) -> Result<EditResult, JsValue> {
        self.convert_notes_inner(
            conversion,
            start_node.as_deref(),
            start_offset,
            end_node.as_deref(),
            end_offset,
        )
        .map_err(to_js)
    }
}

impl WasmDocument {
    pub(crate) fn note_settings_inner(&self, kind: &str, node: &str) -> Result<String, String> {
        let kind = kind_of(kind)?;
        let definitions = self.document.definitions();
        let section = NodeId::from_str(node)
            .ok()
            .and_then(|paragraph| body_section_of(&self.document, paragraph))
            .and_then(|id| definitions.sections.iter().find(|section| section.id == id))
            .or_else(|| definitions.sections.last());
        let own = section.map(|section| match kind {
            NoteKind::Footnote => &section.footnote_props,
            NoteKind::Endnote => &section.endnote_props,
        });
        let defaults = match kind {
            NoteKind::Footnote => &definitions.settings.footnote_props,
            NoteKind::Endnote => &definitions.settings.endnote_props,
        };
        let mut resolved = resolve(own, defaults, kind);
        resolved.sections = definitions.sections.len();
        serde_json::to_string(&resolved).map_err(|error| error.to_string())
    }

    pub(crate) fn set_note_settings_inner(
        &mut self,
        kind: &str,
        node: &str,
        scope: &str,
        properties_json: &str,
    ) -> Result<EditResult, String> {
        let kind = kind_of(kind)?;
        let properties: NoteProperties = serde_json::from_str(properties_json)
            .map_err(|error| format!("note options: {error}"))?;
        if let Some(position) = properties.position
            && !position_applies(kind, position)
        {
            return Err(format!("A {} can't be placed there.", kind_token(kind)));
        }
        let scope = match scope {
            "document" => NoteScope::Document,
            "section" => {
                let paragraph = parse_node(node)?;
                let section = body_section_of(&self.document, paragraph).or_else(|| {
                    self.document
                        .definitions()
                        .sections
                        .last()
                        .map(|section| section.id)
                });
                match section {
                    Some(section) => NoteScope::Section(section),
                    None => NoteScope::Document,
                }
            }
            other => return Err(format!("\u{201c}{other}\u{201d} isn't a scope.")),
        };
        let ops = lowering::set_note_properties(&self.document, scope, kind, &properties);
        self.apply_action_as(ops, HistoryKind::PageSetup)
    }

    pub(crate) fn adjacent_note_inner(
        &self,
        kind: &str,
        node: &str,
        offset: u32,
        forward: bool,
    ) -> Result<String, String> {
        let kind = kind_of(kind)?;
        let mut order = Vec::new();
        paragraphs(self.document.body(), &mut order);
        let index = |paragraph: NodeId| order.iter().position(|candidate| *candidate == paragraph);
        let caret = NodeId::from_str(node)
            .ok()
            .and_then(index)
            .map(|at| (at, offset));
        let mut found = Vec::new();
        references(self.document.body(), &mut found);
        let candidates = found
            .into_iter()
            .filter(|(candidate, _, _)| *candidate == kind)
            .filter_map(|(_, paragraph, at)| {
                index(paragraph).map(|order| ((order, at), paragraph, at))
            });
        let hit = if forward {
            candidates
                .filter(|(key, _, _)| caret.is_none_or(|caret| *key > caret))
                .min_by_key(|(key, _, _)| *key)
        } else {
            candidates
                .filter(|(key, _, _)| caret.is_none_or(|caret| *key < caret))
                .max_by_key(|(key, _, _)| *key)
        };
        Ok(match hit {
            Some((_, paragraph, at)) => format!("{{\"node\":\"{paragraph}\",\"offset\":{at}}}"),
            None => "null".to_owned(),
        })
    }

    pub(crate) fn convert_notes_inner(
        &mut self,
        conversion: &str,
        start_node: Option<&str>,
        start_offset: u32,
        end_node: Option<&str>,
        end_offset: u32,
    ) -> Result<EditResult, String> {
        let conversion = match conversion {
            "footnotesToEndnotes" => NoteConversion::FootnotesToEndnotes,
            "endnotesToFootnotes" => NoteConversion::EndnotesToFootnotes,
            "swap" => NoteConversion::Swap,
            other => return Err(format!("\u{201c}{other}\u{201d} isn't a note conversion.")),
        };
        let range = match (start_node, end_node) {
            (Some(start), Some(end)) => Some((
                (parse_node(start)?, start_offset),
                (parse_node(end)?, end_offset),
            )),
            _ => None,
        };
        let ids = &mut self.edit_ids;
        let edit = lowering::convert_notes(&self.document, conversion, range, &mut || {
            ids.next_id().ok()
        })?;
        if edit.operations.is_empty() {
            return Err(crate::docs::edit::refusal::marked(
                "notes.nothing-to-convert",
                "There are no notes of that kind to convert here.",
            ));
        }
        let caret = edit
            .operations
            .iter()
            .find_map(|op| match op {
                crate::docs::edit::Operation::InsertNote { at, .. } => Some(*at),
                _ => None,
            })
            .unwrap_or_else(|| Pos::new(self.document.id(), 0));
        self.apply_action_caret_as(edit.operations, caret, HistoryKind::NoteChange)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use crate::docs::export::write_document;
    use crate::docs::model::NodeId;
    use crate::docs::model::v1::{
        BlockNode, Definitions, Document, InlineNode, Note, NoteId, NoteKind, NoteReference,
        Paragraph, ParagraphProperties, Run, RunProperties,
    };

    use crate::docs::wasm::open_document;

    fn id(n: u64) -> NodeId {
        NodeId::from_parts(n, 178).unwrap()
    }

    fn run(n: u64, text: &str) -> InlineNode {
        InlineNode::Run(Run {
            id: id(n),
            properties: RunProperties::default().into(),
            text: text.to_owned(),
        })
    }

    fn note(n: u64, text: &str) -> Note {
        Note {
            blocks: vec![BlockNode::Paragraph(Paragraph {
                id: id(n),
                properties: ParagraphProperties::default().into(),
                inlines: vec![run(n + 1, text)],
            })],
        }
    }

    fn imported() -> crate::docs::wasm::WasmDocument {
        imported_with(false)
    }

    fn imported_with(section: bool) -> crate::docs::wasm::WasmDocument {
        let mut definitions = Definitions::default();
        if section {
            definitions
                .sections
                .push(crate::docs::wasm::tests::sections_boundary(
                    970,
                    (12_240, 15_840),
                    1_440,
                    Vec::new(),
                    Vec::new(),
                    false,
                ));
        }
        definitions
            .footnotes
            .insert(NoteId::new(id(50)), note(500, "first"));
        definitions
            .footnotes
            .insert(NoteId::new(id(51)), note(510, "third"));
        definitions
            .endnotes
            .insert(NoteId::new(id(60)), note(600, "second"));
        let reference = |n: u64, kind, note: u64| {
            InlineNode::NoteReference(NoteReference {
                id: id(n),
                kind,
                note: NoteId::new(id(note)),
            })
        };
        let document = Document::new(
            id(1),
            vec![BlockNode::Paragraph(Paragraph {
                id: id(10),
                properties: ParagraphProperties::default().into(),
                inlines: vec![
                    run(11, "Alpha"),
                    reference(12, NoteKind::Footnote, 50),
                    run(13, " Beta"),
                    reference(14, NoteKind::Endnote, 60),
                    run(15, " Gamma"),
                    reference(16, NoteKind::Footnote, 51),
                ],
            })],
            definitions,
        )
        .expect("valid");
        open_document(&write_document(&document, &BTreeMap::new()).expect("writes"))
            .expect("reopens")
    }

    fn first_paragraph(document: &crate::docs::wasm::WasmDocument) -> String {
        match &document.document.body()[0] {
            BlockNode::Paragraph(paragraph) => paragraph.id.to_string(),
            _ => panic!("a paragraph"),
        }
    }

    #[test]
    fn note_options_apply_to_an_imported_document_as_one_step() {
        let mut document = imported_with(true);
        let node = first_paragraph(&document);
        let before: serde_json::Value =
            serde_json::from_str(&document.note_settings_inner("footnote", &node).unwrap())
                .unwrap();
        assert_eq!(before["numberFormat"], "decimal");
        assert_eq!(before["position"], "pageBottom");
        document
            .set_note_settings_inner(
                "footnote",
                &node,
                "section",
                r#"{"numberFormat":"lowerRoman","numberStart":3,"numberRestart":"eachPage"}"#,
            )
            .expect("applies");
        let after: serde_json::Value =
            serde_json::from_str(&document.note_settings_inner("footnote", &node).unwrap())
                .unwrap();
        assert_eq!(after["numberFormat"], "lowerRoman");
        assert_eq!(after["start"], 3);
        assert_eq!(after["restart"], "eachPage");
        assert_eq!(
            document
                .document
                .definitions()
                .settings
                .footnote_props
                .number_format,
            None,
            "This section leaves the document default untouched"
        );
        assert!(
            document
                .set_note_settings_inner(
                    "footnote",
                    &node,
                    "section",
                    r#"{"position":"documentEnd"}"#
                )
                .is_err(),
            "a footnote cannot go at the end of the document"
        );
        document.undo_inner().expect("undo");
        let undone: serde_json::Value =
            serde_json::from_str(&document.note_settings_inner("footnote", &node).unwrap())
                .unwrap();
        assert_eq!(undone["numberFormat"], "decimal", "one step undoes it");
    }

    #[test]
    fn next_and_previous_footnote_walk_in_document_order() {
        let document = imported();
        let node = first_paragraph(&document);
        let at = |json: String| -> Option<u32> {
            let value: serde_json::Value = serde_json::from_str(&json).unwrap();
            value
                .get("offset")
                .and_then(serde_json::Value::as_u64)
                .map(|n| n as u32)
        };
        assert_eq!(
            at(document
                .adjacent_note_inner("footnote", &node, 0, true)
                .unwrap()),
            Some(5)
        );
        assert_eq!(
            at(document
                .adjacent_note_inner("footnote", &node, 5, true)
                .unwrap()),
            Some(16)
        );
        assert_eq!(
            at(document
                .adjacent_note_inner("footnote", &node, 16, true)
                .unwrap()),
            None
        );
        assert_eq!(
            at(document
                .adjacent_note_inner("footnote", &node, 16, false)
                .unwrap()),
            Some(5)
        );
        assert_eq!(
            at(document
                .adjacent_note_inner("endnote", &node, 0, true)
                .unwrap()),
            Some(10)
        );
    }
}
