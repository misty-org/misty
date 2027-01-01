// SPDX-License-Identifier: Apache-2.0

use crate::docs::edit::CommonField;
use crate::docs::edit::table_structure::MintId;
use crate::docs::edit::{Operation, Pos, RunningRegion};
use crate::docs::model::NodeId;
use crate::docs::model::v1::PageBorders;
use crate::docs::model::v1::{Alignment, InlineNode};
use crate::docs::model::v1::{
    BlockNode, Document, FontName, HeaderFooterId, HeaderFooterKind, HeaderFooterRef,
    LineNumbering, NumberFormat, PageMargins, PageNumbering, PageOrientation, PageSize,
    PageVerticalAlignment, Paragraph, ParagraphProperties, Rgba, SectionBoundary, SectionColumns,
    SectionId, Watermark, WatermarkContent, WatermarkLayout, WatermarkText,
};
use crate::docs::model::v1::{Run, RunProperties};

fn next(ids: MintId<'_>) -> Result<NodeId, String> {
    ids().ok_or_else(|| "id space exhausted".to_owned())
}

#[must_use]
pub fn single_column() -> SectionColumns {
    SectionColumns {
        count: 1,
        space_twips: None,
        separator: None,
        equal_width: None,
        columns: Vec::new(),
    }
}

#[must_use]
pub fn section_at(document: &Document, ordinal: usize) -> Option<&SectionBoundary> {
    document.definitions().sections.get(ordinal)
}

#[must_use]
pub fn boundary(document: &Document, section: SectionId) -> Option<&SectionBoundary> {
    document
        .definitions()
        .sections
        .iter()
        .find(|candidate| candidate.id == section)
}

#[must_use]
pub fn set_geometry(
    document: &Document,
    section: SectionId,
    page_size: PageSize,
    page_margins: PageMargins,
    orientation: Option<PageOrientation>,
    columns: Option<SectionColumns>,
) -> Vec<Operation> {
    let columns = columns.unwrap_or_else(|| {
        boundary(document, section).map_or_else(single_column, |found| found.columns.clone())
    });
    vec![Operation::SetSectionGeometry {
        section,
        page_size,
        page_margins,
        orientation,
        columns,
    }]
}

#[must_use]
pub fn set_line_numbering(section: SectionId, line_numbering: LineNumbering) -> Vec<Operation> {
    vec![Operation::SetSectionLineNumbering {
        section,
        line_numbering,
    }]
}

#[must_use]
pub fn set_page_borders(sections: &[SectionId], page_borders: &PageBorders) -> Vec<Operation> {
    sections
        .iter()
        .map(|&section| Operation::SetSectionPageBorders {
            section,
            page_borders: Box::new(page_borders.clone()),
        })
        .collect()
}

#[must_use]
pub fn set_section_layout(
    section: SectionId,
    page_number_format: Option<NumberFormat>,
    page_number_start: Option<i32>,
    vertical_alignment: Option<PageVerticalAlignment>,
) -> Vec<Operation> {
    vec![
        Operation::SetSectionPageNumbering {
            section,
            page_numbering: PageNumbering {
                format: page_number_format,
                start: page_number_start,
            },
        },
        Operation::SetSectionVerticalAlignment {
            section,
            vertical_alignment,
        },
    ]
}

#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn text_watermark(
    text: String,
    font: Option<&str>,
    size_half_points: Option<u32>,
    color: Rgba,
    bold: bool,
    italic: bool,
    layout: WatermarkLayout,
    semi_transparent: bool,
) -> Watermark {
    Watermark {
        content: WatermarkContent::Text(WatermarkText {
            text,
            font: font.filter(|name| !name.is_empty()).map(|name| FontName {
                name: name.to_owned(),
            }),
            size_half_points,
            color,
            bold,
            italic,
            shape_box: None,
        }),
        layout,
        semi_transparent,
    }
}

#[must_use]
pub fn set_watermark(document: &Document, watermark: Option<Box<Watermark>>) -> Vec<Operation> {
    document
        .definitions()
        .sections
        .iter()
        .map(|candidate| Operation::SetSectionWatermark {
            section: candidate.id,
            watermark: watermark.clone(),
        })
        .collect()
}

#[must_use]
pub fn set_title_page(section: SectionId, enabled: bool) -> Vec<Operation> {
    vec![Operation::SetSectionTitlePage {
        section,
        title_page: Some(enabled),
    }]
}

#[must_use]
pub fn set_even_and_odd(enabled: bool) -> Vec<Operation> {
    vec![Operation::SetEvenAndOddHeaders { enabled }]
}

fn references(boundary: &SectionBoundary, region: RunningRegion) -> &[HeaderFooterRef] {
    match region {
        RunningRegion::Header => &boundary.headers,
        RunningRegion::Footer => &boundary.footers,
    }
}

#[derive(Clone, Debug)]
pub struct RunningEdit {
    pub operations: Vec<Operation>,
    pub caret: Pos,
}

pub fn create_running_content(
    section: SectionId,
    region: RunningRegion,
    kind: HeaderFooterKind,
    ids: MintId<'_>,
) -> Result<RunningEdit, String> {
    let body = HeaderFooterId::new(next(ids)?);
    let paragraph = next(ids)?;
    Ok(RunningEdit {
        operations: vec![
            Operation::CreateHeaderFooterBody {
                region,
                id: body,
                blocks: vec![BlockNode::Paragraph(Paragraph {
                    id: paragraph,
                    properties: ParagraphProperties::default().into(),
                    inlines: Vec::new(),
                })],
            },
            Operation::SetSectionRunningRef {
                section,
                region,
                kind,
                reference: Some(body),
            },
        ],
        caret: Pos::new(paragraph, 0),
    })
}

#[must_use]
pub fn effective_reference(
    document: &Document,
    ordinal: usize,
    region: RunningRegion,
    kind: HeaderFooterKind,
) -> Option<HeaderFooterId> {
    document
        .definitions()
        .sections
        .iter()
        .take(ordinal.saturating_add(1))
        .filter_map(|boundary| {
            references(boundary, region)
                .iter()
                .find(|reference| reference.kind == kind)
                .map(|reference| reference.reference)
        })
        .next_back()
}

#[must_use]
pub fn is_linked_to_previous(
    document: &Document,
    ordinal: usize,
    region: RunningRegion,
    kind: HeaderFooterKind,
) -> Option<bool> {
    if ordinal == 0 {
        return None;
    }
    let boundary = section_at(document, ordinal)?;
    Some(
        !references(boundary, region)
            .iter()
            .any(|reference| reference.kind == kind),
    )
}

fn body_blocks(
    document: &Document,
    region: RunningRegion,
    id: HeaderFooterId,
) -> Option<&[BlockNode]> {
    let definitions = document.definitions();
    match region {
        RunningRegion::Header => definitions.headers.get(&id),
        RunningRegion::Footer => definitions.footers.get(&id),
    }
    .map(|body| body.blocks.as_slice())
}

#[must_use]
pub fn shown_blocks(
    document: &Document,
    ordinal: usize,
    region: RunningRegion,
    kind: HeaderFooterKind,
) -> Option<&[BlockNode]> {
    body_blocks(
        document,
        region,
        effective_reference(document, ordinal, region, kind)?,
    )
}

fn empty_paragraph(id: NodeId) -> BlockNode {
    BlockNode::Paragraph(Paragraph {
        id,
        properties: ParagraphProperties::default().into(),
        inlines: Vec::new(),
    })
}

struct Minter<'a, 'b>(&'a mut (dyn FnMut() -> Option<NodeId> + 'b));

impl crate::docs::edit::RunIds for Minter<'_, '_> {
    fn next(&mut self) -> Option<NodeId> {
        (self.0)()
    }
}

#[must_use]
pub fn paragraph_order(blocks: &[BlockNode]) -> Vec<NodeId> {
    fn walk(blocks: &[BlockNode], out: &mut Vec<NodeId>) {
        for block in blocks {
            match block {
                BlockNode::Paragraph(paragraph) => out.push(paragraph.id),
                BlockNode::Table(table) => {
                    for row in &table.rows {
                        for cell in &row.cells {
                            walk(&cell.blocks, out);
                        }
                    }
                }
                BlockNode::Sdt(sdt) => walk(&sdt.blocks, out),
                BlockNode::AltChunk(_) => {}
            }
        }
    }
    let mut out = Vec::new();
    walk(blocks, &mut out);
    out
}

#[derive(Clone, Debug, Default)]
pub struct RunningLink {
    pub operations: Vec<Operation>,
    pub loss: crate::docs::edit::clone::CloneReport,
    pub paragraphs: Vec<(NodeId, NodeId)>,
}

pub fn set_linked_to_previous(
    document: &Document,
    ordinal: usize,
    region: RunningRegion,
    kind: HeaderFooterKind,
    linked: bool,
    ids: MintId<'_>,
) -> Result<RunningLink, String> {
    let boundary =
        section_at(document, ordinal).ok_or_else(|| format!("there is no section {ordinal}"))?;
    let Some(now_linked) = is_linked_to_previous(document, ordinal, region, kind) else {
        return Err("the first section has no previous section to link to".to_owned());
    };
    if now_linked == linked {
        return Ok(RunningLink::default());
    }
    let section = boundary.id;
    let before = shown_blocks(document, ordinal, region, kind).unwrap_or(&[]);
    if linked {
        let after = shown_blocks(document, ordinal - 1, region, kind).unwrap_or(&[]);
        let paragraphs = match paragraph_order(after).first() {
            Some(first) => paragraph_order(before)
                .into_iter()
                .map(|id| (id, *first))
                .collect(),
            None => Vec::new(),
        };
        return Ok(RunningLink {
            operations: vec![Operation::SetSectionRunningRef {
                section,
                region,
                kind,
                reference: None,
            }],
            loss: crate::docs::edit::clone::CloneReport::default(),
            paragraphs,
        });
    }
    let body = HeaderFooterId::new(next(ids)?);
    let mut loss = crate::docs::edit::clone::CloneReport::default();
    let blocks = if before.is_empty() {
        vec![empty_paragraph(next(ids)?)]
    } else {
        crate::docs::edit::clone::clone_blocks_with_fresh_ids(
            before,
            &mut Minter(&mut *ids),
            &mut loss,
        )
        .ok_or_else(|| "id space exhausted".to_owned())?
    };
    let paragraphs = paragraph_order(before)
        .into_iter()
        .zip(paragraph_order(&blocks))
        .collect();
    Ok(RunningLink {
        operations: vec![
            Operation::CreateHeaderFooterBody {
                region,
                id: body,
                blocks,
            },
            Operation::SetSectionRunningRef {
                section,
                region,
                kind,
                reference: Some(body),
            },
        ],
        loss,
        paragraphs,
    })
}

#[must_use]
pub fn blocks_are_blank(blocks: &[BlockNode]) -> bool {
    blocks.iter().all(|block| match block {
        BlockNode::Paragraph(paragraph) => paragraph.inlines.is_empty(),
        BlockNode::Table(_) | BlockNode::Sdt(_) | BlockNode::AltChunk(_) => false,
    })
}

pub fn remove_running_content(
    document: &Document,
    ordinal: usize,
    region: RunningRegion,
    kind: HeaderFooterKind,
    ids: MintId<'_>,
) -> Result<Vec<Operation>, String> {
    let boundary =
        section_at(document, ordinal).ok_or_else(|| format!("there is no section {ordinal}"))?;
    if shown_blocks(document, ordinal, region, kind).is_none_or(blocks_are_blank) {
        return Err(match region {
            RunningRegion::Header => "there is no header to remove here",
            RunningRegion::Footer => "there is no footer to remove here",
        }
        .to_owned());
    }
    let section = boundary.id;
    let earlier_shows = ordinal > 0
        && shown_blocks(document, ordinal - 1, region, kind)
            .is_some_and(|blocks| !blocks_are_blank(blocks));
    if !earlier_shows {
        return Ok(vec![Operation::SetSectionRunningRef {
            section,
            region,
            kind,
            reference: None,
        }]);
    }
    let body = HeaderFooterId::new(next(ids)?);
    let paragraph = next(ids)?;
    Ok(vec![
        Operation::CreateHeaderFooterBody {
            region,
            id: body,
            blocks: vec![empty_paragraph(paragraph)],
        },
        Operation::SetSectionRunningRef {
            section,
            region,
            kind,
            reference: Some(body),
        },
    ])
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PageNumberAlign {
    Left,
    Center,
    Right,
}

impl PageNumberAlign {
    #[must_use]
    pub fn parse(token: &str) -> Option<Self> {
        match token {
            "left" => Some(Self::Left),
            "center" | "centre" => Some(Self::Center),
            "right" => Some(Self::Right),
            _ => None,
        }
    }

    const fn alignment(self) -> Alignment {
        match self {
            Self::Left => Alignment::Start,
            Self::Center => Alignment::Center,
            Self::Right => Alignment::End,
        }
    }
}

pub fn insert_page_number(
    document: &Document,
    ordinal: usize,
    region: RunningRegion,
    kind: HeaderFooterKind,
    align: PageNumberAlign,
    text: &PageNumberText,
    ids: MintId<'_>,
) -> Result<RunningEdit, String> {
    let boundary =
        section_at(document, ordinal).ok_or_else(|| format!("there is no section {ordinal}"))?;
    let inlines = page_number_inlines(text, ids)?;
    let length = crate::docs::edit::inlines_text_len(&inlines);
    let Some(blocks) = shown_blocks(document, ordinal, region, kind) else {
        let body = HeaderFooterId::new(next(ids)?);
        let paragraph = next(ids)?;
        let properties = ParagraphProperties {
            alignment: Some(align.alignment()),
            ..ParagraphProperties::default()
        };
        return Ok(RunningEdit {
            operations: vec![
                Operation::CreateHeaderFooterBody {
                    region,
                    id: body,
                    blocks: vec![BlockNode::Paragraph(Paragraph {
                        id: paragraph,
                        properties: properties.into(),
                        inlines,
                    })],
                },
                Operation::SetSectionRunningRef {
                    section: boundary.id,
                    region,
                    kind,
                    reference: Some(body),
                },
            ],
            caret: Pos::new(paragraph, length),
        });
    };
    let edge = match region {
        RunningRegion::Header => blocks.first(),
        RunningRegion::Footer => blocks.last(),
    };
    let Some(BlockNode::Paragraph(edge)) = edge else {
        return Err(match region {
            RunningRegion::Header => {
                "the header starts with a table; put the caret where the number goes and insert it there"
            }
            RunningRegion::Footer => {
                "the footer ends with a table; put the caret where the number goes and insert it there"
            }
        }
        .to_owned());
    };
    let mut properties = (*edge.properties).clone();
    properties.alignment = Some(align.alignment());
    let mut operations = Vec::with_capacity(3);
    let target = if edge.inlines.is_empty() {
        edge.id
    } else {
        let new_id = next(ids)?;
        match region {
            RunningRegion::Header => {
                operations.push(Operation::SplitParagraph {
                    at: Pos::new(edge.id, 0),
                    new_id,
                    properties: None,
                });
                edge.id
            }
            RunningRegion::Footer => {
                operations.push(Operation::SplitParagraph {
                    at: Pos::new(edge.id, crate::docs::edit::inlines_text_len(&edge.inlines)),
                    new_id,
                    properties: None,
                });
                new_id
            }
        }
    };
    operations.push(Operation::SetParagraphProperties {
        node: target,
        properties: Box::new(properties),
    });
    operations.push(Operation::SetInlines {
        node: target,
        inlines,
    });
    Ok(RunningEdit {
        operations,
        caret: Pos::new(target, length),
    })
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PageNumberText {
    Number,
    OfTotal {
        before: String,
        between: String,
        after: String,
    },
}

fn page_number_inlines(text: &PageNumberText, ids: MintId<'_>) -> Result<Vec<InlineNode>, String> {
    fn field(common: CommonField, ids: MintId<'_>) -> Result<InlineNode, String> {
        let id = next(ids)?;
        let result = next(ids)?;
        Ok(InlineNode::Field(Box::new(common.build(id, result))))
    }
    let mut inlines = Vec::with_capacity(4);
    match text {
        PageNumberText::Number => inlines.push(field(CommonField::Page, ids)?),
        PageNumberText::OfTotal {
            before,
            between,
            after,
        } => {
            for (words, common) in [
                (before, Some(CommonField::Page)),
                (between, Some(CommonField::NumPages)),
                (after, None),
            ] {
                if !words.is_empty() {
                    inlines.push(InlineNode::Run(Run {
                        id: next(ids)?,
                        properties: RunProperties::default().into(),
                        text: words.clone(),
                    }));
                }
                if let Some(common) = common {
                    inlines.push(field(common, ids)?);
                }
            }
        }
    }
    Ok(inlines)
}
