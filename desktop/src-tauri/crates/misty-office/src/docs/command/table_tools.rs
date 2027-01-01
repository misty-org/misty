// SPDX-License-Identifier: Apache-2.0

use crate::docs::edit::table_structure::{MintId, normalize_vertical_merges, sync_cell_widths};
use crate::docs::edit::{Operation, refused};
use crate::docs::edit::{find_table, locate_table_cell, locate_table_row};
use crate::docs::model::NodeId;
use crate::docs::model::v1::Document;
use crate::docs::model::v1::{
    BlockNode, GridColumn, InlineNode, Paragraph, ParagraphProperties, Run, RunProperties, Tab,
    Table, TableCell, TableCellProperties, TableGridMap, TableLayout, TableLook, TableProperties,
    TableRow, TableRowProperties, TableWidth, TextDirection,
};

use crate::docs::command::table::{TableEdit, first_paragraph_of_cell, grid_borders};

fn mint(ids: MintId<'_>) -> Result<NodeId, String> {
    ids().ok_or_else(|| "id space exhausted".to_owned())
}

fn empty_paragraph(ids: MintId<'_>) -> Result<Paragraph, String> {
    Ok(Paragraph {
        id: mint(ids)?,
        properties: ParagraphProperties::default().into(),
        inlines: Vec::new(),
    })
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LookOption {
    HeaderRow,
    TotalRow,
    BandedRows,
    FirstColumn,
    LastColumn,
    BandedColumns,
}

impl LookOption {
    pub const ALL: [Self; 6] = [
        Self::HeaderRow,
        Self::FirstColumn,
        Self::TotalRow,
        Self::LastColumn,
        Self::BandedRows,
        Self::BandedColumns,
    ];

    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::HeaderRow => "headerRow",
            Self::TotalRow => "totalRow",
            Self::BandedRows => "bandedRows",
            Self::FirstColumn => "firstColumn",
            Self::LastColumn => "lastColumn",
            Self::BandedColumns => "bandedColumns",
        }
    }

    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|option| option.name() == name)
    }

    #[must_use]
    pub const fn is_on(self, look: &TableLook) -> bool {
        match self {
            Self::HeaderRow => look.first_row,
            Self::TotalRow => look.last_row,
            Self::BandedRows => !look.no_h_band,
            Self::FirstColumn => look.first_column,
            Self::LastColumn => look.last_column,
            Self::BandedColumns => !look.no_v_band,
        }
    }

    pub const fn set(self, look: &mut TableLook, on: bool) {
        match self {
            Self::HeaderRow => look.first_row = on,
            Self::TotalRow => look.last_row = on,
            Self::BandedRows => look.no_h_band = !on,
            Self::FirstColumn => look.first_column = on,
            Self::LastColumn => look.last_column = on,
            Self::BandedColumns => look.no_v_band = !on,
        }
    }
}

#[must_use]
pub fn look_options_on(look: &TableLook) -> Vec<&'static str> {
    LookOption::ALL
        .into_iter()
        .filter(|option| option.is_on(look))
        .map(LookOption::name)
        .collect()
}

#[must_use]
pub fn set_look_option(table: &Table, option: LookOption, on: bool) -> Vec<Operation> {
    set_look_options(table, &[(option, on)])
}

#[must_use]
pub fn set_look_options(table: &Table, changes: &[(LookOption, bool)]) -> Vec<Operation> {
    if changes.is_empty() {
        return Vec::new();
    }
    let mut properties: TableProperties = table.properties.clone();
    for &(option, on) in changes {
        option.set(&mut properties.look, on);
    }
    vec![Operation::SetTableProperties {
        table: table.id,
        properties: Box::new(properties),
    }]
}

const DEFAULT_CELL_MARGIN_LR: i32 = 108;

#[must_use]
pub fn cell_content_width(table: &Table, row: usize, cell: usize) -> Option<i32> {
    let grid = TableGridMap::build(table);
    let slot = grid.cell(row, cell)?;
    let total: i32 = table
        .grid
        .get(slot.first_column..slot.end_column())?
        .iter()
        .map(|column| column.width_twips)
        .sum::<Option<i32>>()?;
    let margins = &table.rows.get(row)?.cells.get(cell)?.properties.margins;
    let start = margins
        .start_twips
        .or(table.properties.cell_margins.start_twips)
        .unwrap_or(DEFAULT_CELL_MARGIN_LR);
    let end = margins
        .end_twips
        .or(table.properties.cell_margins.end_twips)
        .unwrap_or(DEFAULT_CELL_MARGIN_LR);
    Some((total - start - end).max(1))
}

#[must_use]
pub fn content_width_in(
    document: &Document,
    container: Option<NodeId>,
    paragraph: NodeId,
    page_content_width: i32,
) -> i32 {
    if container.is_some()
        && let Some((table, row, _)) = locate_table_row(document, paragraph)
        && let Some((_, cell)) = locate_table_cell(document, paragraph)
        && let Some(table) = find_table(document, table)
        && let Some(width) = cell_content_width(table, row as usize, cell as usize)
    {
        return width;
    }
    page_content_width
}

#[must_use]
pub fn container_blocks(document: &Document, container: Option<NodeId>) -> Option<&[BlockNode]> {
    fn walk(blocks: &[BlockNode], id: NodeId) -> Option<&[BlockNode]> {
        for block in blocks {
            match block {
                BlockNode::Table(table) => {
                    for row in &table.rows {
                        for cell in &row.cells {
                            if cell.id == id {
                                return Some(cell.blocks.as_slice());
                            }
                            if let Some(found) = walk(&cell.blocks, id) {
                                return Some(found);
                            }
                        }
                    }
                }
                BlockNode::Sdt(sdt) => {
                    if sdt.id == id {
                        return Some(sdt.blocks.as_slice());
                    }
                    if let Some(found) = walk(&sdt.blocks, id) {
                        return Some(found);
                    }
                }
                BlockNode::Paragraph(_) | BlockNode::AltChunk(_) => {}
            }
        }
        None
    }
    match container {
        None => Some(document.body()),
        Some(id) => walk(document.body(), id),
    }
}

pub fn paragraph_run(
    document: &Document,
    from: NodeId,
    to: NodeId,
) -> Result<(Option<NodeId>, usize, Vec<Paragraph>), String> {
    let outside = || {
        refused!(
            "table.convert-outside",
            "Select paragraphs in the document body or in one table cell."
        )
        .to_owned()
    };
    let span = || {
        refused!(
            "table.convert-span",
            "Select paragraphs that sit together, outside any table, to convert them."
        )
        .to_owned()
    };
    let locate = crate::docs::command::references::locate_block;
    let (container, a) = locate(document, from).ok_or_else(outside)?;
    let (other, b) = locate(document, to).ok_or_else(outside)?;
    if container != other {
        return Err(span());
    }
    let (first, last) = (a.min(b), a.max(b));
    let blocks = container_blocks(document, container).ok_or_else(outside)?;
    let mut paragraphs = Vec::with_capacity(last - first + 1);
    for block in blocks.get(first..=last).ok_or_else(outside)? {
        match block {
            BlockNode::Paragraph(paragraph) => paragraphs.push(paragraph.clone()),
            BlockNode::Table(_) | BlockNode::Sdt(_) | BlockNode::AltChunk(_) => {
                return Err(span());
            }
        }
    }
    Ok((container, first, paragraphs))
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Separator {
    Paragraph,
    Tab,
    Comma,
    Semicolon,
    Other(char),
}

impl Separator {
    pub fn parse(name: &str, character: &str) -> Result<Self, String> {
        match name {
            "paragraph" => Ok(Self::Paragraph),
            "tab" => Ok(Self::Tab),
            "comma" => Ok(Self::Comma),
            "semicolon" => Ok(Self::Semicolon),
            "other" => character
                .chars()
                .next()
                .filter(|c| !c.is_control())
                .map(Self::Other)
                .ok_or_else(|| {
                    refused!(
                        "table.separator-empty",
                        "Type a character to separate the text at."
                    )
                    .to_owned()
                }),
            _ => Err("separator must be paragraph, tab, comma, semicolon or other".to_owned()),
        }
    }

    const fn character(self) -> Option<char> {
        match self {
            Self::Paragraph | Self::Tab => None,
            Self::Comma => Some(','),
            Self::Semicolon => Some(';'),
            Self::Other(c) => Some(c),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Autofit {
    Fixed,
    Contents,
    Window,
}

impl Autofit {
    #[must_use]
    pub fn parse(name: &str) -> Self {
        match name {
            "contents" => Self::Contents,
            "window" => Self::Window,
            _ => Self::Fixed,
        }
    }
}

pub const MAX_COLUMNS: usize = 63;

fn push_inlines(out: &mut Vec<InlineNode>, inlines: impl IntoIterator<Item = InlineNode>) {
    for inline in inlines {
        if let InlineNode::Run(run) = &inline
            && let Some(InlineNode::Run(last)) = out.last_mut()
            && last.properties == run.properties
        {
            last.text.push_str(&run.text);
            continue;
        }
        out.push(inline);
    }
}

fn split_inlines(
    inlines: &[InlineNode],
    separator: Separator,
    ids: MintId<'_>,
) -> Result<Vec<Vec<InlineNode>>, String> {
    let mut pieces: Vec<Vec<InlineNode>> = vec![Vec::new()];
    for inline in inlines {
        match (inline, separator) {
            (InlineNode::Tab(_), Separator::Tab) => pieces.push(Vec::new()),
            (InlineNode::Run(run), _) if separator.character().is_some() => {
                let Some(cut) = separator.character() else {
                    continue;
                };
                let mut parts = run.text.split(cut).peekable();
                let mut first = true;
                while let Some(part) = parts.next() {
                    if !part.is_empty() {
                        let id = if first { run.id } else { mint(ids)? };
                        let piece = pieces.last_mut().ok_or("no piece")?;
                        push_inlines(
                            piece,
                            [InlineNode::Run(Run {
                                id,
                                properties: run.properties.clone(),
                                text: part.to_owned(),
                            })],
                        );
                    }
                    first = false;
                    if parts.peek().is_some() {
                        pieces.push(Vec::new());
                    }
                }
            }
            (other, _) => {
                let piece = pieces.last_mut().ok_or("no piece")?;
                push_inlines(piece, [other.clone()]);
            }
        }
    }
    Ok(pieces)
}

#[must_use]
pub fn text_to_table_columns(paragraphs: &[&Paragraph], separator: Separator) -> usize {
    if separator == Separator::Paragraph {
        return 1;
    }
    let cut = separator.character();
    paragraphs
        .iter()
        .map(|paragraph| {
            1 + paragraph
                .inlines
                .iter()
                .map(|inline| match (inline, cut) {
                    (InlineNode::Tab(_), None) => 1,
                    (InlineNode::Run(run), Some(c)) => run.text.matches(c).count(),
                    _ => 0,
                })
                .sum::<usize>()
        })
        .max()
        .unwrap_or(1)
        .clamp(1, MAX_COLUMNS)
}

fn cell_of(
    paragraph: Paragraph,
    width: Option<TableWidth>,
    ids: MintId<'_>,
) -> Result<TableCell, String> {
    Ok(TableCell {
        id: mint(ids)?,
        properties: TableCellProperties {
            width,
            ..TableCellProperties::default()
        },
        blocks: vec![BlockNode::Paragraph(paragraph)],
    })
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TextToTable {
    pub separator: Separator,
    pub columns: u32,
    pub autofit: Autofit,
    pub content_width: i32,
}

pub fn text_to_table(
    container: Option<NodeId>,
    index: usize,
    paragraphs: &[&Paragraph],
    options: TextToTable,
    ids: MintId<'_>,
) -> Result<TableEdit, String> {
    let TextToTable {
        separator,
        columns,
        autofit,
        content_width,
    } = options;
    if paragraphs.is_empty() {
        return Err(refused!(
            "table.convert-nothing",
            "Select the paragraphs to convert to a table."
        )
        .to_owned());
    }
    let found = text_to_table_columns(paragraphs, separator);
    let columns = if columns == 0 {
        found
    } else {
        (columns as usize).max(if separator == Separator::Paragraph {
            1
        } else {
            found
        })
    };
    if columns > MAX_COLUMNS {
        return Err(refused!(
            "table.convert-too-wide",
            "A table can have at most 63 columns."
        )
        .to_owned());
    }
    let count = i32::try_from(columns).unwrap_or(1);
    let fixed = content_width.max(count) / count;
    let cell_width = match autofit {
        Autofit::Fixed => Some(TableWidth::dxa(fixed)),
        Autofit::Contents => None,
        Autofit::Window => Some(TableWidth::pct(5000 / count)),
    };

    let mut grid_cells: Vec<Vec<TableCell>> = Vec::new();
    if separator == Separator::Paragraph {
        let mut row = Vec::with_capacity(columns);
        for paragraph in paragraphs {
            row.push(cell_of((*paragraph).clone(), cell_width, ids)?);
            if row.len() == columns {
                grid_cells.push(std::mem::take(&mut row));
            }
        }
        if !row.is_empty() {
            grid_cells.push(row);
        }
    } else {
        for paragraph in paragraphs {
            let pieces = split_inlines(&paragraph.inlines, separator, ids)?;
            let mut row = Vec::with_capacity(columns);
            for (i, inlines) in pieces.into_iter().enumerate() {
                let id = if i == 0 { paragraph.id } else { mint(ids)? };
                row.push(cell_of(
                    Paragraph {
                        id,
                        properties: paragraph.properties.clone(),
                        inlines,
                    },
                    cell_width,
                    ids,
                )?);
            }
            grid_cells.push(row);
        }
    }
    let mut rows = Vec::with_capacity(grid_cells.len());
    for mut cells in grid_cells {
        while cells.len() < columns {
            cells.push(cell_of(empty_paragraph(ids)?, cell_width, ids)?);
        }
        rows.push(TableRow {
            id: mint(ids)?,
            properties: TableRowProperties::default(),
            cells,
        });
    }
    let mut properties = TableProperties::default();
    grid_borders(&mut properties);
    match autofit {
        Autofit::Fixed => properties.layout = Some(TableLayout::Fixed),
        Autofit::Contents => properties.layout = Some(TableLayout::Autofit),
        Autofit::Window => properties.width = Some(TableWidth::pct(5000)),
    }
    let grid = (0..columns)
        .map(|_| GridColumn {
            width_twips: Some(fixed),
        })
        .collect();
    let table = Table {
        id: mint(ids)?,
        grid,
        grid_change: None,
        properties,
        rows,
    };
    let caret = table
        .rows
        .first()
        .and_then(|row| row.cells.first())
        .and_then(first_paragraph_of_cell);
    let index32 = u32::try_from(index).map_err(|_| "the container is too long".to_owned())?;
    Ok(TableEdit {
        operations: vec![
            Operation::DeleteBlocks {
                container,
                index: index32,
                count: u32::try_from(paragraphs.len())
                    .map_err(|_| "too many paragraphs".to_owned())?,
            },
            Operation::InsertTable {
                container,
                index: index32,
                table: Box::new(table),
            },
        ],
        caret,
    })
}

pub fn table_to_text_blocks(
    table: &Table,
    separator: Separator,
    nested: bool,
    ids: MintId<'_>,
) -> Result<Vec<BlockNode>, String> {
    let grid = TableGridMap::build(table);
    let mut out = Vec::new();
    for (r, row) in table.rows.iter().enumerate() {
        let mut current: Option<Paragraph> = None;
        let mut first_cell = true;
        for (c, cell) in row.cells.iter().enumerate() {
            if grid.cell(r, c).is_some_and(|slot| slot.continuation) {
                continue;
            }
            for (b, block) in cell.blocks.iter().enumerate() {
                match block {
                    BlockNode::Paragraph(paragraph) => {
                        let joins = separator != Separator::Paragraph && b == 0 && !first_cell;
                        if joins {
                            let mut target = match current.take() {
                                Some(target) => target,
                                None => empty_paragraph(ids)?,
                            };
                            let joint = match separator {
                                Separator::Tab => InlineNode::Tab(Tab { id: mint(ids)? }),
                                _ => InlineNode::Run(Run {
                                    id: mint(ids)?,
                                    properties: RunProperties::default().into(),
                                    text: separator.character().unwrap_or(',').to_string(),
                                }),
                            };
                            push_inlines(&mut target.inlines, [joint]);
                            push_inlines(&mut target.inlines, paragraph.inlines.iter().cloned());
                            current = Some(target);
                        } else {
                            out.extend(current.take().map(BlockNode::Paragraph));
                            current = Some(paragraph.clone());
                        }
                    }
                    BlockNode::Table(inner) if nested => {
                        out.extend(current.take().map(BlockNode::Paragraph));
                        out.extend(table_to_text_blocks(inner, separator, nested, ids)?);
                    }
                    other => {
                        out.extend(current.take().map(BlockNode::Paragraph));
                        out.push(other.clone());
                    }
                }
            }
            first_cell = false;
        }
        out.extend(current.take().map(BlockNode::Paragraph));
    }
    if out.is_empty() {
        out.push(BlockNode::Paragraph(empty_paragraph(ids)?));
    }
    Ok(out)
}

pub fn table_to_text(
    container: Option<NodeId>,
    index: usize,
    table: &Table,
    separator: Separator,
    nested: bool,
    ids: MintId<'_>,
) -> Result<TableEdit, String> {
    let blocks = table_to_text_blocks(table, separator, nested, ids)?;
    let caret = blocks.iter().find_map(|block| match block {
        BlockNode::Paragraph(paragraph) => Some(paragraph.id),
        _ => None,
    });
    Ok(TableEdit {
        operations: vec![
            Operation::InsertBlocks {
                container,
                index: u32::try_from(index).map_err(|_| "the container is too long".to_owned())?,
                blocks,
            },
            Operation::DeleteTable { table: table.id },
        ],
        caret,
    })
}

pub fn split_table(
    container: Option<NodeId>,
    index: usize,
    table: &Table,
    row: usize,
    ids: MintId<'_>,
) -> Result<(Vec<Operation>, NodeId), String> {
    if row >= table.rows.len() {
        return Err("That table has no such row.".to_owned());
    }
    let paragraph = empty_paragraph(ids)?;
    let between = paragraph.id;
    let at = |i: usize| u32::try_from(i).map_err(|_| "the container is too long".to_owned());
    if row == 0 {
        return Ok((
            vec![Operation::InsertBlocks {
                container,
                index: at(index)?,
                blocks: vec![BlockNode::Paragraph(paragraph)],
            }],
            between,
        ));
    }
    let mut first = table.clone();
    let rest = first.rows.split_off(row);
    normalize_vertical_merges(&mut first);
    let mut second = Table {
        id: mint(ids)?,
        grid: table.grid.clone(),
        grid_change: None,
        properties: table.properties.clone(),
        rows: rest,
    };
    normalize_vertical_merges(&mut second);
    Ok((
        vec![
            Operation::ReplaceTable {
                table: table.id,
                replacement: Box::new(first),
            },
            Operation::InsertBlocks {
                container,
                index: at(index + 1)?,
                blocks: vec![
                    BlockNode::Paragraph(paragraph),
                    BlockNode::Table(Box::new(second)),
                ],
            },
        ],
        between,
    ))
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CellShift {
    Right,
    Down,
    Left,
    Up,
}

impl CellShift {
    pub fn parse(name: &str) -> Result<Self, String> {
        match name {
            "right" => Ok(Self::Right),
            "down" => Ok(Self::Down),
            "left" => Ok(Self::Left),
            "up" => Ok(Self::Up),
            _ => Err("shift must be right, down, left or up".to_owned()),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CellRange {
    pub rows: (usize, usize),
    pub cells: (usize, usize),
}

impl CellRange {
    #[must_use]
    pub fn between(a: (usize, usize), b: (usize, usize)) -> Self {
        Self {
            rows: (a.0.min(b.0), a.0.max(b.0)),
            cells: (a.1.min(b.1), a.1.max(b.1)),
        }
    }

    const fn height(self) -> usize {
        self.rows.1 - self.rows.0 + 1
    }

    const fn width(self) -> usize {
        self.cells.1 - self.cells.0 + 1
    }
}

fn shiftable(table: &Table) -> Result<(), String> {
    let merged = table.rows.iter().any(|row| {
        row.properties.grid_before.unwrap_or(0) > 0
            || row.cells.iter().any(|cell| {
                cell.properties.grid_span.unwrap_or(1) > 1
                    || cell.properties.vertical_merge.is_some()
            })
    });
    if merged {
        return Err(refused!(
            "table.shift-merged",
            "Cells cannot be shifted in a table with merged cells. Unmerge them first."
        )
        .to_owned());
    }
    Ok(())
}

fn cell_like(model: Option<&TableCell>, ids: MintId<'_>) -> Result<TableCell, String> {
    let properties = model.map_or_else(TableCellProperties::default, |cell| TableCellProperties {
        cell_revision: None,
        cell_merge: None,
        prop_change: None,
        ..cell.properties.clone()
    });
    Ok(TableCell {
        id: mint(ids)?,
        properties,
        blocks: vec![BlockNode::Paragraph(empty_paragraph(ids)?)],
    })
}

pub fn insert_cells(
    table: &Table,
    range: CellRange,
    shift: CellShift,
    ids: MintId<'_>,
) -> Result<TableEdit, String> {
    shiftable(table)?;
    if range.rows.1 >= table.rows.len() {
        return Err("That table has no such row.".to_owned());
    }
    let mut next = table.clone();
    let caret;
    match shift {
        CellShift::Right => {
            let width = range.width();
            let mut reach = 0_usize;
            for row in &next.rows[range.rows.0..=range.rows.1] {
                if range.cells.0 > row.cells.len() {
                    return Err("That row has no such cell.".to_owned());
                }
                let after = row.properties.grid_after.unwrap_or(0) as usize;
                reach = reach.max(width.saturating_sub(after));
            }
            let mut first = None;
            for (r, row) in next.rows.iter_mut().enumerate() {
                let grows = (range.rows.0..=range.rows.1).contains(&r);
                let after = row.properties.grid_after.unwrap_or(0) as usize;
                let new_after = if grows {
                    after + reach - width
                } else {
                    after + reach
                };
                row.properties.grid_after = u32::try_from(new_after).ok().filter(|n| *n > 0);
                if grows {
                    let model = row
                        .cells
                        .get(range.cells.0)
                        .or_else(|| row.cells.last())
                        .cloned();
                    for k in 0..width {
                        let cell = cell_like(model.as_ref(), ids)?;
                        if first.is_none() {
                            first = first_paragraph_of_cell(&cell);
                        }
                        row.cells.insert(range.cells.0 + k, cell);
                    }
                }
            }
            if reach > 0 {
                let width_twips = table
                    .grid
                    .get(range.cells.0)
                    .or_else(|| table.grid.last())
                    .and_then(|column| column.width_twips);
                for _ in 0..reach {
                    next.grid.push(GridColumn { width_twips });
                }
            }
            caret = first;
        }
        CellShift::Down => {
            let height = range.height();
            if next.rows[range.rows.0..]
                .iter()
                .any(|row| row.cells.len() <= range.cells.1)
            {
                return Err(refused!(
                    "table.shift-short-row",
                    "A row below is too short to move these cells down."
                )
                .to_owned());
            }
            let last = next.rows.last().cloned().ok_or("empty table")?;
            for _ in 0..height {
                let mut cells = Vec::with_capacity(last.cells.len());
                for model in &last.cells {
                    cells.push(cell_like(Some(model), ids)?);
                }
                next.rows.push(TableRow {
                    id: mint(ids)?,
                    properties: TableRowProperties {
                        header: false,
                        ..last.properties.clone()
                    },
                    cells,
                });
            }
            let total = next.rows.len();
            for c in range.cells.0..=range.cells.1 {
                for r in (range.rows.0 + height..total).rev() {
                    let moved = next.rows[r - height].cells[c].clone();
                    next.rows[r].cells[c] = moved;
                }
                for r in range.rows.0..range.rows.0 + height {
                    let model = next.rows[r].cells[c].clone();
                    next.rows[r].cells[c] = cell_like(Some(&model), ids)?;
                }
            }
            caret = first_paragraph_of_cell(&next.rows[range.rows.0].cells[range.cells.0]);
        }
        CellShift::Left | CellShift::Up => {
            return Err("insert shifts cells right or down".to_owned());
        }
    }
    sync_cell_widths(&mut next);
    Ok(TableEdit {
        operations: vec![Operation::ReplaceTable {
            table: table.id,
            replacement: Box::new(next),
        }],
        caret,
    })
}

pub fn delete_cells(
    table: &Table,
    range: CellRange,
    shift: CellShift,
    ids: MintId<'_>,
) -> Result<TableEdit, String> {
    shiftable(table)?;
    if range.rows.1 >= table.rows.len() {
        return Err("That table has no such row.".to_owned());
    }
    let mut next = table.clone();
    match shift {
        CellShift::Left => {
            for row in &mut next.rows[range.rows.0..=range.rows.1] {
                if range.cells.0 >= row.cells.len() {
                    continue;
                }
                let end = (range.cells.1 + 1).min(row.cells.len());
                let removed = end - range.cells.0;
                row.cells.drain(range.cells.0..end);
                let after = row.properties.grid_after.unwrap_or(0) as usize + removed;
                row.properties.grid_after = u32::try_from(after).ok().filter(|n| *n > 0);
            }
            next.rows.retain(|row| !row.cells.is_empty());
            if next.rows.is_empty() {
                return Err(refused!(
                    "table.shift-empties-table",
                    "That would delete every cell. Delete the table instead."
                )
                .to_owned());
            }
        }
        CellShift::Up => {
            let height = range.height();
            let total = next.rows.len();
            if next.rows[range.rows.0..]
                .iter()
                .any(|row| row.cells.len() <= range.cells.1)
            {
                return Err(refused!(
                    "table.shift-short-row",
                    "A row below is too short to move these cells up."
                )
                .to_owned());
            }
            for c in range.cells.0..=range.cells.1 {
                for r in range.rows.0..total {
                    if r + height < total {
                        let moved = next.rows[r + height].cells[c].clone();
                        next.rows[r].cells[c] = moved;
                    } else {
                        let model = next.rows[r].cells[c].clone();
                        next.rows[r].cells[c] = cell_like(Some(&model), ids)?;
                    }
                }
            }
        }
        CellShift::Right | CellShift::Down => {
            return Err("delete shifts cells left or up".to_owned());
        }
    }
    sync_cell_widths(&mut next);
    let row = range.rows.0.min(next.rows.len() - 1);
    let caret = next.rows[row]
        .cells
        .get(range.cells.0)
        .or_else(|| next.rows[row].cells.last())
        .and_then(first_paragraph_of_cell);
    Ok(TableEdit {
        operations: vec![Operation::ReplaceTable {
            table: table.id,
            replacement: Box::new(next),
        }],
        caret,
    })
}

pub fn text_direction_named(name: &str) -> Result<Option<TextDirection>, String> {
    match name {
        "horizontal" => Ok(None),
        "rotateDown" | "rotate_down" => Ok(Some(TextDirection::TbRl)),
        "rotateUp" | "rotate_up" => Ok(Some(TextDirection::BtLr)),
        _ => Err("text direction must be horizontal, rotateDown or rotateUp".to_owned()),
    }
}

#[must_use]
pub const fn text_direction_name(direction: Option<TextDirection>) -> &'static str {
    match direction {
        Some(TextDirection::TbRl) => "rotateDown",
        Some(TextDirection::BtLr) => "rotateUp",
        Some(TextDirection::LrTb) | None => "horizontal",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::docs::model::v1::VerticalMerge;

    fn ids() -> impl FnMut() -> Option<NodeId> {
        let mut next = 1_000_u64;
        move || {
            next += 1;
            NodeId::from_parts(9, next).ok()
        }
    }

    fn id(n: u64) -> NodeId {
        NodeId::from_parts(1, n).expect("non-zero")
    }

    fn run(n: u64, text: &str) -> InlineNode {
        InlineNode::Run(Run {
            id: id(n),
            properties: RunProperties::default().into(),
            text: text.to_owned(),
        })
    }

    fn paragraph(n: u64, inlines: Vec<InlineNode>) -> Paragraph {
        Paragraph {
            id: id(n),
            properties: ParagraphProperties::default().into(),
            inlines,
        }
    }

    fn text_of(paragraph: &Paragraph) -> String {
        paragraph
            .inlines
            .iter()
            .map(|inline| match inline {
                InlineNode::Run(run) => run.text.clone(),
                InlineNode::Tab(_) => "\t".to_owned(),
                _ => String::new(),
            })
            .collect()
    }

    fn grid(rows: usize, columns: usize) -> Table {
        let mut n = 100;
        let mut next = || {
            n += 1;
            n
        };
        Table {
            id: id(1),
            grid: (0..columns)
                .map(|_| GridColumn {
                    width_twips: Some(1000),
                })
                .collect(),
            grid_change: None,
            properties: TableProperties::default(),
            rows: (0..rows)
                .map(|r| TableRow {
                    id: id(next()),
                    properties: TableRowProperties::default(),
                    cells: (0..columns)
                        .map(|c| TableCell {
                            id: id(next()),
                            properties: TableCellProperties::default(),
                            blocks: vec![BlockNode::Paragraph(paragraph(
                                next(),
                                vec![run(next(), &format!("{r}{c}"))],
                            ))],
                        })
                        .collect(),
                })
                .collect(),
        }
    }

    fn options(separator: Separator, columns: u32, autofit: Autofit) -> TextToTable {
        TextToTable {
            separator,
            columns,
            autofit,
            content_width: 9000,
        }
    }

    #[test]
    fn each_look_option_flips_exactly_its_own_bit() {
        let table = grid(2, 2);
        for option in LookOption::ALL {
            for on in [true, false] {
                let ops = set_look_option(&table, option, on);
                let Operation::SetTableProperties { properties, .. } = &ops[0] else {
                    panic!("expected SetTableProperties");
                };
                assert_eq!(option.is_on(&properties.look), on, "{}", option.name());
                for other in LookOption::ALL.into_iter().filter(|o| *o != option) {
                    assert_eq!(
                        other.is_on(&properties.look),
                        other.is_on(&table.properties.look),
                        "{} moved {}",
                        option.name(),
                        other.name()
                    );
                }
            }
        }
        let ops = set_look_option(&table, LookOption::BandedRows, false);
        let Operation::SetTableProperties { properties, .. } = &ops[0] else {
            panic!();
        };
        assert!(properties.look.no_h_band);
    }

    #[test]
    fn a_column_count_below_the_widest_row_is_raised_to_it() {
        let row = paragraph(10, vec![run(11, "a;b;c")]);
        assert_eq!(text_to_table_columns(&[&row], Separator::Semicolon), 3);
        let mut mint = ids();
        let edit = text_to_table(
            None,
            0,
            &[&row],
            options(Separator::Semicolon, 1, Autofit::Fixed),
            &mut mint,
        )
        .expect("converts");
        let Operation::InsertTable { table, .. } = &edit.operations[1] else {
            panic!();
        };
        assert_eq!(
            table.grid.len(),
            3,
            "no text is dropped by a too-small count"
        );
    }

    #[test]
    fn table_to_text_joins_cells_with_the_separator_and_is_inserted_before_the_delete() {
        let table = grid(2, 3);
        let mut mint = ids();
        let edit =
            table_to_text(None, 4, &table, Separator::Tab, false, &mut mint).expect("converts");
        let Operation::InsertBlocks { blocks, index, .. } = &edit.operations[0] else {
            panic!("the text goes in first");
        };
        assert_eq!(*index, 4);
        assert!(matches!(edit.operations[1], Operation::DeleteTable { .. }));
        let lines: Vec<String> = blocks
            .iter()
            .map(|b| match b {
                BlockNode::Paragraph(p) => text_of(p),
                _ => String::new(),
            })
            .collect();
        assert_eq!(lines, vec!["00\t01\t02", "10\t11\t12"]);

        let edit = table_to_text(None, 0, &table, Separator::Paragraph, false, &mut mint)
            .expect("converts");
        let Operation::InsertBlocks { blocks, .. } = &edit.operations[0] else {
            panic!();
        };
        assert_eq!(
            blocks.len(),
            6,
            "one paragraph per cell for paragraph marks"
        );

        let edit = table_to_text(None, 0, &table, Separator::Other('|'), false, &mut mint)
            .expect("converts");
        let Operation::InsertBlocks { blocks, .. } = &edit.operations[0] else {
            panic!();
        };
        let BlockNode::Paragraph(p) = &blocks[0] else {
            panic!();
        };
        assert_eq!(p.inlines.len(), 1);
        assert_eq!(text_of(p), "00|01|02");
    }

    #[test]
    fn a_nested_table_is_kept_unless_asked_to_convert_it() {
        let mut outer = grid(1, 2);
        let mut inner = grid(1, 2);
        inner.id = id(900);
        for (i, row) in inner.rows.iter_mut().enumerate() {
            row.id = id(901 + i as u64);
        }
        let mut n = 950;
        for row in &mut inner.rows {
            for cell in &mut row.cells {
                n += 1;
                cell.id = id(n);
                for block in &mut cell.blocks {
                    if let BlockNode::Paragraph(p) = block {
                        n += 1;
                        p.id = id(n);
                        for inline in &mut p.inlines {
                            if let InlineNode::Run(r) = inline {
                                n += 1;
                                r.id = id(n);
                            }
                        }
                    }
                }
            }
        }
        outer.rows[0].cells[1]
            .blocks
            .push(BlockNode::Table(Box::new(inner)));
        let mut mint = ids();
        let kept =
            table_to_text_blocks(&outer, Separator::Tab, false, &mut mint).expect("converts");
        assert!(kept.iter().any(|b| matches!(b, BlockNode::Table(_))));
        let flat = table_to_text_blocks(&outer, Separator::Tab, true, &mut mint).expect("converts");
        assert!(flat.iter().all(|b| matches!(b, BlockNode::Paragraph(_))));
    }

    #[test]
    fn a_split_through_a_vertical_merge_closes_it_on_both_sides() {
        let mut table = grid(3, 1);
        table.rows[0].cells[0].properties.vertical_merge = Some(VerticalMerge::Restart);
        table.rows[1].cells[0].properties.vertical_merge = Some(VerticalMerge::Continue);
        let mut mint = ids();
        let (ops, _) = split_table(None, 0, &table, 1, &mut mint).expect("splits");
        let Operation::ReplaceTable { replacement, .. } = &ops[0] else {
            panic!();
        };
        assert_eq!(replacement.rows[0].cells[0].properties.vertical_merge, None);
        let Operation::InsertBlocks { blocks, .. } = &ops[1] else {
            panic!();
        };
        let BlockNode::Table(second) = &blocks[1] else {
            panic!();
        };
        assert_eq!(second.rows[0].cells[0].properties.vertical_merge, None);
    }

    #[test]
    fn a_shift_refuses_a_merged_table_by_name() {
        let mut table = grid(2, 2);
        table.rows[0].cells[0].properties.grid_span = Some(2);
        table.rows[0].cells.pop();
        let mut mint = ids();
        let range = CellRange::between((0, 0), (0, 0));
        let refused = insert_cells(&table, range, CellShift::Right, &mut mint).unwrap_err();
        assert!(refused.contains("merged"), "{refused}");
        let refused = delete_cells(&table, range, CellShift::Up, &mut mint).unwrap_err();
        assert!(refused.contains("merged"), "{refused}");
    }

    #[test]
    fn text_direction_names_round_trip() {
        for name in ["horizontal", "rotateDown", "rotateUp"] {
            assert_eq!(
                text_direction_name(text_direction_named(name).unwrap()),
                name
            );
        }
        assert!(text_direction_named("diagonal").is_err());
    }

    #[test]
    fn a_nested_table_spans_its_cell_less_the_margins() {
        let table = grid(1, 2);
        assert_eq!(
            cell_content_width(&table, 0, 1),
            Some(1000 - 2 * DEFAULT_CELL_MARGIN_LR)
        );
    }
}
