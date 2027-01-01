// SPDX-License-Identifier: Apache-2.0

use std::str::FromStr;

use crate::docs::command::table_tools::{
    self, Autofit, CellRange, CellShift, LookOption, Separator, TextToTable,
};
use crate::docs::edit::{
    Pos, find_table, locate_cell, locate_table_cell, locate_table_row, refused,
};
use crate::docs::model::NodeId;
use crate::docs::model::v1::{Document, Paragraph, Table};
use wasm_bindgen::prelude::*;

use crate::docs::wasm::{EditResult, HistoryKind, WasmDocument, to_js};

fn table_at(document: &Document, node: NodeId) -> Result<(Table, usize, usize), String> {
    let refusal = || refused!("table.caret-outside", "Put the caret in a table first.").to_owned();
    let (table, row, _) = locate_table_row(document, node).ok_or_else(refusal)?;
    let (_, cell) = locate_table_cell(document, node).ok_or_else(refusal)?;
    let table = find_table(document, table).ok_or_else(refusal)?.clone();
    Ok((table, row as usize, cell as usize))
}

fn range_at(document: &Document, anchor: &str, focus: &str) -> Result<(Table, CellRange), String> {
    let anchor = NodeId::from_str(anchor).map_err(|_| "invalid node id".to_owned())?;
    let (table, row, cell) = table_at(document, anchor)?;
    let other = if focus.is_empty() {
        (row, cell)
    } else {
        let focus = NodeId::from_str(focus).map_err(|_| "invalid node id".to_owned())?;
        let (focus_table, r, c) = table_at(document, focus)?;
        if focus_table.id != table.id {
            return Err("the two cells are in different tables".to_owned());
        }
        (r, c)
    };
    Ok((table, CellRange::between((row, cell), other)))
}

fn table_place(document: &Document, table: NodeId) -> Result<(Option<NodeId>, usize), String> {
    crate::docs::command::references::locate_block(document, table).ok_or_else(|| {
        refused!(
            "table.body-only",
            "This works on tables in the document body, not in a header, footer or note."
        )
        .to_owned()
    })
}

impl WasmDocument {
    fn page_content_width(&self) -> i32 {
        let c = &self.default_config;
        c.page_size.width.raw() - c.margin_start.raw() - c.margin_end.raw()
    }

    fn content_width_in(&self, container: Option<NodeId>, paragraph: NodeId) -> i32 {
        table_tools::content_width_in(
            &self.document,
            container,
            paragraph,
            self.page_content_width(),
        )
    }

    fn paragraph_run(
        &self,
        from: &str,
        to: &str,
    ) -> Result<(Option<NodeId>, usize, Vec<Paragraph>), String> {
        let outside = || {
            refused!(
                "table.convert-outside",
                "Select paragraphs in the document body or in one table cell."
            )
            .to_owned()
        };
        let from = NodeId::from_str(from).map_err(|_| outside())?;
        let to = if to.is_empty() {
            from
        } else {
            NodeId::from_str(to).map_err(|_| outside())?
        };
        table_tools::paragraph_run(&self.document, from, to)
    }
}

#[wasm_bindgen]
impl WasmDocument {
    #[wasm_bindgen(js_name = tableLookOptions)]
    #[must_use]
    pub fn table_look_options(&self, node: &str) -> Vec<String> {
        NodeId::from_str(node)
            .ok()
            .and_then(|node| table_at(&self.document, node).ok())
            .map(|(table, _, _)| {
                table_tools::look_options_on(&table.properties.look)
                    .into_iter()
                    .map(ToOwned::to_owned)
                    .collect()
            })
            .unwrap_or_default()
    }

    #[wasm_bindgen(js_name = setTableLookOption)]
    pub fn set_table_look_option(
        &mut self,
        node: &str,
        option: &str,
        on: bool,
    ) -> Result<EditResult, JsValue> {
        self.set_table_look_option_inner(node, option, on)
            .map_err(to_js)
    }

    #[wasm_bindgen(js_name = textToTableColumns)]
    #[must_use]
    pub fn text_to_table_columns(
        &self,
        from: &str,
        to: &str,
        separator: &str,
        character: &str,
    ) -> i32 {
        let Ok(separator) = Separator::parse(separator, character) else {
            return -1;
        };
        let Ok((_, _, paragraphs)) = self.paragraph_run(from, to) else {
            return -1;
        };
        let refs: Vec<&Paragraph> = paragraphs.iter().collect();
        i32::try_from(table_tools::text_to_table_columns(&refs, separator)).unwrap_or(-1)
    }

    #[wasm_bindgen(js_name = convertTextToTable)]
    pub fn convert_text_to_table(
        &mut self,
        from: &str,
        to: &str,
        separator: &str,
        character: &str,
        columns: u32,
        autofit: &str,
    ) -> Result<EditResult, JsValue> {
        self.convert_text_to_table_inner(from, to, separator, character, columns, autofit)
            .map_err(to_js)
    }

    #[wasm_bindgen(js_name = suggestTextToTable)]
    #[allow(clippy::too_many_arguments)]
    pub fn suggest_text_to_table(
        &mut self,
        from: &str,
        to: &str,
        separator: &str,
        character: &str,
        columns: u32,
        autofit: &str,
        author: Option<String>,
        date: Option<String>,
    ) -> Result<EditResult, JsValue> {
        self.suggest_text_to_table_inner(
            from, to, separator, character, columns, autofit, author, date,
        )
        .map_err(to_js)
    }

    #[wasm_bindgen(js_name = convertTableToText)]
    pub fn convert_table_to_text(
        &mut self,
        node: &str,
        separator: &str,
        character: &str,
        nested: bool,
    ) -> Result<EditResult, JsValue> {
        self.convert_table_to_text_inner(node, separator, character, nested)
            .map_err(to_js)
    }

    #[wasm_bindgen(js_name = splitTable)]
    pub fn split_table(&mut self, node: &str) -> Result<EditResult, JsValue> {
        self.split_table_inner(node).map_err(to_js)
    }

    #[wasm_bindgen(js_name = insertTableCells)]
    pub fn insert_table_cells(
        &mut self,
        anchor: &str,
        focus: &str,
        shift: &str,
    ) -> Result<EditResult, JsValue> {
        self.shift_table_cells_inner(anchor, focus, shift, true)
            .map_err(to_js)
    }

    #[wasm_bindgen(js_name = deleteTableCells)]
    pub fn delete_table_cells(
        &mut self,
        anchor: &str,
        focus: &str,
        shift: &str,
    ) -> Result<EditResult, JsValue> {
        self.shift_table_cells_inner(anchor, focus, shift, false)
            .map_err(to_js)
    }

    #[wasm_bindgen(js_name = cellTextDirectionAt)]
    #[must_use]
    pub fn cell_text_direction_at(&self, node: &str) -> String {
        NodeId::from_str(node)
            .ok()
            .and_then(|node| table_at(&self.document, node).ok())
            .and_then(|(table, row, cell)| {
                table
                    .rows
                    .get(row)
                    .and_then(|r| r.cells.get(cell))
                    .map(|c| table_tools::text_direction_name(c.properties.text_direction))
            })
            .unwrap_or_default()
            .to_owned()
    }

    #[wasm_bindgen(js_name = setCellTextDirection)]
    pub fn set_cell_text_direction(
        &mut self,
        anchor: &str,
        focus: &str,
        direction: &str,
    ) -> Result<EditResult, JsValue> {
        self.set_cell_text_direction_inner(anchor, focus, direction)
            .map_err(to_js)
    }
}

impl WasmDocument {
    pub(crate) fn set_table_look_option_inner(
        &mut self,
        node: &str,
        option: &str,
        on: bool,
    ) -> Result<EditResult, String> {
        let option =
            LookOption::parse(option).ok_or_else(|| "unknown table style option".to_owned())?;
        let nid = NodeId::from_str(node).map_err(|_| "invalid node id".to_owned())?;
        let (table, _, _) = table_at(&self.document, nid)?;
        let ops = table_tools::set_look_option(&table, option, on);
        self.apply_action_as(ops, HistoryKind::TableFormatting)
    }

    fn text_to_table_edit(
        &mut self,
        from: &str,
        to: &str,
        separator: &str,
        character: &str,
        columns: u32,
        autofit: &str,
    ) -> Result<(crate::docs::command::table::TableEdit, Vec<NodeId>), String> {
        let separator = Separator::parse(separator, character)?;
        let (container, index, paragraphs) = self.paragraph_run(from, to)?;
        let first = paragraphs.first().map(|p| p.id).ok_or("no paragraphs")?;
        let options = TextToTable {
            separator,
            columns,
            autofit: Autofit::parse(autofit),
            content_width: self.content_width_in(container, first),
        };
        let refs: Vec<&Paragraph> = paragraphs.iter().collect();
        let ids = &mut self.edit_ids;
        let edit = table_tools::text_to_table(container, index, &refs, options, &mut || {
            ids.next_id().ok()
        })?;
        Ok((edit, paragraphs.iter().map(|p| p.id).collect()))
    }

    pub(crate) fn convert_text_to_table_inner(
        &mut self,
        from: &str,
        to: &str,
        separator: &str,
        character: &str,
        columns: u32,
        autofit: &str,
    ) -> Result<EditResult, String> {
        let (edit, sources) =
            self.text_to_table_edit(from, to, separator, character, columns, autofit)?;
        let first = sources.first().copied().ok_or("no paragraphs")?;
        let caret = Pos::new(edit.caret.unwrap_or(first), 0);
        self.apply_action_caret_as(edit.operations, caret, HistoryKind::TableStructure)
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn suggest_text_to_table_inner(
        &mut self,
        from: &str,
        to: &str,
        separator: &str,
        character: &str,
        columns: u32,
        autofit: &str,
        author: Option<String>,
        date: Option<String>,
    ) -> Result<EditResult, String> {
        let (edit, sources) =
            self.text_to_table_edit(from, to, separator, character, columns, autofit)?;
        let author = self.resolve_author(author);
        let lowered = crate::docs::review::table_review::suggest_text_to_table(
            &self.document,
            edit.operations,
            &sources,
            &mut crate::docs::review::ReviewIds {
                nodes: &mut self.edit_ids,
                revisions: &mut self.revision_ids,
            },
            author,
            date,
        )?;
        self.commit_review(lowered)
    }

    pub(crate) fn convert_table_to_text_inner(
        &mut self,
        node: &str,
        separator: &str,
        character: &str,
        nested: bool,
    ) -> Result<EditResult, String> {
        let separator = Separator::parse(separator, character)?;
        let nid = NodeId::from_str(node).map_err(|_| "invalid node id".to_owned())?;
        let (table, _, _) = table_at(&self.document, nid)?;
        let (container, index) = table_place(&self.document, table.id)?;
        let ids = &mut self.edit_ids;
        let edit =
            table_tools::table_to_text(container, index, &table, separator, nested, &mut || {
                ids.next_id().ok()
            })?;
        let caret = Pos::new(edit.caret.unwrap_or(nid), 0);
        self.apply_action_caret_as(edit.operations, caret, HistoryKind::TableStructure)
    }

    pub(crate) fn split_table_inner(&mut self, node: &str) -> Result<EditResult, String> {
        let nid = NodeId::from_str(node).map_err(|_| "invalid node id".to_owned())?;
        let (table, row, _) = table_at(&self.document, nid)?;
        let (container, index) = table_place(&self.document, table.id)?;
        let ids = &mut self.edit_ids;
        let (ops, between) =
            table_tools::split_table(container, index, &table, row, &mut || ids.next_id().ok())?;
        self.apply_action_caret_as(ops, Pos::new(between, 0), HistoryKind::TableStructure)
    }

    pub(crate) fn shift_table_cells_inner(
        &mut self,
        anchor: &str,
        focus: &str,
        shift: &str,
        insert: bool,
    ) -> Result<EditResult, String> {
        let shift = CellShift::parse(shift)?;
        let (table, range) = range_at(&self.document, anchor, focus)?;
        let fallback = NodeId::from_str(anchor).map_err(|_| "invalid node id".to_owned())?;
        let ids = &mut self.edit_ids;
        let mut mint = || ids.next_id().ok();
        let edit = if insert {
            table_tools::insert_cells(&table, range, shift, &mut mint)?
        } else {
            table_tools::delete_cells(&table, range, shift, &mut mint)?
        };
        let caret = Pos::new(edit.caret.unwrap_or(fallback), 0);
        self.apply_action_caret_as(edit.operations, caret, HistoryKind::TableStructure)
    }

    pub(crate) fn set_cell_text_direction_inner(
        &mut self,
        anchor: &str,
        focus: &str,
        direction: &str,
    ) -> Result<EditResult, String> {
        let direction = table_tools::text_direction_named(direction)?;
        let (table, range) = range_at(&self.document, anchor, focus)?;
        let cells = crate::docs::command::table::range_cells(
            &table,
            (range.rows.0, range.cells.0),
            (range.rows.1, range.cells.1),
        )?;
        let ops = crate::docs::command::table::set_cell_properties(cells, |properties| {
            properties.text_direction = direction;
        });
        self.apply_action_as(ops, HistoryKind::TableFormatting)
    }

    pub(crate) fn table_insertion_point(&self, node: NodeId) -> (Option<NodeId>, usize, i32) {
        if let Some((_, cell)) = locate_cell(&self.document, node)
            && let Some((Some(container), index)) =
                crate::docs::command::references::locate_block(&self.document, node)
            && container == cell
        {
            return (
                Some(cell),
                index + 1,
                self.content_width_in(Some(cell), node),
            );
        }
        (
            None,
            crate::docs::command::table::body_index_after(&self.document, node),
            self.page_content_width(),
        )
    }
}
