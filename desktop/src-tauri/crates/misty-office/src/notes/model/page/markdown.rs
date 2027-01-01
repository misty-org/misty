// SPDX-License-Identifier: Apache-2.0

//! Markdown as a page's rows, the way pasting it into the page reads it.

use pulldown_cmark::{CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use yrs::Any;

use super::tree::{Block, Names, Node, Run};
use crate::notes::model::export::safe_target;

fn text(value: &str) -> Any {
    Any::from(value)
}

/// A line of a page, with everything the editor writes about one.
pub(super) fn line(kind: &str, level: u8, checked: bool, runs: Vec<Run>) -> Block {
    let kids = if runs.is_empty() {
        Vec::new()
    } else {
        vec![Node::Text(runs)]
    };
    Block::new(
        "line",
        &[
            ("kind", text(kind)),
            ("level", Any::from(i64::from(level))),
            ("checked", Any::Bool(checked)),
            ("open", Any::Bool(true)),
            ("emoji", text("")),
        ],
        kids,
    )
}

pub(super) fn row(lead: Block, under: Vec<Block>) -> Block {
    let kids = std::iter::once(lead)
        .chain(under)
        .map(Node::Block)
        .collect();
    Block::new("row", &[("color", text(""))], kids)
}

/// Something that is still being read.
struct Open {
    what: What,
    runs: Vec<Run>,
    rows: Vec<Block>,
}

enum What {
    Page,
    Paragraph,
    Heading(u8),
    Quote,
    List {
        numbered: bool,
    },
    Item {
        numbered: bool,
        checked: Option<bool>,
    },
    Code {
        language: String,
    },
    Table,
    TableRow {
        head: bool,
    },
    Cell,
    Picture {
        address: String,
    },
    /// A definition, a footnote or raw HTML: its words are kept as they are.
    Other,
}

struct Reader {
    open: Vec<Open>,
    marks: Vec<(String, Any)>,
}

/// The rows `markdown` makes. Never empty rows for nothing: an empty text makes none.
pub(super) fn rows(markdown: &str) -> Vec<Block> {
    let mut reader = Reader {
        open: vec![Open {
            what: What::Page,
            runs: Vec::new(),
            rows: Vec::new(),
        }],
        marks: Vec::new(),
    };
    let options =
        Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    for event in Parser::new_ext(markdown, options) {
        reader.take(event);
    }
    reader.open.pop().map(|page| page.rows).unwrap_or_default()
}

/// Joins what was read in pieces but looks the same.
fn push_run(runs: &mut Vec<Run>, text: &str, marks: Names) {
    match runs.last_mut() {
        Some(last) if last.marks == marks => last.text.push_str(text),
        _ => runs.push(Run {
            text: text.to_owned(),
            marks,
        }),
    }
}

impl Reader {
    fn now(&mut self) -> &mut Open {
        self.open.last_mut().expect("the page is never closed")
    }

    fn start(&mut self, what: What) {
        self.open.push(Open {
            what,
            runs: Vec::new(),
            rows: Vec::new(),
        });
    }

    fn words(&mut self, text: &str) {
        let marks: Names = self
            .marks
            .iter()
            .filter(|(name, _)| !name.is_empty())
            .cloned()
            .collect();
        push_run(&mut self.now().runs, text, marks);
    }

    fn mark(&mut self, name: &str, value: Any) {
        self.marks.push((name.to_owned(), value));
    }

    fn take(&mut self, event: Event<'_>) {
        let nothing = || Any::Map(Default::default());
        if let Event::Start(
            Tag::Paragraph
            | Tag::Heading { .. }
            | Tag::BlockQuote(_)
            | Tag::CodeBlock(_)
            | Tag::List(_)
            | Tag::Table(_)
            | Tag::HtmlBlock,
        ) = event
        {
            self.settle();
        }
        match event {
            Event::Start(tag) => match tag {
                Tag::Paragraph => self.start(What::Paragraph),
                Tag::Heading { level, .. } => self.start(What::Heading(match level {
                    HeadingLevel::H1 => 1,
                    HeadingLevel::H2 => 2,
                    _ => 3,
                })),
                Tag::BlockQuote(_) => self.start(What::Quote),
                Tag::CodeBlock(kind) => self.start(What::Code {
                    language: match kind {
                        CodeBlockKind::Fenced(info) => info
                            .split_whitespace()
                            .next()
                            .unwrap_or_default()
                            .to_owned(),
                        CodeBlockKind::Indented => String::new(),
                    },
                }),
                Tag::List(first) => self.start(What::List {
                    numbered: first.is_some(),
                }),
                Tag::Item => {
                    let numbered = matches!(self.now().what, What::List { numbered: true });
                    self.start(What::Item {
                        numbered,
                        checked: None,
                    });
                }
                Tag::Table(_) => self.start(What::Table),
                Tag::TableHead => self.start(What::TableRow { head: true }),
                Tag::TableRow => self.start(What::TableRow { head: false }),
                Tag::TableCell => self.start(What::Cell),
                Tag::Emphasis => self.mark("italic", nothing()),
                Tag::Strong => self.mark("bold", nothing()),
                Tag::Strikethrough => self.mark("strike", nothing()),
                Tag::Link {
                    dest_url, title, ..
                } if safe_target(&dest_url) => self.mark("link", link(&dest_url, &title)),
                // One that isn't safe to open is only its words.
                Tag::Link { .. } => self.mark("", Any::Null),
                Tag::Image { dest_url, .. } => self.start(What::Picture {
                    address: dest_url.into_string(),
                }),
                _ => self.start(What::Other),
            },
            Event::End(tag) => match tag {
                TagEnd::Emphasis | TagEnd::Strong | TagEnd::Strikethrough | TagEnd::Link => {
                    self.marks.pop();
                }
                _ => self.close(),
            },
            Event::Text(words) => self.words(&words),
            Event::Code(words) => {
                // Code stands alone: the editor lets no other mark be on it.
                let marks = Names::from([("code".to_owned(), nothing())]);
                push_run(&mut self.now().runs, &words, marks);
            }
            Event::SoftBreak | Event::HardBreak => self.words("\n"),
            Event::Html(html) | Event::InlineHtml(html) => {
                let bare = html.trim().to_ascii_lowercase().replace([' ', '/'], "");
                self.words(if bare == "<br>" { "\n" } else { &html });
            }
            Event::Rule => {
                self.settle();
                let divider = Block::new("divider", &[], Vec::new());
                self.now().rows.push(row(divider, Vec::new()));
            }
            Event::TaskListMarker(done) => {
                for open in self.open.iter_mut().rev() {
                    if let What::Item { checked, .. } = &mut open.what {
                        *checked = Some(done);
                        break;
                    }
                }
            }
            Event::FootnoteReference(name) => self.words(&format!("[^{name}]")),
            Event::InlineMath(tex) => self.words(&format!("${tex}$")),
            Event::DisplayMath(tex) => self.words(&format!("$${tex}$$")),
        }
    }

    /// The words of an item stand before the list under it, though nothing closes them.
    fn settle(&mut self) {
        let open = self.now();
        let loose = matches!(
            open.what,
            What::Item { .. } | What::Page | What::Quote | What::Other
        );
        if loose && !open.runs.is_empty() {
            let runs = trimmed(std::mem::take(&mut open.runs));
            open.rows
                .push(row(line("text", 1, false, runs), Vec::new()));
        }
    }

    fn close(&mut self) {
        self.settle();
        if self.open.len() == 1 {
            return;
        }
        let Some(done) = self.open.pop() else { return };
        let into = self.now();
        match done.what {
            What::Page => {}
            What::Paragraph => {
                // A picture standing alone is a row of its own.
                into.rows.extend(done.rows);
                let runs = trimmed(done.runs);
                if !runs.is_empty() {
                    into.rows
                        .push(row(line("text", 1, false, runs), Vec::new()));
                }
            }
            What::Heading(level) => {
                into.rows.extend(done.rows);
                into.rows.push(row(
                    line("heading", level, false, trimmed(done.runs)),
                    Vec::new(),
                ));
            }
            What::Quote => into.rows.push(under("quote", false, done.rows)),
            What::List { .. } | What::Other => into.rows.extend(done.rows),
            What::Item { numbered, checked } => {
                let kind = match checked {
                    Some(_) => "todo",
                    None if numbered => "number",
                    None => "bullet",
                };
                into.rows
                    .push(under(kind, checked.unwrap_or(false), done.rows));
            }
            What::Code { language } => {
                let mut words: String = done.runs.into_iter().map(|run| run.text).collect();
                if words.ends_with('\n') {
                    words.pop();
                }
                let attrs: &[(&str, Any)] = &[("language", text(&language))];
                let kids = if words.is_empty() {
                    Vec::new()
                } else {
                    vec![Node::Text(vec![Run {
                        text: words,
                        marks: Names::new(),
                    }])]
                };
                let named = if language.is_empty() { &[] } else { attrs };
                into.rows
                    .push(row(Block::new("codeBlock", named, kids), Vec::new()));
            }
            What::Table => {
                let table = Block::new("table", &[], blocks(done.rows));
                into.rows.push(row(table, Vec::new()));
            }
            What::TableRow { head } => {
                let tag = if head { "tableHeader" } else { "tableCell" };
                let cells = done
                    .rows
                    .into_iter()
                    .map(|mut cell| {
                        cell.tag = tag.to_owned();
                        cell
                    })
                    .collect();
                into.rows.push(Block::new("tableRow", &[], blocks(cells)));
            }
            What::Cell => {
                let runs = trimmed(done.runs);
                let words = if runs.is_empty() {
                    Vec::new()
                } else {
                    vec![Node::Text(runs)]
                };
                let paragraph = Block::new("paragraph", &[], words);
                let attrs = [("colspan", Any::from(1_i64)), ("rowspan", Any::from(1_i64))];
                into.rows
                    .push(Block::new("tableCell", &attrs, blocks(vec![paragraph])));
            }
            What::Picture { address } => {
                let alt: String = done.runs.iter().map(|run| run.text.as_str()).collect();
                let alone = matches!(into.what, What::Paragraph) && into.runs.is_empty();
                if alone && safe_target(&address) {
                    let picture = Block::new(
                        "image",
                        &[("src", text(address.trim())), ("alt", text(&alt))],
                        Vec::new(),
                    );
                    into.rows.push(row(picture, Vec::new()));
                } else if !alt.is_empty() {
                    push_run(&mut into.runs, &alt, Names::new());
                }
            }
        }
    }
}

fn blocks(list: Vec<Block>) -> Vec<Node> {
    list.into_iter().map(Node::Block).collect()
}

/// A line made of the first text inside, with the rest under it.
fn under(kind: &str, checked: bool, inside: Vec<Block>) -> Block {
    let mut inside = inside.into_iter().peekable();
    let plain = |row: &Block| {
        row.kids.len() == 1
            && row
                .blocks()
                .next()
                .is_some_and(|lead| lead.tag == "line" && lead.attr("kind") == "text")
    };
    let runs = match inside.next_if(plain) {
        Some(first) => first
            .blocks()
            .next()
            .map(|lead| lead.runs().cloned().collect())
            .unwrap_or_default(),
        None => Vec::new(),
    };
    row(line(kind, 1, checked, runs), inside.collect())
}

/// Spaces and line ends around a block's words belong to the Markdown, not to the words.
fn trimmed(mut runs: Vec<Run>) -> Vec<Run> {
    if let Some(last) = runs.last_mut() {
        last.text.truncate(last.text.trim_end_matches('\n').len());
    }
    runs.retain(|run| !run.text.is_empty());
    runs
}

/// The editor's own attributes of a link.
fn link(address: &str, title: &str) -> Any {
    let attrs = [
        ("href", text(address.trim())),
        ("target", text("_blank")),
        ("rel", text("noopener noreferrer nofollow")),
        ("class", Any::Null),
        (
            "title",
            if title.is_empty() {
                Any::Null
            } else {
                text(title)
            },
        ),
    ];
    Any::Map(std::sync::Arc::new(
        attrs
            .into_iter()
            .map(|(name, value)| (name.to_owned(), value))
            .collect(),
    ))
}
