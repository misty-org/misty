use std::collections::BTreeMap;

use crate::slides::model::comment::{AuthorList, ThreadedCommentList};
use crate::slides::model::shape::{NonVisualDrawing, ObjectId};
use crate::slides::model::slide::{SlideKind, SlideParts};

use crate::slides::transaction::{Applied, Document, Operation, TxnError};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Review {
    pub comments: BTreeMap<u32, ThreadedCommentList>,
    pub authors: Option<AuthorList>,
}

fn is_kind(parts: &SlideParts, ordinal: u32, kind: SlideKind) -> bool {
    parts
        .structure
        .entry(ordinal)
        .is_some_and(|e| e.kind == kind)
}

pub(crate) fn apply_review<D: Document + ?Sized>(
    doc: &mut D,
    op: &Operation,
) -> Result<Option<Applied>, TxnError> {
    let applied = match op {
        Operation::SetComments { ordinal, comments } => {
            let slide = *ordinal;
            if !is_kind(doc.parts_mut(), slide, SlideKind::Slide) {
                return Err(TxnError::BadPart(slide));
            }
            let map = &mut review(doc)?.comments;
            let before = match comments.as_deref() {
                Some(list) => map.insert(slide, list.clone()),
                None => map.remove(&slide),
            };
            let changed = before.as_ref() != comments.as_deref();
            (
                Operation::SetComments {
                    ordinal: slide,
                    comments: before.map(Box::new),
                },
                changed,
            )
        }
        Operation::SetAuthors { authors } => {
            let slot = &mut review(doc)?.authors;
            let wanted = authors.as_deref().cloned();
            let changed = *slot != wanted;
            let before = core::mem::replace(slot, wanted);
            (
                Operation::SetAuthors {
                    authors: before.map(Box::new),
                },
                changed,
            )
        }
        Operation::SetNotes { ordinal, notes } => set_notes(doc.parts_mut(), *ordinal, *notes)?,
        Operation::SetNonVisual { node, non_visual } => {
            set_non_visual(doc.parts_mut(), *node, non_visual.as_deref())?
        }
        _ => return Ok(None),
    };
    Ok(Some(applied))
}

fn set_notes(parts: &mut SlideParts, slide: u32, notes: Option<u32>) -> Result<Applied, TxnError> {
    if !is_kind(parts, slide, SlideKind::Slide) {
        return Err(TxnError::BadPart(slide));
    }
    if let Some(n) = notes {
        let taken = parts
            .structure
            .parts
            .iter()
            .any(|e| e.id.part != slide && e.notes == Some(n));
        if !is_kind(parts, n, SlideKind::Notes) || parts.get(n).is_none() || taken {
            return Err(TxnError::BadPart(n));
        }
    }
    let entry = parts
        .structure
        .parts
        .get_mut(usize::try_from(slide).map_err(|_| TxnError::BadPart(slide))?)
        .ok_or(TxnError::BadPart(slide))?;
    let before = core::mem::replace(&mut entry.notes, notes);
    if let Some(old) = before {
        parts.structure.notes.retain(|&o| o != old);
    }
    if let Some(n) = notes
        && !parts.structure.notes.contains(&n)
    {
        parts.structure.notes.push(n);
    }
    Ok((
        Operation::SetNotes {
            ordinal: slide,
            notes: before,
        },
        before != notes,
    ))
}

fn set_non_visual(
    parts: &mut SlideParts,
    node: ObjectId,
    wanted: Option<&NonVisualDrawing>,
) -> Result<Applied, TxnError> {
    let shape = parts
        .get_mut(node.part)
        .and_then(|p| p.node_mut(node))
        .ok_or(TxnError::NoSuchObject(node))?;
    if node.node == 0 {
        return Err(TxnError::NoSuchObject(node));
    }
    if wanted.map(|n| n.spid) != shape.non_visual.as_ref().map(|n| n.spid) {
        return Err(TxnError::NoSuchObject(node));
    }
    let wanted = wanted.cloned();
    let changed = shape.non_visual != wanted;
    let before = core::mem::replace(&mut shape.non_visual, wanted);
    Ok((
        Operation::SetNonVisual {
            node,
            non_visual: before.map(Box::new),
        },
        changed,
    ))
}

fn review<D: Document + ?Sized>(doc: &mut D) -> Result<&mut Review, TxnError> {
    doc.review_mut().ok_or(TxnError::NoReview)
}
