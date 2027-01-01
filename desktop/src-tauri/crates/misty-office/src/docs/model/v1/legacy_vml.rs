use serde::{Deserialize, Serialize};

use super::{BlockNode, GroupChild, InlineNode};
use crate::docs::model::NodeId;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LegacyVml {
    pub source: Vec<String>,
    pub members: Vec<NodeId>,
    pub text_boxes: Vec<NodeId>,
    pub fingerprint: String,
}

#[must_use]
pub fn legacy_vml_fingerprint(members: &[&InlineNode]) -> String {
    let stripped: Vec<InlineNode> = members
        .iter()
        .map(|node| {
            let mut node = (*node).clone();
            strip_text_box_blocks(&mut node);
            node
        })
        .collect();
    let bytes = serde_json::to_vec(&stripped).unwrap_or_default();
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{hash:016x}")
}

fn strip_text_box_blocks(node: &mut InlineNode) {
    match node {
        InlineNode::TextBox(text_box) => text_box.blocks = Vec::<BlockNode>::new(),
        InlineNode::Group(group) => strip_children(&mut group.children),
        _ => {}
    }
}

fn strip_children(children: &mut [GroupChild]) {
    for child in children {
        match child {
            GroupChild::TextBox(text_box) => text_box.blocks = Vec::new(),
            GroupChild::Group(group) => strip_children(&mut group.children),
            GroupChild::Picture(_) | GroupChild::Shape(_) => {}
        }
    }
}

#[must_use]
pub fn legacy_vml_text_box_blocks<'a>(
    members: &[&'a InlineNode],
    id: NodeId,
) -> Option<&'a [BlockNode]> {
    fn in_children(children: &[GroupChild], id: NodeId) -> Option<&[BlockNode]> {
        children.iter().find_map(|child| match child {
            GroupChild::TextBox(text_box) if text_box.id == id => Some(text_box.blocks.as_slice()),
            GroupChild::Group(group) => in_children(&group.children, id),
            _ => None,
        })
    }
    members.iter().find_map(|node| match node {
        InlineNode::TextBox(text_box) if text_box.id == id => Some(text_box.blocks.as_slice()),
        InlineNode::Group(group) => in_children(&group.children, id),
        _ => None,
    })
}
