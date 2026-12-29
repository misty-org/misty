//! A new Office file from the text an agent wrote: Markdown for a document or a presentation, CSV for a spreadsheet.

use std::path::Path;

use misty_office::{docs, sheets, slides};
use serde_json::{json, Value};

use crate::documents::agent_ops;

const MAX_ROWS: usize = 1_048_576;
const MAX_COLS: usize = 16_384;

/// The bytes of a new `.docx`, `.xlsx` or `.pptx` with this text in it, and none for a file with another ending.
pub fn document_from_text(name: &str, text: &str) -> Result<Option<Vec<u8>>, String> {
    let name = Path::new(name.trim());
    let ending = name
        .extension()
        .and_then(|ending| ending.to_str())
        .unwrap_or_default();
    let text = text.trim_start_matches('\u{feff}').replace("\r\n", "\n");
    match ending.to_ascii_lowercase().as_str() {
        "docx" => document(&text).map(Some),
        "xlsx" => workbook(&text).map(Some),
        "pptx" => {
            let title = name
                .file_stem()
                .and_then(|stem| stem.to_str())
                .unwrap_or_default();
            deck(title, &text).map(Some)
        }
        _ => Ok(None),
    }
}

/// Closes an engine's session however its file turned out.
fn in_session<T>(
    opened: Result<Value, String>,
    close: fn(String) -> Result<(), String>,
    work: impl FnOnce(&str) -> Result<T, String>,
) -> Result<T, String> {
    let opened = opened?;
    let session = opened["sessionId"]
        .as_str()
        .ok_or("The new file didn't open.")?;
    let result = work(session);
    close(session.to_owned())?;
    result
}

fn document(markdown: &str) -> Result<Vec<u8>, String> {
    let blank = in_session(docs::open(None, None), docs::close, |session| {
        docs::export(session.to_owned(), "docx".to_owned())
    })?;
    if markdown.trim().is_empty() {
        return Ok(blank);
    }
    let step = json!({ "op": "insert", "text": markdown });
    let (_, file) = agent_ops::edit_docs(&blank, None, &[step])?;
    file.ok_or_else(|| "The text didn't get into the document.".to_owned())
}

fn workbook(text: &str) -> Result<Vec<u8>, String> {
    let first = text.lines().next().unwrap_or_default();
    let tabs = first.contains('\t') && !first.contains(',');
    let text = with_empty_rows(text);
    let mut reader = csv::ReaderBuilder::new()
        .has_headers(false)
        .flexible(true)
        .delimiter(if tabs { b'\t' } else { b',' })
        .from_reader(text.as_bytes());
    let mut edits = Vec::new();
    for (row, record) in reader.records().enumerate() {
        let record = record.map_err(|why| format!("The CSV can't be read: {why}"))?;
        if row >= MAX_ROWS || record.len() > MAX_COLS {
            return Err("The CSV is bigger than a sheet can be.".to_owned());
        }
        for (col, field) in record
            .iter()
            .enumerate()
            .filter(|(_, field)| !field.is_empty())
        {
            edits.push(json!({ "row": row, "col": col, "input": field }));
        }
    }
    in_session(sheets::open(None, None, None), sheets::close, |session| {
        if !edits.is_empty() {
            let edits = json!({ "edits": edits });
            sheets::action(session.to_owned(), "setCells".to_owned(), edits)?;
        }
        sheets::export(session.to_owned(), "xlsx".to_owned())
    })
}

/// The CSV reader leaves empty lines out, and then every formula below one would point a row too low.
fn with_empty_rows(text: &str) -> String {
    let mut quoted = false;
    let lines = text.lines().map(|line| {
        let empty = line.is_empty() && !quoted;
        quoted ^= line.matches('"').count() % 2 == 1;
        if empty {
            "\"\""
        } else {
            line
        }
    });
    lines.collect::<Vec<_>>().join("\n")
}

/// One slide: its title, and the lines of its body with two spaces in front for each level down.
#[derive(Default)]
struct Slide {
    title: String,
    top: bool,
    body: Vec<String>,
    bullets: bool,
}

/// The slides a text is, and what stands in front of its first heading.
fn slides_in(markdown: &str) -> (Slide, Vec<Slide>) {
    let mut before = Slide::default();
    let mut slides: Vec<Slide> = Vec::new();
    // How far the lists that a line is in are indented, from the outer one to its own.
    let mut indents: Vec<usize> = Vec::new();
    for line in markdown.lines() {
        let text = line.trim();
        let rule = text.len() >= 3
            && ["-", "*", "_"]
                .iter()
                .any(|c| text.replace(c, "").is_empty());
        if text.is_empty() || rule || text.starts_with("```") {
            continue;
        }
        if let Some(title) = text.strip_prefix("# ").or_else(|| text.strip_prefix("## ")) {
            indents.clear();
            slides.push(Slide {
                title: agent_ops::markdown_marks_removed(title),
                top: text.starts_with("# "),
                ..Slide::default()
            });
            continue;
        }
        let slide = slides.last_mut().unwrap_or(&mut before);
        if let Some(row) = text.strip_prefix('|') {
            let cells: Vec<String> = row
                .trim_end_matches('|')
                .split('|')
                .map(agent_ops::markdown_marks_removed)
                .collect();
            let divider = |cell: &String| cell.chars().all(|c| matches!(c, '-' | ':'));
            if !cells.iter().all(divider) {
                slide.body.push(cells.join(" | "));
            }
            continue;
        }
        let numbered = text.split_once(". ").is_some_and(|(number, _)| {
            !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit())
        });
        let listed = numbered || ["- ", "* ", "+ "].iter().any(|mark| text.starts_with(mark));
        if listed {
            let indent = line.len() - line.trim_start().len();
            indents.retain(|outer| *outer < indent);
            indents.push(indent);
            slide.bullets = true;
        } else {
            indents.clear();
        }
        let level = "  ".repeat(indents.len().saturating_sub(1));
        slide.body.push(format!(
            "{level}{}",
            agent_ops::markdown_marks_removed(text)
        ));
    }
    (before, slides)
}

fn deck(name: &str, markdown: &str) -> Result<Vec<u8>, String> {
    let (before, mut slides) = slides_in(markdown);
    let mut steps = Vec::new();
    if !before.body.is_empty() || !slides.is_empty() {
        // A first heading without a list under it is the title of the whole, and otherwise the file's name is.
        let titled = before.body.is_empty() && slides[0].top && !slides[0].bullets;
        let mut first = if titled { slides.remove(0) } else { before };
        if !titled {
            first.title = name.to_owned();
            if first.bullets || first.body.len() > 1 {
                let body = std::mem::take(&mut first.body);
                let title = first.title.clone();
                slides.insert(
                    0,
                    Slide {
                        title,
                        body,
                        ..Slide::default()
                    },
                );
            }
        }
        for (shape, text) in [("title", first.title), ("body", first.body.join("\n"))] {
            if !text.is_empty() {
                steps.push(json!({ "op": "text_set", "slide": 0, "shapeId": shape, "text": text }));
            }
        }
    }
    for slide in slides {
        let layout = if slide.body.is_empty() {
            "Title Only"
        } else {
            "Title and Content"
        };
        let body = slide.body.join("\n");
        let step =
            json!({ "op": "slide_add", "layout": layout, "title": slide.title, "body": body });
        steps.push(step);
    }
    in_session(slides::open(None, None, None), slides::close, |session| {
        match agent_ops::edit_slides(session, &steps)? {
            (_, Some(file)) => Ok(file),
            _ => slides::export(session.to_owned(), "pptx".to_owned(), None, None),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::documents::headless_office::reads;

    const MARKDOWN: &str = "# Big **Plan**\nFor 2027\n\n## Goals\n\n- One\n    - Deep [link](https://a.example)\n        - Deeper\n- Two\n\n## Only a title\n\n## Table\n\n| A | B |\n| --- | --- |\n| 1 | 2 |\n";

    fn made(name: &str, text: &str) -> Vec<u8> {
        document_from_text(name, text).unwrap().unwrap()
    }

    fn doc(file: &[u8]) -> String {
        let read = reads::document(file, None).unwrap();
        read["text"].as_str().unwrap().to_owned()
    }

    fn cells(name: &str, text: &str) -> Value {
        let opened = sheets::open(Some(made(name, text)), Some(name.to_owned()), None);
        in_session(opened, sheets::close, |id| reads::cells(id, None, None)).unwrap()["cells"]
            .clone()
    }

    /// Each slide's layout, title and body.
    fn deck_of(name: &str, text: &str) -> Vec<[String; 3]> {
        let opened = slides::open(Some(made(name, text)), None, None);
        let read = in_session(opened, slides::close, |id| reads::deck(id, None)).unwrap();
        let slides = read["slides"].as_array().unwrap().iter();
        slides
            .map(|slide| {
                let shapes = slide["shapes"].as_array().unwrap();
                let text = |is: &str| {
                    let shape = shapes.iter().find(|shape| shape["is"] == is);
                    shape
                        .and_then(|s| s["text"].as_str())
                        .unwrap_or_default()
                        .to_owned()
                };
                [
                    slide["layout"].as_str().unwrap().to_owned(),
                    text("title"),
                    text("body"),
                ]
            })
            .collect()
    }

    #[test]
    fn markdown_becomes_a_document_and_comes_back() {
        let made = doc(&made("Plan.DOCX", MARKDOWN));
        assert_eq!(made, MARKDOWN.replace("**Plan**\n", "**Plan**\n\n"));
        // The engine writes every number of a list as 1, as Markdown allows.
        let numbered = "1. First\n2. Second\n\n*Slanted* and ~~gone~~\n";
        let made = doc(&self::made("a.docx", numbered));
        assert_eq!(made, numbered.replace("2.", "1."));
    }

    #[test]
    fn csv_becomes_a_workbook_with_numbers_and_formulas() {
        let csv = "\u{feff}Name,N\r\nA,1\r\n\r\n\"x\n\ny\",2.5\r\nSum,=SUM(B2:B4)\r\n\"a, \"\"b\"\"\",007\r\n";
        assert_eq!(
            cells("n.xlsx", csv),
            json!({
                "A1": "Name", "B1": "N", "A2": "A", "B2": 1, "A4": "x\n\ny", "B4": 2.5,
                "A5": "Sum", "B5": { "value": 3.5, "formula": "=SUM(B2:B4)" },
                "A6": "a, \"b\"", "B6": "007",
            })
        );
        assert_eq!(cells("n.xlsx", "a\tb\n1\t2,5")["B1"], "b");
        // Rows don't have to be equally long.
        assert_eq!(cells("n.xlsx", "a\nb,c,d\n")["C2"], "d");
    }

    #[test]
    fn headings_become_slides() {
        let slide =
            |layout: &str, title: &str, body: &str| [layout, title, body].map(str::to_owned);
        assert_eq!(
            deck_of("New.pptx", MARKDOWN),
            [
                slide("Title Slide", "Big Plan", "For 2027"),
                slide("Title and Content", "Goals", "One\nDeep link\nDeeper\nTwo"),
                slide("Title Only", "Only a title", ""),
                slide("Title and Content", "Table", "A | B\n1 | 2"),
            ]
        );
        // Without a heading for the whole, the file's name is its title.
        assert_eq!(
            deck_of(
                "Week 3.pptx",
                "## Monday\n- Rest\n\n---\n\n## Tuesday\n1. Work\n"
            ),
            [
                slide("Title Slide", "Week 3", ""),
                slide("Title and Content", "Monday", "Rest"),
                slide("Title and Content", "Tuesday", "Work"),
            ]
        );
        assert_eq!(
            deck_of("Week 3.pptx", "- One\n- Two"),
            [
                slide("Title Slide", "Week 3", ""),
                slide("Title and Content", "Week 3", "One\nTwo")
            ]
        );
        assert_eq!(
            deck_of("Week 3.pptx", "Just this"),
            [slide("Title Slide", "Week 3", "Just this")]
        );
    }

    #[test]
    fn no_text_gives_an_empty_file() {
        assert_eq!(doc(&made("a.docx", " \n")).trim(), "");
        assert_eq!(cells("a.xlsx", ""), json!({}));
        let deck = deck_of("a.pptx", "");
        assert_eq!(deck.len(), 1);
        assert_eq!((deck[0][1].as_str(), deck[0][2].as_str()), ("", ""));
    }

    #[test]
    fn other_files_are_not_made_here() {
        for name in ["a.md", "a.xls", "docx", "", ".docx"] {
            assert!(
                document_from_text(name, "# Hi").unwrap().is_none(),
                "{name}"
            );
        }
    }

    #[test]
    fn a_list_goes_down_a_level_with_each_indent() {
        let slides = slides_in("## A\n- one\n   - two\n      - three\n - four\ntext\n+ five").1;
        assert_eq!(
            slides[0].body,
            ["one", "  two", "    three", "  four", "text", "five"]
        );
    }
}
