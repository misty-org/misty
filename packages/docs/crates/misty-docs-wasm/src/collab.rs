// SPDX-License-Identifier: Apache-2.0

//! The session facade: the protocol state machine the browser's transport drives.
//!
//! # What this is, and the line it draws
//!
//! The browser owns the **socket**. This owns the **session**. That division is the whole
//! design, and it is the one ADR-063 records: a browser's transport is the host's `WebSocket`,
//! so nothing here opens a connection, reads a clock, retries, backs off or counts attempts —
//! and nothing in `webapp/src` parses a frame, decides what a refusal means or touches a
//! document.
//!
//! So `webapp/src/collab_transport.mjs` is a reconnecting byte pipe with an outbound queue, and
//! every byte it carries was produced here and every byte it receives is handed back here.
//!
//! # The established pattern, named before any code — SKILL §8
//!
//! A **sans-I/O protocol implementation**: the state machine is a pure function of the bytes it
//! is fed, and the transport is a separate object that does nothing but move them. It is the
//! shape `h11`, `hyper`'s core and every well-factored protocol library has, and it is the same
//! factoring `misty_docs_transaction::protocol`'s own header already states for the engine. The
//! reason to say so first is that the tempting alternative — a WASM module that holds a
//! `WebSocket` through `web-sys` — would put reconnection, back-off and the browser's event loop
//! inside a crate that must also compile for a native test, and would make the session
//! untestable without a browser.
//!
//! # Why the grant arriving here cannot widen anything
//!
//! `Welcome` and `Resumed` carry the capabilities the relay decided, and this module is where
//! the URL grant stops being the source of truth. The value is applied through
//! `WasmDocument::adopt_participant_capabilities`, which **intersects**, so what arrives on the
//! wire can only ever narrow what this replica holds — exactly as a value supplied from the
//! query string can. A relay that widened a grant mid-session is therefore not obeyed by this
//! replica until it reloads, which is the safe direction and the one
//! `adopt_participant_capabilities` documents: the relay keeps its own copy and judges every
//! submission against it, so a client that is too narrow disables a control and a client that
//! is too wide is refused on the wire.
//!
//! # The choke point is not bypassed, and here is why
//!
//! `every_document_mutation_is_a_transaction` scans `lib.rs` and requires the envelope's one
//! document-mutating call to sit inside `apply_group` and nowhere else. Nothing here adds a
//! second: an arrival is applied by
//! [`ClientSession::receive`](misty_docs_transaction::session::ClientSession::receive), which
//! goes down `RevisionLog::apply` **inside the engine crate** — the same envelope, one layer
//! further in. That is the point of ADR-005 rather than an exception to it, and
//! `the_collab_facade_applies_nothing_outside_the_session` holds the line for this module the
//! way the lib.rs guard holds it for that one.
//!
//! That paragraph deliberately does not spell the forbidden call out, and `lib.rs`'s own prose
//! follows the same rule — it writes `misty_docs_edit::apply` without its parenthesis. Both
//! guards scan source text, so a sentence quoting what it forbids reddens the guard on prose
//! rather than on code. This header's first draft did exactly that, which is why the scan now
//! drops whole-line comments before it looks: a convention an author has to remember is a
//! convention that breaks, and dropping a line that is a comment in its entirety cannot hide
//! any code.
//!
//! # The reader's caret
//!
//! **Carried across every arrival** (`107` P-4, §2.2, ADR-069). The session composes, per
//! merged arrival, a map from the view the reader was looking at to the one they are looking
//! at now, and `collabMapSelection` carries the host's selection through it. The host calls
//! it synchronously in its frame handler, before it paints and before the next keystroke.
//! Until it did, a remote insertion before the caret left it at its old offset, and two
//! people typing in one paragraph produced the later typist's word reversed.
//!
//! # Complexity
//!
//! O(bytes) to decode, and whatever the arrival costs to apply — which on the uncontended path
//! is one `RevisionLog::apply`, the same call a keystroke makes. Nothing here walks the
//! document; the re-pagination after an arrival is the incremental one, through `damage_of`.

use misty_docs_edit::refusal::marked;
// Their own line, for the parallel-lane import rule.
use misty_docs_transaction::protocol::{Participant, Profile};
use wasm_bindgen::prelude::*;

use crate::WasmDocument;
use std::collections::BTreeMap;

/// A [`Profile`] as the chrome reads and writes it: the field names of `docs/175` §14
/// (`avatarUrl`, camel case), so the strip's `participantDisplay` takes it as it comes.
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct JsProfile {
    id: String,
    name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    initials: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    avatar_url: Option<String>,
}

impl From<&Profile> for JsProfile {
    fn from(profile: &Profile) -> Self {
        Self {
            id: profile.id.clone(),
            name: profile.name.clone(),
            initials: profile.initials.clone(),
            color: profile.color.clone(),
            avatar_url: profile.avatar_url.clone(),
        }
    }
}

/// One participant present in the room, as the chrome's roster reads it.
#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct JsParticipant {
    client: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    profile: Option<JsProfile>,
    attested: bool,
}

impl From<&Participant> for JsParticipant {
    fn from(participant: &Participant) -> Self {
        Self {
            client: participant.client.get(),
            profile: participant.profile.as_ref().map(JsProfile::from),
            attested: participant.attested,
        }
    }
}

impl WasmDocument {
    /// The operations Undo or Redo applies for `group`: the **selective** inverse, rebased
    /// over everybody's later edits (`misty_docs_transaction::selective`), so a shared
    /// document's Undo reverts this reader's step and nothing of their collaborators'.
    ///
    /// Alone in a document this is the recorded inverse, unchanged and at the same cost; the
    /// selective path runs only when somebody else's commit follows the step. An empty answer
    /// means somebody already removed everything the step did — the caller retires it.
    ///
    /// The document is borrowed as the scratch surface the carry needs and handed back as it
    /// was: nothing here mutates it, which is why this can sit in the session facade without
    /// being a second mutation path.
    ///
    /// # Errors
    ///
    /// `history.undo-conflict` with the reader's sentence when the step cannot be carried
    /// over a later edit — refused rather than guessed, because a guessed undo in a shared
    /// document deletes or rewrites somebody else's text.
    ///
    /// # Complexity
    ///
    /// `O(k · (k + m))` transforms for `k` operations in the step and `m` after it, bounded by
    /// the log's bound and O(1) in document size; paid on an Undo press, never a keystroke.
    pub(crate) fn selective_history_step(
        &mut self,
        group: misty_docs_transaction::GroupId,
    ) -> Result<Vec<misty_docs_edit::Operation>, String> {
        self.log
            .selective_inverse(group, &mut self.document, &mut self.edit_ids)
            .map_err(|error| marked("history.undo-conflict", error.reason()))
    }
}

impl WasmDocument {
    /// The name, initials and id space the relay attaches to this replica's work, in a room
    /// that named this participant (`docs/175` §5.2) — `None` standalone, or in a room where
    /// nobody did. The facade's one answer, so the editor never reaches the session for it.
    pub(crate) fn room_author(&self) -> Option<(String, String, misty_docs_model::IdSpace)> {
        let session = self.session.as_ref()?;
        let me = session.me()?;
        Some((
            me.name.clone(),
            me.initials_or_derived(),
            session.id_space(),
        ))
    }
}

// Canonical marker first: plain normalized JSON remains a supported recovery input.
#[derive(Debug, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct SnapshotPackage {
    collab_snapshot_version: u32,
    pub(crate) document: String,
    pub(crate) resources: BTreeMap<String, Vec<u8>>,
}

const MAX_SNAPSHOT_BYTES: usize = 64 * 1024 * 1024;
const MAX_SNAPSHOT_RESOURCES: usize = 32 * 1024 * 1024;

fn check_resources(resources: &BTreeMap<String, Vec<u8>>) -> Result<(), String> {
    if resources.len() > 2048
        || resources.keys().any(|id| id.is_empty() || id.len() > 1024)
        || resources.values().map(Vec::len).sum::<usize>() > MAX_SNAPSHOT_RESOURCES
    {
        return Err("The shared snapshot resource limit was exceeded.".to_owned());
    }
    Ok(())
}

pub(crate) fn read_snapshot_package(bytes: &[u8]) -> Result<Option<SnapshotPackage>, String> {
    let start = bytes
        .iter()
        .position(|b| !b.is_ascii_whitespace())
        .unwrap_or(bytes.len());
    if !bytes[start..].starts_with(b"{\"collabSnapshotVersion\":") {
        return Ok(None);
    }
    if bytes.len() > MAX_SNAPSHOT_BYTES {
        return Err("The shared snapshot exceeds 64 MiB.".to_owned());
    }
    let package: SnapshotPackage = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    if package.collab_snapshot_version != 1 {
        return Err("Unsupported shared snapshot version.".to_owned());
    }
    check_resources(&package.resources)?;
    Ok(Some(package))
}
