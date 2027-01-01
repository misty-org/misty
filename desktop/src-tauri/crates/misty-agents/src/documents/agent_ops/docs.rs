//! Steps for a document. They work on the engine's document itself and not on a session of it, because only that can
//! select words, take in Markdown and make a tracked change.

use misty_office::docs::wasm::{EditResult, WasmDocument};
use serde_json::{json, Value};

use super::docs_place::{
    find, find_one, is_given, length, markdown_marks_removed, not_there, paragraphs, spot,
    Paragraph, Span, Spot,
};
use super::fields::{color, picture, picture_kind, Op, Wrong};
use super::{Done, Engine};

const EMU_PER_PIXEL: f64 = 9_525.0;
const EMU_PER_TWIP: f64 = 635.0;
const TWIPS_PER_INCH: f64 = 1_440.0;
const HIGHLIGHTS: [&str; 16] = [
    "none",
    "yellow",
    "green",
    "cyan",
    "magenta",
    "blue",
    "red",
    "darkblue",
    "darkcyan",
    "darkgreen",
    "darkmagenta",
    "darkred",
    "darkyellow",
    "darkgray",
    "lightgray",
    "black",
];
const MARKDOWN: &str = "text.markdown";

/// A stretch of the document, from one paragraph to another.
struct Range {
    from: (String, u32),
    to: (String, u32),
}

impl From<&Span> for Range {
    fn from(span: &Span) -> Self {
        Self {
            from: (span.node.clone(), span.start),
            to: (span.node.clone(), span.end),
        }
    }
}

/// The engine keeps what it says to people aside, since its own error can't be read outside a browser.
fn said<T, E>(result: Result<T, E>) -> Result<T, String> {
    result.map_err(|_| misty_office::docs::wasm::take_last_error())
}

fn now() -> Option<String> {
    Some(chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
}

pub(super) struct Editor {
    doc: WasmDocument,
    author: Option<String>,
}

impl Editor {
    pub fn open(bytes: &[u8], author: Option<&str>) -> Result<Self, String> {
        let mut doc = said(misty_office::docs::wasm::open(bytes))?;
        let author = author
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map(str::to_owned);
        if let Some(name) = &author {
            said(doc.set_active_author(name, None, None))?;
        }
        Ok(Self { doc, author })
    }

    pub fn file(&self) -> Result<Vec<u8>, String> {
        said(self.doc.export_docx())
    }

    /// Where new paragraphs go for a place: in front of the paragraph it is in, or behind it.
    fn beside(&self, spot: &Spot) -> (String, u32) {
        let offset = if spot.before {
            0
        } else {
            self.doc.paragraph_length(&spot.node)
        };
        (spot.node.clone(), offset)
    }

    /// New paragraphs, from Markdown where the text can take them and line by line in a cell, a header or a note.
    fn put(&mut self, spot: &Spot, markdown: &str) -> Result<(), String> {
        let (node, offset) = self.beside(spot);
        let (first, last) = (self.doc.first_position(), self.doc.last_position());
        let was_empty = first.node() == last.node() && self.doc.paragraph_length(&last.node()) == 0;
        let put = said(
            self.doc
                .insert_document_file(&node, offset, markdown.as_bytes(), MARKDOWN),
        );
        match put {
            Ok(_) => {
                let last = self.doc.last_position().node();
                // The line an empty document starts with would be left at its end.
                if was_empty && self.doc.paragraph_length(&last) == 0 {
                    // A table has to have one behind it, and then it stays.
                    let _ = said(self.doc.delete_backward(&last, 0));
                }
                Ok(())
            }
            Err(why) if why.contains("insertion point in the document body") => {
                let lines: Vec<String> = markdown
                    .lines()
                    .map(markdown_marks_removed)
                    .filter(|line| !line.is_empty())
                    .collect();
                let mut text = lines.join("\n");
                if self.doc.paragraph_length(&node) > 0 {
                    text = if spot.before {
                        format!("{text}\n")
                    } else {
                        format!("\n{text}")
                    };
                }
                self.type_text(&node, offset, &text)
            }
            Err(why) => Err(why),
        }
    }

    /// Text at a point, with a new paragraph for each line.
    fn type_text(&mut self, node: &str, offset: u32, text: &str) -> Result<(), String> {
        self.type_over(node, offset, offset, text)
    }

    fn type_over(&mut self, node: &str, start: u32, end: u32, text: &str) -> Result<(), String> {
        let text = text.replace("\r\n", "\n");
        if text.is_empty() {
            if start < end {
                said(self.doc.delete_selection(node, start, node, end))?;
            }
            return Ok(());
        }
        if !text.contains('\n') && start < end {
            said(self.doc.replace_selection(node, start, node, end, text))?;
            return Ok(());
        }
        said(
            self.doc
                .insert_plain_text_as(node, start, node, end, text, "paste"),
        )?;
        Ok(())
    }

    /// An empty paragraph of its own for something that isn't text.
    fn new_paragraph(&mut self, spot: &Spot) -> Result<String, String> {
        const HOLDER: &str = "misty-new-paragraph";
        self.put(spot, HOLDER)?;
        let node = paragraphs(&self.doc)
            .into_iter()
            .find(|paragraph| paragraph.text == HOLDER)
            .map(|paragraph| paragraph.node)
            .ok_or("A new paragraph couldn't be made there.")?;
        self.type_over(&node, 0, length(HOLDER), "")?;
        Ok(node)
    }

    fn all_text(&self) -> Range {
        let last = self.doc.last_position().node();
        let len = self.doc.paragraph_length(&last);
        Range {
            from: (self.doc.first_position().node(), 0),
            to: (last, len),
        }
    }

    fn paragraph(&self, node: &str) -> Range {
        Range {
            from: (node.to_owned(), 0),
            to: (node.to_owned(), self.doc.paragraph_length(node)),
        }
    }

    /// What `format` works on: a passage, a paragraph, or the whole text.
    fn ranges(&self, op: &Op) -> Result<Vec<Range>, Wrong> {
        let all = op.flag("all")?.unwrap_or(false);
        if op.get("find").is_some() {
            let passage = op.need_words("find")?;
            let found = if all {
                find(&self.doc, passage)
            } else {
                find_one(&self.doc, "find", passage)?
            };
            if found.spans.is_empty() {
                return Err(not_there("find", passage));
            }
            return Ok(found.spans.iter().map(Range::from).collect());
        }
        if is_given(op) {
            let spot = spot(&self.doc, op)?;
            if !spot.in_line {
                return Ok(vec![self.paragraph(&spot.node)]);
            }
            // The paragraph behind the one these words are in, or the one in front of it.
            let all = paragraphs(&self.doc);
            let here = all.iter().position(|p| p.node == spot.node);
            let there = match here {
                Some(here) if spot.before => here.checked_sub(1),
                Some(here) => Some(here + 1),
                None => None,
            };
            let node = there.and_then(|index| all.get(index)).ok_or_else(|| {
                Wrong::Failed("there is no paragraph on that side of it.".to_owned())
            })?;
            return Ok(vec![self.paragraph(&node.node)]);
        }
        if all {
            return Ok(vec![self.all_text()]);
        }
        Err(Wrong::Shape(
            "Say what to format: `find`, `at` with a node ID, or `all`: true.".to_owned(),
        ))
    }

    fn insert(&mut self, op: &Op) -> Result<(), Wrong> {
        let text = op.need_words("text")?;
        let spot = spot(&self.doc, op)?;
        if op.flag("inline")?.unwrap_or(false) {
            if text.contains('\n') {
                return Err(Wrong::Shape(
                    "`inline` types inside a line, so `text` has to be one line.".to_owned(),
                ));
            }
            self.type_text(&spot.node, spot.offset, text)?;
            return Ok(());
        }
        Ok(self.put(&spot, text)?)
    }

    fn replace(&mut self, op: &Op, done: &mut Done) -> Result<(), Wrong> {
        let passage = op.need_words("find")?;
        let with = op.need_text("replace")?;
        let all = op.flag("all")?.unwrap_or(true);
        let mut found = find(&self.doc, passage);
        if found.spans.is_empty() {
            return Err(not_there("find", passage));
        }
        if !all {
            found.spans.truncate(1);
        }
        let with = new_words(with, found.without_marks);
        // From the last to the first, so that the places still to come stay where they are.
        for span in found.spans.iter().rev() {
            self.type_over(&span.node, span.start, span.end, &with)?;
        }
        done.count += found.spans.len() - 1;
        Ok(())
    }

    fn suggest(&mut self, op: &Op, done: &mut Done) -> Result<(), Wrong> {
        let passage = op.need_words("find")?;
        let with = op.need_text("replace")?;
        let all = op.flag("all")?.unwrap_or(false);
        let found = if all {
            find(&self.doc, passage)
        } else {
            find_one(&self.doc, "find", passage)?
        };
        if found.spans.is_empty() {
            return Err(not_there("find", passage));
        }
        let with = new_words(with, found.without_marks);
        if with.contains('\n') {
            return Err(Wrong::Shape(
                "`replace` has to be one line for a suggestion.".to_owned(),
            ));
        }
        for span in found.spans.iter().rev() {
            let (node, start, end) = (span.node.as_str(), span.start, span.end);
            let author = self.author.clone();
            said(if with.is_empty() {
                self.doc.suggest_delete(node, start, end, author, now())
            } else {
                self.doc
                    .suggest_replace(node, start, end, &with, author, now(), None)
            })?;
        }
        done.count += found.spans.len() - 1;
        Ok(())
    }

    fn comment(&mut self, op: &Op) -> Result<(), Wrong> {
        let key = if op.get("body").is_some() {
            "body"
        } else {
            "text"
        };
        let text = op.need_words(key)?;
        let range = if op.get("find").is_some() {
            let passage = op.need_words("find")?;
            Range::from(&find_one(&self.doc, "find", passage)?.spans[0])
        } else {
            let spot = spot(&self.doc, op)?;
            // Words that say where it goes are the words it is about.
            let words = op.text("after")?.or(op.text("before")?);
            match words {
                Some(words) if spot.in_line => {
                    Range::from(&find_one(&self.doc, "after", words)?.spans[0])
                }
                _ => self.paragraph(&spot.node),
            }
        };
        said(self.doc.add_comment(
            &range.from.0,
            range.from.1,
            &range.to.0,
            range.to.1,
            text,
            self.author.clone(),
            None,
            now(),
        ))?;
        Ok(())
    }

    fn comment_ids(&self) -> Vec<String> {
        ids_of(&self.doc.list_comments())
    }

    /// The ID of a comment or a tracked change that is there.
    fn known_id<'a>(&self, op: &Op<'a>, key: &str, known: &[String]) -> Result<&'a str, Wrong> {
        let id = op.need_words(key)?.trim();
        if known.iter().any(|known| known == id) {
            return Ok(id);
        }
        Err(Wrong::Failed(format!(
            "there is no `{key}` `{id}`. docs_read lists the ones there are."
        )))
    }

    fn decide(&mut self, op: &Op) -> Result<(), Wrong> {
        let accept = op.flag("accept")?.ok_or_else(|| op.missing("accept"))?;
        let known = ids_of(&self.doc.list_revisions());
        if op.get("revisionId").is_some() {
            let id = self.known_id(op, "revisionId", &known)?;
            said(self.doc.decide_revision(id, accept))?;
            return Ok(());
        }
        if known.is_empty() {
            return Err(Wrong::Failed("there are no tracked changes.".to_owned()));
        }
        said(self.doc.decide_all_revisions(accept))?;
        Ok(())
    }

    fn style_named(&self, name: &str) -> Result<String, Wrong> {
        let styles = self.doc.list_styles();
        let wanted = name.trim();
        // A new document calls them "heading 1" and Word shows "Heading 1".
        styles
            .iter()
            .find(|style| style.eq_ignore_ascii_case(wanted))
            .cloned()
            .ok_or_else(|| {
                Wrong::Failed(format!(
                    "there is no style `{wanted}` in this document. There are: {}.",
                    styles.join(", ")
                ))
            })
    }

    fn format(&mut self, op: &Op) -> Result<(), Wrong> {
        let ranges = self.ranges(op)?;
        let clear = op.flag("clear")?.unwrap_or(false);
        let style = op
            .text("style")?
            .map(|name| self.style_named(name))
            .transpose()?;
        let font = op.text("font")?;
        let size = op.number("size")?;
        let paint = op
            .text("color")?
            .map(|text| rgb("color", text))
            .transpose()?;
        let highlight = op.choice("highlight", &HIGHLIGHTS)?;
        let (bold, italic) = (op.flag("bold")?, op.flag("italic")?);
        let (underline, strike) = (op.flag("underline")?, op.flag("strike")?);
        let alignment = op.choice("alignment", &["left", "center", "right", "justify"])?;
        let list = op.choice("list", &["bullet", "numbered", "checklist", "none"])?;
        let spacing = op.number("lineSpacing")?;
        if spacing.is_some_and(|lines| !(0.5..=10.0).contains(&lines)) {
            return Err(Wrong::Shape(
                "`lineSpacing` is a number of lines, such as 1, 1.5 or 2.".to_owned(),
            ));
        }
        let toggles = [bold, italic, underline, strike]
            .iter()
            .any(Option::is_some);
        let nothing = !clear
            && !toggles
            && style.is_none()
            && font.is_none()
            && size.is_none()
            && paint.is_none()
            && highlight.is_none()
            && alignment.is_none()
            && list.is_none()
            && spacing.is_none();
        if nothing {
            return Err(Wrong::Shape("It says nothing to change.".to_owned()));
        }
        for range in &ranges {
            let ((sn, so), (en, eo)) = (&range.from, &range.to);
            let (so, eo) = (*so, *eo);
            let doc = &mut self.doc;
            if clear {
                said(doc.clear_formatting(sn, so, en, eo))?;
            }
            if let Some(style) = &style {
                said(doc.set_paragraph_style(sn, so, en, eo, style))?;
            }
            if let Some(font) = font {
                said(doc.set_font(sn, so, en, eo, font.to_owned()))?;
            }
            if let Some(size) = size {
                said(doc.set_font_size(sn, so, en, eo, size as f32))?;
            }
            if let Some((r, g, b)) = paint {
                said(doc.set_text_color(sn, so, en, eo, r, g, b))?;
            }
            if let Some(name) = highlight {
                said(doc.set_highlight(sn, so, en, eo, name))?;
            }
            if toggles {
                said(doc.format_selection(sn, so, en, eo, bold, italic, underline, strike))?;
            }
            if let Some(side) = alignment {
                said(doc.set_alignment(sn, so, en, eo, side))?;
            }
            if let Some(lines) = spacing {
                said(doc.set_line_spacing(sn, so, en, eo, (lines * 100.0).round() as u16))?;
            }
            if let Some(kind) = list {
                self.set_list(range, kind)?;
            }
        }
        Ok(())
    }

    /// The engine turns a list on and off with one switch, so what a paragraph is now is looked at first.
    fn set_list(&mut self, range: &Range, kind: &str) -> Result<(), String> {
        let all = paragraphs(&self.doc);
        let place = |node: &str| all.iter().position(|paragraph| paragraph.node == node);
        let (Some(first), Some(last)) = (place(&range.from.0), place(&range.to.0)) else {
            return Err("That paragraph isn't there any more.".to_owned());
        };
        let kind = if kind == "none" { "" } else { kind };
        let differs = |doc: &WasmDocument, node: &str| doc.list_style_at(node) != kind;
        // Those next to each other go together, so that they are one list.
        let mut index = first;
        while index <= last {
            let node = &all[index].node;
            if !differs(&self.doc, node) {
                index += 1;
                continue;
            }
            let was = self.doc.list_style_at(node);
            let mut until = index;
            while until < last
                && differs(&self.doc, &all[until + 1].node)
                && self.doc.list_style_at(&all[until + 1].node) == was
            {
                until += 1;
            }
            let end = &all[until];
            let turn = if kind.is_empty() { was.as_str() } else { kind };
            said(
                self.doc
                    .toggle_list(node, 0, &end.node, length(&end.text), turn),
            )?;
            index = until + 1;
        }
        Ok(())
    }

    fn insert_table(&mut self, op: &Op) -> Result<(), Wrong> {
        let cells = op.grid("cells")?.unwrap_or_default();
        let widest = cells.iter().map(Vec::len).max().unwrap_or(0);
        let rows = op
            .whole("rows")?
            .unwrap_or(if cells.is_empty() { 2 } else { 0 });
        let cols = op
            .whole("cols")?
            .unwrap_or(if cells.is_empty() { 2 } else { 0 });
        let rows = rows.max(cells.len() as u32);
        let cols = cols.max(widest as u32);
        if rows == 0 || cols == 0 || cols > 63 || rows > 2_000 {
            return Err(Wrong::Shape(
                "A table has 1 to 2000 `rows` and 1 to 63 `cols`.".to_owned(),
            ));
        }
        let spot = spot(&self.doc, op)?;
        // The engine puts one behind a paragraph, so one that goes in front stands behind the paragraph before it.
        let node = if spot.before {
            self.paragraph_before(&spot.node)
        } else {
            Some(spot.node.clone())
        };
        let node = match node {
            Some(node) => node,
            None => self.new_paragraph(&spot)?,
        };
        let mut cell = said(self.doc.insert_table(&node, rows, cols))?.node();
        for row in 0..rows as usize {
            for col in 0..cols as usize {
                let text = cells.get(row).and_then(|row| row.get(col));
                if let Some(text) = text.filter(|text| !text.is_empty()) {
                    self.type_text(&cell, 0, text)?;
                }
                let last = row + 1 == rows as usize && col + 1 == cols as usize;
                if !last {
                    cell = said(self.doc.move_table_cell(&cell, true))?.node();
                }
            }
        }
        Ok(())
    }

    /// The paragraph in front of one, if both are in the text itself and not in a table.
    fn paragraph_before(&self, node: &str) -> Option<String> {
        let all = paragraphs(&self.doc);
        let here = all.iter().position(|paragraph| paragraph.node == node)?;
        let before = &all.get(here.checked_sub(1)?)?.node;
        let in_text = |node: &str| self.doc.story_kind(node) == "body" && !self.doc.in_table(node);
        (in_text(before) && in_text(node)).then(|| before.clone())
    }

    /// A paragraph of the cell a step is about, by the words in it or by its row and column.
    fn cell(&self, op: &Op, needs: (bool, bool)) -> Result<String, Wrong> {
        if op.get("find").is_some() || is_given(op) {
            let node = if op.get("find").is_some() {
                let passage = op.need_words("find")?;
                find_one(&self.doc, "find", passage)?.spans[0].node.clone()
            } else {
                spot(&self.doc, op)?.node
            };
            if !self.doc.in_table(&node) {
                return Err(Wrong::Failed("that isn't in a table.".to_owned()));
            }
            return Ok(node);
        }
        let mut tables: Vec<(String, Vec<Paragraph>)> = Vec::new();
        for paragraph in paragraphs(&self.doc) {
            let info = self.doc.table_info(&paragraph.node);
            if !info.found() {
                continue;
            }
            match tables.iter_mut().find(|(table, _)| *table == info.table()) {
                Some((_, inside)) => inside.push(paragraph),
                None => tables.push((info.table(), vec![paragraph])),
            }
        }
        let index = op.whole("table")?;
        if index.is_none() && tables.len() > 1 {
            return Err(Wrong::Shape(format!(
                "There are {} tables. Say which one with `table`, from 0, or with `find`.",
                tables.len()
            )));
        }
        let index = index.unwrap_or(0) as usize;
        let count = tables.len();
        let Some((_, inside)) = tables.into_iter().nth(index) else {
            return Err(Wrong::Failed(format!(
                "there is no table {index}. The document has {count}."
            )));
        };
        let (row, col) = (op.whole("row")?, op.whole("col")?);
        for (key, value, needed) in [("row", row, needs.0), ("col", col, needs.1)] {
            if needed && value.is_none() {
                return Err(op.missing(key));
            }
        }
        let (row, col) = (row.unwrap_or(0), col.unwrap_or(0));
        let at = |paragraph: &&Paragraph| {
            let info = self.doc.table_info(&paragraph.node);
            info.row() == row && info.column() == col
        };
        if let Some(paragraph) = inside.iter().find(at) {
            return Ok(paragraph.node.clone());
        }
        let info = self.doc.table_info(&inside[0].node);
        Err(Wrong::Failed(format!(
            "there is no cell in row {row}, column {col}. That table has {} rows and {} columns, counted from 0.",
            info.rows(),
            info.columns()
        )))
    }

    fn edit_table(&mut self, op: &Op) -> Result<(), Wrong> {
        let how = op.how(&[
            "set_cell",
            "insert_row_above",
            "insert_row_below",
            "insert_col_left",
            "insert_col_right",
            "delete_row",
            "delete_col",
            "distribute_rows",
            "distribute_cols",
            "delete_table",
        ])?;
        let how = how.ok_or_else(|| op.missing("action"))?;
        let needs = (
            how == "set_cell" || how.contains("_row_") || how == "delete_row",
            how == "set_cell" || how.contains("_col_") || how == "delete_col",
        );
        let node = self.cell(op, needs)?;
        if how == "set_cell" {
            let text = op.need_text("text")?;
            let range = self.doc.cell_text_range(&node);
            if !range.found() {
                return Err(Wrong::Failed(
                    "that cell holds a text box, so its text can't be set.".to_owned(),
                ));
            }
            let from = (range.start_node(), range.start_offset());
            let to = (range.end_node(), range.end_offset());
            if from != to {
                said(self.doc.delete_selection(&from.0, from.1, &to.0, to.1))?;
            }
            return Ok(self.type_text(&from.0, from.1, text)?);
        }
        let doc = &mut self.doc;
        said(match how {
            "insert_row_above" => doc.insert_row(&node, false),
            "insert_row_below" => doc.insert_row(&node, true),
            "insert_col_left" => doc.insert_column(&node, false),
            "insert_col_right" => doc.insert_column(&node, true),
            "delete_row" => doc.delete_row(&node),
            "delete_col" => doc.delete_column(&node),
            "distribute_rows" => doc.distribute_table_rows(&node),
            "distribute_cols" => doc.distribute_table_columns(&node),
            _ => doc.delete_table(&node),
        })?;
        Ok(())
    }

    fn insert_break(&mut self, op: &Op) -> Result<(), Wrong> {
        let kind = op.choice("kind", &["page", "section", "column"])?;
        let spot = spot(&self.doc, op)?;
        let (node, offset) = self.beside(&spot);
        said(match kind.unwrap_or("page") {
            "section" => self.doc.insert_section_break(&node, offset, "nextPage"),
            kind => self.doc.insert_break(&node, offset, kind),
        })?;
        Ok(())
    }

    fn insert_link(&mut self, op: &Op) -> Result<(), Wrong> {
        let url = op.need_words("url")?.trim().to_owned();
        let text = op.text("text")?.filter(|text| !text.trim().is_empty());
        if text.is_some_and(|text| text.contains('\n')) {
            return Err(Wrong::Shape("`text` has to be one line.".to_owned()));
        }
        if op.get("find").is_some() {
            let passage = op.need_words("find")?;
            let mut span = find_one(&self.doc, "find", passage)?.spans[0].clone();
            if let Some(text) = text {
                self.type_over(&span.node, span.start, span.end, text)?;
                span.end = span.start + length(text);
            }
            return Ok(self.link(&span.node, span.start, span.end, url)?);
        }
        let text = text.unwrap_or(&url).to_owned();
        let spot = spot(&self.doc, op)?;
        if !spot.in_line {
            let node = self.new_paragraph(&spot)?;
            self.type_text(&node, 0, &text)?;
            return Ok(self.link(&node, 0, length(&text), url)?);
        }
        // Beside the words that say where it goes, with a space between them.
        let typed = if spot.before {
            format!("{text} ")
        } else {
            format!(" {text}")
        };
        self.type_text(&spot.node, spot.offset, &typed)?;
        let start = spot.offset + u32::from(!spot.before);
        Ok(self.link(&spot.node, start, start + length(&text), url)?)
    }

    fn link(&mut self, node: &str, start: u32, end: u32, url: String) -> Result<(), String> {
        said(self.doc.set_hyperlink(node, start, end, url, None)).map(drop)
    }

    fn insert_contents(&mut self, op: &Op) -> Result<(), Wrong> {
        let spot = spot(&self.doc, op)?;
        // The engine puts it in front of a paragraph.
        let node = if spot.before {
            spot.node
        } else {
            self.new_paragraph(&spot)?
        };
        said(self.doc.insert_table_of_contents_with(&node, "{}"))?;
        Ok(())
    }

    fn insert_note(&mut self, op: &Op) -> Result<(), Wrong> {
        let kind = op.choice("kind", &["footnote", "endnote"])?;
        let text = op.need_words("text")?;
        let spot = spot(&self.doc, op)?;
        // A note belongs behind what it is about, also when that is a whole paragraph.
        let offset = if spot.in_line {
            spot.offset
        } else {
            self.doc.paragraph_length(&spot.node)
        };
        let body = said(if kind == Some("endnote") {
            self.doc.insert_endnote(&spot.node, offset)
        } else {
            self.doc.insert_footnote(&spot.node, offset)
        })?;
        Ok(self.type_text(&body.node(), body.offset(), text)?)
    }

    fn insert_image(&mut self, op: &Op) -> Result<(), Wrong> {
        let bytes = picture(op)?;
        let (mime, natural) = picture_kind(&bytes).ok_or_else(|| {
            Wrong::Shape("`base64` has to be a PNG, JPEG, GIF, BMP, TIFF or WebP.".to_owned())
        })?;
        let (width, height) = (op.number("width")?, op.number("height")?);
        if [width, height].into_iter().flatten().any(|size| size < 1.0) {
            return Err(Wrong::Shape(
                "`width` and `height` are in pixels.".to_owned(),
            ));
        }
        let (w, h) = natural.unwrap_or((480.0, 320.0));
        let (width, height) = match (width, height) {
            (Some(width), Some(height)) => (width, height),
            (Some(width), None) => (width, width * h / w),
            (None, Some(height)) => (height * w / h, height),
            // Its own size, or less if it wouldn't fit between the margins.
            (None, None) => {
                let shrink = (self.text_width() / (w * EMU_PER_PIXEL)).min(1.0);
                (w * shrink, h * shrink)
            }
        };
        let alt = op.text("alt")?.map(str::to_owned);
        let spot = spot(&self.doc, op)?;
        let (node, offset) = if spot.in_line {
            (spot.node, spot.offset)
        } else {
            (self.new_paragraph(&spot)?, 0)
        };
        let (width, height) = (width * EMU_PER_PIXEL, height * EMU_PER_PIXEL);
        let had = self.objects();
        said(
            self.doc
                .insert_image(&node, offset, bytes, width, height, mime.to_owned()),
        )?;
        let new = self.objects().into_iter().find(|id| !had.contains(id));
        if let (Some(id), Some(alt)) = (new, alt) {
            said(self.doc.set_object_descr(&id, Some(alt)))?;
        }
        Ok(())
    }

    /// The IDs of the pictures and boxes. The engine doesn't say which one a picture became.
    fn objects(&self) -> Vec<String> {
        let list: Vec<Value> = serde_json::from_str(&self.doc.object_order()).unwrap_or_default();
        list.iter()
            .filter_map(|object| object["node"].as_str().map(str::to_owned))
            .collect()
    }

    /// The room between the margins, in EMU.
    fn text_width(&self) -> f64 {
        let setup: Value = serde_json::from_str(&self.doc.page_setup()).unwrap_or_default();
        let part = |place: &str| setup.pointer(place).and_then(Value::as_f64);
        let width = part("/pageSize/widthTwips").unwrap_or(12_240.0);
        let margins = part("/pageMargins/startTwips").unwrap_or(TWIPS_PER_INCH)
            + part("/pageMargins/endTwips").unwrap_or(TWIPS_PER_INCH);
        (width - margins).max(TWIPS_PER_INCH) * EMU_PER_TWIP
    }

    fn page_setup(&mut self, op: &Op) -> Result<(), Wrong> {
        let paint = op
            .text("pageColor")?
            .map(|text| color("pageColor", text))
            .transpose()?;
        let orientation = op.choice("orientation", &["portrait", "landscape"])?;
        let margins = op.object("margins")?;
        if paint.is_none() && orientation.is_none() && margins.is_none() {
            return Err(Wrong::Shape("It says nothing to change.".to_owned()));
        }
        if let Some(hex) = paint {
            said(self.doc.set_page_color(&format!("#{hex}")))?;
        }
        if orientation.is_none() && margins.is_none() {
            return Ok(());
        }
        let first = self.doc.first_position().node();
        let setup: Value =
            serde_json::from_str(&self.doc.page_setup_sections(&first)).unwrap_or_default();
        for section in setup["sections"].as_array().into_iter().flatten() {
            let mut section = section.clone();
            if let Some(orientation) = orientation {
                let size = &mut section["pageSize"];
                let (w, h) = (size["widthTwips"].clone(), size["heightTwips"].clone());
                let wide = w.as_i64() > h.as_i64();
                if wide != (orientation == "landscape") {
                    size["widthTwips"] = h;
                    size["heightTwips"] = w;
                }
                section["orientation"] = json!(orientation);
            }
            for (side, value) in margins.into_iter().flatten() {
                let key = match side.as_str() {
                    "top" => "topTwips",
                    "bottom" => "bottomTwips",
                    "left" => "startTwips",
                    "right" => "endTwips",
                    _ => {
                        return Err(Wrong::Shape(format!(
                            "`margins` has top, bottom, left and right, and no `{side}`."
                        )))
                    }
                };
                let inches = value
                    .as_f64()
                    .filter(|inches| (0.0..=10.0).contains(inches));
                let inches = inches.ok_or_else(|| {
                    Wrong::Shape(format!("`margins.{side}` has to be 0 to 10 inches."))
                })?;
                section["pageMargins"][key] = json!((inches * TWIPS_PER_INCH).round() as i64);
            }
            said(self.doc.set_page_setup(&section.to_string()))?;
        }
        Ok(())
    }

    fn header_or_footer(&mut self, op: &Op) -> Result<(), Wrong> {
        let kind = op
            .choice("kind", &["header", "footer"])?
            .unwrap_or("header");
        let text = op.need_text("text")?;
        let there = self.doc.running_content_caret(kind, 1);
        let node = match there {
            Some(caret) => {
                let from = self.doc.story_edge(&caret.node(), false);
                let to = self.doc.story_edge(&caret.node(), true);
                if (from.node(), from.offset()) != (to.node(), to.offset()) {
                    said(self.doc.delete_selection(
                        &from.node(),
                        from.offset(),
                        &to.node(),
                        to.offset(),
                    ))?;
                }
                from.node()
            }
            None => said(self.doc.create_running_content(kind, 1))?.node(),
        };
        Ok(self.type_text(&node, 0, text)?)
    }
}

/// What to write for a passage. When that was found without its Markdown marks, these go here too.
fn new_words(text: &str, without_marks: bool) -> String {
    if !without_marks {
        return text.to_owned();
    }
    let lines: Vec<String> = text.lines().map(markdown_marks_removed).collect();
    lines.join("\n")
}

fn ids_of(list: &str) -> Vec<String> {
    let list: Vec<Value> = serde_json::from_str(list).unwrap_or_default();
    list.iter()
        .filter_map(|entry| entry["id"].as_str().map(str::to_owned))
        .collect()
}

fn rgb(key: &str, text: &str) -> Result<(u8, u8, u8), Wrong> {
    let hex = color(key, text)?;
    let value = u32::from_str_radix(&hex, 16).unwrap_or(0);
    let [_, r, g, b] = value.to_be_bytes();
    Ok((r, g, b))
}

impl Engine for Editor {
    fn raw(&mut self, action: &str, _: &Value, _: &mut Done) -> Result<(), String> {
        Err(format!(
            "an engine's own action can't be in one call with `op` steps. Send `{action}` in a call of its own."
        ))
    }

    fn step(&mut self, op: &Op, done: &mut Done) -> Result<(), Wrong> {
        match op.name() {
            "insert" => self.insert(op)?,
            "replace" => self.replace(op, done)?,
            "suggest" => self.suggest(op, done)?,
            "revision_decide" => self.decide(op)?,
            "comment_add" => self.comment(op)?,
            "comment_reply" => {
                let text = op.need_words("text")?;
                let id = self.known_id(op, "commentId", &self.comment_ids())?;
                let author = self.author.clone();
                said(self.doc.reply_to_comment(id, text, author, None, now()))?;
            }
            "comment_resolve" => {
                let resolved = op.flag("resolved")?.unwrap_or(true);
                let id = self.known_id(op, "commentId", &self.comment_ids())?;
                said(self.doc.set_comment_resolved(id, resolved))?;
            }
            "comment_delete" => {
                let id = self.known_id(op, "commentId", &self.comment_ids())?;
                said(self.doc.delete_comment(id))?;
            }
            "format" => self.format(op)?,
            "table_insert" => self.insert_table(op)?,
            "table_edit" => self.edit_table(op)?,
            "insert_break" => self.insert_break(op)?,
            "insert_hyperlink" => self.insert_link(op)?,
            "insert_toc" => self.insert_contents(op)?,
            "insert_note" => self.insert_note(op)?,
            "insert_image" => self.insert_image(op)?,
            "insert_textbox" => {
                let text = op.need_words("text")?;
                let spot = spot(&self.doc, op)?;
                let (node, offset) = if spot.in_line {
                    (spot.node, spot.offset)
                } else {
                    self.beside(&spot)
                };
                let inside = said(self.doc.insert_text_box(&node, offset))?;
                self.type_text(&inside.node(), inside.offset(), text)?;
            }
            "page_setup" => self.page_setup(op)?,
            "set_header_footer" => self.header_or_footer(op)?,
            "undo" | "redo" => {
                let undo = op.name() == "undo";
                let possible = if undo {
                    self.doc.can_undo()
                } else {
                    self.doc.can_redo()
                };
                if !possible {
                    return Err(Wrong::Failed(format!(
                        "there is nothing to {} in this call.",
                        op.name()
                    )));
                }
                let _: EditResult = said(if undo {
                    self.doc.undo()
                } else {
                    self.doc.redo()
                })?;
            }
            other => return Err(Wrong::Failed(format!("`{other}` can't be done here."))),
        }
        done.changed = true;
        done.count += 1;
        Ok(())
    }
}
