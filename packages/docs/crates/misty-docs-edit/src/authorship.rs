// SPDX-License-Identifier: Apache-2.0

//! Who wrote a comment or a tracked change, decided by the order and not by the sender —
//!
//!
//! # Why this is a function every replica runs, and not a check anybody refuses on
//!
//! A comment travels inside [`Operation::UpdateReviewState`], whose `comments` field replaces
//! the **whole** map, and the relay holds no document, so the relay cannot tell a new
//! comment from an old one and cannot check an author field. A replica that *refused* a forged
//! author would be one ordered revision short of everybody else, which is the divergence
//! `docs/169` records for `IdCollision`. So nothing is refused. The relay attaches the author it
//! verified to the arrival (`Arrival.author`), and every replica runs [`conform`], a
//! deterministic function of the document **before** the operation, the operation and that
//! stamp. Same ordered input, same output, so convergence is kept; a forged author never
//! reaches another screen or a saved file.
//!
//! # The rule
//!
//! For every **mark** an operation carries (a tracked insertion or deletion, a move range, a
//! tracked run-format change, a tracked paragraph mark or paragraph-format change) and every
//! **comment** in a replacement comments map:
//!
//! 1. **Held** — the document already has it (same node, same comment id): it keeps the
//!    author the document holds. An operation that rewrites somebody else's authorship has
//!    that part restored and the rest still applies.
//! 2. **Introduced by the sender** — not held, and its identity was minted in the sender's
//!    own id space (`IdSpace`): it takes the stamp's name (and, for a comment, its
//!    initials). This is the case a forger reaches, and the case a paste reaches: a pasted
//!    tracked change is minted fresh by the paster, so **it takes the paster's name**. That
//!    differs from Word, where a pasted tracked change keeps its original author; it is the
//!    owner's decision until `152` §10 Q2's subtree walk exists.
//! 3. **Restored** — not held, and minted in some *other* space: it is an undo or redo putting
//!    back a mark somebody else made, and it keeps the author it carries. Without this rule an
//!    undo of "accept" would hand the restored suggestion to whoever pressed undo.
//!
//! **The agent principal.** An introduced item may instead
//! carry [`agent_author`] of the stamp's name, "Misty AI on behalf of Ada Lovelace", and then
//! keeps it: the assistant a participant ran wrote it. The principal is DERIVED from the
//! attested stamp, never stated by the sender, so a participant can attribute work to their
//! own assistant and to nobody else's: "Misty AI on behalf of Bob Stone" from Ada's
//! connection is restamped to "Ada Lovelace" like any other forgery. The agent label is one
//! fixed name, [`AGENT_NAME`], not a free prefix, so "Bob Stone on behalf of Ada Lovelace" is
//! not a principal either. Every replica runs the same check on the same stamp, so the agent
//! author converges as the person's name does.
//!
//! The date of an introduced item is kept as authored: it is display data, Word lets it be
//! anything, and a relay clock would be one more value to trust.
//!
//! # What this does not see, stated rather than claimed away
//!
//! - **A forger minting in another participant's space** reaches rule 3 and keeps the author
//!   it wrote. Telling that apart from a genuine undo needs the history of who minted what,
//!   which no replica keeps. The id-space rule closes the cheap forgery — a new comment or a
//!   new suggestion in one's own space under somebody else's name — which is the one an honest
//!   client's code path could be bent into.
//! - **Table row and cell marks** (`w:trPr`/`w:tcPr` insertions and deletions) are carried
//!   unconformed. No editor command authors one today.
//! - **Block stories inside an inline** (a text box, a group) are separate paragraphs with their
//!   own `UpdateReviewState`, and are not descended into from their anchor's paragraph.
//!
//! # Complexity
//!
//! O(the inlines of the paragraphs the operation names) plus one paragraph lookup per named
//! paragraph, and O(comments in the replacement map × log comments). Never a walk of the
//! document: the operations that carry review state already carry only touched paragraphs.

use misty_docs_model::v1::Document;

/// Initials derived from a display name: the first character of up to its first two
/// whitespace-separated words, upper-cased ("Ada Lovelace" → "AL").
///
/// One derivation, used by the editor's own active author and by [`conform`], so an honest
/// replica's optimistic comment and everybody else's conformed copy carry the same initials.
#[must_use]
pub fn derive_initials(name: &str) -> String {
    name.split_whitespace()
        .filter(|part| !part.is_empty())
        .take(2)
        .filter_map(|part| part.chars().next())
        .flat_map(char::to_uppercase)
        .collect()
}

#[cfg(test)]
#[path = "authorship_tests.rs"]
mod tests;
