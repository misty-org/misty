use std::collections::HashMap;

use crate::docs::edit::surface_block_lists;
use crate::docs::layout::cascade::StyleCascade;
use crate::docs::model::NodeId;
use crate::docs::model::v1::{BlockNode, Paragraph};
use wasm_bindgen::prelude::*;

use crate::docs::wasm::{
    WasmDocument, collect_block_text_all_surfaces, parse_range, visit_paragraphs,
};

#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct OutlineEntry {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) heading: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) list: Option<OutlineList>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) cell: Option<OutlineCell>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct OutlineList {
    pub(crate) ordered: bool,
    pub(crate) level: u8,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct OutlineCell {
    pub(crate) table: String,
    pub(crate) row: u32,
    pub(crate) col: u32,
}

#[wasm_bindgen]
impl WasmDocument {
    #[wasm_bindgen(js_name = copyBlockOutline)]
    #[must_use]
    pub fn copy_block_outline(
        &self,
        start_node: &str,
        start_offset: u32,
        end_node: &str,
        end_offset: u32,
    ) -> String {
        let Some(range) = parse_range(start_node, start_offset, end_node, end_offset) else {
            return "[]".to_owned();
        };
        serde_json::to_string(&self.block_outline(range.start.node, range.end.node))
            .unwrap_or_else(|_| "[]".to_owned())
    }

    pub(crate) fn block_outline(&self, a: NodeId, b: NodeId) -> Vec<OutlineEntry> {
        let mut nodes: Vec<(NodeId, String)> = Vec::new();
        collect_block_text_all_surfaces(&self.document, &mut nodes);
        let (Some(si), Some(ei)) = (
            nodes.iter().position(|(id, _)| *id == a),
            nodes.iter().position(|(id, _)| *id == b),
        ) else {
            return Vec::new();
        };
        let (lo, hi) = (si.min(ei), si.max(ei));
        let described = self.describe_paragraphs();
        nodes[lo..=hi]
            .iter()
            .map(|(id, _)| described.get(id).cloned().unwrap_or_default())
            .collect()
    }

    fn describe_paragraphs(&self) -> HashMap<NodeId, OutlineEntry> {
        let cascade = StyleCascade::new(self.document.definitions());
        let mut out = HashMap::new();
        let mut describe = |paragraph: &Paragraph, cell: Option<OutlineCell>| {
            let heading = self.heading_level_of(paragraph.properties.get(), &cascade);
            let list = paragraph
                .properties
                .numbering
                .as_ref()
                .map(|reference| OutlineList {
                    ordered: self.numbering_ordered(reference),
                    level: reference.level,
                });
            out.insert(
                paragraph.id,
                OutlineEntry {
                    heading,
                    list,
                    cell,
                },
            );
        };
        for blocks in surface_block_lists(&self.document) {
            walk(blocks, &mut describe);
        }
        out
    }
}

const PASTED_HEADING_HALF_POINTS: [u32; 6] = [32, 26, 24, 22, 22, 22];

impl WasmDocument {
    pub(crate) fn pasted_heading_style(
        &mut self,
        level: u8,
        install: &mut Vec<crate::docs::edit::Operation>,
    ) -> Result<crate::docs::model::v1::StyleId, String> {
        use crate::docs::edit::Operation;
        use crate::docs::layout::fold::heading_level_from_name;
        use crate::docs::model::v1::{
            ParagraphProperties, RunProperties, Spacing, Style, StyleId, StyleKind,
        };
        let level = level.clamp(1, 6);
        let is_heading = |style: &Style| {
            style.kind == StyleKind::Paragraph
                && style
                    .name
                    .as_deref()
                    .is_some_and(|name| name.trim().to_ascii_lowercase().starts_with("heading"))
                && heading_level_from_name(style.name.as_deref()) == Some(level)
        };
        if let Some(id) = self
            .document
            .definitions()
            .styles
            .iter()
            .find(|(_, style)| is_heading(style))
            .map(|(id, _)| *id)
        {
            return Ok(id);
        }
        if let Some(id) = install.iter().find_map(|op| match op {
            Operation::SetStyleDefinition {
                id,
                style: Some(style),
            } if is_heading(style) => Some(*id),
            _ => None,
        }) {
            return Ok(id);
        }
        let based_on = self
            .document
            .definitions()
            .styles
            .iter()
            .find(|(_, style)| style.kind == StyleKind::Paragraph && style.is_default)
            .map(|(id, _)| *id);
        let id = StyleId::new(
            self.edit_ids
                .next_id()
                .map_err(|_| "id space exhausted".to_owned())?,
        );
        let style = Style {
            kind: StyleKind::Paragraph,
            is_default: false,
            name: Some(format!("Heading {level}")),
            aliases: None,
            based_on,
            next: based_on,
            link: None,
            hidden: false,
            ui_priority: Some(9),
            semi_hidden: false,
            unhide_when_used: true,
            q_format: true,
            locked: false,
            paragraph: Some(ParagraphProperties {
                outline_level: Some(level - 1),
                keep_next: Some(true),
                spacing: Some(Spacing {
                    before_twips: Some(240),
                    after_twips: Some(80),
                    ..Spacing::default()
                }),
                ..ParagraphProperties::default()
            }),
            run: Some(RunProperties {
                bold: Some(true),
                size_half_points: Some(PASTED_HEADING_HALF_POINTS[usize::from(level - 1)]),
                ..RunProperties::default()
            }),
            table: None,
            table_row: None,
            table_cell: None,
            conditional: Vec::new(),
            custom_style: false,
        };
        install.push(Operation::SetStyleDefinition {
            id,
            style: Some(Box::new(style)),
        });
        Ok(id)
    }
}

fn walk(blocks: &[BlockNode], describe: &mut impl FnMut(&Paragraph, Option<OutlineCell>)) {
    for block in blocks {
        match block {
            BlockNode::Table(table) => {
                let id = table.id.to_string();
                for (row, cells) in table.rows.iter().enumerate() {
                    for (col, cell) in cells.cells.iter().enumerate() {
                        let here = OutlineCell {
                            table: id.clone(),
                            row: u32::try_from(row).unwrap_or(u32::MAX),
                            col: u32::try_from(col).unwrap_or(u32::MAX),
                        };
                        visit_paragraphs(&cell.blocks, &mut |paragraph| {
                            describe(paragraph, Some(here.clone()));
                        });
                    }
                }
            }
            BlockNode::Sdt(sdt) => walk(&sdt.blocks, describe),
            other => visit_paragraphs(std::slice::from_ref(other), &mut |paragraph| {
                describe(paragraph, None);
            }),
        }
    }
}
