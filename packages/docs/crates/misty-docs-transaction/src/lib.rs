// SPDX-License-Identifier: Apache-2.0

//! The transaction envelope and the ordered revision log — the one path by which a live
//! document changes (doc 147).
//!
//! # What this crate is
//!
//! Command sourcing over an append-only log, with one mutation choke point. The shape is
//! ProseMirror's (`Transaction` → steps → `StepMap`, with history derived from the
//! transaction stream) and CodeMirror 6's independently; nothing here is novel. This crate
//! owns the **envelope** — identity, revision, grouping, inverse, position map — and
//! `misty-docs-edit` owns the **operations**, which are closed by invariant I2 (doc 45) and
//! each of which already returns its own inverse.
//!
//! ```text
//!   Transaction ──apply──▶ Commit ──appended──▶ RevisionLog
//!        │                    │                     │
//!   the intent          one link in          the ordered chain;
//!                       the chain            undo/redo READ it
//! ```
//!
//! # The two rules that make this affordable on a keystroke
//!
//! `107` §4 B1 requires per-keystroke work to be O(1) in document size. So:
//!
//! - **No document clone for a single-operation transaction.** [`misty_docs_edit::apply`]
//!   validates before it mutates, and its `a_refused_operation_leaves_the_document_unchanged`
//!   asserts it, so a one-operation transaction is already all-or-nothing. A
//!   multi-operation transaction takes exactly one working copy, which is what the caller
//!   used to pay by hand.
//! - **No whole-model validation per transaction.** `24`'s Phase-0 pipeline revalidated the
//!   document on every commit. That is O(document) and stays on the v0 path (see [`v0`]),
//!   which is not a keystroke path.
//!
//! # Position space
//!
//! Positions here are **UTF-8 byte offsets** into a paragraph's plain text — the live op
//! set's anchor space, shared with hit-testing (`58` §3, `59`). [`Affinity`] is retained
//! because it is orthogonal to the unit and decides the insert-at-the-same-boundary tie OT
//! needs (`107` §3.3). The Phase-0 grapheme-addressed vocabulary is [`v0`]; ADR-043 records
//! why the live path differs and why that is deliberate.
//!
#![deny(missing_docs)]
#![forbid(unsafe_code)]

use std::collections::VecDeque;
use std::error::Error;
use std::fmt;

use misty_docs_edit::{EditError, Mint};
use misty_docs_model::NodeId;
use misty_docs_model::v1::Document;


/// The live operation vocabulary. One set, re-exported rather than re-declared: a second
/// enum over the same document is the defect doc 147 exists to remove.
pub use misty_docs_edit::Operation;

/// Monotonic session-local document revision.
#[derive(Clone, Copy, Debug, Default, Eq, Ord, PartialEq, PartialOrd)]
pub struct RevisionId(u64);

impl RevisionId {
    /// Creates a revision from its numeric value.
    #[must_use]
    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    /// Returns the numeric revision.
    #[must_use]
    pub const fn get(self) -> u64 {
        self.0
    }

    /// The next revision, or `None` when the counter is exhausted.
    #[must_use]
    fn next(self) -> Option<Self> {
        self.0.checked_add(1).map(Self)
    }
}

/// Stable identity of one transaction.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TransactionId(u128);

impl TransactionId {
    /// Creates a transaction ID.
    #[must_use]
    pub const fn new(value: u128) -> Self {
        Self(value)
    }

    /// Returns the numeric representation.
    #[must_use]
    pub const fn get(self) -> u128 {
        self.0
    }
}

/// Identity of one undo group — the granularity a user's Undo acts on.
///
/// A coalesced typing run is many commits (the OT substrate keeps each keystroke) and one
/// group (the user pressed Undo once and expects the word back).
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct GroupId(u64);

impl GroupId {
    /// Returns the numeric representation.
    #[must_use]
    pub const fn get(self) -> u64 {
        self.0
    }
}

/// The user-facing name of the step a commit belongs to ("Typing", "Table structure", …).
///
/// The engine owns this vocabulary so a host never has to reverse-engineer a command from
/// its inverse operations. It is `&'static str` because the log is in memory; a persisted
/// log needs a stable serialisable code (doc 147 §7 Q2).
pub type Label = &'static str;

/// Why a commit exists — the field that makes undo a *read* of the log rather than a second
/// stack beside it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Origin {
    /// A user edit.
    Edit,
    /// The inverse of `group`, applied as a new commit.
    Undo {
        /// The group this commit reverted.
        group: GroupId,
    },
    /// The inverse of an undo commit's group, applied as a new commit.
    Redo {
        /// The undo group this commit reverted.
        group: GroupId,
    },
}

/// How a transaction joins the undo grouping.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Coalesce {
    /// Open a new undo group: one user action, one Undo.
    New,
    /// Continue the newest group, contributing this commit's own inverse to it. Typing.
    Continue,
    /// Continue the newest group, contributing **no** inverse.
    ///
    /// The review-typing rule: a `SetInlines` inverse is a whole-paragraph snapshot, so a
    /// word typed in suggesting mode must not retain one snapshot per character. The group's
    /// earliest snapshot already restores the paragraph. Forward operations are still
    /// recorded in full, so nothing the OT substrate needs is lost.
    ContinueKeepingFirstInverse,
}

/// An atomic set of operations against one base revision, not yet applied.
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
    /// A user edit, opening a new undo group.
    ///
    /// `mints` is one identity space per operation, in the same order. Carrying them here
    /// rather than handing the applier a generator is what makes an application replayable:
    /// two replicas applying this transaction to one state name every node they create
    /// identically. See [`misty_docs_edit::apply`] and doc 150 §9.3.
    ///
    /// [`Transaction::reserve`] is the way to build them locally; an arrival builds them
    /// from what its sender declared on the wire.
    ///
    /// A transaction whose `mints` is shorter than its `operations` is refused at
    /// application with [`TransactionError::Edit`]`(`[`EditError::IdExhausted`]`)` rather
    /// than being quietly applied with borrowed identities.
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

    /// Reserves an identity region wide enough for `operations`, and builds the transaction.
    ///
    /// The one place an author's generator is touched on the edit path. Everything after
    /// this point — the log, `apply`, an undo, a rebase, a remote replica — works from the
    /// region this reserved, which is why the same edit names the same nodes everywhere.
    ///
    /// `None` only when the id space is exhausted.
    #[must_use]
    pub fn reserve(
        id: TransactionId,
        base_revision: RevisionId,
        label: Label,
        ids: &mut misty_docs_model::IdGenerator,
        operations: Vec<Operation>,
    ) -> Option<Self> {
        let mints = Mint::reserve_each(ids, operations.len())?;
        Some(Self::new(id, base_revision, label, mints, operations))
    }

    /// The same transaction, joining the newest undo group instead of opening one.
    #[must_use]
    pub const fn coalescing(mut self, coalesce: Coalesce) -> Self {
        self.coalesce = coalesce;
        self
    }

    /// The same transaction, recorded as the revert of `group` rather than as an edit.
    ///
    /// This is what makes undo derived: the log carries *why* each commit exists, so
    /// "what does Undo target" and "is Redo available" are answered by reading the chain
    /// backwards instead of by maintaining two stacks.
    #[must_use]
    pub const fn with_origin(mut self, origin: Origin) -> Self {
        self.origin = origin;
        self
    }

    /// Returns the transaction ID.
    #[must_use]
    pub const fn id(&self) -> TransactionId {
        self.id
    }

    /// Returns the step label.
    #[must_use]
    pub const fn label(&self) -> Label {
        self.label
    }

    /// Returns operations in application order.
    #[must_use]
    pub fn operations(&self) -> &[Operation] {
        &self.operations
    }
}

/// One applied transaction: one link in the revision chain.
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
    /// The transaction that produced this commit.
    #[must_use]
    pub const fn id(&self) -> TransactionId {
        self.id
    }

    /// The revision this commit produced — always `base_revision + 1`.
    #[must_use]
    pub const fn revision(&self) -> RevisionId {
        self.revision
    }

    /// The undo group this commit belongs to.
    #[must_use]
    pub const fn group(&self) -> GroupId {
        self.group
    }

    /// The user-facing step name.
    #[must_use]
    pub const fn label(&self) -> Label {
        self.label
    }

    /// Why this commit exists.
    #[must_use]
    pub const fn origin(&self) -> Origin {
        self.origin
    }

    /// The forward operations, in application order. The OT substrate.
    #[must_use]
    pub fn operations(&self) -> &[Operation] {
        &self.operations
    }

    /// The inverse operations, in the order that applying them undoes this commit.
    #[must_use]
    pub fn inverse_operations(&self) -> &[Operation] {
        &self.inverse_operations
    }
}

/// The document's own history, as an ordered sequence.
///
/// Append-only: every applied transaction — forward, undo or redo — appends exactly one
/// commit and advances [`head`](Self::head) by one. Nothing pops. The only removal is
/// compaction from the FRONT, behind the undo horizon, when the group bound is reached.
///
/// This is the artifact `107` §5 replays: `Snapshot(r0) ─ op(r1) ─ … ─ op(rN)`. Durability
/// and snapshot compaction are `107` 6.1 and are not built here.
#[derive(Clone, Debug)]
pub struct RevisionLog {
    commits: VecDeque<Commit>,
    head: RevisionId,
    next_group: u64,
    max_groups: usize,
    /// Own groups no undo read offers any more: half-evicted ones, and ones whose every
    /// effect somebody else already removed. See [`RevisionLog::retire`]. Bounded by the
    /// groups the log holds, because eviction prunes it.
    retired: Vec<GroupId>,
}

/// Undo steps retained before the oldest is dropped whole.
///
/// This is a bound on *steps*, not on commits, and deliberately so: a 60-character word is
/// one step and sixty commits, so bounding commits would silently shorten undo depth for
/// anyone who types — a behaviour change disguised as a constant.
///
/// It replaces `misty-docs-wasm`'s `MAX_HISTORY_ENTRIES`, which capped an undo `Vec` and a
/// redo `Vec` at 256 each. `RevisionLog::enforce_bounds` reproduces both caps, plus a
/// ceiling on the settled groups that accumulate behind them.
pub const DEFAULT_MAX_UNDO_GROUPS: usize = 256;

/// Commits one undo group may hold before a coalescing transaction opens a new group instead.
///
/// # Why a cap on the group and not on the log
///
/// `107` §4 **B7** requires the log to be bounded, explicitly, like `21`'s `HARD_MAX_*`
/// package limits. [`DEFAULT_MAX_UNDO_GROUPS`] bounds *steps*, and deliberately so — a
/// 60-character word is one step and sixty commits — which left the **commit** count
/// unbounded: one coalescing gesture is one group and one commit per keystroke, so a long
/// dictation or a paste-driven macro grew the log without limit while the group bound looked
/// satisfied.
///
/// Capping the log directly would be worse than the disease. A group is dropped *whole* (so
/// undo never sees half a step), so a cap the current group itself exceeded would evict that
/// group — deleting the very gesture the reader is in the middle of making.
///
/// So the cap is on the group, and eviction stays exactly where it was. A run longer than this
/// **splits into a second undo step**, which is what Word and Google Docs both do with a long
/// typing run, and the existing group bound then evicts as it always has. One mechanism, not
/// two.
///
/// # The bound this yields
///
/// `group_count` is already capped at `2 × max_groups` by the log's own bound enforcement, so
/// the log holds at most `2 × max_groups × MAX_COMMITS_PER_GROUP` commits —
/// `2 × 256 × 200 = 102,400` at the defaults, which at roughly 200 bytes for a one-character
/// `InsertText` and its inverse is about 20 MB of worst case.
/// [`RevisionLog::commit_ceiling`] computes it rather than restating it, so the number in this
/// comment cannot drift away from the code.
pub const MAX_COMMITS_PER_GROUP: usize = 200;

impl Default for RevisionLog {
    fn default() -> Self {
        Self::new(DEFAULT_MAX_UNDO_GROUPS)
    }
}

impl RevisionLog {
    /// An empty log at revision zero, retaining at most `max_groups` undo groups.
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

    /// The current document revision.
    #[must_use]
    pub const fn head(&self) -> RevisionId {
        self.head
    }

    /// Commits in application order, oldest retained first.
    #[must_use]
    pub fn commits(&self) -> impl ExactSizeIterator<Item = &Commit> {
        self.commits.iter()
    }

    /// Applies `transaction` to `document` and appends the resulting commit.
    ///
    /// **This is the only way a live document changes.** On `Err` the document is exactly
    /// what it was on entry and nothing is appended.
    ///
    /// Cost is O(operations in the transaction) plus each operation's own cost — no document
    /// clone for a single operation, and no whole-model validation ever (`107` §4 B1). A
    /// multi-operation transaction clones once, which is the rollback the caller used to
    /// spell out by hand.
    ///
    /// The transaction is taken **by value** so its operations move into the commit rather
    /// than being copied into it. The log has to keep them — that is the OT substrate — and
    /// a pasted block sequence is a real payload, so the difference between one copy and two
    /// is not academic.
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

        // One working copy for a group, none for a single operation: `misty_docs_edit::apply`
        // validates before it mutates, so a refused single operation has already left the
        // document alone. This is the rule the WASM choke point used to hold; it moved here
        // with the mutation it protects.
        let snapshot = (transaction.operations.len() > 1).then(|| document.clone());
        let mut inverse_operations = Vec::with_capacity(transaction.operations.len());
        for (index, operation) in transaction.operations.iter().enumerate() {
            let step = *transaction
                .mints
                .get(index)
                .ok_or(TransactionError::Edit(EditError::IdExhausted))?;
            match misty_docs_edit::apply(document, step, operation) {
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

    /// The group a transaction joins: the newest one when coalescing, otherwise a fresh one.
    ///
    /// A coalescing transaction opens a **new** group once the newest one holds
    /// [`MAX_COMMITS_PER_GROUP`] commits. That is what bounds the log in commits as well as in
    /// steps (B7); see that constant for why the cap is on the group rather than on the log.
    /// The promotion is to `Coalesce::New`'s behaviour in every respect, including keeping the
    /// new group's first inverse — a group whose first commit recorded none could not be
    /// rolled back at all, so promoting is strictly the safer of the two.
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

    /// Commits the log retains for `group`.
    ///
    /// O(retained commits), which the bounds cap, so O(1) in document size. Called once per
    /// coalescing transaction.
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

    /// Keeps the log bounded, in whole groups, from the front.
    ///
    /// Three caps, and the first two are the two `Vec`s the flat stacks used to be:
    ///
    /// 1. at most `max_groups` **undoable** steps;
    /// 2. at most `max_groups` **redoable** steps;
    /// 3. at most `2 * max_groups` groups in total, which is what stops the *settled*
    ///    groups — an edit and the undo that reverted it, both now unreachable — from
    ///    accumulating for ever behind an undo/redo ping-pong.
    ///
    /// A single total-group cap was tried first and is wrong: undoing appends a commit, so
    /// a log capped at 256 groups evicts an undoable edit off the front on every undo, and
    /// the user runs out of undo steps about half way through the history they were
    /// promised. `history_drops_the_oldest_action_at_the_bound` catches exactly that.
    ///
    /// Cost is O(groups²) in the worst case and O(groups) in practice — one append can only
    /// put the log one over any cap — and `groups` is bounded by the caps themselves, so
    /// this is O(1) in document size (`107` §4 B1).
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

    /// Drops the oldest group whole, then any leading undo/redo group left dangling by it —
    /// a group whose target has just been evicted cancels nothing and can only mislead the
    /// backward scans into cancelling a step the user can still reach.
    ///
    /// Returns whether anything was dropped, so the caller cannot spin on an empty log.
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

    /// Drops the front run of `group`'s commits.
    ///
    /// Only the front run, because the log is a chain and only its front may go. An own group
    /// interleaved with arrivals can therefore lose its oldest commits and keep its newest, and
    /// half a step must not be offered as a whole one: such a group is **retired** — never
    /// undone — rather than undone partially. A group whose last commit has gone is dropped
    /// from the retired set too, so that set is bounded by the groups the log still holds.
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

    /// How many groups the log retains, **everybody's** — the quantity B7's ceiling is
    /// derived from, so arrivals count here even though no history read ever sees them.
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

    /// Takes `group` out of every undo read, for good.
    ///
    /// For a step whose every effect somebody else has already removed — undoing it would
    /// change nothing, and refusing for ever would leave the reader unable to undo anything
    /// older. Word-processor precedent: Google Docs simply moves on to the next older step.
    /// O(retired groups), which the group bound caps.
    pub fn retire(&mut self, group: GroupId) {
        if !self.retired.contains(&group) {
            self.retired.push(group);
        }
    }

    /// The group Undo would revert, if any.
    ///
    /// Read backwards: each `Undo` commit cancels the next `Edit`-or-`Redo` group found.
    /// Bounded by the group bound, so O(1) in document size.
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

    /// The group Redo would re-apply, if any.
    ///
    /// Read backwards: each `Redo` commit cancels the next `Undo` group, and an `Edit`
    /// commit ends the scan. That last clause is where "a fresh edit clears redo" comes
    /// from — it is a consequence of the log's order, not a `redo.clear()` anywhere.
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

    /// How many user actions Undo can still reverse.
    ///
    /// The same backward scan as [`undo_target`](Self::undo_target), counted rather than
    /// stopped at the first hit. Bounded by the group bound, so O(1) in document size.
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

    /// How many undone actions Redo can still re-apply.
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

    /// Each of **this replica's** groups and its origin, newest group first — the one walk
    /// the four history reads share, so the "a group is a run of commits" rule has exactly
    /// one implementation.
    ///
    fn groups_newest_first_with_id(&self) -> impl Iterator<Item = (GroupId, Origin)> + '_ {
        let mut last: Option<GroupId> = None;
        self.commits
            .iter()
            .rev()
            .filter_map(move |commit| {
                if last == Some(commit.group) {
                    return None;
                }
                last = Some(commit.group);
                Some((commit.group, commit.origin))
            })
    }

    /// Each group's origin, newest group first.
    fn groups_newest_first(&self) -> impl Iterator<Item = Origin> + '_ {
        self.groups_newest_first_with_id().map(|(_, origin)| origin)
    }

    /// The user-facing label of `group` — its newest commit's.
    ///
    /// Newest, not oldest, because that reproduces the shipped behaviour exactly: the flat
    /// stack re-pushed a merged typing entry with a fresh kind on every keystroke.
    #[must_use]
    pub fn label_of(&self, group: GroupId) -> Option<Label> {
        self.commits
            .iter()
            .rev()
            .find(|commit| commit.group == group)
            .map(|commit| commit.label)
    }

    /// The operations that revert `group`, in the order they must be applied.
    ///
    /// Newest commit first, and within a commit the inverse order the commit already
    /// recorded — which is what makes a multi-operation action undo as one step.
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

/// Transaction validation or application failure.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum TransactionError {
    /// The transaction was based on a different revision.
    StaleRevision {
        /// Transaction's declared revision.
        expected: RevisionId,
        /// Current log head.
        actual: RevisionId,
    },
    /// The transaction had no operation.
    EmptyTransaction,
    /// The revision counter was exhausted.
    RevisionExhausted,
    /// An operation was refused. The document is unchanged.
    Edit(EditError),
}

impl TransactionError {
    /// The refusal already written as a sentence for the reader, when the underlying
    /// operation has one. Hosts pass these through verbatim.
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

/// Distinct identity spaces for a test, without threading a generator through every helper.
///
/// Monotonic across the whole test binary, so two transactions in one test never share a
/// block and a node minted by one can never be named by another — the property production
/// gets from one generator per replica.
#[cfg(test)]
pub(crate) fn test_mints(count: usize) -> Vec<misty_docs_edit::Mint> {
    use misty_docs_edit::Mint;
    use std::sync::atomic::{AtomicU64, Ordering};

    /// A namespace no test document mints in.
    const NAMESPACE: u64 = 0x0FED_0000;
    static NEXT: AtomicU64 = AtomicU64::new(0);

    let count = count.max(1);
    let first = NEXT.fetch_add(count as u64, Ordering::Relaxed);
    let mut ids = misty_docs_model::IdGenerator::new(NAMESPACE);
    ids.reserve_through(first.saturating_mul(Mint::BLOCK));
    Mint::reserve_each(&mut ids, count).expect("a test mint")
}

#[cfg(test)]
mod tests {
    use misty_docs_edit::Pos;
    use misty_docs_model::IdGenerator;
    use misty_docs_model::v1::{BlockNode, Definitions, Paragraph, ParagraphProperties};

    use super::*;

    /// `Transaction::new` with a fresh identity space per operation, which is what the
    /// author's generator gives it in production.
    fn transaction(
        id: TransactionId,
        base_revision: RevisionId,
        label: Label,
        operations: Vec<Operation>,
    ) -> Transaction {
        let mints = test_mints(operations.len());
        Transaction::new(id, base_revision, label, mints, operations)
    }

    /// A document of `paragraphs` empty paragraphs, and their ids in order.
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

    // ---- AI turns (`Coalesce::Join`) ------------------------------------
}
