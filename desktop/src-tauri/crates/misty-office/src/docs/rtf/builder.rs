use crate::docs::model::v1::BlockNode;
use crate::docs::model::v1::GridColumn;
use crate::docs::model::v1::InlineNode;
use crate::docs::model::v1::Paragraph;
use crate::docs::model::v1::ParagraphProperties;
use crate::docs::model::v1::Run;
use crate::docs::model::v1::RunProperties;
use crate::docs::model::v1::Table;
use crate::docs::model::v1::TableCell;
use crate::docs::model::v1::TableCellProperties;
use crate::docs::model::v1::TableProperties;
use crate::docs::model::v1::TableRow;
use crate::docs::model::v1::TableRowProperties;
use crate::docs::model::v1::TableWidth;
use crate::docs::model::{IdGenerator, NodeId};

use crate::docs::rtf::limits::enforce;
use crate::docs::rtf::{RtfError, RtfLimits};

#[derive(Clone, Debug, Default)]
pub(crate) struct CellDefinition {
    pub(crate) right_boundary_twips: i32,
    pub(crate) properties: TableCellProperties,
    pub(crate) merge_continue: bool,
}

#[derive(Debug, Default)]
pub(crate) struct BodyBuilder {
    blocks: Vec<BlockNode>,
    inlines: Vec<InlineNode>,
    pending_text: String,
    pending_properties: RunProperties,
    cell_blocks: Vec<BlockNode>,
    row_cells: Vec<TableCell>,
    row_widths: Vec<i32>,
    rows: Vec<TableRow>,
    table_grid: Vec<GridColumn>,
    paragraph_count: usize,
    inline_count: usize,
    cell_count: usize,
    row_count: usize,
}

impl BodyBuilder {
    pub(crate) fn push_text(
        &mut self,
        text: &str,
        properties: &RunProperties,
        ids: &mut IdGenerator,
        limits: RtfLimits,
    ) -> Result<(), RtfError> {
        if text.is_empty() {
            return Ok(());
        }
        if !self.pending_text.is_empty() && &self.pending_properties != properties {
            self.flush_run(ids, limits)?;
        }
        if self.pending_text.is_empty() {
            self.pending_properties = properties.clone();
        }
        self.pending_text.push_str(text);
        Ok(())
    }

    pub(crate) fn push_inline(
        &mut self,
        inline: InlineNode,
        ids: &mut IdGenerator,
        limits: RtfLimits,
    ) -> Result<(), RtfError> {
        self.flush_run(ids, limits)?;
        self.charge_inline(limits)?;
        self.inlines.push(inline);
        Ok(())
    }

    pub(crate) fn end_paragraph(
        &mut self,
        properties: ParagraphProperties,
        ids: &mut IdGenerator,
        limits: RtfLimits,
    ) -> Result<NodeId, RtfError> {
        self.flush_run(ids, limits)?;
        self.paragraph_count = self.paragraph_count.saturating_add(1);
        enforce(
            "rtf_paragraphs",
            self.paragraph_count,
            limits.max_paragraphs,
        )?;
        let id = next_id(ids)?;
        let paragraph = BlockNode::Paragraph(Paragraph {
            id,
            properties: properties.into(),
            inlines: std::mem::take(&mut self.inlines),
        });
        if self.in_cell() {
            self.cell_blocks.push(paragraph);
        } else {
            self.close_open_table(ids, limits)?;
            self.blocks.push(paragraph);
        }
        Ok(id)
    }

    pub(crate) fn end_cell(
        &mut self,
        definition: &CellDefinition,
        previous_boundary_twips: i32,
        ids: &mut IdGenerator,
        limits: RtfLimits,
    ) -> Result<(), RtfError> {
        self.cell_count = self.cell_count.saturating_add(1);
        enforce("rtf_table_cells", self.cell_count, limits.max_table_cells)?;
        self.flush_run(ids, limits)?;
        if !self.inlines.is_empty() || self.cell_blocks.is_empty() {
            self.paragraph_count = self.paragraph_count.saturating_add(1);
            enforce(
                "rtf_paragraphs",
                self.paragraph_count,
                limits.max_paragraphs,
            )?;
            self.cell_blocks.push(BlockNode::Paragraph(Paragraph {
                id: next_id(ids)?,
                properties: ParagraphProperties::default().into(),
                inlines: std::mem::take(&mut self.inlines),
            }));
        }
        let width = definition
            .right_boundary_twips
            .saturating_sub(previous_boundary_twips)
            .clamp(0, 31_680);
        let mut properties = definition.properties.clone();
        if properties.width.is_none() && width > 0 {
            properties.width = Some(TableWidth::dxa(width));
        }
        if definition.merge_continue {
            if let Some(previous) = self.row_cells.last_mut() {
                let span = previous.properties.grid_span.unwrap_or(1).saturating_add(1);
                previous.properties.grid_span = Some(span.min(16_384));
                if let Some(TableWidth { value, .. }) = previous.properties.width.as_mut() {
                    *value = value.saturating_add(width).min(31_680);
                }
                previous.blocks.append(&mut self.cell_blocks);
                if let Some(last) = self.row_widths.last_mut() {
                    *last = last.saturating_add(width).min(31_680);
                }
                self.cell_blocks.clear();
                return Ok(());
            }
        }
        self.row_cells.push(TableCell {
            id: next_id(ids)?,
            properties,
            blocks: std::mem::take(&mut self.cell_blocks),
        });
        self.row_widths.push(width);
        Ok(())
    }

    pub(crate) fn end_row(
        &mut self,
        properties: TableRowProperties,
        ids: &mut IdGenerator,
        limits: RtfLimits,
    ) -> Result<bool, RtfError> {
        if self.row_cells.is_empty() {
            self.cell_blocks.clear();
            self.row_widths.clear();
            return Ok(false);
        }
        self.row_count = self.row_count.saturating_add(1);
        enforce("rtf_table_rows", self.row_count, limits.max_table_rows)?;
        if self.table_grid.is_empty() {
            self.table_grid = self
                .row_widths
                .iter()
                .map(|width| GridColumn {
                    width_twips: Some((*width).clamp(0, 31_680)),
                })
                .collect();
        }
        self.row_widths.clear();
        self.rows.push(TableRow {
            id: next_id(ids)?,
            properties,
            cells: std::mem::take(&mut self.row_cells),
        });
        Ok(true)
    }

    pub(crate) fn in_cell(&self) -> bool {
        !self.cell_blocks.is_empty() || !self.row_cells.is_empty()
    }

    pub(crate) fn finish(
        mut self,
        trailing: ParagraphProperties,
        ids: &mut IdGenerator,
        limits: RtfLimits,
    ) -> Result<Vec<BlockNode>, RtfError> {
        self.flush_run(ids, limits)?;
        if !self.inlines.is_empty() {
            self.end_paragraph(trailing, ids, limits)?;
        }
        if self.in_cell() {
            self.row_cells.push(TableCell {
                id: next_id(ids)?,
                properties: TableCellProperties::default(),
                blocks: if self.cell_blocks.is_empty() {
                    vec![BlockNode::Paragraph(Paragraph {
                        id: next_id(ids)?,
                        properties: ParagraphProperties::default().into(),
                        inlines: Vec::new(),
                    })]
                } else {
                    std::mem::take(&mut self.cell_blocks)
                },
            });
            self.end_row(TableRowProperties::default(), ids, limits)?;
        }
        self.close_open_table(ids, limits)?;
        if self.blocks.is_empty() {
            self.blocks.push(BlockNode::Paragraph(Paragraph {
                id: next_id(ids)?,
                properties: ParagraphProperties::default().into(),
                inlines: Vec::new(),
            }));
        }
        Ok(self.blocks)
    }

    pub(crate) fn amend_last_paragraph(
        &mut self,
        amend: impl FnOnce(&mut ParagraphProperties),
    ) -> bool {
        let target = if self.in_cell() {
            self.cell_blocks.last_mut()
        } else {
            self.blocks.last_mut()
        };
        match target {
            Some(BlockNode::Paragraph(paragraph)) => {
                amend(&mut paragraph.properties);
                true
            }
            _ => false,
        }
    }

    fn close_open_table(
        &mut self,
        ids: &mut IdGenerator,
        limits: RtfLimits,
    ) -> Result<(), RtfError> {
        if self.rows.is_empty() {
            return Ok(());
        }
        let _ = limits;
        self.blocks.push(BlockNode::Table(Box::new(Table {
            id: next_id(ids)?,
            grid: std::mem::take(&mut self.table_grid),
            grid_change: None,
            properties: TableProperties::default(),
            rows: std::mem::take(&mut self.rows),
        })));
        Ok(())
    }

    fn flush_run(&mut self, ids: &mut IdGenerator, limits: RtfLimits) -> Result<(), RtfError> {
        if self.pending_text.is_empty() {
            return Ok(());
        }
        let text = std::mem::take(&mut self.pending_text);
        if let Some(InlineNode::Run(previous)) = self.inlines.last_mut()
            && previous.properties == self.pending_properties
        {
            previous.text.push_str(&text);
            return Ok(());
        }
        self.charge_inline(limits)?;
        self.inlines.push(InlineNode::Run(Run {
            id: next_id(ids)?,
            properties: self.pending_properties.clone().into(),
            text,
        }));
        Ok(())
    }

    fn charge_inline(&mut self, limits: RtfLimits) -> Result<(), RtfError> {
        self.inline_count = self.inline_count.saturating_add(1);
        enforce(
            "rtf_inline_nodes",
            self.inline_count,
            limits.max_inline_nodes,
        )
    }
}

pub(crate) fn next_id(ids: &mut IdGenerator) -> Result<NodeId, RtfError> {
    ids.next_id().map_err(|error| RtfError::Model {
        reason: error.to_string(),
    })
}
