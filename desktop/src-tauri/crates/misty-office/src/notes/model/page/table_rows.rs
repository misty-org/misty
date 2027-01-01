// SPDX-License-Identifier: Apache-2.0

//! Replacing whole rows of a table, quoted as the Markdown the page is read as.

use super::PageError;
use super::find::{block_at, row_of, words_of};
use super::markdown::rows;
use super::tree::{Block, Node};

/// Where rows that say the same stand: the way down to their table, and the first of them.
struct Found {
    table: Vec<usize>,
    from: usize,
}

/// How many cells a line of Markdown has.
fn width_of(line: &str) -> usize {
    let mut bars = 0;
    let mut escaped = false;
    for letter in line.chars() {
        bars += usize::from(letter == '|' && !escaped);
        escaped = letter == '\\' && !escaped;
    }
    bars.saturating_sub(1)
}

/// The line under a table's heading.
fn is_rule(line: &str) -> bool {
    line.trim_matches('|').split('|').all(|cell| {
        let dashes = cell.trim().trim_matches(':');
        dashes.len() > 2 && dashes.chars().all(|letter| letter == '-')
    })
}

/// The rows this text quotes, when it is nothing but rows of a table.
fn quoted(markdown: &str) -> Option<Vec<Block>> {
    let lines: Vec<&str> = markdown
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    let is_row = |line: &&str| line.len() > 1 && line.starts_with('|') && line.ends_with('|');
    if lines.is_empty() || !lines.iter().all(is_row) {
        return None;
    }
    let width = lines.iter().map(|line| width_of(line)).max()?;
    // Rows are read only under a heading, so they get one for as long as that takes.
    let mut text = format!("{}|\n{}|", "|x".repeat(width), "|---".repeat(width));
    for line in lines.iter().filter(|line| !is_rule(line)) {
        text.push('\n');
        text.push_str(line);
    }
    let read = rows(&text);
    let table = read.first()?.blocks().next()?;
    Some(table.blocks().skip(1).cloned().collect())
}

fn says(row: &Block) -> Vec<String> {
    row.blocks()
        .map(|cell| {
            let words: Vec<String> = cell.blocks().map(words_of).collect();
            words.join("\n").trim().to_owned()
        })
        .collect()
}

fn look(nodes: &[Node], path: &mut Vec<usize>, wanted: &[Vec<String>], found: &mut Vec<Found>) {
    for (at, node) in nodes.iter().enumerate() {
        let Node::Block(block) = node else { continue };
        path.push(at);
        if block.tag == "table" {
            let there: Vec<Vec<String>> = block.blocks().map(says).collect();
            let mut from = 0;
            while from + wanted.len() <= there.len() {
                if there[from..from + wanted.len()] == *wanted {
                    found.push(Found {
                        table: path.clone(),
                        from,
                    });
                    from += wanted.len();
                } else {
                    from += 1;
                }
            }
        }
        look(&block.kids, path, wanted, found);
        path.pop();
    }
}

/// A row as wide as the table, whose cells stay the kind they were.
fn fitted(mut row: Block, old: Option<&Block>, width: usize) -> Block {
    let empty = || {
        Block::new(
            "tableCell",
            &[],
            vec![Node::Block(Block::new("paragraph", &[], Vec::new()))],
        )
    };
    let was: Vec<&Block> = old.map(|old| old.blocks().collect()).unwrap_or_default();
    let width = if was.is_empty() { width } else { was.len() };
    let mut cells: Vec<Block> = row.blocks().cloned().collect();
    cells.resize_with(width.max(cells.len()), empty);
    for (cell, was) in cells.iter_mut().zip(was) {
        cell.tag.clone_from(&was.tag);
        cell.attrs.clone_from(&was.attrs);
    }
    row.kids = cells.into_iter().map(Node::Block).collect();
    row
}

/// Puts `markdown` where the rows that `passage` quotes stand, and says how many times it did. None when the passage
/// isn't rows of a table in this page.
pub(super) fn replace(
    old: &[Node],
    passage: &str,
    markdown: &str,
    every: bool,
) -> Option<Result<(Vec<Node>, usize), PageError>> {
    let wanted: Vec<Vec<String>> = quoted(passage)?.iter().map(says).collect();
    if wanted.is_empty() {
        return None;
    }
    let mut found = Vec::new();
    look(old, &mut Vec::new(), &wanted, &mut found);
    match found.len() {
        0 => return None,
        1 => {}
        times if !every => return Some(Err(PageError::Ambiguous(times))),
        _ => {}
    }
    let coming = if markdown.trim().is_empty() {
        Some(Vec::new())
    } else {
        quoted(markdown)
    };
    let mut new = old.to_vec();
    // From the last one back, so the places before it stay right.
    for place in found.iter().rev() {
        let table = block_at(&mut new, &place.table)?;
        let is_whole = table.kids.len() == wanted.len();
        match &coming {
            Some(rows) if !(rows.is_empty() && is_whole) => {
                let width = table.blocks().map(|row| row.blocks().count()).max()?;
                if rows.iter().any(|row| row.blocks().count() > width) {
                    return Some(Err(PageError::TooWide(width)));
                }
                let there = place.from..place.from + wanted.len();
                let gone: Vec<Block> = table
                    .blocks()
                    .skip(place.from)
                    .take(wanted.len())
                    .cloned()
                    .collect();
                let fit = |(at, row): (usize, &Block)| {
                    Node::Block(fitted(row.clone(), gone.get(at), width))
                };
                let put: Vec<Node> = rows.iter().enumerate().map(fit).collect();
                table.kids.splice(there, put);
            }
            None if !is_whole => return Some(Err(PageError::NotRows)),
            // Something else takes the place of the whole table.
            _ => {
                let (list, at) = row_of(&mut new, &place.table)?;
                list.splice(
                    at..=at,
                    super::markdown::rows(markdown).into_iter().map(Node::Block),
                );
            }
        }
    }
    Some(Ok((new, found.len())))
}
