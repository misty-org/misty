// SPDX-License-Identifier: Apache-2.0

use std::str::FromStr;

use crate::docs::layout::cascade::StyleCascade;
use crate::docs::model::NodeId;
use crate::docs::model::v1::{
    BlockNode, Color, HighlightColor, InlineNode, Paragraph, RgbColor, RunProperties, Shading,
};
use serde::Serialize;
use wasm_bindgen::prelude::*;

use crate::docs::wasm::WasmDocument;

pub const TEXT_FLOOR: f64 = 4.5;
pub const LARGE_TEXT_FLOOR: f64 = 3.0;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ContrastFinding {
    pub node: String,
    pub offset: u32,
    pub text: String,
    pub foreground: String,
    pub background: String,
    pub ratio: f64,
    pub large: bool,
}

fn luminance(color: RgbColor) -> f64 {
    let channel = |value: u8| {
        let v = f64::from(value) / 255.0;
        if v <= 0.039_28 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.0722_f64.mul_add(
        channel(color.b),
        0.2126_f64.mul_add(channel(color.r), 0.7152 * channel(color.g)),
    )
}

#[must_use]
pub fn contrast_ratio(a: RgbColor, b: RgbColor) -> f64 {
    let (la, lb) = (luminance(a), luminance(b));
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

const fn rgb(r: u8, g: u8, b: u8) -> RgbColor {
    RgbColor { r, g, b }
}

const fn highlight_rgb(color: HighlightColor) -> Option<RgbColor> {
    Some(match color {
        HighlightColor::None => return None,
        HighlightColor::Black => rgb(0, 0, 0),
        HighlightColor::Blue => rgb(0, 0, 0xFF),
        HighlightColor::Cyan => rgb(0, 0xFF, 0xFF),
        HighlightColor::DarkBlue => rgb(0, 0, 0x80),
        HighlightColor::DarkCyan => rgb(0, 0x80, 0x80),
        HighlightColor::DarkGray => rgb(0x80, 0x80, 0x80),
        HighlightColor::DarkGreen => rgb(0, 0x80, 0),
        HighlightColor::DarkMagenta => rgb(0x80, 0, 0x80),
        HighlightColor::DarkRed => rgb(0x80, 0, 0),
        HighlightColor::DarkYellow => rgb(0x80, 0x80, 0),
        HighlightColor::Green => rgb(0, 0xFF, 0),
        HighlightColor::LightGray => rgb(0xC0, 0xC0, 0xC0),
        HighlightColor::Magenta => rgb(0xFF, 0, 0xFF),
        HighlightColor::Red => rgb(0xFF, 0, 0),
        HighlightColor::White => rgb(0xFF, 0xFF, 0xFF),
        HighlightColor::Yellow => rgb(0xFF, 0xFF, 0),
    })
}

const fn shading_fill(shading: &Shading) -> Option<RgbColor> {
    shading.fill
}

fn hex(color: RgbColor) -> String {
    format!("{:02X}{:02X}{:02X}", color.r, color.g, color.b)
}

struct Walk<'a> {
    cascade: StyleCascade<'a>,
    page: RgbColor,
    out: Vec<ContrastFinding>,
}

impl Walk<'_> {
    fn blocks(&mut self, blocks: &[BlockNode], cell: Option<RgbColor>) {
        for block in blocks {
            match block {
                BlockNode::Paragraph(paragraph) => self.paragraph(paragraph, cell),
                BlockNode::Table(table) => {
                    for row in &table.rows {
                        for table_cell in &row.cells {
                            let fill = shading_fill(&table_cell.properties.shading).or(cell);
                            self.blocks(&table_cell.blocks, fill);
                        }
                    }
                }
                BlockNode::Sdt(sdt) => self.blocks(&sdt.blocks, cell),
                BlockNode::AltChunk(_) => {}
            }
        }
    }

    fn paragraph(&mut self, paragraph: &Paragraph, cell: Option<RgbColor>) {
        let direct = paragraph.properties.get();
        let style = self.cascade.paragraph_style(direct);
        let resolved = self.cascade.resolve_paragraph(direct);
        let behind = shading_fill(&resolved.shading)
            .or(cell)
            .unwrap_or(self.page);
        let mut offset = 0;
        if let Some(finding) = self.inlines(&paragraph.inlines, style, behind, &mut offset) {
            self.out.push(ContrastFinding {
                node: paragraph.id.to_string(),
                ..finding
            });
        }
    }

    fn inlines(
        &self,
        inlines: &[InlineNode],
        style: Option<crate::docs::model::v1::StyleId>,
        behind: RgbColor,
        offset: &mut u32,
    ) -> Option<ContrastFinding> {
        for inline in inlines {
            let start = *offset;
            match inline {
                InlineNode::Run(run) => {
                    let effective = self.cascade.resolve_run(style, run.properties.get());
                    if let Some(finding) = grade(&effective, behind) {
                        let text: String = run.text.chars().take(40).collect();
                        *offset += crate::docs::edit::inline_text_len(inline);
                        return Some(ContrastFinding {
                            offset: start,
                            text,
                            ..finding
                        });
                    }
                }
                InlineNode::Hyperlink(link) => {
                    if let Some(found) = self.inlines(&link.inlines, style, behind, offset) {
                        return Some(found);
                    }
                    continue;
                }
                InlineNode::Sdt(sdt) => {
                    if let Some(found) = self.inlines(&sdt.inlines, style, behind, offset) {
                        return Some(found);
                    }
                    continue;
                }
                _ => {}
            }
            *offset = start + crate::docs::edit::inline_text_len(inline);
        }
        None
    }
}

fn grade(properties: &RunProperties, behind: RgbColor) -> Option<ContrastFinding> {
    if properties.hidden == Some(true) {
        return None;
    }
    let Some(Color::Rgb(foreground)) = properties.color else {
        return None;
    };
    let background = properties
        .highlight
        .and_then(highlight_rgb)
        .or_else(|| shading_fill(&properties.shading))
        .unwrap_or(behind);
    let size = properties.size_half_points.unwrap_or(22);
    let large = size >= 36 || (properties.bold == Some(true) && size >= 28);
    let ratio = contrast_ratio(foreground, background);
    let floor = if large { LARGE_TEXT_FLOOR } else { TEXT_FLOOR };
    (ratio < floor).then(|| ContrastFinding {
        node: String::new(),
        offset: 0,
        text: String::new(),
        foreground: hex(foreground),
        background: hex(background),
        ratio: (ratio * 100.0).round() / 100.0,
        large,
    })
}

impl WasmDocument {
    pub(crate) fn contrast_findings(&self) -> Vec<ContrastFinding> {
        let mut walk = Walk {
            cascade: StyleCascade::new(self.document.definitions()),
            page: self.document.background().unwrap_or(rgb(0xFF, 0xFF, 0xFF)),
            out: Vec::new(),
        };
        walk.blocks(self.document.body(), None);
        walk.out
    }

    pub(crate) fn first_paragraph_in(&self, node: NodeId) -> Option<NodeId> {
        fn first(blocks: &[BlockNode]) -> Option<NodeId> {
            blocks.iter().find_map(|block| match block {
                BlockNode::Paragraph(paragraph) => Some(paragraph.id),
                BlockNode::Table(table) => table
                    .rows
                    .iter()
                    .flat_map(|row| row.cells.iter())
                    .find_map(|cell| first(&cell.blocks)),
                BlockNode::Sdt(sdt) => first(&sdt.blocks),
                BlockNode::AltChunk(_) => None,
            })
        }
        fn find(blocks: &[BlockNode], node: NodeId) -> Option<NodeId> {
            blocks.iter().find_map(|block| match block {
                BlockNode::Paragraph(paragraph) => (paragraph.id == node).then_some(node),
                BlockNode::Table(table) if table.id == node => first(std::slice::from_ref(block)),
                BlockNode::Table(table) => table
                    .rows
                    .iter()
                    .flat_map(|row| row.cells.iter())
                    .find_map(|cell| find(&cell.blocks, node)),
                BlockNode::Sdt(sdt) if sdt.id == node => first(&sdt.blocks),
                BlockNode::Sdt(sdt) => find(&sdt.blocks, node),
                BlockNode::AltChunk(_) => None,
            })
        }
        find(self.document.body(), node)
    }
}

#[wasm_bindgen]
impl WasmDocument {
    #[wasm_bindgen(js_name = accessibilityContrastFindings)]
    #[must_use]
    pub fn accessibility_contrast_findings(&self) -> String {
        serde_json::to_string(&self.contrast_findings()).unwrap_or_else(|_| "[]".to_owned())
    }

    #[wasm_bindgen(js_name = firstParagraphIn)]
    #[must_use]
    pub fn first_paragraph_in_js(&self, node: &str) -> Option<String> {
        let id = NodeId::from_str(node).ok()?;
        self.first_paragraph_in(id).map(|found| found.to_string())
    }
}
