use crate::docs::model::v1::{Alignment, Shading};
use crate::docs::model::v1::{
    BlockNode, BorderEdge, CellMargins, CellMergeRevision, CellVerticalAlignment, CnfStyle,
    GridColumn, HeightRule, MAX_TABLE_DEPTH, MarkRevision, Paragraph, ParagraphProperties,
    PropChange, StyleId, Table, TableBorders, TableCell, TableCellProperties, TableFloatPosition,
    TableLayout, TableOverlap, TableProperties, TableRow, TableRowProperties, TableWidth,
    TextDirection, VerticalMerge,
};
use crate::docs::model::{IdGenerator, NodeId};

use crate::docs::import::error::ImportError;

struct CellBuilder {
    id: NodeId,
    properties: TableCellProperties,
    blocks: Vec<BlockNode>,
}

struct RowBuilder {
    id: NodeId,
    properties: TableRowProperties,
    cells: Vec<TableCell>,
    cell: Option<CellBuilder>,
}

struct TableBuilder {
    id: NodeId,
    grid: Vec<GridColumn>,
    grid_change: Option<PropChange<Vec<GridColumn>>>,
    properties: TableProperties,
    rows: Vec<TableRow>,
    row: Option<RowBuilder>,
}

#[derive(Default)]
pub(crate) struct TableStack {
    stack: Vec<TableBuilder>,
}

fn next_id(ids: &mut IdGenerator) -> Result<NodeId, ImportError> {
    ids.next_id()
        .map_err(|_| ImportError::LimitExceeded { limit: "node_ids" })
}

fn set_border_field(borders: &mut TableBorders, edge: &[u8], value: BorderEdge) {
    match edge {
        b"top" => borders.top = Some(value),
        b"start" | b"left" => borders.start = Some(value),
        b"bottom" => borders.bottom = Some(value),
        b"end" | b"right" => borders.end = Some(value),
        b"insideH" => borders.inside_h = Some(value),
        b"insideV" => borders.inside_v = Some(value),
        _ => {}
    }
}

fn set_margin_field(margins: &mut CellMargins, edge: &[u8], twips: i32) {
    match edge {
        b"top" => margins.top_twips = Some(twips),
        b"start" | b"left" => margins.start_twips = Some(twips),
        b"bottom" => margins.bottom_twips = Some(twips),
        b"end" | b"right" => margins.end_twips = Some(twips),
        _ => {}
    }
}

pub(crate) fn last_paragraph_mut(blocks: &mut [BlockNode]) -> Option<&mut Paragraph> {
    match blocks.last_mut()? {
        BlockNode::Paragraph(paragraph) => Some(paragraph),
        BlockNode::Sdt(sdt) => last_paragraph_mut(&mut sdt.blocks),
        BlockNode::Table(_) | BlockNode::AltChunk(_) => None,
    }
}

impl TableStack {
    pub(crate) fn is_active(&self) -> bool {
        !self.stack.is_empty()
    }

    pub(crate) fn in_cell(&self) -> bool {
        self.stack
            .last()
            .and_then(|table| table.row.as_ref())
            .map(|row| row.cell.is_some())
            .unwrap_or(false)
    }

    fn current_cell(&mut self) -> Option<&mut CellBuilder> {
        self.stack.last_mut()?.row.as_mut()?.cell.as_mut()
    }

    pub(crate) fn open_table(&mut self, ids: &mut IdGenerator) -> Result<bool, ImportError> {
        if self.stack.len() as u32 >= MAX_TABLE_DEPTH {
            return Ok(false);
        }
        let id = next_id(ids)?;
        self.stack.push(TableBuilder {
            id,
            grid: Vec::new(),
            grid_change: None,
            properties: TableProperties::default(),
            rows: Vec::new(),
            row: None,
        });
        Ok(true)
    }

    pub(crate) fn open_row(&mut self, ids: &mut IdGenerator) -> Result<(), ImportError> {
        if self.stack.is_empty() {
            return Ok(());
        }
        let id = next_id(ids)?;
        if let Some(table) = self.stack.last_mut() {
            table.row = Some(RowBuilder {
                id,
                properties: TableRowProperties::default(),
                cells: Vec::new(),
                cell: None,
            });
        }
        Ok(())
    }

    pub(crate) fn open_cell(&mut self, ids: &mut IdGenerator) -> Result<(), ImportError> {
        let has_row = self
            .stack
            .last()
            .map(|table| table.row.is_some())
            .unwrap_or(false);
        if !has_row {
            return Ok(());
        }
        let id = next_id(ids)?;
        if let Some(row) = self.stack.last_mut().and_then(|table| table.row.as_mut()) {
            row.cell = Some(CellBuilder {
                id,
                properties: TableCellProperties::default(),
                blocks: Vec::new(),
            });
        }
        Ok(())
    }

    pub(crate) fn add_grid_column(&mut self, width_twips: Option<i32>) {
        if let Some(table) = self.stack.last_mut() {
            table.grid.push(GridColumn { width_twips });
        }
    }

    pub(crate) fn set_grid_span(&mut self, span: u32) {
        if let Some(cell) = self.current_cell() {
            cell.properties.grid_span = Some(span);
        }
    }

    pub(crate) fn set_vertical_merge(&mut self, merge: VerticalMerge) {
        if let Some(cell) = self.current_cell() {
            cell.properties.vertical_merge = Some(merge);
        }
    }

    pub(crate) fn set_cell_width(&mut self, width: TableWidth) {
        if let Some(cell) = self.current_cell() {
            cell.properties.width = Some(width);
        }
    }

    pub(crate) fn set_cell_shading(&mut self, shading: Shading) {
        if let Some(cell) = self.current_cell() {
            cell.properties.shading = shading;
        }
    }

    pub(crate) fn set_cell_vertical_alignment(&mut self, alignment: CellVerticalAlignment) {
        if let Some(cell) = self.current_cell() {
            cell.properties.vertical_alignment = Some(alignment);
        }
    }

    pub(crate) fn set_cell_no_wrap(&mut self, no_wrap: bool) {
        if let Some(cell) = self.current_cell() {
            cell.properties.no_wrap = no_wrap;
        }
    }

    pub(crate) fn set_cell_text_direction(&mut self, direction: TextDirection) {
        if let Some(cell) = self.current_cell() {
            cell.properties.text_direction = Some(direction);
        }
    }

    pub(crate) fn set_row_revision(&mut self, revision: MarkRevision) {
        if let Some(properties) = self.row_properties() {
            properties.row_revision = Some(revision);
        }
    }

    pub(crate) fn set_cell_revision(&mut self, revision: MarkRevision) {
        if let Some(cell) = self.current_cell() {
            cell.properties.cell_revision = Some(revision);
        }
    }

    pub(crate) fn set_cell_merge(&mut self, merge: CellMergeRevision) {
        if let Some(cell) = self.current_cell() {
            cell.properties.cell_merge = Some(merge);
        }
    }

    fn table_properties(&mut self) -> Option<&mut TableProperties> {
        self.stack.last_mut().map(|table| &mut table.properties)
    }

    fn row_properties(&mut self) -> Option<&mut TableRowProperties> {
        self.stack
            .last_mut()?
            .row
            .as_mut()
            .map(|row| &mut row.properties)
    }

    pub(crate) fn take_table_properties(&mut self) -> Option<TableProperties> {
        self.table_properties().map(std::mem::take)
    }

    pub(crate) fn set_table_properties(&mut self, properties: TableProperties) {
        if let Some(slot) = self.table_properties() {
            *slot = properties;
        }
    }

    pub(crate) fn take_row_properties(&mut self) -> Option<TableRowProperties> {
        self.row_properties().map(std::mem::take)
    }

    pub(crate) fn set_row_properties(&mut self, properties: TableRowProperties) {
        if let Some(slot) = self.row_properties() {
            *slot = properties;
        }
    }

    pub(crate) fn take_cell_properties(&mut self) -> Option<TableCellProperties> {
        self.current_cell()
            .map(|cell| std::mem::take(&mut cell.properties))
    }

    pub(crate) fn set_cell_properties(&mut self, properties: TableCellProperties) {
        if let Some(cell) = self.current_cell() {
            cell.properties = properties;
        }
    }

    pub(crate) fn take_grid(&mut self) -> Option<Vec<GridColumn>> {
        self.stack
            .last_mut()
            .map(|table| std::mem::take(&mut table.grid))
    }

    pub(crate) fn set_grid(&mut self, grid: Vec<GridColumn>) {
        if let Some(table) = self.stack.last_mut() {
            table.grid = grid;
        }
    }

    pub(crate) fn set_grid_change(&mut self, change: PropChange<Vec<GridColumn>>) {
        if let Some(table) = self.stack.last_mut() {
            table.grid_change = Some(change);
        }
    }

    pub(crate) fn set_table_style(&mut self, style: StyleId) {
        if let Some(properties) = self.table_properties() {
            properties.style_ref = Some(style);
        }
    }

    pub(crate) fn set_table_bidi_visual(&mut self, on: bool) {
        if let Some(properties) = self.table_properties() {
            properties.tbl_bidi_visual = on;
        }
    }

    pub(crate) fn set_table_alignment(&mut self, alignment: Alignment) {
        if let Some(properties) = self.table_properties() {
            properties.alignment = Some(alignment);
        }
    }

    pub(crate) fn set_table_row_band_size(&mut self, size: u32) {
        if let Some(properties) = self.table_properties() {
            properties.row_band_size = Some(size);
        }
    }

    pub(crate) fn set_table_col_band_size(&mut self, size: u32) {
        if let Some(properties) = self.table_properties() {
            properties.col_band_size = Some(size);
        }
    }

    pub(crate) fn set_table_width(&mut self, width: TableWidth) {
        if let Some(properties) = self.table_properties() {
            properties.width = Some(width);
        }
    }

    pub(crate) fn set_table_layout(&mut self, layout: TableLayout) {
        if let Some(properties) = self.table_properties() {
            properties.layout = Some(layout);
        }
    }

    pub(crate) fn set_table_indent(&mut self, twips: i32) {
        if let Some(properties) = self.table_properties() {
            properties.indent_twips = Some(twips);
        }
    }

    pub(crate) fn set_table_cell_spacing(&mut self, twips: i32) {
        if let Some(properties) = self.table_properties() {
            properties.cell_spacing_twips = Some(twips);
        }
    }

    pub(crate) fn set_table_overlap(&mut self, overlap: TableOverlap) {
        if let Some(properties) = self.table_properties() {
            properties.overlap = Some(overlap);
        }
    }

    pub(crate) fn set_table_float_position(&mut self, position: TableFloatPosition) {
        if let Some(properties) = self.table_properties() {
            properties.float_position = Some(position);
        }
    }

    pub(crate) fn set_table_caption(&mut self, caption: String) {
        if let Some(properties) = self.table_properties() {
            properties.caption = Some(caption);
        }
    }

    pub(crate) fn set_table_description(&mut self, description: String) {
        if let Some(properties) = self.table_properties() {
            properties.description = Some(description);
        }
    }

    pub(crate) fn set_row_alignment(&mut self, alignment: Alignment) {
        if let Some(properties) = self.row_properties() {
            properties.alignment = Some(alignment);
        }
    }

    pub(crate) fn set_row_cell_spacing(&mut self, twips: i32) {
        if let Some(properties) = self.row_properties() {
            properties.cell_spacing_twips = Some(twips);
        }
    }

    pub(crate) fn set_cell_fit_text(&mut self, on: bool) {
        if let Some(cell) = self.current_cell() {
            cell.properties.fit_text = on;
        }
    }

    pub(crate) fn set_cell_hide_mark(&mut self, on: bool) {
        if let Some(cell) = self.current_cell() {
            cell.properties.hide_mark = on;
        }
    }

    pub(crate) fn set_table_shading(&mut self, shading: Shading) {
        if let Some(properties) = self.table_properties() {
            properties.shading = shading;
        }
    }

    pub(crate) fn set_table_look_flag(&mut self, flag: &[u8], on: bool) {
        if let Some(properties) = self.table_properties() {
            match flag {
                b"firstRow" => properties.look.first_row = on,
                b"lastRow" => properties.look.last_row = on,
                b"firstColumn" => properties.look.first_column = on,
                b"lastColumn" => properties.look.last_column = on,
                b"noHBand" => properties.look.no_h_band = on,
                b"noVBand" => properties.look.no_v_band = on,
                _ => {}
            }
        }
    }

    pub(crate) fn set_row_height(&mut self, value_twips: Option<u32>, rule: Option<HeightRule>) {
        if let Some(properties) = self.row_properties() {
            properties.height.value_twips = value_twips;
            properties.height.rule = rule;
        }
    }

    pub(crate) fn set_row_cant_split(&mut self, cant_split: bool) {
        if let Some(properties) = self.row_properties() {
            properties.cant_split = cant_split;
        }
    }

    pub(crate) fn set_row_header(&mut self, header: bool) {
        if let Some(properties) = self.row_properties() {
            properties.header = header;
        }
    }

    pub(crate) fn set_row_conditional_format(&mut self, cnf: CnfStyle) {
        if let Some(properties) = self.row_properties() {
            properties.conditional_format = (!cnf.is_empty()).then_some(cnf);
        }
    }

    pub(crate) fn set_row_grid_before(&mut self, count: u32) {
        if let Some(properties) = self.row_properties() {
            properties.grid_before = Some(count);
        }
    }

    pub(crate) fn set_row_grid_after(&mut self, count: u32) {
        if let Some(properties) = self.row_properties() {
            properties.grid_after = Some(count);
        }
    }

    pub(crate) fn set_row_w_before(&mut self, width: TableWidth) {
        if let Some(properties) = self.row_properties() {
            properties.w_before = Some(width);
        }
    }

    pub(crate) fn set_row_w_after(&mut self, width: TableWidth) {
        if let Some(properties) = self.row_properties() {
            properties.w_after = Some(width);
        }
    }

    pub(crate) fn set_cell_conditional_format(&mut self, cnf: CnfStyle) {
        if let Some(cell) = self.current_cell() {
            cell.properties.conditional_format = (!cnf.is_empty()).then_some(cnf);
        }
    }

    pub(crate) fn set_table_border(&mut self, edge: &[u8], border: BorderEdge) {
        if let Some(properties) = self.table_properties() {
            set_border_field(&mut properties.borders, edge, border);
        }
    }

    pub(crate) fn set_cell_border(&mut self, edge: &[u8], border: BorderEdge) {
        if let Some(cell) = self.current_cell() {
            set_border_field(&mut cell.properties.borders, edge, border);
        }
    }

    pub(crate) fn set_table_margin(&mut self, edge: &[u8], twips: i32) {
        if let Some(properties) = self.table_properties() {
            set_margin_field(&mut properties.cell_margins, edge, twips);
        }
    }

    pub(crate) fn set_cell_margin(&mut self, edge: &[u8], twips: i32) {
        if let Some(cell) = self.current_cell() {
            set_margin_field(&mut cell.properties.margins, edge, twips);
        }
    }

    pub(crate) fn push_block(&mut self, block: BlockNode) -> Option<BlockNode> {
        match self.current_cell() {
            Some(cell) => {
                cell.blocks.push(block);
                None
            }
            None => Some(block),
        }
    }

    pub(crate) fn last_cell_paragraph_mut(&mut self) -> Option<&mut Paragraph> {
        last_paragraph_mut(&mut self.current_cell()?.blocks)
    }

    pub(crate) fn close_cell(&mut self, ids: &mut IdGenerator) -> Result<(), ImportError> {
        let empty = match self.current_cell() {
            Some(cell) => cell.blocks.is_empty(),
            None => return Ok(()),
        };
        if empty {
            let id = next_id(ids)?;
            if let Some(cell) = self.current_cell() {
                cell.blocks.push(BlockNode::Paragraph(Paragraph {
                    id,
                    properties: ParagraphProperties::default().into(),
                    inlines: Vec::new(),
                }));
            }
        }
        if let Some(row) = self.stack.last_mut().and_then(|table| table.row.as_mut())
            && let Some(cell) = row.cell.take()
        {
            row.cells.push(TableCell {
                id: cell.id,
                properties: cell.properties,
                blocks: cell.blocks,
            });
        }
        Ok(())
    }

    pub(crate) fn close_row(&mut self) -> bool {
        if let Some(table) = self.stack.last_mut()
            && let Some(row) = table.row.take()
        {
            if row.cells.is_empty() {
                return false;
            }
            table.rows.push(TableRow {
                id: row.id,
                properties: row.properties,
                cells: row.cells,
            });
        }
        true
    }

    pub(crate) fn flush_open(
        &mut self,
        ids: &mut IdGenerator,
    ) -> Result<Vec<BlockNode>, ImportError> {
        let mut roots = Vec::new();
        while self.is_active() {
            self.close_cell(ids)?;
            self.close_row();
            if let Some(table) = self.close_table()
                && let Some(returned) = self.push_block(BlockNode::Table(Box::new(table)))
            {
                roots.push(returned);
            }
        }
        Ok(roots)
    }

    pub(crate) fn close_table(&mut self) -> Option<Table> {
        let table = self.stack.pop()?;
        if table.rows.is_empty() {
            return None;
        }
        Some(Table {
            id: table.id,
            grid: table.grid,
            grid_change: table.grid_change,
            properties: table.properties,
            rows: table.rows,
        })
    }
}
