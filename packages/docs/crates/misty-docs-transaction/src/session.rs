// SPDX-License-Identifier: Apache-2.0

//! The two session state machines, and the rollback/replay rebase driver.
//!
//! # What is here
//!
//! - [`ClientSession`] — a participant's protocol state: its chunk counter, what is in
//!   flight, where the order has reached, and the one-way desync latch. Pure, except for
//!   [`ClientSession::receive`], which is the driver.
//! - [`ServerSession`] — the order, the dedupe table, and the retained history. It holds
//!   **no document**, runs **no transform**, and interprets no operation. Doc 152 / ADR-047
//!   is the decision that made that a property rather than an accident.
//! - [`ClientSession::receive`] — the rebase driver, and the only thing in this module that
//!   touches a document. It lives here because this is the one place that holds the log, the
//!   document and [`transform`](crate::transform) together, which is what doc 147's choke
//!   point requires: every mutation still goes through
//!   [`RevisionLog`], including a rollback.
//!
//! No clock, no socket, no task, no channel. Time and identity arrive as arguments, which is
//! the only way a save cadence or a reconnect race is testable at all.
//!
//! # Why a client with nothing pending does not roll back
//!
//! The common case is not the contended one. A participant who is reading, or who has had
//! every edit acknowledged, has no unordered commit — so an arriving chunk is applied by
//! [`RevisionLog::apply`], **the same call a local keystroke
//! makes**, with no rollback, no transform, no placement and no working copy. That is doc
//! 107 B6 ("a remote keystroke must cost what a local one costs") for free, and it is
//! asserted rather than hoped for.
//!
//! # Why rebasing a sequence needs a probe, and what the probe rests on
//!
//! `transform(subject, against, side)` reads `against`'s **inverse** to know what the
//! concurrent change destroyed (doc 150 §2.3). A peer receives operations, never inverses —
//! a malicious inverse would be a way to diverge the replicas quietly — so the inverse has
//! to be produced locally, and only `apply` produces one.
//!
//! For the first unordered commit, rollback gives it: at the base state, applying the
//! arriving operations yields their inverses. For the *second*, the arrival has to be seen
//! as it would be after the first, and its inverse there is the composition
//! `p₁'⁻¹ ∘ R⁻¹ ∘ p₁` — three operations, where [`Change`] carries
//! one. So the driver does not compose; it **probes**: at each state the rollback walks back
//! through, it applies the arrival's image, keeps the inverses, and applies them straight
//! back. Two O(edit) applications and no document copy.
//!
//! The probe rests on exactly one invariant, and it is one undo already rests on: applying
//! an operation's inverse restores the state it was applied to (ADR-030 I2). If that is ever
//! false, undo is broken too, and `a_probe_leaves_the_document_exactly_as_it_found_it` is
//! the guard that says so.
//!
//! # Where the base-state placement comes from — doc 150 §10 Q1, closed
//!
//! Doc 150 §4 requires a [`BlockPlacement`] resolved
//! against the state **both** operations were written against, and recorded as its sharpest
//! edge that "neither replica holds that state at the moment it transforms". A rollback
//! driver does: rolling back to the horizon *is* arriving at that state. The driver builds
//! [`BlockIndex`] there and nowhere else, so the precondition
//! is satisfied by construction rather than by a caller's promise. The cost is one
//! O(document) walk per **contended** arrival — never per keystroke, and never on the
//! uncontended path. Doc 152 §10 Q1 records maintaining it incrementally as the way to pay
//! less.

use misty_docs_model::v1::Document;
use std::error::Error;

use misty_docs_edit::access::Capabilities;

use crate::protocol::{ClientId, Refusal, Revision, Seq};
// Its own line, for the parallel-lane import rule (a sorted block conflicts on every addition).
use crate::protocol::Profile;
use crate::transform::BlockPlacement;
use crate::wire::IdSpace;
use crate::RevisionId;

/// One chunk this client has sent and not yet had acknowledged.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Outstanding {
    seq: Seq,
    /// The local revision the log had reached when this chunk was taken, so an
    /// acknowledgement can settle exactly the commits it covers.
    upto: RevisionId,
}

/// A participant's protocol state.
#[derive(Clone, Debug)]
pub struct ClientSession {
    client: ClientId,
    /// What the relay said this participant may do. **Received, never asserted** — see
    /// [`ServerMessage::Welcome`]'s `capabilities` field.
    capabilities: Capabilities,
    space: IdSpace,
    document_space: IdSpace,
    revision: Revision,
    chunks: u64,
    sent: Vec<Outstanding>,
    flushed: RevisionId,
    awaiting: Option<Revision>,
    desynced: bool,
    stopped: Option<Refusal>,
    /// Every [`Reception::local_map`] since the host last took it, composed in order.
    ///
    /// Held here rather than by the host because one frame can carry several arrivals (a
    /// `Welcome`'s or a `Resumed`'s missed history) and because a host that skipped one read
    /// must still map its caret through *everything* since the last one — a map that was
    /// dropped is a caret that is silently stale, which is the defect this exists to end.
    caret_map: crate::PositionMap,
    /// The profile the relay attaches to this participant's own arrivals (`docs/175` §5.2),
    /// from the last `Welcome` or `Resumed`. The facade authors under it, so this replica's
    /// optimistic comments and changes are already what everybody else conforms them to.
    me: Option<Profile>,
}

impl ClientSession {
    /// The space this participant mints identities in. Nobody else mints in it.
    #[must_use]
    pub const fn id_space(&self) -> IdSpace {
        self.space
    }

    /// The profile the relay attaches to this participant's arrivals, or `None` in a room where
    /// nobody named this participant. See [`ServerMessage::Welcome`]'s `me`.
    #[must_use]
    pub const fn me(&self) -> Option<&Profile> {
        self.me.as_ref()
    }

    /// The ordered position this session has reached.
    #[must_use]
    pub const fn revision(&self) -> Revision {
        self.revision
    }
}

#[cfg(test)]
#[path = "identity_tests.rs"]
mod identity_tests;
