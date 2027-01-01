// SPDX-License-Identifier: Apache-2.0

use std::collections::VecDeque;
use std::error::Error;
use std::fmt;

use crate::docs::edit::{EditError, Mint};
use crate::docs::model::v1::Document;

pub use crate::docs::edit::Operation;

#[derive(Clone, Copy, Debug, Default, Eq, Ord, PartialEq, PartialOrd)]
pub struct RevisionId(u64);

impl RevisionId {
    #[must_use]
    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    #[must_use]
    pub const fn get(self) -> u64 {
        self.0
    }

    #[must_use]
    fn next(self) -> Option<Self> {
        self.0.checked_add(1).map(Self)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TransactionId(u128);

impl TransactionId {
    #[must_use]
    pub const fn new(value: u128) -> Self {
        Self(value)
    }

    #[must_use]
    pub const fn get(self) -> u128 {
        self.0
    }
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct GroupId(u64);

impl GroupId {
    #[must_use]
    pub const fn get(self) -> u64 {
        self.0
    }
}

pub type Label = &'static str;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Origin {
    Edit,
    Undo { group: GroupId },
    Redo { group: GroupId },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Coalesce {
    New,
    Continue,
    ContinueKeepingFirstInverse,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Transaction {
    id: TransactionId,
    base_revision: RevisionId,
    label: Label,
    coalesce: Coalesce,
    origin: Origin,
    mints: Vec<Mint>,
    operations: Vec<Operation>,
}

impl Transaction {
    #[must_use]
    pub fn new(
        id: TransactionId,
        base_revision: RevisionId,
        label: Label,
        mints: Vec<Mint>,
        operations: Vec<Operation>,
    ) -> Self {
        Self {
            id,
            base_revision,
            label,
            coalesce: Coalesce::New,
            origin: Origin::Edit,
            mints,
            operations,
        }
    }

    #[must_use]
    pub fn reserve(
        id: TransactionId,
        base_revision: RevisionId,
        label: Label,
        ids: &mut crate::docs::model::IdGenerator,
        operations: Vec<Operation>,
    ) -> Option<Self> {
        let mints = Mint::reserve_each(ids, operations.len())?;
        Some(Self::new(id, base_revision, label, mints, operations))
    }

    #[must_use]
    pub const fn coalescing(mut self, coalesce: Coalesce) -> Self {
        self.coalesce = coalesce;
        self
    }

    #[must_use]
    pub const fn with_origin(mut self, origin: Origin) -> Self {
        self.origin = origin;
        self
    }

    #[must_use]
    pub const fn id(&self) -> TransactionId {
        self.id
    }

    #[must_use]
    pub const fn label(&self) -> Label {
        self.label
    }

    #[must_use]
    pub fn operations(&self) -> &[Operation] {
        &self.operations
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Commit {
    id: TransactionId,
    base_revision: RevisionId,
    revision: RevisionId,
    group: GroupId,
    label: Label,
    origin: Origin,
    mints: Vec<Mint>,
    operations: Vec<Operation>,
    inverse_operations: Vec<Operation>,
}

impl Commit {
    #[must_use]
    pub const fn id(&self) -> TransactionId {
        self.id
    }

    #[must_use]
    pub const fn revision(&self) -> RevisionId {
        self.revision
    }

    #[must_use]
    pub const fn group(&self) -> GroupId {
        self.group
    }

    #[must_use]
    pub const fn label(&self) -> Label {
        self.label
    }

    #[must_use]
    pub const fn origin(&self) -> Origin {
        self.origin
    }

    #[must_use]
    pub fn operations(&self) -> &[Operation] {
        &self.operations
    }

    #[must_use]
    pub fn inverse_operations(&self) -> &[Operation] {
        &self.inverse_operations
    }
}

#[derive(Clone, Debug)]
pub struct RevisionLog {
    commits: VecDeque<Commit>,
    head: RevisionId,
    next_group: u64,
    max_groups: usize,
    retired: Vec<GroupId>,
}

pub const DEFAULT_MAX_UNDO_GROUPS: usize = 256;

pub const MAX_COMMITS_PER_GROUP: usize = 200;

impl Default for RevisionLog {
    fn default() -> Self {
        Self::new(DEFAULT_MAX_UNDO_GROUPS)
    }
}

impl RevisionLog {
    #[must_use]
    pub fn new(max_groups: usize) -> Self {
        Self {
            commits: VecDeque::new(),
            head: RevisionId::default(),
            next_group: 0,
            max_groups: max_groups.max(1),
            retired: Vec::new(),
        }
    }

    #[must_use]
    pub const fn head(&self) -> RevisionId {
        self.head
    }

    #[must_use]
    pub fn commits(&self) -> impl ExactSizeIterator<Item = &Commit> {
        self.commits.iter()
    }

    pub fn apply(
        &mut self,
        document: &mut Document,
        transaction: Transaction,
    ) -> Result<&Commit, TransactionError> {
        if transaction.base_revision != self.head {
            return Err(TransactionError::StaleRevision {
                expected: transaction.base_revision,
                actual: self.head,
            });
        }
        if transaction.operations.is_empty() {
            return Err(TransactionError::EmptyTransaction);
        }
        let revision = self
            .head
            .next()
            .ok_or(TransactionError::RevisionExhausted)?;

        let snapshot = (transaction.operations.len() > 1).then(|| document.clone());
        let mut inverse_operations = Vec::with_capacity(transaction.operations.len());
        for (index, operation) in transaction.operations.iter().enumerate() {
            let step = *transaction
                .mints
                .get(index)
                .ok_or(TransactionError::Edit(EditError::IdExhausted))?;
            match crate::docs::edit::apply(document, step, operation) {
                Ok(inverse) => {
                    inverse_operations.push(inverse);
                }
                Err(error) => {
                    if let Some(snapshot) = snapshot {
                        *document = snapshot;
                    }
                    return Err(TransactionError::Edit(error));
                }
            }
        }
        inverse_operations.reverse();

        let group = self.group_for(transaction.coalesce);
        let commit = Commit {
            id: transaction.id,
            base_revision: transaction.base_revision,
            revision,
            group,
            label: transaction.label,
            origin: transaction.origin,
            mints: transaction.mints,
            operations: transaction.operations,
            inverse_operations: match transaction.coalesce {
                Coalesce::ContinueKeepingFirstInverse => Vec::new(),
                Coalesce::New | Coalesce::Continue => inverse_operations,
            },
        };
        self.head = revision;
        self.commits.push_back(commit);
        self.enforce_bounds();
        Ok(self.commits.back().expect("just pushed"))
    }

    fn group_for(&mut self, coalesce: Coalesce) -> GroupId {
        match coalesce {
            Coalesce::Continue | Coalesce::ContinueKeepingFirstInverse => {
                if let Some(last) = self.commits.back().map(|commit| commit.group)
                    && !self.retired.contains(&last)
                    && self.commits_in_group(last) < MAX_COMMITS_PER_GROUP
                {
                    return last;
                }
                self.allocate_group()
            }
            Coalesce::New => self.allocate_group(),
        }
    }

    fn commits_in_group(&self, group: GroupId) -> usize {
        self.commits
            .iter()
            .filter(|commit| commit.group == group)
            .count()
    }

    fn allocate_group(&mut self) -> GroupId {
        let id = GroupId(self.next_group);
        self.next_group = self.next_group.saturating_add(1);
        id
    }

    fn enforce_bounds(&mut self) {
        while self.undo_depth() > self.max_groups
            || self.redo_depth() > self.max_groups
            || self.group_count() > self.max_groups.saturating_mul(2)
        {
            if !self.drop_oldest_group() {
                return;
            }
        }
    }

    fn drop_oldest_group(&mut self) -> bool {
        let Some(front) = self.commits.front() else {
            return false;
        };
        let oldest = front.group;
        self.drop_front_group(oldest);
        while let Some(front) = self.commits.front() {
            if front.origin == Origin::Edit {
                break;
            }
            let dangling = front.group;
            self.drop_front_group(dangling);
        }
        true
    }

    fn drop_front_group(&mut self, group: GroupId) {
        while self
            .commits
            .front()
            .is_some_and(|commit| commit.group == group)
        {
            self.commits.pop_front();
        }
        if self.commits.iter().any(|commit| commit.group == group) {
            if !self.retired.contains(&group) {
                self.retired.push(group);
            }
        } else {
            self.retired.retain(|retired| *retired != group);
        }
    }

    fn group_count(&self) -> usize {
        let mut seen: Option<GroupId> = None;
        self.commits
            .iter()
            .rev()
            .filter(|commit| {
                let fresh = seen != Some(commit.group);
                seen = Some(commit.group);
                fresh
            })
            .count()
    }

    pub fn retire(&mut self, group: GroupId) {
        if !self.retired.contains(&group) {
            self.retired.push(group);
        }
    }

    #[must_use]
    pub fn undo_target(&self) -> Option<GroupId> {
        let mut cancelled = 0_usize;
        for (group, origin) in self.groups_newest_first_with_id() {
            match origin {
                Origin::Undo { .. } => cancelled += 1,
                Origin::Edit | Origin::Redo { .. } if self.retired.contains(&group) => {}
                Origin::Edit | Origin::Redo { .. } => {
                    if cancelled == 0 {
                        return Some(group);
                    }
                    cancelled -= 1;
                }
            }
        }
        None
    }

    #[must_use]
    pub fn redo_target(&self) -> Option<GroupId> {
        let mut cancelled = 0_usize;
        for (group, origin) in self.groups_newest_first_with_id() {
            match origin {
                Origin::Redo { .. } => cancelled += 1,
                Origin::Undo { .. } => {
                    if cancelled == 0 {
                        return Some(group);
                    }
                    cancelled -= 1;
                }
                Origin::Edit => return None,
            }
        }
        None
    }

    #[must_use]
    pub fn undo_depth(&self) -> usize {
        let mut cancelled = 0_usize;
        let mut depth = 0_usize;
        for (group, origin) in self.groups_newest_first_with_id() {
            match origin {
                Origin::Undo { .. } => cancelled += 1,
                Origin::Edit | Origin::Redo { .. } if self.retired.contains(&group) => {}
                Origin::Edit | Origin::Redo { .. } => {
                    if cancelled == 0 {
                        depth += 1;
                    } else {
                        cancelled -= 1;
                    }
                }
            }
        }
        depth
    }

    #[must_use]
    pub fn redo_depth(&self) -> usize {
        let mut cancelled = 0_usize;
        let mut depth = 0_usize;
        for origin in self.groups_newest_first() {
            match origin {
                Origin::Redo { .. } => cancelled += 1,
                Origin::Undo { .. } => {
                    if cancelled == 0 {
                        depth += 1;
                    } else {
                        cancelled -= 1;
                    }
                }
                Origin::Edit => break,
            }
        }
        depth
    }

    fn groups_newest_first_with_id(&self) -> impl Iterator<Item = (GroupId, Origin)> + '_ {
        let mut last: Option<GroupId> = None;
        self.commits.iter().rev().filter_map(move |commit| {
            if last == Some(commit.group) {
                return None;
            }
            last = Some(commit.group);
            Some((commit.group, commit.origin))
        })
    }

    fn groups_newest_first(&self) -> impl Iterator<Item = Origin> + '_ {
        self.groups_newest_first_with_id().map(|(_, origin)| origin)
    }

    #[must_use]
    pub fn label_of(&self, group: GroupId) -> Option<Label> {
        self.commits
            .iter()
            .rev()
            .find(|commit| commit.group == group)
            .map(|commit| commit.label)
    }

    #[must_use]
    pub fn inverse_of(&self, group: GroupId) -> Vec<Operation> {
        self.commits
            .iter()
            .rev()
            .filter(|commit| commit.group == group)
            .flat_map(|commit| commit.inverse_operations.iter().cloned())
            .collect()
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum TransactionError {
    StaleRevision {
        expected: RevisionId,
        actual: RevisionId,
    },
    EmptyTransaction,
    RevisionExhausted,
    Edit(EditError),
}

impl TransactionError {
    #[must_use]
    pub const fn reason(&self) -> Option<&'static str> {
        match self {
            Self::Edit(error) => error.reason(),
            _ => None,
        }
    }
}

impl fmt::Display for TransactionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::StaleRevision { expected, actual } => write!(
                formatter,
                "transaction revision {} does not match current revision {}",
                expected.get(),
                actual.get()
            ),
            Self::EmptyTransaction => formatter.write_str("transaction has no operation"),
            Self::RevisionExhausted => formatter.write_str("revision counter is exhausted"),
            Self::Edit(error) => write!(formatter, "operation refused: {error:?}"),
        }
    }
}

impl Error for TransactionError {}

#[cfg(test)]
pub(crate) fn test_mints(count: usize) -> Vec<crate::docs::edit::Mint> {
    use crate::docs::edit::Mint;
    use std::sync::atomic::{AtomicU64, Ordering};

    const NAMESPACE: u64 = 0x0FED_0000;
    static NEXT: AtomicU64 = AtomicU64::new(0);

    let count = count.max(1);
    let first = NEXT.fetch_add(count as u64, Ordering::Relaxed);
    let mut ids = crate::docs::model::IdGenerator::new(NAMESPACE);
    ids.reserve_through(first.saturating_mul(Mint::BLOCK));
    Mint::reserve_each(&mut ids, count).expect("a test mint")
}

#[cfg(test)]
mod tests {
    use crate::docs::edit::Pos;
    use crate::docs::model::v1::{BlockNode, Definitions, Paragraph, ParagraphProperties};
    use crate::docs::model::{IdGenerator, NodeId};

    use super::*;

    fn transaction(
        id: TransactionId,
        base_revision: RevisionId,
        label: Label,
        operations: Vec<Operation>,
    ) -> Transaction {
        let mints = test_mints(operations.len());
        Transaction::new(id, base_revision, label, mints, operations)
    }

    fn document(paragraphs: usize) -> (Document, Vec<NodeId>, IdGenerator) {
        let mut ids = IdGenerator::new(1);
        let document_id = ids.next_id().expect("id");
        let mut blocks = Vec::new();
        let mut nodes = Vec::new();
        for _ in 0..paragraphs {
            let id = ids.next_id().expect("id");
            nodes.push(id);
            blocks.push(BlockNode::Paragraph(Paragraph {
                id,
                properties: ParagraphProperties::default().into(),
                inlines: Vec::new(),
            }));
        }
        let doc = Document::new(document_id, blocks, Definitions::default()).expect("document");
        (doc, nodes, ids)
    }

    fn typing(id: u128, base: RevisionId, node: NodeId, offset: u32, text: &str) -> Transaction {
        transaction(
            TransactionId::new(id),
            base,
            "Typing",
            vec![Operation::InsertText {
                at: Pos::new(node, offset),
                text: text.to_owned(),
            }],
        )
    }

    #[test]
    fn every_applied_transaction_advances_the_revision_by_one() {
        let (mut doc, nodes, _ids) = document(1);
        let mut log = RevisionLog::default();
        assert_eq!(log.head().get(), 0);
        for step in 0..4_u64 {
            let tx = typing(
                u128::from(step),
                log.head(),
                nodes[0],
                u32::try_from(step).expect("small"),
                "x",
            );
            let revision = log.apply(&mut doc, tx).expect("applies").revision();
            assert_eq!(revision.get(), step + 1);
            assert_eq!(log.head(), revision);
        }
        assert_eq!(log.commits().len(), 4);
    }

    #[test]
    fn a_fresh_edit_clears_redo_without_clearing_anything() {
        let (mut doc, nodes, _ids) = document(1);
        let mut log = RevisionLog::default();
        log.apply(&mut doc, typing(1, log.head(), nodes[0], 0, "a"))
            .expect("edit");
        let group = log.undo_target().expect("undoable");
        let undo = transaction(
            TransactionId::new(2),
            log.head(),
            "Typing",
            log.inverse_of(group),
        )
        .with_origin(Origin::Undo { group });
        log.apply(&mut doc, undo).expect("undo");
        assert!(log.redo_target().is_some());

        log.apply(&mut doc, typing(3, log.head(), nodes[0], 0, "b"))
            .expect("fresh edit");
        assert_eq!(
            log.redo_target(),
            None,
            "a fresh edit must end the redo scan — and the log still holds every commit"
        );
        assert_eq!(log.commits().len(), 3, "nothing was popped to achieve that");
    }
}
