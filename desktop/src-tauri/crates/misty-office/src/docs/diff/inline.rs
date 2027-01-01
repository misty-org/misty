use unicode_segmentation::UnicodeSegmentation;

use crate::docs::diff::align::{Step, align};
use crate::docs::diff::hash::hash_str;

pub const MAX_INLINE_TOKENS: usize = 20_000;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TextEdit {
    pub left: (u32, u32),
    pub right: (u32, u32),
}

impl TextEdit {
    #[must_use]
    pub const fn removes(&self) -> bool {
        self.left.1 > self.left.0
    }

    #[must_use]
    pub const fn adds(&self) -> bool {
        self.right.1 > self.right.0
    }
}

#[derive(Clone, Debug, Default)]
pub struct TextDiff {
    pub edits: Vec<TextEdit>,
    pub comparisons: u64,
    pub truncated: bool,
}

#[must_use]
pub fn diff_text(left: &str, right: &str) -> TextDiff {
    let left_clusters = tokens(left);
    let right_clusters = tokens(right);
    if left_clusters.len().min(right_clusters.len()) > MAX_INLINE_TOKENS {
        return TextDiff {
            edits: vec![TextEdit {
                left: (0, u32::try_from(left.len()).unwrap_or(u32::MAX)),
                right: (0, u32::try_from(right.len()).unwrap_or(u32::MAX)),
            }],
            comparisons: 0,
            truncated: true,
        };
    }
    let left_keys: Vec<u128> = left_clusters.iter().map(|cluster| cluster.hash).collect();
    let right_keys: Vec<u128> = right_clusters.iter().map(|cluster| cluster.hash).collect();
    let alignment = align(&left_keys, &right_keys, 0, 0);

    let mut edits: Vec<TextEdit> = Vec::new();
    let mut pending: Option<TextEdit> = None;
    let mut left_cursor = 0u32;
    let mut right_cursor = 0u32;
    for step in &alignment.steps {
        match *step {
            Step::Equal(left_index, right_index) => {
                if let Some(edit) = pending.take() {
                    edits.push(edit);
                }
                left_cursor = left_clusters[left_index as usize].end;
                right_cursor = right_clusters[right_index as usize].end;
            }
            Step::Delete(index) => {
                let cluster = left_clusters[index as usize];
                let slot = pending.get_or_insert(TextEdit {
                    left: (cluster.start, cluster.start),
                    right: (right_cursor, right_cursor),
                });
                slot.left.1 = cluster.end;
            }
            Step::Insert(index) => {
                let cluster = right_clusters[index as usize];
                let slot = pending.get_or_insert(TextEdit {
                    left: (left_cursor, left_cursor),
                    right: (cluster.start, cluster.start),
                });
                slot.right.1 = cluster.end;
            }
        }
    }
    if let Some(edit) = pending.take() {
        edits.push(edit);
    }
    TextDiff {
        edits,
        comparisons: alignment.comparisons,
        truncated: false,
    }
}

#[derive(Clone, Copy, Debug)]
struct Cluster {
    start: u32,
    end: u32,
    hash: u128,
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum Class {
    Word,
    Space,
    Other,
}

fn class_of(cluster: &str) -> Class {
    match cluster.chars().next() {
        Some(character) if character.is_alphanumeric() => Class::Word,
        Some(character) if character.is_whitespace() => Class::Space,
        _ => Class::Other,
    }
}

fn tokens(text: &str) -> Vec<Cluster> {
    let mut out: Vec<Cluster> = Vec::new();
    let mut open: Option<(usize, Class)> = None;
    let flush = |out: &mut Vec<Cluster>, start: usize, end: usize| {
        out.push(Cluster {
            start: u32::try_from(start).unwrap_or(u32::MAX),
            end: u32::try_from(end).unwrap_or(u32::MAX),
            hash: hash_str(&text[start..end]),
        });
    };
    for (start, cluster) in text.grapheme_indices(true) {
        let end = start + cluster.len();
        let class = class_of(cluster);
        match open {
            Some((_, open_class)) if open_class == class && class != Class::Other => {}
            Some((open_start, _)) => {
                flush(&mut out, open_start, start);
                open = Some((start, class));
            }
            None => open = Some((start, class)),
        }
        if class == Class::Other {
            flush(&mut out, start, end);
            open = None;
        }
    }
    if let Some((open_start, _)) = open {
        flush(&mut out, open_start, text.len());
    }
    out
}
