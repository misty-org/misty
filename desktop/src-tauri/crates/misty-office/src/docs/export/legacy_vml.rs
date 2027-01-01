use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use crate::docs::model::NodeId;
use crate::docs::model::v1::{
    BlockNode, DefinitionMap, Definitions, GroupChild, InlineNode, LegacyVml, MediaId,
    MediaReference, legacy_vml_fingerprint, legacy_vml_text_box_blocks,
};

use crate::docs::export::report::{Disposition, Reporter};

pub(crate) const REGENERATED_FEATURE: &str = "docx.export.vml.regenerated";

pub(crate) const FILL_RULE_FEATURE: &str = "docx.export.custom_geometry.even_odd_fill";

#[derive(Debug, Default)]
pub(crate) struct LegacyVmlWrites {
    lead_of: BTreeMap<NodeId, NodeId>,
    part: RefCell<String>,
    written: RefCell<BTreeSet<NodeId>>,
    regenerated: RefCell<BTreeMap<NodeId, String>>,
    fill_rule_losses: RefCell<BTreeMap<String, u32>>,
}

impl LegacyVmlWrites {
    pub(crate) fn new(definitions: &Definitions) -> Self {
        let lead_of = definitions
            .legacy_vml
            .iter()
            .flat_map(|(lead, entry)| entry.members.iter().map(move |member| (*member, *lead)))
            .collect();
        Self {
            lead_of,
            ..Self::default()
        }
    }

    pub(crate) fn enter_part(&self, part: &str) {
        part.clone_into(&mut self.part.borrow_mut());
    }

    pub(crate) fn writable<'a>(
        definitions: &'a Definitions,
        media: &DefinitionMap<MediaId, MediaReference>,
        inlines: &'a [InlineNode],
    ) -> Option<(&'a LegacyVml, Vec<&'a [BlockNode]>)> {
        let first = inlines.first()?;
        let entry = definitions.legacy_vml.get(&first.id())?;
        let run = inlines.get(..entry.members.len())?;
        if !run
            .iter()
            .map(InlineNode::id)
            .eq(entry.members.iter().copied())
        {
            return None;
        }
        let members: Vec<&InlineNode> = run.iter().collect();
        if legacy_vml_fingerprint(&members) != entry.fingerprint {
            return None;
        }
        let mut drawn = BTreeSet::new();
        for member in &members {
            member_media(member, &mut drawn);
        }
        if !drawn.iter().all(|id| media.get(id).is_some()) {
            return None;
        }
        let blocks: Vec<&[BlockNode]> = entry
            .text_boxes
            .iter()
            .map(|id| legacy_vml_text_box_blocks(&members, *id))
            .collect::<Option<_>>()?;
        (entry.source.len() == blocks.len() + 1).then_some((entry, blocks))
    }

    pub(crate) fn mark_written(&self, lead: NodeId) {
        self.written.borrow_mut().insert(lead);
    }

    pub(crate) fn note_projection(&self, id: NodeId) {
        if let Some(lead) = self.lead_of.get(&id) {
            let part = self.part.borrow().clone();
            self.regenerated.borrow_mut().entry(*lead).or_insert(part);
        }
    }

    pub(crate) fn note_fill_rule_loss(&self) {
        let part = self.part.borrow().clone();
        *self.fill_rule_losses.borrow_mut().entry(part).or_insert(0) += 1;
    }

    pub(crate) fn report(&self, reporter: &mut Reporter) {
        for (part, count) in self.fill_rule_losses.borrow().iter() {
            for _ in 0..*count {
                reporter.record_construct(
                    FILL_RULE_FEATURE,
                    part,
                    "custGeom",
                    None,
                    Disposition::DegradedNotRetained,
                );
            }
        }
        let written = self.written.borrow();
        for (lead, part) in self.regenerated.borrow().iter() {
            if !written.contains(lead) {
                reporter.record_construct(
                    REGENERATED_FEATURE,
                    part,
                    "pict",
                    None,
                    Disposition::DegradedNotRetained,
                );
            }
        }
    }
}

fn member_media(node: &InlineNode, out: &mut BTreeSet<MediaId>) {
    fn children(list: &[GroupChild], out: &mut BTreeSet<MediaId>) {
        for child in list {
            match child {
                GroupChild::Picture(picture) => {
                    out.insert(picture.media);
                }
                GroupChild::Group(group) => children(&group.children, out),
                GroupChild::TextBox(_) | GroupChild::Shape(_) => {}
            }
        }
    }
    match node {
        InlineNode::Drawing(drawing) => {
            out.insert(drawing.media);
        }
        InlineNode::AnchoredDrawing(drawing) => {
            out.insert(drawing.media);
        }
        InlineNode::Group(group) => children(&group.children, out),
        _ => {}
    }
}
