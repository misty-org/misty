use crate::slides::model::slide::SlideParts;
use crate::slides::model::theme::{BaseStyles, Theme};

use crate::slides::transaction::{Applied, Operation, TxnError};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SectionMark {
    pub id: String,
    pub name: String,
    pub first: u32,
}

pub const MIN_SLIDE_SIZE: i64 = 914_400;
pub const MAX_SLIDE_SIZE: i64 = 51_206_400;

pub trait Document {
    fn parts_mut(&mut self) -> &mut SlideParts;

    fn theme_mut(&mut self, master: u32) -> Option<&mut Theme> {
        let _ = master;
        None
    }

    fn slide_size_mut(&mut self) -> Option<&mut (i64, i64)> {
        None
    }

    fn sections_mut(&mut self) -> Option<&mut Vec<SectionMark>> {
        None
    }

    fn chart_mut(&mut self, part: &str) -> Option<&mut crate::slides::model::chart::ChartPart> {
        let _ = part;
        None
    }

    fn review_mut(&mut self) -> Option<&mut crate::slides::transaction::Review> {
        None
    }

    fn properties_mut(
        &mut self,
    ) -> Option<&mut crate::slides::model::properties::DocumentProperties> {
        None
    }
}

impl Document for SlideParts {
    fn parts_mut(&mut self) -> &mut SlideParts {
        self
    }
}

pub(crate) fn apply_design<D: Document + ?Sized>(
    doc: &mut D,
    op: &Operation,
) -> Result<Option<Applied>, TxnError> {
    let applied = match op {
        Operation::SetColorScheme { master, scheme } => {
            let master = *master;
            let wanted = scheme.as_deref().cloned();
            let slot = &mut styles(doc, master)?.color_scheme;
            let changed = *slot != wanted;
            let before = core::mem::replace(slot, wanted);
            (
                Operation::SetColorScheme {
                    master,
                    scheme: before.map(Box::new),
                },
                changed,
            )
        }
        Operation::SetFontScheme { master, scheme } => {
            let master = *master;
            let wanted = scheme.as_deref().cloned();
            let slot = &mut styles(doc, master)?.font_scheme;
            let changed = *slot != wanted;
            let before = core::mem::replace(slot, wanted);
            (
                Operation::SetFontScheme {
                    master,
                    scheme: before.map(Box::new),
                },
                changed,
            )
        }
        Operation::SetSlideSize { cx, cy } => {
            let (cx, cy) = (*cx, *cy);
            let fits = |v: i64| (MIN_SLIDE_SIZE..=MAX_SLIDE_SIZE).contains(&v);
            if !fits(cx) || !fits(cy) {
                return Err(TxnError::BadSlideSize { cx, cy });
            }
            let size = doc.slide_size_mut().ok_or(TxnError::NoDesign)?;
            let before = core::mem::replace(size, (cx, cy));
            (
                Operation::SetSlideSize {
                    cx: before.0,
                    cy: before.1,
                },
                before != (cx, cy),
            )
        }
        Operation::SetBackground { part, background } => {
            let part = *part;
            let id = crate::slides::model::shape::ObjectId { part, node: 0 };
            let common = doc
                .parts_mut()
                .get_mut(part)
                .and_then(|p| p.common.as_mut())
                .ok_or(TxnError::NoSuchObject(id))?;
            let wanted = background.as_deref().cloned();
            let changed = common.background != wanted;
            let before = core::mem::replace(&mut common.background, wanted);
            (
                Operation::SetBackground {
                    part,
                    background: before.map(Box::new),
                },
                changed,
            )
        }
        Operation::SetTextStyles { master, styles } => {
            let master = *master;
            let id = crate::slides::model::shape::ObjectId {
                part: master,
                node: 0,
            };
            let part = doc
                .parts_mut()
                .get_mut(master)
                .filter(|p| p.kind == crate::slides::model::slide::SlideKind::Master)
                .ok_or(TxnError::NoSuchObject(id))?;
            let wanted = styles.as_deref().cloned();
            let changed = part.text_styles != wanted;
            let before = core::mem::replace(&mut part.text_styles, wanted);
            (
                Operation::SetTextStyles {
                    master,
                    styles: before.map(Box::new),
                },
                changed,
            )
        }
        Operation::SetSections { sections } => {
            let slot = doc.sections_mut().ok_or(TxnError::NoDesign)?;
            let changed = slot != sections;
            let before = core::mem::replace(slot, sections.clone());
            (Operation::SetSections { sections: before }, changed)
        }
        Operation::SetDocumentProperties { properties } => {
            let slot = doc.properties_mut().ok_or(TxnError::NoDesign)?;
            let changed = **properties != *slot;
            let before = core::mem::replace(slot, (**properties).clone());
            (
                Operation::SetDocumentProperties {
                    properties: Box::new(before),
                },
                changed,
            )
        }
        _ => return Ok(None),
    };
    Ok(Some(applied))
}

fn styles<D: Document + ?Sized>(doc: &mut D, master: u32) -> Result<&mut BaseStyles, TxnError> {
    doc.theme_mut(master)
        .and_then(|t| t.elements.as_mut())
        .ok_or(TxnError::NoDesign)
}

#[cfg(test)]
mod tests;
