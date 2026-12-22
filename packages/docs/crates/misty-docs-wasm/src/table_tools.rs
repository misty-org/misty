// SPDX-License-Identifier: Apache-2.0

//! The editor's table tools: style options, converting between text and tables,
//! splitting a table, inserting and deleting cells with a shift, nesting a table
//! in a cell, and cell text direction (`docs/153` table rows; `109` RM-26,
//! RM-27, RM-37).
//!
//! The lowerings are `misty_docs_command::table_tools`, shared with agents
//! (`docs/181` §4.2 step 1); this module resolves what the editor names — the
//! caret's paragraph, the two corners of a cell range, the paragraphs of a
//! selection — and applies the result as one undoable action. Every binding has
//! an `_inner` twin returning `Result<_, String>`, because a native test cannot
//! build the `JsValue` the boundary returns.
//!
//! # Complexity
//!
//! Resolving a node is the existing O(document) id lookup every table command
//! already makes (`locate_table_row`, `locate_block`); the work after it is
//! O(cells of the table) or O(inlines of the converted paragraphs). None of it
//! is on a keystroke path.

use std::str::FromStr;

use misty_docs_command::table_tools::{
    self, Autofit, CellRange, CellShift, LookOption, Separator, TextToTable,
};
use misty_docs_edit::{Pos, find_table, locate_cell, locate_table_cell, locate_table_row, refused};
use misty_docs_model::NodeId;
use misty_docs_model::v1::{Document, Paragraph, Table};
use wasm_bindgen::prelude::*;

use crate::{EditResult, HistoryKind, WasmDocument, to_js};

/// The table holding paragraph `node`, with the row and cell index of the
/// paragraph's cell. O(document).
fn table_at(document: &Document, node: NodeId) -> Result<(Table, usize, usize), String> {
    let refusal = || refused!("table.caret-outside", "Put the caret in a table first.").to_owned();
    let (table, row, _) = locate_table_row(document, node).ok_or_else(refusal)?;
    let (_, cell) = locate_table_cell(document, node).ok_or_else(refusal)?;
    let table = find_table(document, table).ok_or_else(refusal)?.clone();
    Ok((table, row as usize, cell as usize))
}

/// The cell range between `anchor` and `focus` (`""` = the anchor's cell
/// alone), both in the same table. O(document).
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

/// Where table `table` sits: its container and index. O(document).
fn table_place(document: &Document, table: NodeId) -> Result<(Option<NodeId>, usize), String> {
    misty_docs_command::references::locate_block(document, table).ok_or_else(|| {
        refused!(
            "table.body-only",
            "This works on tables in the document body, not in a header, footer or note."
        )
        .to_owned()
    })
}

impl WasmDocument {
    /// The content width of the document's default page, in twips. O(1).
    fn page_content_width(&self) -> i32 {
        let c = &self.default_config;
        c.page_size.width.raw() - c.margin_start.raw() - c.margin_end.raw()
    }

    /// The width a table made in `container` should span (shared with
    /// agents: `table_tools::content_width_in`). O(document).
    fn content_width_in(&self, container: Option<NodeId>, paragraph: NodeId) -> i32 {
        table_tools::content_width_in(
            &self.document,
            container,
            paragraph,
            self.page_content_width(),
        )
    }

    /// The paragraphs `from..=to` (`""` = `from` alone), through the lowering
    /// agents use too (`table_tools::paragraph_run`).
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
    /// The table style options on for the table holding `node`, by name
    /// (`headerRow`, `firstColumn`, `totalRow`, `lastColumn`, `bandedRows`,
    /// `bandedColumns`); empty outside a table. **O(document)** for the lookup.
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

    /// Turns one table style option (`w:tblLook`) on or off for the table
    /// holding `node`. One undoable step.
    ///
    /// # Errors
    /// Not in a table, or an unknown option name.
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

    /// The Convert Text to Table dialog's suggested column count for the
    /// paragraphs `from..=to` at `separator` (`paragraph`, `tab`, `comma`,
    /// `semicolon`, `other` with `character`), or `-1` when they cannot be
    /// converted. **O(document)** to resolve.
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

    /// Converts the paragraphs `from..=to` into a table (Insert ▸ Table ▸
    /// Convert Text to Table): `separator` and `character` as for
    /// [`textToTableColumns`](Self::text_to_table_columns), `columns` (`0` =
    /// what the text needs), `autofit` `fixed` / `contents` / `window`. The
    /// caret goes to the first cell. One undoable step.
    ///
    /// # Errors
    /// The paragraphs are not consecutive in one container, the separator is
    /// unknown or empty, or the table would be too wide.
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

    /// [`convertTextToTable`](Self::convert_text_to_table) in Suggesting mode
    /// (`docs/183` §24): the table is a tracked insertion before the paragraphs,
    /// which stay struck through until a reviewer decides, so Reject restores
    /// them exactly. `author` and `date` as for the other `suggest*` calls. One
    /// undoable step.
    ///
    /// # Errors
    /// As `convertTextToTable`, and paragraphs that already carry tracked
    /// changes or hold objects other than text and tabs.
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

    /// Converts the table holding `node` to text (Table ▸ Convert to Text):
    /// `separator` and `character` as above, `nested` converting nested tables
    /// too. One undoable step.
    ///
    /// # Errors
    /// Not in a body table, or an unknown or empty separator.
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

    /// Splits the table holding `node` so the caret's row starts a second
    /// table (Word's Split Table, Ctrl/Cmd+Shift+Enter); in the first row, an
    /// empty paragraph goes above the table instead. The caret goes to the
    /// paragraph between, as Word's does. One undoable step.
    ///
    /// # Errors
    /// Not in a body table.
    #[wasm_bindgen(js_name = splitTable)]
    pub fn split_table(&mut self, node: &str) -> Result<EditResult, JsValue> {
        self.split_table_inner(node).map_err(to_js)
    }

    /// Inserts cells at the range between `anchor` and `focus` (`""` = the
    /// anchor's cell) with `shift` `right` or `down` (Word's Insert Cells). One
    /// undoable step.
    ///
    /// # Errors
    /// Not in a table, a merged table, or another shift.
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

    /// Deletes the cells of the range between `anchor` and `focus` with
    /// `shift` `left` or `up` (Word's Delete Cells). One undoable step.
    ///
    /// # Errors
    /// Not in a table, a merged table, another shift, or a delete that would
    /// leave no cells.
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

    /// The text direction of the cell holding `node`: `horizontal`,
    /// `rotateDown` or `rotateUp`; empty outside a table. **O(document).**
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

    /// Sets the text direction (`horizontal`, `rotateDown`, `rotateUp`) of
    /// every cell in the range between `anchor` and `focus` (`""` = the
    /// anchor's cell), each merged cell once. One undoable step.
    ///
    /// # Errors
    /// Not in a table, or an unknown direction.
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
    /// See [`WasmDocument::set_table_look_option`].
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

    /// The untracked conversion of `from..=to`, with the source paragraphs' ids.
    fn text_to_table_edit(
        &mut self,
        from: &str,
        to: &str,
        separator: &str,
        character: &str,
        columns: u32,
        autofit: &str,
    ) -> Result<(misty_docs_command::table::TableEdit, Vec<NodeId>), String> {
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

    /// See [`WasmDocument::convert_text_to_table`].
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

    /// See [`WasmDocument::suggest_text_to_table`].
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
        let lowered = misty_docs_review::table_review::suggest_text_to_table(
            &self.document,
            edit.operations,
            &sources,
            &mut misty_docs_review::ReviewIds {
                nodes: &mut self.edit_ids,
                revisions: &mut self.revision_ids,
            },
            author,
            date,
        )?;
        self.commit_review(lowered)
    }

    /// See [`WasmDocument::convert_table_to_text`].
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

    /// See [`WasmDocument::split_table`].
    pub(crate) fn split_table_inner(&mut self, node: &str) -> Result<EditResult, String> {
        let nid = NodeId::from_str(node).map_err(|_| "invalid node id".to_owned())?;
        let (table, row, _) = table_at(&self.document, nid)?;
        let (container, index) = table_place(&self.document, table.id)?;
        let ids = &mut self.edit_ids;
        let (ops, between) =
            table_tools::split_table(container, index, &table, row, &mut || ids.next_id().ok())?;
        self.apply_action_caret_as(ops, Pos::new(between, 0), HistoryKind::TableStructure)
    }

    /// See [`WasmDocument::insert_table_cells`] and
    /// [`WasmDocument::delete_table_cells`].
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

    /// See [`WasmDocument::set_cell_text_direction`].
    pub(crate) fn set_cell_text_direction_inner(
        &mut self,
        anchor: &str,
        focus: &str,
        direction: &str,
    ) -> Result<EditResult, String> {
        let direction = table_tools::text_direction_named(direction)?;
        let (table, range) = range_at(&self.document, anchor, focus)?;
        let cells = misty_docs_command::table::range_cells(
            &table,
            (range.rows.0, range.cells.0),
            (range.rows.1, range.cells.1),
        )?;
        let ops = misty_docs_command::table::set_cell_properties(cells, |properties| {
            properties.text_direction = direction;
        });
        self.apply_action_as(ops, HistoryKind::TableFormatting)
    }

    /// Where Insert ▸ Table puts a new table for the caret's paragraph `node`:
    /// inside the caret's table cell, after the paragraph (`docs/153`
    /// `table.nested`), when the paragraph sits directly in a cell; otherwise
    /// after the caret's top-level body block, as it always has. Returns the
    /// container, the index and the width to span. O(document).
    pub(crate) fn table_insertion_point(&self, node: NodeId) -> (Option<NodeId>, usize, i32) {
        if let Some((_, cell)) = locate_cell(&self.document, node)
            && let Some((Some(container), index)) =
                misty_docs_command::references::locate_block(&self.document, node)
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
            misty_docs_command::table::body_index_after(&self.document, node),
            self.page_content_width(),
        )
    }
}
