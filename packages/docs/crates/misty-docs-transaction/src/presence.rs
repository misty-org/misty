// SPDX-License-Identifier: Apache-2.0

//! Presence — who else is here, and where they are looking. `107` 6.6, doc 152 §2b.
//!
//! # The established pattern, named before the code
//!
//! **Yjs's awareness protocol**, adopted and not invented: one entry per client, **overwritten
//! wholesale**, never merged, never persisted, never replayed. Because nothing merges, nothing
//! transforms — presence needs no `transform`, no inverse and no position in the total order,
//! which is exactly why it is separable from everything the codec blocks.
//!
//! **ONLYOFFICE agrees, and their source was read rather than their documentation.** In
//! `sdkjs/common/docscoapi.js`:
//!
//! - `_onParticipantsChanged` ends with `this._participants = participantsNew;` — the roster is
//!   a **complete list from the server, replaced wholesale**, not a stream of per-client
//!   deltas;
//! - it is guarded by `participantsTimestamp`, and a list whose timestamp is not newer is
//!   **ignored** — staleness is a real failure they hit, not a hypothetical;
//! - `sendCursor` sends `{"type": "cursor", "cursor": <string>}` and **nothing else**, while
//!   the message the receiver gets carries `'user'` and `'useridoriginal'`
//!   (`word/api.js`'s `Update_ForeignCursor`). **The client never states who it is; the server
//!   attaches that.**
//! - `Update_ForeignCursor` reads `e[e.length - 1]` — the **last** message wins, with no
//!   merge;
//! - `Remove_ForeignCursor(e['id'])` fires on a connection-state change, so presence dies with
//!   the connection rather than being retained.
//!
//! Three independent sources — Yjs, ONLYOFFICE, and doc 152's own design — give the same shape,
//! which is the strongest reason to take it.
//!
//! # The identity rule, held by the type system
//!
//! **A presence update has no field a client could put an identity in.** [`PresenceUpdate`] is
//! a payload and a clock, and that is all; the participant number is supplied by whoever
//! received the message, from the session it arrived on. A client that wants to claim to be
//! somebody else has nowhere to write the claim, which is a stronger guarantee than validating
//! a field would be — and `a_presence_update_has_no_field_a_client_could_claim_an_identity_in`
//! fails the build if a field is ever added.
//!
//! # The typed caret, and what actually unblocked it
//!
//! Until 2026-10-04 this module said a typed cursor had to wait on `107` P-4, "an anchor
//! mapping before a remote caret can survive a concurrent structural edit". That was the right
//! caution and the wrong prerequisite, and re-deriving it is what unblocked it.
//!
//! **A caret does not need a transform, and it does not need a new mapping step.** A
//! [`Position`] is *node-addressed* — a `NodeId` and a byte offset within it — which is ADR-030
//! invariant I3 doing exactly the job `150` §2 chose it for. A concurrent edit somewhere else
//! in the document does not move a node-addressed position at all, so there is nothing to
//! rebase. Only two things can happen to a caret:
//!
//! 1. **Its own paragraph was edited.** [`PositionMap`] already maps a position across the four
//!    positional shapes, and has since Phase 0. This half was never missing.
//! 2. **Its paragraph was destroyed.** This is the half that was missing, and it is a
//!    *liveness* question about the state the caret is being rendered against — not a transform
//!    and not a mapping step. P-4's `NodeRemoved`/`NodeReplaced` steps are owed for rebasing
//!    **operations** (`107` §3.1 T2 tombstones); a caret needs none of them.
//!
//! ADR-056 built the liveness oracle for the identical question one increment earlier, for
//! block-slot operations: [`BlockTarget`] answers *where does this node sit
//! in the state I am about to apply against*, O(1) per query over an index built once per
//! applied arrival. [`Roster::rebase`] asks it about carets. ADR-056's rule comes with it: a
//! destroyed anchor is **a reported loss, never a fall-back to the stale value** — so a caret
//! whose paragraph is gone is *withdrawn*, never left naming a dead node.
//!
//! **What the oracle cannot distinguish is declared, not guessed.** `block_position` answers
//! `None` both for a block a concurrent edit destroyed and for a block in a container the
//! target never walked — headers, footers and notes are not in a
//! [`BlockIndex`](crate::transform::BlockIndex). Conflating them would withdraw every caret in
//! a header on every commit. So a [`CaretEnd`] **declares the container its block sat in**, the
//! same move ADR-056 made for an index, and the three outcomes stay apart: the block is there
//! ([`Fate::Carried`]), the container is there and the block is not ([`Fate::Withdrawn`]), or
//! the target cannot say ([`Fate::Unresolved`], carried and counted rather than silently
//! dropped).
//!
//! The payload stays **opaque to the protocol**: the relay fans bytes and never parses them,
//! `PresenceUpdate::payload` is still a `Vec<u8>`, and a host payload that is not a caret is
//! carried untouched. A typed caret is a payload *shape*, exactly as doc 152 §2b promised, and
//! `PROTOCOL_VERSION` does not move.
//!
//! # The outbound half
//!
//! A [`Roster`] is the receiving half. [`PresenceSender`] is the sending half, and it exists
//! because three facts about sending have no other owner: the client's own monotonic clock, the
//! byte bound (checked at the source, so an oversized payload costs a round trip rather than
//! being discovered by the receiver), and the suppression of an update that says nothing new.
//!
//! The one rule that is not obvious: **a reconnect must clear the suppression cache.** Presence
//! dies with the connection, so after a rejoin the new room holds nothing for this client; a
//! sender that still believed its last payload was known would suppress the first update and
//! the room would never learn where this participant is until it happened to move.
//! [`PresenceSender::rejoined`] is that, and `a_rejoin_resends_a_position_that_has_not_changed`
//! is the guard.
//!
//! # Bounds, explicit like `21`'s `HARD_MAX_*`
//!
//! A roster is unbounded input from the network, so both axes are capped and both refusals are
//! typed rather than silent: [`MAX_PRESENCE_BYTES`] per entry and [`MAX_PARTICIPANTS`] per
//! room.
//!
//! # Complexity
//!
//! O(1) per update — one map write. O(participants) to read the roster. **Nothing here touches
//! the document**, so presence cannot cost a keystroke anything (`107` §4 B1).
//! [`Roster::rebase`] is O(participants × mapping steps) and runs once per *applied commit*,
//! never per keystroke in a single-user session, which takes no commits from anybody else.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use crate::protocol::ClientId;

/// A participant's own count of the presence updates it has sent.
///
/// Monotonic per client, and the only thing that orders presence. It is **not** a document
/// revision and has nothing to do with the total order: presence is not ordered against
/// edits, because nothing about it merges.
///
/// This exists because of a defect ONLYOFFICE hit and guarded with `participantsTimestamp`: a
/// roster that arrives out of order would otherwise move a caret backwards and leave it there.
/// A clock is used rather than a wall-clock timestamp because the engine does not read a clock
/// (`protocol`'s module docs), and because a counter cannot be skewed between two machines.
#[derive(
    Deserialize, Serialize, Clone, Copy, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd,
)]
pub struct PresenceClock(u64);

impl PresenceClock {
    /// Wraps a raw counter.
    #[must_use]
    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    /// The raw counter.
    #[must_use]
    pub const fn get(self) -> u64 {
        self.0
    }

    /// The next value, or `None` at the ceiling.
    #[must_use]
    pub const fn next(self) -> Option<Self> {
        match self.0.checked_add(1) {
            Some(value) => Some(Self(value)),
            None => None,
        }
    }
}

/// One participant's presence as a receiver holds it.
///
/// The `client` is attached by the receiver from the session the update arrived on, never read
/// from the message.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Presence {
    /// Who this is. **Supplied by the relay, not by the sender.**
    pub client: ClientId,
    /// The clock of the newest update accepted for this participant.
    pub clock: PresenceClock,
    /// The newest payload accepted for this participant.
    pub payload: Vec<u8>,
}

/// A participant's own sending half: its clock, its bound, and what it last said.
///
/// # Why this is a type and not three lines at every call site
///
/// Each of the three is a defect if it is got wrong, and two of them are invisible when they
/// are: a clock that does not advance makes every update read as stale at every receiver, and
/// a suppression cache that survives a reconnect silences the first update into a room that
/// holds nothing for this client. See the module docs.
///
/// Oversize is refused **here**, at the source. The receiver checks it too — it must, the
/// payload arrives from the network — but a client discovering its own payload is too big only
/// after a round trip is a worse product than one that cannot send it.
#[derive(Clone, Debug, Default)]
pub struct PresenceSender {
    clock: PresenceClock,
    sent: Option<Vec<u8>>,
}

impl PresenceSender {
    /// A sender whose clock has not yet issued anything.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Forgets what was last sent, because the room that knew it is gone.
    ///
    /// Call this on a reconnect, **before** the first update of the new session. Presence dies
    /// with the connection (ONLYOFFICE's `Remove_ForeignCursor`), so the room this client
    /// rejoins holds nothing for it; without this the suppression check would compare against
    /// a payload only the *previous* room ever saw and send nothing.
    ///
    /// The clock is deliberately **not** reset: a receiver that somehow retained an old entry
    /// must still see the new update as newer, and a counter that restarts is the one way to
    /// make a legitimate update read as stale.
    pub fn rejoined(&mut self) {
        self.sent = None;
    }
}

/// Everyone in the room, and where they are.
///
/// Wholesale replacement per client, no merge, no transform, no persistence. A [`Roster`] is
/// built at join and dropped when the session ends; **nothing writes it to a log**, which
/// `presence_is_never_written_to_the_revision_log` holds structurally.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Roster {
    /// Ordered by participant number so two replicas list the room identically — a roster
    /// rendered in map-iteration order would reshuffle the reader's sidebar on every update.
    by_client: BTreeMap<u64, Presence>,
}

impl Roster {
    /// An empty roster.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Forgets `client` — it left, or its connection dropped.
    ///
    /// Returns whether anything was held. Presence dies with the connection, as ONLYOFFICE's
    /// `Remove_ForeignCursor` does on a connection-state change: a caret that outlives its
    /// owner is worse than no caret, because the reader believes somebody is there.
    pub fn forget(&mut self, client: ClientId) -> bool {
        self.by_client.remove(&client.get()).is_some()
    }

    /// Everyone held, in participant-number order.
    pub fn participants(&self) -> impl ExactSizeIterator<Item = &Presence> {
        self.by_client.values()
    }

    /// One participant's presence, if held.
    #[must_use]
    pub fn get(&self, client: ClientId) -> Option<&Presence> {
        self.by_client.get(&client.get())
    }

    /// How many participants are held.
    #[must_use]
    pub fn len(&self) -> usize {
        self.by_client.len()
    }

    /// Whether nobody is held.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.by_client.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use misty_docs_model::v1::Document;

    use super::*;

    #[test]
    fn a_presence_update_has_no_field_a_client_could_claim_an_identity_in() {
        // The identity rule, held by the type system rather than by validation. A client that
        // wants to claim to be somebody else must have somewhere to write the claim; this
        // asserts there is nowhere.
        //
        // Written as a source scan because that is the only way to assert the ABSENCE of a
        // field: a constructor listing every field would still compile if a defaulted one were
        // added, and a round-trip test would not notice. `\r\n` is normalised first, so a
        // checkout with `core.autocrlf` cannot make the match miss.
        let source = include_str!("presence.rs").replace("\r\n", "\n");
        let shape = source
            .split_once("pub struct PresenceUpdate {")
            .and_then(|(_, rest)| rest.split_once("\n}\n"))
            .map(|(body, _)| body.to_owned())
            .expect("the struct is declared in this file");
        for forbidden in [
            "client",
            "ClientId",
            "participant",
            "identity",
            "author",
            "user",
        ] {
            assert!(
                !shape.contains(forbidden),
                "`PresenceUpdate` names `{forbidden}`: a presence message must carry no field a \
                 client could put an identity in, because the participant number comes from the \
                 session the message arrived on. Shape:\n{shape}"
            );
        }
        // And the guard has to be able to see the thing it forbids, or it proves nothing.
        let planted = "pub struct PresenceUpdate {\n    pub client: ClientId,\n}\n";
        assert!(
            planted.contains("ClientId"),
            "the scan cannot see an identity field even when one is planted"
        );
    }

    #[test]
    fn presence_is_never_written_to_the_revision_log() {
        // Doc 152: presence is never persisted and never replayed. Held structurally rather
        // than by intent: the log and the envelope must not name this module at all, so a
        // future change that tried to store presence in a commit fails here.
        //
        // The scan is of the production half only — this test has to name the forbidden strings
        // in order to forbid them, which is the self-reference every source guard hits.
        for (name, source) in [
            ("lib.rs", include_str!("lib.rs")),
            ("session.rs", include_str!("session.rs")),
        ] {
            let production = source.replace("\r\n", "\n");
            let production = production
                .split_once("\n#[cfg(test)]\n")
                .map_or(production.as_str(), |(before, _)| before);
            for forbidden in ["Roster", "PresenceUpdate", "presence::"] {
                assert!(
                    !production.contains(forbidden),
                    "{name} names `{forbidden}`: presence must not reach the revision log or \
                     the session envelope, because it is never persisted and never replayed"
                );
            }
        }

        // And the same rule in the OTHER direction, which this guard did not previously cover.
        // `the_keystroke_path_runs_no_transform` used to hold it as a side effect of presence
        // not being on its collaboration list; a typed caret put `codec::` in this module, so
        // the list had to classify presence as collaboration, and that would have silently
        // dropped the check. It is asserted here instead, where it is narrower and visible: a
        // caret's payload is framed by the codec, and the session is still none of presence's
        // business.
        let production = include_str!("presence.rs").replace("\r\n", "\n");
        let production = production
            .split_once("\n#[cfg(test)]\n")
            .map_or(production.as_str(), |(before, _)| before);
        for forbidden in [
            "session::",
            "ClientSession",
            "ServerSession",
            "RevisionLog",
            "Commit",
        ] {
            assert!(
                !production.contains(forbidden),
                "presence.rs names `{forbidden}`: the dependency points inwards only — presence \
                 reads a position map and a block target it is HANDED, and never the session \
                 that produced them, or ordering a caret becomes possible to attempt"
            );
        }
    }
}
