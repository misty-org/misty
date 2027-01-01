// SPDX-License-Identifier: Apache-2.0

use std::collections::BTreeSet;

use crate::docs::model::NodeId;
use crate::docs::model::v1::BlockNode;
use crate::docs::model::v1::Definitions;
use crate::docs::model::v1::ParagraphProperties;

use crate::docs::layout::cascade::StyleCascade;

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct FoldSet(BTreeSet<NodeId>);

impl FoldSet {
    pub const EMPTY: Self = Self(BTreeSet::new());

    #[must_use]
    pub fn new() -> Self {
        Self(BTreeSet::new())
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    #[must_use]
    pub fn contains(&self, node: NodeId) -> bool {
        self.0.contains(&node)
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn iter(&self) -> impl Iterator<Item = NodeId> + '_ {
        self.0.iter().copied()
    }

    pub fn insert(&mut self, node: NodeId) -> bool {
        self.0.insert(node)
    }

    pub fn remove(&mut self, node: NodeId) -> bool {
        self.0.remove(&node)
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }

    #[must_use]
    pub fn fingerprint(&self) -> u64 {
        self.0.iter().fold(0_u64, |acc, id| {
            let mut hash = 0xcbf2_9ce4_8422_2325_u64;
            for byte in id.as_u128().to_le_bytes() {
                hash ^= u64::from(byte);
                hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
            }
            acc.wrapping_add(hash)
        })
    }
}

impl FromIterator<NodeId> for FoldSet {
    fn from_iter<I: IntoIterator<Item = NodeId>>(iter: I) -> Self {
        Self(iter.into_iter().collect())
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum BlockVisibility {
    Visible,
    Hidden,
}

pub(crate) struct FoldStep {
    pub(crate) visibility: BlockVisibility,
    pub(crate) effective: Option<ParagraphProperties>,
}

pub(crate) fn step(
    suppress: &mut Option<u8>,
    block: &BlockNode,
    folds: &FoldSet,
    definitions: &Definitions,
    cascade: &StyleCascade<'_>,
) -> FoldStep {
    if folds.is_empty() && suppress.is_none() {
        return FoldStep {
            visibility: BlockVisibility::Visible,
            effective: None,
        };
    }
    let paragraph = match block {
        BlockNode::Paragraph(paragraph) => Some(paragraph),
        _ => None,
    };
    let effective = paragraph.map(|p| cascade.resolve_paragraph(p.properties.get()));
    let level = match (paragraph, effective.as_ref()) {
        (Some(p), Some(effective)) => heading_level_of(effective, p.properties.get(), definitions),
        _ => None,
    };
    if let Some(armed) = *suppress {
        match level {
            Some(found) if found <= armed => *suppress = None,
            _ => {
                return FoldStep {
                    visibility: BlockVisibility::Hidden,
                    effective,
                };
            }
        }
    }
    if let (Some(found), Some(paragraph)) = (level, paragraph)
        && folds.contains(paragraph.id)
    {
        *suppress = Some(found);
    }
    FoldStep {
        visibility: BlockVisibility::Visible,
        effective,
    }
}

#[must_use]
pub fn is_visible(
    suppress: &mut Option<u8>,
    block: &BlockNode,
    folds: &FoldSet,
    definitions: &Definitions,
    cascade: &StyleCascade<'_>,
) -> bool {
    step(suppress, block, folds, definitions, cascade).visibility == BlockVisibility::Visible
}

#[must_use]
pub fn heading_level(
    direct: &ParagraphProperties,
    definitions: &Definitions,
    cascade: &StyleCascade<'_>,
) -> Option<u8> {
    heading_level_of(&cascade.resolve_paragraph(direct), direct, definitions)
}

#[must_use]
pub fn heading_level_of(
    effective: &ParagraphProperties,
    direct: &ParagraphProperties,
    definitions: &Definitions,
) -> Option<u8> {
    if let Some(level) = effective.outline_level {
        return (level <= 8).then_some(level + 1);
    }
    let mut style_id = direct.style_ref;
    for _ in 0..24 {
        let style = style_id.and_then(|id| definitions.styles.get(&id))?;
        if let Some(level) = style
            .paragraph
            .as_ref()
            .and_then(|paragraph| paragraph.outline_level)
            .filter(|level| *level <= 8)
        {
            return Some(level + 1);
        }
        if let Some(level) = heading_level_from_name(style.name.as_deref()) {
            return Some(level);
        }
        style_id = style.based_on;
    }
    None
}

#[must_use]
pub fn heading_level_from_name(name: Option<&str>) -> Option<u8> {
    let compact: String = name?
        .to_lowercase()
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    if compact == "title" {
        return Some(1);
    }
    compact
        .strip_prefix("heading")
        .and_then(|n| n.parse::<u8>().ok())
        .filter(|n| (1..=9).contains(n))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::docs::model::v1::Paragraph;
    use crate::docs::model::v1::SharedParagraphProperties;

    fn node(raw: u128) -> NodeId {
        NodeId::new(raw).expect("non-zero")
    }

    fn heading(id: u128, level: u8) -> BlockNode {
        BlockNode::Paragraph(Paragraph {
            id: node(id),
            properties: SharedParagraphProperties::new(ParagraphProperties {
                outline_level: Some(level - 1),
                ..ParagraphProperties::default()
            }),
            inlines: Vec::new(),
        })
    }

    fn body(id: u128) -> BlockNode {
        BlockNode::Paragraph(Paragraph {
            id: node(id),
            properties: SharedParagraphProperties::default(),
            inlines: Vec::new(),
        })
    }

    #[test]
    fn a_fold_hides_to_the_next_sibling_or_higher_heading() {
        let definitions = Definitions::default();
        let cascade = StyleCascade::new(&definitions);
        let blocks = [
            heading(1, 1),
            heading(2, 2),
            body(3),
            heading(4, 2),
            heading(5, 1),
            body(6),
        ];
        let folds: FoldSet = [node(1)].into_iter().collect();
        let mut suppress = None;
        let seen: Vec<BlockVisibility> = blocks
            .iter()
            .map(|block| step(&mut suppress, block, &folds, &definitions, &cascade).visibility)
            .collect();
        use BlockVisibility::{Hidden, Visible};
        assert_eq!(
            seen,
            vec![Visible, Hidden, Hidden, Hidden, Visible, Visible],
            "the folded heading stays visible, its whole subtree hides, and the \
             next same-level heading ends the fold",
        );
        assert_eq!(suppress, None, "the fold cleared at the following H1");
    }

    #[test]
    fn an_empty_fold_set_hides_nothing_and_resolves_no_levels() {
        let definitions = Definitions::default();
        let cascade = StyleCascade::new(&definitions);
        let blocks = [heading(1, 1), body(2)];
        let folds = FoldSet::new();
        let mut suppress = None;
        for block in &blocks {
            assert_eq!(
                step(&mut suppress, block, &folds, &definitions, &cascade).visibility,
                BlockVisibility::Visible
            );
        }
        assert_eq!(suppress, None);
        assert_eq!(
            folds.fingerprint(),
            0,
            "the empty set stamps as it always did"
        );
    }

    #[test]
    fn a_deeper_fold_inside_a_folded_range_needs_no_stack() {
        let definitions = Definitions::default();
        let cascade = StyleCascade::new(&definitions);
        let blocks = [heading(1, 1), heading(2, 2), body(3), heading(4, 1)];
        let folds: FoldSet = [node(1), node(2)].into_iter().collect();
        let mut suppress = None;
        let seen: Vec<BlockVisibility> = blocks
            .iter()
            .map(|block| step(&mut suppress, block, &folds, &definitions, &cascade).visibility)
            .collect();
        use BlockVisibility::{Hidden, Visible};
        assert_eq!(seen, vec![Visible, Hidden, Hidden, Visible]);
    }

    #[test]
    fn a_fingerprint_separates_two_different_fold_sets() {
        let one: FoldSet = [node(7)].into_iter().collect();
        let two: FoldSet = [node(8)].into_iter().collect();
        assert_ne!(one.fingerprint(), two.fingerprint());
        let both: FoldSet = [node(7), node(8)].into_iter().collect();
        assert_ne!(both.fingerprint(), one.fingerprint());
        assert_eq!(both.len(), 2);
        assert!(both.contains(node(7)));
    }

    #[test]
    fn an_explicit_body_text_level_overrides_a_heading_style() {
        use crate::docs::model::v1::{Style, StyleId, StyleKind};
        let style = StyleId::new(node(90));
        let mut definitions = Definitions::default();
        definitions.styles.insert(
            style,
            Style {
                kind: StyleKind::Paragraph,
                is_default: false,
                name: Some("Heading 1".to_owned()),
                aliases: None,
                based_on: None,
                next: None,
                link: None,
                hidden: false,
                ui_priority: None,
                semi_hidden: false,
                unhide_when_used: false,
                q_format: false,
                locked: false,
                paragraph: None,
                run: None,
                table: None,
                table_row: None,
                table_cell: None,
                conditional: Vec::new(),
                custom_style: false,
            },
        );
        let cascade = StyleCascade::new(&definitions);
        let styled = ParagraphProperties {
            style_ref: Some(style),
            ..ParagraphProperties::default()
        };
        assert_eq!(heading_level(&styled, &definitions, &cascade), Some(1));
        let body_text = ParagraphProperties {
            outline_level: Some(9),
            ..styled
        };
        assert_eq!(
            heading_level(&body_text, &definitions, &cascade),
            None,
            "outline level 9 is body text, whatever the style says"
        );
    }

    #[test]
    fn a_heading_style_name_is_an_outline_level() {
        assert_eq!(heading_level_from_name(Some("Heading 3")), Some(3));
        assert_eq!(heading_level_from_name(Some("heading1")), Some(1));
        assert_eq!(heading_level_from_name(Some("HEADING 9")), Some(9));
        assert_eq!(heading_level_from_name(Some("Title")), Some(1));
        assert_eq!(heading_level_from_name(Some("Heading 10")), None);
        assert_eq!(heading_level_from_name(Some("Body Text")), None);
        assert_eq!(heading_level_from_name(None), None);
    }
}
