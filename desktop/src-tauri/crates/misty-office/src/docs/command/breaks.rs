// SPDX-License-Identifier: Apache-2.0

use crate::docs::edit::breaks::{BreakSite, break_site, section_break_ops, section_split_site};
use crate::docs::edit::table_structure::MintId;
use crate::docs::edit::{Operation, Pos, refused};
use crate::docs::model::NodeId;
use crate::docs::model::v1::{Break, BreakKind, Document, InlineNode, SectionId, SectionType};

fn next(ids: MintId<'_>) -> Result<NodeId, String> {
    ids().ok_or_else(|| "id space exhausted".to_owned())
}

pub fn insert_break(
    document: &Document,
    at: Pos,
    kind: BreakKind,
    ids: MintId<'_>,
) -> Result<Vec<Operation>, String> {
    if kind != BreakKind::Line
        && let BreakSite::Elsewhere(refusal) = break_site(document, at.node)
    {
        return Err(refusal.reason().to_owned());
    }
    let id = next(ids)?;
    Ok(vec![Operation::InsertInlineObject {
        at,
        node: Box::new(InlineNode::Break(Break { id, kind })),
    }])
}

pub fn insert_blank_page(
    document: &Document,
    at: Pos,
    ids: MintId<'_>,
) -> Result<Vec<Operation>, String> {
    if let BreakSite::Elsewhere(refusal) = break_site(document, at.node) {
        return Err(refusal.reason().to_owned());
    }
    let first = next(ids)?;
    let second = next(ids)?;
    Ok([first, second]
        .into_iter()
        .map(|id| Operation::InsertInlineObject {
            at,
            node: Box::new(InlineNode::Break(Break {
                id,
                kind: BreakKind::Page,
            })),
        })
        .collect())
}

#[derive(Clone, Debug)]
pub struct SectionBreak {
    pub operations: Vec<Operation>,
    pub caret: Pos,
}

pub fn section_break(
    document: &Document,
    at: Pos,
    start: SectionType,
    ids: MintId<'_>,
) -> Result<SectionBreak, String> {
    let split =
        section_split_site(document, at.node).map_err(|refusal| refusal.reason().to_owned())?;
    let inherited = document
        .definitions()
        .sections
        .iter()
        .find(|boundary| boundary.id == split.current)
        .ok_or_else(|| {
            refused!("section.not-defined", "The caret's section is not defined.").to_owned()
        })?
        .clone();
    let new_section = SectionId::new(next(ids)?);
    let new_paragraph = next(ids)?;
    let mut operations =
        section_break_ops(at, &split, &inherited, new_section, new_paragraph, start);
    if let Some(protected) = document
        .definitions()
        .section_form_protection(split.current)
    {
        operations.push(Operation::SetSectionFormProtection {
            section: new_section,
            protected: Some(protected),
        });
    }
    Ok(SectionBreak {
        operations,
        caret: Pos::new(new_paragraph, 0),
    })
}
