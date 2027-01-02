// SPDX-License-Identifier: Apache-2.0

//! A page of the Library without its editor: read as Markdown, made, and written in. The file holds the
//! page's Y.Doc, so a change made here merges with whoever has the page open.

mod canvas;
mod find;
mod markdown;
mod table_rows;
#[cfg(test)]
mod tests;
mod tree;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Value, json};
use yrs::updates::decoder::Decode;
use yrs::{Any, Doc, Map, ReadTxn, StateVector, Transact, Update};

use crate::notes::model::doc::{doc_to_json, ensure_roots};
use crate::notes::model::roots;
use markdown::{line, row, rows};
use tree::{Block, Node, read, sync};

/// The fragment a page's rows live in. A canvas from before pages keeps its blocks in `content`.
const PAGE: &str = "page";
const FORMAT: &str = "misty-page";
const OLD_FORMAT: &str = "misty-canvas";

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PageError {
    #[error("This file isn't a page.")]
    NotAPage,
    #[error("This page's file is damaged and couldn't be read.")]
    Damaged,
    /// The editor turns one into a page the first time somebody opens it. Two of them doing so at once
    /// would leave everything in it twice.
    #[error("This page was made in an older Misty. Ask its owner to open it once, then try again.")]
    Older,
    #[error("Say which passage to replace.")]
    NoPassage,
    #[error("That passage isn't in the page. Read the page again and quote its words exactly.")]
    NotFound,
    #[error(
        "That passage appears {0} times. Include more of the words around it, or pass `all` to replace all of them."
    )]
    Ambiguous(usize),
    #[error(
        "This table has {0} columns. Write rows with as many cells, or rewrite the page to change its columns."
    )]
    TooWide(usize),
    #[error(
        "Those are rows of a table. Write what takes their place as rows too, or nothing to remove them."
    )]
    NotRows,
}

pub struct Page {
    doc: Doc,
}

fn empty_doc(client: Option<u64>) -> Doc {
    let doc = client.map_or_else(Doc::new, Doc::with_client_id);
    ensure_roots(&doc);
    doc.get_or_insert_xml_fragment(PAGE);
    doc
}

fn state(doc: &Doc) -> Vec<u8> {
    doc.transact()
        .encode_state_as_update_v1(&StateVector::default())
}

fn merge(doc: &Doc, state: &[u8]) -> Result<(), PageError> {
    let update = Update::decode_v1(state).map_err(|_| PageError::Damaged)?;
    doc.transact_mut()
        .apply_update(update)
        .map_err(|_| PageError::Damaged)
}

/// FNV-1a, 32 bits, over UTF-16 units: what the editor numbers a new page's first change with.
fn hash(text: &str) -> u32 {
    text.encode_utf16().fold(0x811c_9dc5_u32, |value, unit| {
        (value ^ u32::from(unit)).wrapping_mul(0x0100_0193)
    })
}

/// The empty row a page starts with, as the very same change the editor makes, so a page somebody opens
/// at this moment doesn't get two.
fn blank_state() -> Vec<u8> {
    const BLANK: &str = r#"{"type":"doc","content":[{"type":"row","attrs":{"color":"","id":null},"content":[{"type":"line","attrs":{"kind":"text"}}]}]}"#;
    let doc = empty_doc(Some(hash(BLANK).into()));
    let page = doc.get_or_insert_xml_fragment(PAGE);
    sync(&mut doc.transact_mut(), &page, &[], &[blank()]);
    state(&doc)
}

fn blank() -> Node {
    Node::Block(row(line("text", 1, false, Vec::new()), Vec::new()))
}

fn is_blank(node: &Node) -> bool {
    let Node::Block(row) = node else { return false };
    row.kids.len() == 1
        && row
            .blocks()
            .next()
            .is_some_and(|lead| lead.tag == "line" && lead.kids.is_empty())
}

/// Agents often start with the title as a heading; a page shows its title already.
fn without_title<'a>(markdown: &'a str, title: &str) -> &'a str {
    let text = markdown.trim_start();
    let (first, rest) = text.split_once('\n').unwrap_or((text, ""));
    let heading = first
        .strip_prefix("# ")
        .map(|heading| heading.trim().trim_end_matches('#').trim_end());
    match heading {
        Some(heading)
            if !title.is_empty() && heading.to_lowercase() == title.trim().to_lowercase() =>
        {
            rest.trim_start()
        }
        _ => markdown,
    }
}

fn nodes(rows: Vec<Block>) -> Vec<Node> {
    rows.into_iter().map(Node::Block).collect()
}

impl Page {
    /// A page that already says something, for a file nobody has opened yet.
    pub fn new(title: &str, markdown: &str) -> Self {
        let doc = empty_doc(None);
        let meta = doc.get_or_insert_map(roots::META);
        meta.insert(&mut doc.transact_mut(), "title", Any::from(title));
        let page = Self { doc };
        let rows = nodes(rows(without_title(markdown, title)));
        if rows.is_empty() {
            page.start();
        } else {
            page.put(&[], &rows);
        }
        page
    }

    pub fn read(file: &str) -> Result<Self, PageError> {
        let doc = empty_doc(None);
        if !file.trim().is_empty() {
            let file: Value = serde_json::from_str(file).map_err(|_| PageError::NotAPage)?;
            if file["format"] != FORMAT && file["format"] != OLD_FORMAT {
                return Err(PageError::NotAPage);
            }
            let saved = file["state"].as_str().unwrap_or_default();
            if !saved.is_empty() {
                merge(
                    &doc,
                    &STANDARD.decode(saved).map_err(|_| PageError::Damaged)?,
                )?;
            }
        }
        let page = Self { doc };
        if page.rows().is_empty() && !page.is_older() {
            page.start();
        }
        Ok(page)
    }

    /// What goes into the page's file.
    pub fn file(&self) -> String {
        let file =
            json!({ "format": FORMAT, "version": 1, "state": STANDARD.encode(state(&self.doc)) });
        format!("{file}\n")
    }

    pub fn title(&self) -> String {
        let txn = self.doc.transact();
        txn.get_map(roots::META)
            .and_then(|meta| meta.get(&txn, "title"))
            .map(|title| title.to_string(&txn).trim().to_owned())
            .unwrap_or_default()
    }

    /// The page as Markdown. `names` says what the Library calls a file today.
    pub fn markdown(&self, names: &dyn Fn(&str) -> Option<String>) -> String {
        let mut whole = doc_to_json(&self.doc);
        if !self.is_older() {
            let rows = self.rows();
            let rows = rows.iter().filter_map(|node| match node {
                Node::Block(row) => Some(row),
                Node::Text(_) => None,
            });
            whole["content"] = canvas::blocks(rows, names).into();
        }
        // The caller says the title by itself.
        whole["meta"]["title"] = "".into();
        crate::notes::model::export::to_markdown(&whole)
            .trim()
            .to_owned()
    }

    /// Writes at the end. An empty last line is where the writing goes on.
    pub fn append(&self, markdown: &str) -> Result<(), PageError> {
        self.change(|old| {
            let mut new = old.to_vec();
            let coming = nodes(rows(without_title(markdown, &self.title())));
            if !coming.is_empty() && new.last().is_some_and(is_blank) {
                new.pop();
            }
            new.extend(coming);
            Ok(new)
        })
    }

    /// Makes the page say only this.
    pub fn rewrite(&self, markdown: &str) -> Result<(), PageError> {
        self.change(|_| Ok(nodes(rows(without_title(markdown, &self.title())))))
    }

    /// Puts `markdown` where `passage` stands, and says how many times it did.
    pub fn replace(&self, passage: &str, markdown: &str, all: bool) -> Result<usize, PageError> {
        let mut count = 0;
        self.change(|old| {
            let (new, times) = table_rows::replace(old, passage, markdown, all)
                .unwrap_or_else(|| find::replace(old, passage, &rows(markdown), all))?;
            count = times;
            Ok(new)
        })?;
        Ok(count)
    }

    fn change(
        &self,
        make: impl FnOnce(&[Node]) -> Result<Vec<Node>, PageError>,
    ) -> Result<(), PageError> {
        if self.is_older() {
            return Err(PageError::Older);
        }
        let old = self.rows();
        let mut new = make(&old)?;
        if new.is_empty() {
            new.push(blank());
        }
        self.put(&old, &new);
        Ok(())
    }

    fn rows(&self) -> Vec<Node> {
        let page = self.doc.get_or_insert_xml_fragment(PAGE);
        read(&self.doc.transact(), &page)
    }

    fn put(&self, old: &[Node], new: &[Node]) {
        let page = self.doc.get_or_insert_xml_fragment(PAGE);
        sync(&mut self.doc.transact_mut(), &page, old, new);
    }

    fn start(&self) {
        // Made just above from nothing, so it always fits.
        let _ = merge(&self.doc, &blank_state());
    }

    /// Whether it is a canvas no page has been made of yet.
    fn is_older(&self) -> bool {
        use yrs::XmlFragment as _;
        let page = self.doc.get_or_insert_xml_fragment(PAGE);
        let older = self.doc.get_or_insert_xml_fragment(roots::CONTENT);
        let txn = self.doc.transact();
        page.len(&txn) == 0 && older.len(&txn) > 0
    }
}
