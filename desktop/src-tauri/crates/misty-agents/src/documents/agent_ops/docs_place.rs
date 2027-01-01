//! Where in a document a step goes, found by the words that are there.

use misty_office::docs::wasm::WasmDocument;
use serde::Deserialize;

use super::fields::{Op, Wrong};

/// One paragraph of the text, a header, a footer, a note or a text box, in the order they are read.
#[derive(Deserialize)]
#[serde(from = "(String, String)")]
pub(super) struct Paragraph {
    pub node: String,
    pub text: String,
}

impl From<(String, String)> for Paragraph {
    fn from((node, text): (String, String)) -> Self {
        Self { node, text }
    }
}

/// Words inside one paragraph, in bytes.
#[derive(Clone)]
pub(super) struct Span {
    pub node: String,
    pub start: u32,
    pub end: u32,
}

/// What a passage was found as.
pub(super) struct Found {
    pub spans: Vec<Span>,
    /// It was only there without its Markdown marks, as in `**Total**` for a bold Total.
    pub without_marks: bool,
}

/// A place for something new.
#[derive(Clone)]
pub(super) struct Spot {
    pub node: String,
    pub offset: u32,
    /// In front of what was named, and not behind it.
    pub before: bool,
    /// It was named by words in a line, so it can be a place inside that line.
    pub in_line: bool,
}

pub(super) fn paragraphs(doc: &WasmDocument) -> Vec<Paragraph> {
    serde_json::from_str(&doc.searchable_text()).unwrap_or_default()
}

pub(super) fn length(text: &str) -> u32 {
    u32::try_from(text.len()).unwrap_or(u32::MAX)
}

/// One character as it is compared: a curly quote is a quote and a hard space is a space.
fn plain(c: char) -> char {
    match c {
        '\u{2018}' | '\u{2019}' => '\'',
        '\u{201C}' | '\u{201D}' => '"',
        '\u{A0}' | '\u{202F}' => ' ',
        other => other,
    }
}

/// How many bytes of `text` are `passage` when their case is ignored, or none if it doesn't start with it.
fn loose_match(text: &str, passage: &str) -> Option<usize> {
    let mut chars = text.char_indices();
    for wanted in passage.chars() {
        let (_, c) = chars.next()?;
        if !plain(c).to_lowercase().eq(plain(wanted).to_lowercase()) {
            return None;
        }
    }
    Some(chars.next().map_or(text.len(), |(at, _)| at))
}

fn matches_in(text: &str, passage: &str, loose: bool) -> Vec<(usize, usize)> {
    if !loose {
        return text
            .match_indices(passage)
            .map(|(at, found)| (at, at + found.len()))
            .collect();
    }
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(rest) = text.get(from..) {
        let Some(first) = rest.chars().next() else {
            break;
        };
        match loose_match(rest, passage) {
            Some(len) => {
                out.push((from, from + len));
                from += len;
            }
            None => from += first.len_utf8(),
        }
    }
    out
}

/// A line of Markdown as the document shows it. What an agent reads is Markdown, so that is how it quotes.
pub(crate) fn markdown_marks_removed(line: &str) -> String {
    let mut text = line.trim();
    let heading = text.trim_start_matches('#');
    if heading.len() < text.len() && heading.starts_with(' ') {
        text = heading.trim_start();
    }
    for mark in ["- [ ] ", "- [x] ", "- ", "* ", "+ ", "> "] {
        if let Some(rest) = text.strip_prefix(mark) {
            text = rest;
            break;
        }
    }
    let digits = text.bytes().take_while(u8::is_ascii_digit).count();
    if digits > 0 {
        if let Some(rest) = text[digits..].strip_prefix(". ") {
            text = rest;
        }
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        if let Some((words, after)) = link_at(rest) {
            out.push_str(&markdown_marks_removed(words));
            rest = after;
            continue;
        }
        rest = &rest[c.len_utf8()..];
        match c {
            '\\' => {
                let next = rest.chars().next().filter(char::is_ascii_punctuation);
                out.push(next.unwrap_or('\\'));
                rest = &rest[next.map_or(0, char::len_utf8)..];
            }
            '*' | '`' => {}
            '_' | '~' if rest.starts_with(c) => rest = &rest[1..],
            _ => out.push(c),
        }
    }
    out.trim().to_owned()
}

/// The words of a link that starts here, and what comes behind it.
fn link_at(text: &str) -> Option<(&str, &str)> {
    let inside = text.strip_prefix('[')?;
    let (words, rest) = inside.split_once("](")?;
    if words.contains(['[', ']']) {
        return None;
    }
    let (_, after) = rest.split_once(')')?;
    Some((words, after))
}

/// Every place a passage is, looked for exactly first and more loosely when it isn't there.
pub(super) fn find(doc: &WasmDocument, passage: &str) -> Found {
    let all = paragraphs(doc);
    let bare = markdown_marks_removed(passage);
    let tries = [
        (passage, false, false),
        (passage, true, false),
        (bare.as_str(), false, true),
        (bare.as_str(), true, true),
    ];
    for (words, loose, without_marks) in tries {
        if words.is_empty() || (without_marks && words == passage) {
            continue;
        }
        let spans: Vec<Span> = all
            .iter()
            .flat_map(|paragraph| {
                matches_in(&paragraph.text, words, loose)
                    .into_iter()
                    .map(|(start, end)| Span {
                        node: paragraph.node.clone(),
                        start: length(&paragraph.text[..start]),
                        end: length(&paragraph.text[..end]),
                    })
            })
            .collect();
        if !spans.is_empty() {
            return Found {
                spans,
                without_marks,
            };
        }
    }
    Found {
        spans: Vec::new(),
        without_marks: false,
    }
}

fn shortened(text: &str) -> String {
    let mut out: String = text.chars().take(80).collect();
    if out.len() < text.len() {
        out.push('…');
    }
    out
}

pub(super) fn not_there(key: &str, passage: &str) -> Wrong {
    let hint = if passage.contains('\n') {
        "A passage has to be inside one paragraph."
    } else {
        "Copy a few words of it as docs_read shows them, from inside one paragraph."
    };
    Wrong::Failed(format!(
        "`{key}` isn't in the document: “{}”. {hint}",
        shortened(passage)
    ))
}

/// The one place a passage is.
pub(super) fn find_one(doc: &WasmDocument, key: &str, passage: &str) -> Result<Found, Wrong> {
    let found = find(doc, passage);
    match found.spans.len() {
        0 => Err(not_there(key, passage)),
        1 => Ok(found),
        count => Err(Wrong::Failed(format!(
            "`{key}` is in the document {count} times: “{}”. Take a longer passage that is there once.",
            shortened(passage)
        ))),
    }
}

fn is_node_id(text: &str) -> bool {
    text.len() == 32 && text.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// The length of the paragraph with this node ID.
fn length_of(doc: &WasmDocument, key: &str, node: &str) -> Result<u32, Wrong> {
    paragraphs(doc)
        .iter()
        .find(|paragraph| paragraph.node == node)
        .map(|paragraph| length(&paragraph.text))
        .ok_or_else(|| {
            Wrong::Failed(format!(
                "there is no paragraph `{}` for `{key}`. Take node IDs from docs_read, and read again after a change.",
                shortened(node)
            ))
        })
}

/// The end of the text.
fn end(doc: &WasmDocument) -> Spot {
    let last = doc.last_position();
    let node = last.node();
    let offset = doc.paragraph_length(&node);
    Spot {
        node,
        offset,
        before: false,
        in_line: false,
    }
}

/// Whether a step says where it goes.
pub(super) fn is_given(op: &Op) -> bool {
    ["at", "after", "before"]
        .into_iter()
        .any(|key| op.get(key).is_some())
}

/// Where a step goes: `at`, `after`, `before`, or the end of the document without them.
pub(super) fn spot(doc: &WasmDocument, op: &Op) -> Result<Spot, Wrong> {
    let (at, after, before) = (op.text("at")?, op.text("after")?, op.text("before")?);
    let given: Vec<(&str, &str)> = [("at", at), ("after", after), ("before", before)]
        .into_iter()
        .filter_map(|(key, value)| Some((key, value?)))
        .collect();
    let (key, value) = match given.as_slice() {
        [] => return Ok(end(doc)),
        [one] => *one,
        _ => {
            return Err(Wrong::Shape(
                "Only one of `at`, `after` and `before` can say where it goes.".to_owned(),
            ))
        }
    };
    if value.trim().is_empty() {
        return Err(Wrong::Shape(format!("`{key}` is empty.")));
    }
    let id = value.trim();
    if key == "at" || is_node_id(id) {
        let id = id.to_ascii_lowercase();
        let len = length_of(doc, key, &id)?;
        let before = key != "after";
        return Ok(Spot {
            node: id,
            offset: if before { 0 } else { len },
            before,
            in_line: false,
        });
    }
    let found = find_one(doc, key, value)?;
    let span = &found.spans[0];
    let before = key == "before";
    Ok(Spot {
        node: span.node.clone(),
        offset: if before { span.start } else { span.end },
        before,
        in_line: true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_quote_from_markdown_reads_as_the_document_does() {
        for (line, shown) in [
            ("## Budget *2026*", "Budget 2026"),
            ("- **Total**: 5", "Total: 5"),
            ("1. See [the plan](https://a.b/c_d)", "See the plan"),
            ("a\\_b and snake_case", "a_b and snake_case"),
            ("~~old~~ `code`", "old code"),
            ("#hashtag", "#hashtag"),
        ] {
            assert_eq!(markdown_marks_removed(line), shown);
        }
    }

    #[test]
    fn a_loose_match_ignores_case_and_curly_quotes() {
        assert_eq!(matches_in("It’s ÉTÉ", "it's été", true), vec![(0, 12)]);
        assert_eq!(matches_in("aaa", "aa", true), vec![(0, 2)]);
        assert!(matches_in("abc", "abd", true).is_empty());
    }
}
