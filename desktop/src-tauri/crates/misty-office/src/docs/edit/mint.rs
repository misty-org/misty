// SPDX-License-Identifier: Apache-2.0

use serde::{Deserialize, Serialize};

use crate::docs::model::{IdGenerator, NodeId};

use crate::docs::edit::RunIds;

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
pub struct Mint(NodeId);

impl Mint {
    pub const BLOCK: u64 = 1024;

    pub const LANE: u64 = 128;

    #[must_use]
    pub fn reserve(ids: &mut IdGenerator, blocks: u64) -> Option<Self> {
        let span = blocks.checked_mul(Self::BLOCK)?;
        let base = ids
            .next_counter()
            .checked_next_multiple_of(Self::BLOCK)?
            .max(Self::BLOCK);
        let end = base.checked_add(span)?;
        ids.reserve_through(end - 1);
        NodeId::from_parts(ids.namespace(), base).ok().map(Self)
    }

    #[must_use]
    pub fn reserve_each(ids: &mut IdGenerator, count: usize) -> Option<Vec<Self>> {
        let count = count.max(1) as u64;
        let first = Self::reserve(ids, count)?;
        (0..count).map(|index| first.nth(index)).collect()
    }

    #[must_use]
    pub fn nth(self, index: u64) -> Option<Self> {
        let counter = (self.0.as_u128() as u64).checked_add(index.checked_mul(Self::BLOCK)?)?;
        NodeId::from_parts(self.namespace(), counter).ok().map(Self)
    }

    #[must_use]
    pub const fn ids(self) -> MintedIds {
        MintedIds {
            namespace: (self.0.as_u128() >> 64) as u64,
            next: self.0.as_u128() as u64,
            remaining: Self::LANE,
        }
    }

    #[must_use]
    const fn namespace(self) -> u64 {
        (self.0.as_u128() >> 64) as u64
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MintedIds {
    namespace: u64,
    next: u64,
    remaining: u64,
}

impl RunIds for MintedIds {
    fn next(&mut self) -> Option<NodeId> {
        if self.remaining == 0 {
            return None;
        }
        let id = NodeId::from_parts(self.namespace, self.next).ok()?;
        self.next += 1;
        self.remaining -= 1;
        Some(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn mint() -> Mint {
        Mint::reserve(&mut IdGenerator::new(9), 1).expect("a block")
    }

    #[test]
    fn a_lane_hands_out_consecutive_identities_and_then_refuses() {
        let mut ids = mint().ids();
        let first = ids.next().expect("an id");
        let second = ids.next().expect("an id");
        assert_eq!(second.as_u128(), first.as_u128() + 1);
        for _ in 2..Mint::LANE {
            assert!(ids.next().is_some());
        }
        assert!(
            ids.next().is_none(),
            "a lane must refuse past its width rather than wrap into the next lane"
        );
    }

    #[test]
    fn two_replicas_of_one_lane_mint_the_same_identities() {
        let lane = mint();
        let (mut a, mut b) = (lane.ids(), lane.ids());
        let taken: Vec<_> = (0..8).map(|_| a.next()).collect();
        let again: Vec<_> = (0..8).map(|_| b.next()).collect();
        assert_eq!(taken, again);
        assert!(taken.iter().all(Option::is_some));
    }

    #[test]
    fn consecutive_reservations_never_overlap_and_never_meet_the_generators_own_ids() {
        let mut generator = IdGenerator::new(9);
        let payload = generator.next_id().expect("an id");
        let first = Mint::reserve(&mut generator, 2).expect("two blocks");
        let after = generator.next_id().expect("an id");
        let second = Mint::reserve(&mut generator, 1).expect("a block");

        let mut seen = BTreeSet::new();
        assert!(seen.insert(payload));
        assert!(seen.insert(after));
        for lane in [first, first.nth(1).expect("the second block"), second] {
            let mut ids = lane.ids();
            while let Some(id) = ids.next() {
                assert!(seen.insert(id), "{id} was handed out twice");
            }
        }
    }

    #[test]
    fn one_operation_applied_to_one_state_twice_mints_the_same_identities() {
        use crate::docs::model::v1::{
            BlockNode, Definitions, Document, InlineNode, Paragraph, ParagraphProperties, Run,
            RunProperties,
        };

        use crate::docs::edit::{FormatDelta, Operation, Pos, Range};

        fn seed() -> (Document, NodeId) {
            let mut ids = IdGenerator::new(7);
            let document_id = ids.next_id().expect("an id");
            let paragraph = ids.next_id().expect("an id");
            let run = ids.next_id().expect("an id");
            let document = Document::new(
                document_id,
                vec![BlockNode::Paragraph(Paragraph {
                    id: paragraph,
                    properties: ParagraphProperties::default().into(),
                    inlines: vec![InlineNode::Run(Run {
                        id: run,
                        properties: RunProperties::default().into(),
                        text: "abcdefgh".to_owned(),
                    })],
                })],
                Definitions::default(),
            )
            .expect("a document");
            (document, paragraph)
        }

        let (base, paragraph) = seed();
        let operation = Operation::FormatText {
            range: Range {
                start: Pos::new(paragraph, 2),
                end: Pos::new(paragraph, 6),
            },
            delta: FormatDelta {
                bold: Some(true),
                ..FormatDelta::default()
            },
        };
        let lane = mint();

        let mut first = base.clone();
        crate::docs::edit::apply(&mut first, lane, &operation).expect("the format applies");
        let mut second = base.clone();
        crate::docs::edit::apply(&mut second, lane, &operation).expect("the format applies");

        let runs = |document: &Document| match &document.body()[0] {
            BlockNode::Paragraph(paragraph) => paragraph
                .inlines
                .iter()
                .map(|inline| match inline {
                    InlineNode::Run(run) => run.id,
                    other => panic!("unexpected inline {other:?}"),
                })
                .collect::<Vec<_>>(),
            other => panic!("unexpected block {other:?}"),
        };
        assert_eq!(
            runs(&first).len(),
            3,
            "the precondition: the operation has to create runs for this to be about minting"
        );
        assert_eq!(
            first, second,
            "two applications of one operation to one state must agree on every node's name"
        );
        assert!(
            runs(&first)
                .iter()
                .skip(1)
                .all(|id| lane.ids().namespace == (id.as_u128() >> 64) as u64),
            "every identity the operation created must come out of the space it declared"
        );
    }
}
