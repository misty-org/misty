// SPDX-License-Identifier: Apache-2.0

//! A page's blocks as a plain tree, read from its Y.Doc and written back as the smallest change that
//! makes one from the other. What didn't change keeps its place in the shared document, so a change made
//! here merges with what somebody types at the same moment.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use serde_json::{Map as JsonMap, Value};
use yrs::types::Attrs;
use yrs::types::text::YChange;
use yrs::types::xml::XmlOut;
use yrs::{
    Any, Out, ReadTxn, Text, TransactionMut, Xml, XmlElementPrelim, XmlFragment, XmlTextPrelim,
    XmlTextRef,
};

use crate::doc::any_to_json;

/// Attributes of a block, or marks of words, by name.
pub(super) type Names = BTreeMap<String, Any>;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Run {
    pub text: String,
    /// The key in the document: a mark's name, with a suffix when several of its kind overlap.
    pub marks: Names,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Block {
    pub tag: String,
    pub attrs: Names,
    pub kids: Vec<Node>,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Node {
    Text(Vec<Run>),
    Block(Block),
}

impl Block {
    pub fn new(tag: &str, attrs: &[(&str, Any)], kids: Vec<Node>) -> Self {
        Self {
            tag: tag.to_owned(),
            attrs: attrs
                .iter()
                .map(|(name, value)| ((*name).to_owned(), value.clone()))
                .collect(),
            kids,
        }
    }

    pub fn attr(&self, name: &str) -> &str {
        match self.attrs.get(name) {
            Some(Any::String(text)) => text,
            _ => "",
        }
    }

    pub fn blocks(&self) -> impl Iterator<Item = &Block> {
        self.kids.iter().filter_map(|kid| match kid {
            Node::Block(block) => Some(block),
            Node::Text(_) => None,
        })
    }

    /// The runs of words directly in it.
    pub fn runs(&self) -> impl Iterator<Item = &Run> {
        self.kids.iter().flat_map(|kid| match kid {
            Node::Text(runs) => runs.as_slice(),
            Node::Block(_) => &[],
        })
    }

    /// The same thing as the editor's JSON.
    pub fn json(&self) -> Value {
        let mut out = JsonMap::new();
        out.insert("type".into(), self.tag.as_str().into());
        if !self.attrs.is_empty() {
            out.insert("attrs".into(), names_json(&self.attrs));
        }
        let content: Vec<Value> = self
            .kids
            .iter()
            .flat_map(|kid| match kid {
                Node::Block(block) => vec![block.json()],
                Node::Text(runs) => runs.iter().map(run_json).collect(),
            })
            .collect();
        if !content.is_empty() {
            out.insert("content".into(), content.into());
        }
        Value::Object(out)
    }
}

fn names_json(names: &Names) -> Value {
    Value::Object(
        names
            .iter()
            .map(|(name, value)| (name.clone(), any_to_json(value)))
            .collect(),
    )
}

fn run_json(run: &Run) -> Value {
    let mut out = JsonMap::new();
    out.insert("type".into(), "text".into());
    out.insert("text".into(), run.text.as_str().into());
    if !run.marks.is_empty() {
        let marks: Vec<Value> = run
            .marks
            .iter()
            .map(|(key, value)| {
                let mut mark = JsonMap::new();
                mark.insert("type".into(), key.split("--").next().unwrap_or(key).into());
                let attrs = any_to_json(value);
                if attrs.as_object().is_some_and(|attrs| !attrs.is_empty()) {
                    mark.insert("attrs".into(), attrs);
                }
                Value::Object(mark)
            })
            .collect();
        out.insert("marks".into(), marks.into());
    }
    Value::Object(out)
}

/* ---------- Reading ---------- */

pub(super) fn read<T: ReadTxn, F: XmlFragment>(txn: &T, parent: &F) -> Vec<Node> {
    parent
        .children(txn)
        .map(|child| match child {
            XmlOut::Text(text) => Node::Text(runs_of(txn, &text)),
            XmlOut::Element(element) => Node::Block(Block {
                tag: element.tag().to_string(),
                attrs: element
                    .attributes(txn)
                    .filter_map(|(name, value)| match value {
                        Out::Any(Any::Null | Any::Undefined) => None,
                        Out::Any(value) => Some((name.to_string(), value)),
                        _ => None,
                    })
                    .collect(),
                kids: read(txn, &element),
            }),
            XmlOut::Fragment(inner) => Node::Block(Block {
                tag: String::new(),
                attrs: Names::new(),
                kids: read(txn, &inner),
            }),
        })
        .collect()
}

fn runs_of<T: ReadTxn>(txn: &T, text: &XmlTextRef) -> Vec<Run> {
    text.diff(txn, |_: YChange| ())
        .into_iter()
        .filter_map(|piece| {
            let Out::Any(Any::String(words)) = piece.insert else {
                return None;
            };
            Some(Run {
                text: words.to_string(),
                marks: piece
                    .attributes
                    .into_iter()
                    .flat_map(|marks| *marks)
                    .filter(|(_, value)| !matches!(value, Any::Null))
                    .map(|(name, value)| (name.to_string(), value))
                    .collect(),
            })
        })
        .collect()
}

/* ---------- Writing ---------- */

/// Makes `parent`, which holds `old`, hold `new`.
pub(super) fn sync<F: XmlFragment>(
    txn: &mut TransactionMut,
    parent: &F,
    old: &[Node],
    new: &[Node],
) {
    let start = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    let most = old.len().min(new.len()) - start;
    let end = old
        .iter()
        .rev()
        .zip(new.iter().rev())
        .take(most)
        .take_while(|(a, b)| a == b)
        .count();
    let (was, now) = (&old[start..old.len() - end], &new[start..new.len() - end]);
    // What changed without moving is changed in place; the rest goes, and the new comes.
    let mut same = 0;
    while same < was.len().min(now.len())
        && change(txn, parent, start + same, &was[same], &now[same])
    {
        same += 1;
    }
    let at = (start + same) as u32;
    let gone = (was.len() - same) as u32;
    if gone > 0 {
        parent.remove_range(txn, at, gone);
    }
    for (index, node) in now[same..].iter().enumerate() {
        insert(txn, parent, at + index as u32, node);
    }
}

/// Changes one child in place, or says it has to be replaced.
fn change<F: XmlFragment>(
    txn: &mut TransactionMut,
    parent: &F,
    index: usize,
    old: &Node,
    new: &Node,
) -> bool {
    match (old, new, parent.get(txn, index as u32)) {
        (Node::Text(old), Node::Text(new), Some(XmlOut::Text(text))) => {
            type_words(txn, &text, old, new);
            true
        }
        (Node::Block(old), Node::Block(new), Some(XmlOut::Element(element)))
            if old.tag == new.tag =>
        {
            for name in old
                .attrs
                .keys()
                .filter(|name| !new.attrs.contains_key(*name))
            {
                element.remove_attribute(txn, &name.as_str());
            }
            for (name, value) in &new.attrs {
                if old.attrs.get(name) != Some(value) {
                    element.insert_attribute(txn, name.as_str(), value.clone());
                }
            }
            sync(txn, &element, &old.kids, &new.kids);
            true
        }
        _ => false,
    }
}

fn insert<F: XmlFragment>(txn: &mut TransactionMut, parent: &F, index: u32, node: &Node) {
    match node {
        Node::Text(runs) => {
            let text = parent.insert(txn, index, XmlTextPrelim::new(""));
            type_words(txn, &text, &[], runs);
        }
        Node::Block(block) => {
            let element = parent.insert(txn, index, XmlElementPrelim::empty(block.tag.as_str()));
            // The words first and the attributes after, as the editor does it: two people who start the
            // same empty page then write the very same change.
            for (index, kid) in block.kids.iter().enumerate() {
                insert(txn, &element, index as u32, kid);
            }
            for name in order_of(block) {
                element.insert_attribute(txn, name, block.attrs[name].clone());
            }
        }
    }
}

/// A block's attributes in the order the editor declares them.
fn order_of(block: &Block) -> Vec<&str> {
    const LINE: [&str; 5] = ["kind", "level", "checked", "open", "emoji"];
    let mut names: Vec<&str> = block.attrs.keys().map(String::as_str).collect();
    names.sort_by_key(|name| {
        LINE.iter()
            .position(|known| known == name)
            .unwrap_or(LINE.len())
    });
    names
}

/// Every character with the marks it has. Whole characters, so nothing is ever cut inside one.
fn letters(runs: &[Run]) -> Vec<(char, &Names)> {
    runs.iter()
        .flat_map(|run| run.text.chars().map(|letter| (letter, &run.marks)))
        .collect()
}

/// Places in the document's words are counted in bytes, as `yrs` counts them by default.
fn type_words(txn: &mut TransactionMut, text: &XmlTextRef, old: &[Run], new: &[Run]) {
    let (old, new) = (letters(old), letters(new));
    let start = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
    let most = old.len().min(new.len()) - start;
    let end = old
        .iter()
        .rev()
        .zip(new.iter().rev())
        .take(most)
        .take_while(|(a, b)| a == b)
        .count();
    let bytes = |letters: &[(char, &Names)]| -> u32 {
        letters
            .iter()
            .map(|(letter, _)| letter.len_utf8() as u32)
            .sum()
    };
    let mut at = bytes(&old[..start]);
    let gone = &old[start..old.len() - end];
    if !gone.is_empty() {
        text.remove_range(txn, at, bytes(gone));
    }
    let mut before: Vec<&str> = match start.checked_sub(1) {
        Some(last) => old[last].1.keys().map(String::as_str).collect(),
        None => Vec::new(),
    };
    let coming = &new[start..new.len() - end];
    let mut from = 0;
    while from < coming.len() {
        let marks = coming[from].1;
        let words: String = coming[from..]
            .iter()
            .take_while(|(_, others)| *others == marks)
            .map(|(letter, _)| letter)
            .collect();
        from += words.chars().count();
        let mut attrs: Attrs = marks
            .iter()
            .map(|(name, value)| (Arc::from(name.as_str()), value.clone()))
            .collect::<HashMap<_, _>>();
        // New words take on the marks before them unless they are told not to.
        for name in &before {
            attrs.entry(Arc::from(*name)).or_insert(Any::Null);
        }
        text.insert_with_attributes(txn, at, &words, attrs);
        at += words.len() as u32;
        before = marks.keys().map(String::as_str).collect();
    }
}
