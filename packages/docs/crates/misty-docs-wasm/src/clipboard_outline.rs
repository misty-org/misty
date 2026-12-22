//! The block structure of a copied range, for the clipboard's `text/html`
//! flavour (`docs/174` TA-12).
//!
//! [`copy_rich_runs`](crate::WasmDocument::copy_rich_runs) is the run stream a
//! copy carries: formatted text with one `paragraphBreak` marker between
//! consecutive paragraphs. It says nothing about what each paragraph IS, so the
//! visible HTML built from it was a `<p>` per paragraph, and a list, a heading or
//! a table pasted into Word or Google Docs arrived as flat paragraphs.
//!
//! [`copy_block_outline`](crate::WasmDocument::copy_block_outline) answers that
//! question with one entry per paragraph of the SAME range, in the SAME order —
//! the paragraph sequence `copy_rich_runs` walks — so the host zips the two:
//! entry `i` describes the runs between paragraph break `i - 1` and `i`. Each
//! entry carries the paragraph's heading level (the engine's one heading rule,
//! `misty_docs_layout::fold::heading_level`, which the outline panel and the
//! accessibility projection also use), its list kind and level, and the cell of
//! the outermost table it sits in. A nested table flattens into its outer cell:
//! HTML clipboards are read by apps that handle one level reliably, and the text
//! is never lost.
//!
//! # Complexity
//!
//! O(document): one walk for the paragraph sequence (shared with
//! `copy_rich_runs`), one walk recording each paragraph's descriptor in a map,
//! and one map lookup per paragraph in the range. Never on a keystroke path —
//! it runs once per copy, like `copy_rich_runs` itself.

use std::collections::HashMap;

use misty_docs_edit::surface_block_lists;
use misty_docs_layout::cascade::StyleCascade;
use misty_docs_model::NodeId;
use misty_docs_model::v1::{BlockNode, Paragraph};
use wasm_bindgen::prelude::*;

use crate::{WasmDocument, collect_block_text_all_surfaces, parse_range, visit_paragraphs};

/// One paragraph of a copied range. Every field is optional and omitted when
/// absent, so a plain paragraph is `{}`.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct OutlineEntry {
    /// 1-based heading level (`Heading 1` = 1).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) heading: Option<u8>,
    /// The list the paragraph is an item of.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) list: Option<OutlineList>,
    /// The outermost table cell holding the paragraph.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) cell: Option<OutlineCell>,
}

/// A list item's kind and 0-based nesting level.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct OutlineList {
    pub(crate) ordered: bool,
    pub(crate) level: u8,
}

/// A table cell's coordinates. `table` is the table's node id, so two adjacent
/// tables never merge into one.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct OutlineCell {
    pub(crate) table: String,
    pub(crate) row: u32,
    pub(crate) col: u32,
}

#[wasm_bindgen]
impl WasmDocument {
    /// The block structure of a copied range as JSON: one `OutlineEntry` per
    /// paragraph [`copy_rich_runs`](Self::copy_rich_runs) walks for the same
    /// range, in the same order. `"[]"` when either endpoint is unknown. See the
    /// module documentation for how the host zips the two. O(document).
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

    /// The entries for the paragraphs from `a` to `b` (either order), or none
    /// when either is not a paragraph.
    pub(crate) fn block_outline(&self, a: NodeId, b: NodeId) -> Vec<OutlineEntry> {
        // The sequence `copy_rich_runs_inner` walks; sharing it is what keeps
        // entry `i` and paragraph `i` of the run stream the same paragraph.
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

    /// Every paragraph's descriptor, by id, from one walk of every surface.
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

/// Word's built-in heading sizes in half-points, `Heading 1`..`Heading 6`, used
/// only when the document has no heading style of that level to reuse.
const PASTED_HEADING_HALF_POINTS: [u32; 6] = [32, 26, 24, 22, 22, 22];

impl WasmDocument {
    /// The paragraph style a pasted `<hN>` takes (`docs/174` TA-11): the
    /// document's own heading style of that level when it has one (by name,
    /// `Heading N`, case- and space-insensitive — the engine's heading naming
    /// rule), else a new `Heading N` whose creation is pushed onto `install`, so
    /// the caller puts it in the SAME transaction as the paste and one undo
    /// removes both (`147`, ADR-005). A style created earlier in the same paste
    /// is found in `install` and reused, never created twice.
    ///
    /// The created style is Word's shape: outline level `N - 1` (which is what
    /// makes it a heading to the outline, folding and the accessibility tree),
    /// bold, Word's size for the level, kept with the next paragraph.
    ///
    /// **Complexity: O(styles + install)**, bounded by the style registry.
    pub(crate) fn pasted_heading_style(
        &mut self,
        level: u8,
        install: &mut Vec<misty_docs_edit::Operation>,
    ) -> Result<misty_docs_model::v1::StyleId, String> {
        use misty_docs_edit::Operation;
        use misty_docs_layout::fold::heading_level_from_name;
        use misty_docs_model::v1::{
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

/// Visits every paragraph under `blocks` with the outermost table cell holding
/// it. A table's paragraphs — its nested tables' and text boxes' included — all
/// report the outer cell.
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
