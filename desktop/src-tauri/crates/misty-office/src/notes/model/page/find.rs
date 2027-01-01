// SPDX-License-Identifier: Apache-2.0

//! Finding a passage in a page's words and putting something else there.

use super::PageError;
use super::markdown::{line, row, rows};
use super::tree::{Block, Names, Node, Run};

/// What stands between two blocks of words when a passage runs over both.
const GAP: &str = "\n\n";
/// Stands for something among the words that has none of its own: a mention, a date, a link to a page.
const THING: char = '\u{fffc}';

/// One place words are in: the way down to a line, a cell or a block of code.
struct Spot {
    path: Vec<usize>,
    from: usize,
    len: usize,
}

struct Hit {
    first: (usize, usize),
    last: (usize, usize),
}

fn holds_words(block: &Block) -> bool {
    matches!(block.tag.as_str(), "line" | "paragraph" | "codeBlock")
}

pub(super) fn words_of(block: &Block) -> String {
    block
        .kids
        .iter()
        .map(|kid| match kid {
            Node::Text(runs) => runs.iter().map(|run| run.text.as_str()).collect(),
            Node::Block(_) => THING.to_string(),
        })
        .collect()
}

fn index(nodes: &[Node], path: &mut Vec<usize>, all: &mut String, spots: &mut Vec<Spot>) {
    for (at, node) in nodes.iter().enumerate() {
        let Node::Block(block) = node else { continue };
        path.push(at);
        if holds_words(block) {
            if !spots.is_empty() {
                all.push_str(GAP);
            }
            let words = words_of(block);
            spots.push(Spot {
                path: path.clone(),
                from: all.len(),
                len: words.len(),
            });
            all.push_str(&words);
        } else {
            index(&block.kids, path, all, spots);
        }
        path.pop();
    }
}

fn hits(all: &str, spots: &[Spot], passage: &str) -> Vec<Hit> {
    let place = |at: usize| {
        let spot = spots.iter().rposition(|spot| spot.from <= at)?;
        (at <= spots[spot].from + spots[spot].len).then(|| (spot, at - spots[spot].from))
    };
    all.match_indices(passage)
        .filter_map(|(from, found)| {
            Some(Hit {
                first: place(from)?,
                last: place(from + found.len())?,
            })
        })
        .collect()
}

pub(super) fn replace(
    old: &[Node],
    passage: &str,
    coming: &[Block],
    every: bool,
) -> Result<(Vec<Node>, usize), PageError> {
    if passage.trim().is_empty() {
        return Err(PageError::NoPassage);
    }
    let (mut all, mut spots) = (String::new(), Vec::new());
    index(old, &mut Vec::new(), &mut all, &mut spots);
    let mut found = hits(&all, &spots, passage);
    if found.is_empty() {
        // Quoted as Markdown, the way the page was read.
        let quoted: Vec<Node> = rows(passage).into_iter().map(Node::Block).collect();
        let (mut plain, mut lines) = (String::new(), Vec::new());
        index(&quoted, &mut Vec::new(), &mut plain, &mut lines);
        if !plain.is_empty() && plain != passage {
            found = hits(&all, &spots, &plain);
        }
    }
    match found.len() {
        0 => return Err(PageError::NotFound),
        1 => {}
        times if !every => return Err(PageError::Ambiguous(times)),
        _ => {}
    }
    let mut new = old.to_vec();
    // From the last one back, so the places before it stay right.
    for hit in found.iter().rev() {
        put(&mut new, &spots, hit, coming);
    }
    Ok((new, found.len()))
}

pub(super) fn block_at<'a>(nodes: &'a mut [Node], path: &[usize]) -> Option<&'a mut Block> {
    let (first, rest) = path.split_first()?;
    let Some(Node::Block(block)) = nodes.get_mut(*first) else {
        return None;
    };
    if rest.is_empty() {
        Some(block)
    } else {
        block_at(&mut block.kids, rest)
    }
}

/// Cuts a block's words in two at a place counted in the bytes of [`words_of`].
fn cut(kids: Vec<Node>, at: usize) -> (Vec<Node>, Vec<Node>) {
    let (mut before, mut after) = (Vec::new(), Vec::new());
    let mut passed = 0;
    for kid in kids {
        match kid {
            Node::Block(thing) => {
                let side = if passed < at { &mut before } else { &mut after };
                side.push(Node::Block(thing));
                passed += THING.len_utf8();
            }
            Node::Text(runs) => {
                let (mut left, mut right) = (Vec::new(), Vec::new());
                for run in runs {
                    let end = passed + run.text.len();
                    if end <= at {
                        left.push(run);
                    } else if passed >= at {
                        right.push(run);
                    } else {
                        let (a, b) = run.text.split_at(at - passed);
                        left.push(Run {
                            text: a.to_owned(),
                            marks: run.marks.clone(),
                        });
                        right.push(Run {
                            text: b.to_owned(),
                            marks: run.marks,
                        });
                    }
                    passed = end;
                }
                before.push(Node::Text(left));
                after.push(Node::Text(right));
            }
        }
    }
    (before, after)
}

/// One text where several stood side by side, and none where nothing is left.
fn joined(kids: Vec<Node>) -> Vec<Node> {
    let mut out: Vec<Node> = Vec::new();
    for kid in kids {
        match (out.last_mut(), kid) {
            (Some(Node::Text(runs)), Node::Text(more)) => {
                for run in more {
                    match runs.last_mut() {
                        Some(last) if last.marks == run.marks => last.text.push_str(&run.text),
                        _ => runs.push(run),
                    }
                }
            }
            (_, kid) => out.push(kid),
        }
    }
    out.retain(
        |kid| !matches!(kid, Node::Text(runs) if runs.iter().all(|run| run.text.is_empty())),
    );
    out
}

/// A replacement that is only words, with nothing that makes it a kind of block.
fn only_words(coming: &[Block]) -> Option<Vec<Run>> {
    match coming {
        [] => Some(Vec::new()),
        [one] if one.kids.len() == 1 => one
            .blocks()
            .next()
            .filter(|lead| lead.tag == "line" && lead.attr("kind") == "text")
            .map(|lead| lead.runs().cloned().collect()),
        _ => None,
    }
}

fn marks_after(kids: &[Node]) -> Option<Names> {
    kids.iter().find_map(|kid| match kid {
        Node::Text(runs) => runs
            .iter()
            .find(|run| !run.text.is_empty())
            .map(|run| run.marks.clone()),
        Node::Block(_) => None,
    })
}

fn put(nodes: &mut Vec<Node>, spots: &[Spot], hit: &Hit, coming: &[Block]) {
    let (first, last) = (&spots[hit.first.0], &spots[hit.last.0]);
    let Some(tail) = clear_after(nodes, spots, hit) else {
        return;
    };
    let Some(start) = block_at(nodes, &first.path) else {
        return;
    };
    let whole = std::mem::take(&mut start.kids);
    let (mut head, cut_off) = cut(whole, hit.first.1);
    let look = marks_after(&cut_off).or_else(|| marks_after(&tail));
    let tail = if first.path == last.path {
        cut(cut_off, hit.last.1 - hit.first.1).1
    } else {
        tail
    };
    // Inside a table or code there is no room for blocks, so they come as their words.
    let flat = only_words(coming).or_else(|| {
        (start.tag != "line").then(|| {
            let leads = coming.iter().flat_map(Block::blocks);
            let words: Vec<String> = leads
                .filter(|lead| holds_words(lead))
                .map(words_of)
                .collect();
            vec![Run {
                text: words.join("\n"),
                marks: Names::new(),
            }]
        })
    });
    if let Some(mut runs) = flat {
        // Plain words take on the look of what they stand for.
        if runs.iter().all(|run| run.marks.is_empty()) {
            for run in &mut runs {
                run.marks = look.clone().unwrap_or_default();
            }
        }
        head.push(Node::Text(runs));
        head.extend(tail);
        start.kids = joined(head);
        return;
    }
    start.kids = joined(head);
    let instead = start.kids.is_empty();
    put_rows(nodes, &first.path, instead, coming, joined(tail));
}

/// Puts whole rows after the row a line is in, or in its place when nothing of it is left.
fn put_rows(
    nodes: &mut Vec<Node>,
    line_path: &[usize],
    instead: bool,
    coming: &[Block],
    tail: Vec<Node>,
) {
    let mut coming: Vec<Block> = coming.to_vec();
    if !tail.is_empty() {
        let mut rest = line("text", 1, false, Vec::new());
        rest.kids = tail;
        coming.push(row(rest, Vec::new()));
    }
    let Some((list, at)) = row_of(nodes, line_path) else {
        return;
    };
    let from = if instead { at } else { at + 1 };
    if instead {
        // What stood under the row stays under what takes its place.
        if let (Node::Block(old), Some(last)) = (list.remove(at), coming.last_mut()) {
            last.kids.extend(old.kids.into_iter().skip(1));
        }
    }
    list.splice(from..from, coming.into_iter().map(Node::Block));
}

/// The rows a line's own row stands among, and where it stands.
pub(super) fn row_of<'a>(
    nodes: &'a mut Vec<Node>,
    line_path: &[usize],
) -> Option<(&'a mut Vec<Node>, usize)> {
    let (_, row_path) = line_path.split_last()?;
    let (at, above) = row_path.split_last()?;
    let list = match above {
        [] => nodes,
        path => &mut block_at(nodes, path)?.kids,
    };
    (*at < list.len()).then_some((list, *at))
}

/// Takes away what a passage ran over after the line it starts in, from the end back, and gives what
/// follows the passage in its last line when that joins the first.
fn clear_after(nodes: &mut Vec<Node>, spots: &[Spot], hit: &Hit) -> Option<Vec<Node>> {
    let joins = block_at(nodes, &spots[hit.first.0].path)?.tag == "line";
    let mut tail = Vec::new();
    for at in (hit.first.0 + 1..=hit.last.0).rev() {
        let spot = &spots[at];
        let block = block_at(nodes, &spot.path)?;
        let is_line = block.tag == "line";
        let kids = std::mem::take(&mut block.kids);
        if at == hit.last.0 {
            let (_, rest) = cut(kids, hit.last.1);
            if !(joins && is_line) {
                block.kids = joined(rest);
                continue;
            }
            tail = rest;
        }
        if !is_line {
            continue;
        }
        let in_column = spot.path.len() > 2;
        let (list, at) = row_of(nodes, &spot.path)?;
        if let Node::Block(old) = list.remove(at) {
            // Rows under it move up into its place.
            list.splice(at..at, old.kids.into_iter().skip(1));
        }
        if in_column && list.is_empty() {
            list.push(Node::Block(row(
                line("text", 1, false, Vec::new()),
                Vec::new(),
            )));
        }
    }
    Some(tail)
}
