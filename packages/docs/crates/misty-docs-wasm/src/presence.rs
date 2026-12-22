// SPDX-License-Identifier: Apache-2.0

//! The roster, across the JS boundary — who else is in the room and where they
//! are looking (`docs/152` §2b, `107` 6.6).
//!
//! `misty_docs_transaction::presence::Roster` has been built, bounded and guarded
//! since 2026-10-01 and **had no reader at all**: doc 152 §2b says so in as many
//! words, and `SKILL` §9.4 names "built and unreachable" as the most expensive
//! recurring pattern in this repository. This module is the reader. It adds no
//! rule and no second implementation — every acceptance decision, every bound and
//! the staleness rule are the engine's, taken verbatim.
//!
//! # Why a handle of its own, and not a field on `WasmDocument`
//!
//! Presence is **not** document state, and the separation is structural rather
//! than tidy:
//!
//! - it is never persisted and never replayed, which
//!   `presence_is_never_written_to_the_revision_log` holds in the engine. A field
//!   on the document handle would put it one careless line away from a commit;
//! - it dies with the connection (ONLYOFFICE's `Remove_ForeignCursor` fires on a
//!   connection-state change, and for good reason: a caret that outlives its
//!   owner tells the reader somebody is there who is not). Dropping a handle is
//!   how that is expressed;
//! - a disconnected document constructs no roster. Connected editors map only
//!   the bounded participant roster through each edit's position map.
//!
//! A standalone document in **mode 1** — opened from a file, no link, no host
//! embedding it — never constructs one of these and needs nothing from this
//! module. That is the local-first guarantee, unchanged.
//!
//! # The identity rule, and where it is kept
//!
//! A participant number is **assigned by the relay and attached by the
//! receiver**, never read out of the message: `PresenceUpdate` carries a clock
//! and an opaque payload and has no identity field for a client to write a claim
//! into. This boundary preserves that shape exactly — [`WasmRoster::presence_update`]
//! takes the participant number as a *separate argument*, which the host fills
//! from the session the frame arrived on, not from the frame's contents.
//!
//! # Typed caret payloads and geometry
//!
//! The raw opaque-payload API remains lossless. Typed carets use stable node IDs,
//! offsets and affinity; the session facade encodes frames and the engine maps
//! anchors through each edit. Geometry comes from the document layout. Presence
//! never mutates a document or enters its transaction log.
//!
//! Updates cost O(log participants); mapping and geometry visit a bounded roster.
//! Payload size and participant count use the engine's admission limits.

use misty_docs_transaction::presence::Roster;
// `ClientId` is a newtype over the participant number the relay assigns — data,
// with no behaviour and no connection to the ordering machinery. Its own `use`
// line, where the pinned rustfmt sorts it, so a parallel lane adding an import
// does not conflict here.
use misty_docs_transaction::protocol::ClientId;
use wasm_bindgen::prelude::*;

/// Everyone in the room, and where they are looking.
///
/// Created on joining a room and **dropped when the connection ends** — presence
/// does not outlive its transport. Holds no document, issues no `Operation`, and
/// reaches no revision log.
#[wasm_bindgen]
#[derive(Debug, Default)]
pub struct WasmRoster {
    pub(crate) roster: Roster,
    pub(crate) sender: misty_docs_transaction::presence::PresenceSender,
    mapped_head: Option<misty_docs_transaction::RevisionId>,
    mapped_epoch: Option<u32>,
    /// Who is present and what they look like (`docs/175` §4.3): the `Welcome` list, then the
    /// joins and leaves the relay announces. Dies with the handle, like the carets.
    /// Already in the chrome's shape: the facade (`collab.rs`) converts the wire's rows, so
    /// this module never names the protocol beyond `ClientId`.
    pub(crate) present: std::collections::BTreeMap<u64, crate::collab::JsParticipant>,
    /// This replica's own participant number, from its `Welcome` or `Resumed`.
    pub(crate) me: Option<u64>,
}

#[wasm_bindgen]
impl WasmRoster {
    /// Clears transient membership and resends the current position after reconnect.
    pub fn clear(&mut self) {
        self.roster = Roster::new();
        self.present.clear();
        self.sender.rejoined();
    }

    /// Forgets `client` — it left, or its connection dropped. Returns whether
    /// anything was held.
    ///
    /// A host calls this on a leave frame **and** on a connection-state change,
    /// which is what ONLYOFFICE's `Remove_ForeignCursor` does: a caret that
    /// outlives its owner is worse than no caret, because the reader believes
    /// somebody is there.
    pub fn forget(&mut self, client: u64) -> bool {
        self.roster.forget(ClientId::new(client))
    }

    /// Everyone held, in participant-number order, as JSON:
    /// `[{"client":n,"clock":n,"payloadBytes":n}]`.
    ///
    /// Participant-number order, not map-iteration order, so two replicas list
    /// the room identically and a reader's sidebar does not reshuffle itself on
    /// every update.
    ///
    /// The payload itself is **not** in this JSON, and that is deliberate: it is
    /// opaque bytes, and the only lossless way to put arbitrary bytes in JSON is
    /// to invent an encoding at the boundary. `payloadBytes` is its length, so a
    /// host can render a participant chip without touching the payload at all,
    /// and [`payload_of`](Self::payload_of) hands back the bytes unchanged for the
    /// ones it wants to draw.
    ///
    /// Complexity: O(participants), capped at [`max_participants`].
    ///
    /// Since `docs/175` §4.3 the list is **everyone present**, not only everyone who has sent a
    /// caret: the relay's participant list joins the caret roster, and each row carries
    /// `profile` (`{id, name, initials?, color?, avatarUrl?}`, when anybody named the person)
    /// and `attested` (whether the host vouched for it). A participant present but caretless has
    /// no `clock` or `payloadBytes`. This replica is included; [`me`](Self::me) says which row
    /// it is.
    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn participants(&self) -> String {
        let mut rows: std::collections::BTreeMap<u64, serde_json::Value> = self
            .present
            .iter()
            .map(|(client, participant)| {
                (
                    *client,
                    serde_json::to_value(participant).unwrap_or(serde_json::Value::Null),
                )
            })
            .collect();
        for held in self.roster.participants() {
            let row = rows.entry(held.client.get()).or_insert_with(
                || serde_json::json!({ "client": held.client.get(), "attested": false }),
            );
            if let Some(row) = row.as_object_mut() {
                row.insert("clock".to_owned(), held.clock.get().into());
                row.insert("payloadBytes".to_owned(), held.payload.len().into());
            }
        }
        let rows: Vec<_> = rows.into_values().collect();
        serde_json::to_string(&rows).unwrap_or_else(|_| "[]".to_owned())
    }

    /// This replica's own row of [`participants`](Self::participants) as JSON
    /// (`{client, profile?, attested}`), or `null` before the room has welcomed it.
    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn me(&self) -> String {
        self.me
            .and_then(|client| self.present.get(&client))
            .and_then(|participant| serde_json::to_string(participant).ok())
            .unwrap_or_else(|| "null".to_owned())
    }

    /// Whether nobody is held — a room this replica is alone in, which under
    /// "one doc, one room" is the ordinary state of a shared document on its
    /// first open rather than an error.
    #[wasm_bindgen(getter, js_name = isEmpty)]
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.roster.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// **Presence is not document state**, and the facade must keep it that way.
    ///
    /// The engine holds its half structurally:
    /// `presence_is_never_written_to_the_revision_log` fails the build if the
    /// revision log or the session envelope so much as names this module. That scan
    /// cannot see the facade, and the facade is where the mistake is easy — a
    /// `Roster` field on the document handle would sit one careless line away from
    /// a commit, would be walked by anything on the editing path, and would outlive
    /// the connection it belongs to.
    ///
    /// So this scans `WasmDocument`'s own declaration. A source scan is the only way
    /// to assert the ABSENCE of a field: a constructor listing every field still
    /// compiles when another one is added.
    #[test]
    fn the_document_handle_holds_no_roster() {
        let source = include_str!("lib.rs").replace("\r\n", "\n");
        let declaration = source
            .split_once("pub struct WasmDocument {")
            .and_then(|(_, rest)| rest.split_once("\n}\n"))
            .map(|(body, _)| body.to_owned())
            .expect("`WasmDocument` is declared in lib.rs");
        for forbidden in ["Roster", "Presence", "presence::"] {
            assert!(
                !declaration.contains(forbidden),
                "`WasmDocument` names `{forbidden}`: presence is never persisted, never \
                 replayed and dies with its connection, so it must not be document state"
            );
        }
        // The guard is only worth having if it can see the thing it forbids.
        let planted = "    roster: Roster,\n";
        assert!(
            ["Roster", "Presence", "presence::"]
                .iter()
                .any(|forbidden| planted.contains(forbidden)),
            "the scan cannot see a field it is supposed to forbid"
        );
    }
}
