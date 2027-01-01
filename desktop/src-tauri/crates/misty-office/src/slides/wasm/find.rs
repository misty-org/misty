use crate::slides::model::shape::ObjectId;
use crate::slides::transaction::Operation;

use crate::slides::wasm::{BridgeError, Viewer};

pub const MAX_FIND_MATCHES: usize = 10_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Found {
    pub index: usize,
    pub object: ObjectId,
    pub start: usize,
    pub end: usize,
}

fn fold(s: &str, match_case: bool) -> Vec<char> {
    if match_case {
        s.chars().collect()
    } else {
        s.chars()
            .map(|c| {
                let mut l = c.to_lowercase();
                match (l.next(), l.next()) {
                    (Some(one), None) => one,
                    _ => c,
                }
            })
            .collect()
    }
}

impl Viewer {
    pub fn find_text(&self, query: &str, match_case: bool) -> Result<Vec<Found>, BridgeError> {
        let needle = fold(query, match_case);
        let mut out = Vec::new();
        if needle.is_empty() {
            return Ok(out);
        }
        for index in 0..self.slide_count() {
            let part = self.slide_ordinal(index)?;
            let Some(tree) = self.deck.parts().get(part).and_then(|p| p.shape_tree()) else {
                continue;
            };
            let objects: Vec<ObjectId> = tree
                .descendants()
                .filter(|n| n.text_body.is_some())
                .map(|n| n.id)
                .collect();
            for object in objects {
                let Ok(length) = self.text_length(object) else {
                    continue;
                };
                let hay = fold(&self.text_slice(object, 0, length)?, match_case);
                let mut at = 0;
                while at + needle.len() <= hay.len() {
                    if hay.get(at..at + needle.len()) == Some(needle.as_slice()) {
                        out.push(Found {
                            index,
                            object,
                            start: at,
                            end: at + needle.len(),
                        });
                        if out.len() >= MAX_FIND_MATCHES {
                            return Ok(out);
                        }
                        at += needle.len();
                    } else {
                        at += 1;
                    }
                }
            }
        }
        Ok(out)
    }

    pub fn replace_text_all(
        &mut self,
        query: &str,
        with: &str,
        match_case: bool,
    ) -> Result<usize, BridgeError> {
        let found = self.find_text(query, match_case)?;
        let mut ops = Vec::with_capacity(found.len().saturating_mul(2));
        for f in found.iter().rev() {
            ops.push(Operation::DeleteRange {
                object: f.object,
                start: f.start,
                end: f.end,
            });
            if !with.is_empty() {
                ops.push(Operation::InsertText {
                    object: f.object,
                    at: f.start,
                    text: with.to_owned(),
                });
            }
        }
        if ops.is_empty() {
            return Ok(0);
        }
        self.edit(Operation::Batch(ops), false)?;
        Ok(found.len())
    }

    pub fn replace_one(
        &mut self,
        object: ObjectId,
        start: usize,
        end: usize,
        with: &str,
    ) -> Result<bool, BridgeError> {
        let mut ops = vec![Operation::DeleteRange { object, start, end }];
        if !with.is_empty() {
            ops.push(Operation::InsertText {
                object,
                at: start,
                text: with.to_owned(),
            });
        }
        self.edit(Operation::Batch(ops), false)
    }
}
