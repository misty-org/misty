// SPDX-License-Identifier: Apache-2.0

//! An operation on the wire, and the identity discipline that keeps two replicas from
//! minting the same id for two different nodes.
//!
//! # The hazard, measured rather than assumed
//!
//! The sibling engine records this as its ADR-025: *an interned id is replica-local; the
//! value crosses the wire, the id never does.* A `StringId(3)` means **the sender's** third
//! string, so the receiver must be handed the value and re-intern it locally. They found it
//! as a production defect three separate times.
//!
//! Our shape is different, and the difference was verified before this module was written:
//!
//! 1. **Our operations already carry their values.** `SetStyleDefinition` carries the whole
//!    `Style` beside the `StyleId`, `CreateBookmark` carries the name, `InsertNote` carries
//!    the note's blocks, `InsertFieldRange` carries the definition. There is no operation
//!    in the set of 55 that names a definition it does not either carry or that the total
//!    order guarantees already exists. So there is **no side table to add to the wire op**,
//!    and adding one would be redundant bytes.
//! 2. **`v1::intern` is not an id table.** It is `Shared<T>` — an `Arc` flyweight that
//!    "serializes exactly as `T` does". It puts no id on the wire at all, so it carries
//!    none of this hazard.
//! 3. **The hazard we do have is worse, and it is at the mint.** Every one of `StyleId`,
//!    `BookmarkId`, `FieldRangeId`, `NoteId`, `SectionId`, `HeaderFooterId`, `CommentId`,
//!    `MediaId` and the numbering ids is a newtype over [`NodeId`], which is
//!    `(namespace: u64, counter: u64)`. The live editor derives that namespace **from the
//!    document** — `(document.id() >> 64) ^ 0xED17_ED17_ED17_ED17` — and starts its counter
//!    at one. Two replicas of one document therefore mint **identical ids for different
//!    nodes**, from the first edit. That is not an id that means something else on the
//!    receiver; it is two nodes with one name.
//!
//! # The rule, and why it needs no wire field
//!
//! **An introduction needs a private space; a reference needs the order.**
//!
//! - *Introductions* — the ids an operation mints — must come from a space nobody else
//!   mints in. [`space_of`] derives one per participant from the document's own space and
//!   the server-assigned [`ClientId`], and it is **injective in the client id**, so two
//!   participants can never collide. It is derived rather than carried, so a receiver
//!   computes the sender's space from the [`Arrival`](crate::protocol::Arrival)'s `client`
//!   field and nothing has to be trusted.
//! - *References* — the ids an operation names but did not mint — are safe because the
//!   session is **totally ordered** and everybody starts from one snapshot: the operation
//!   that created a definition is ordered before any operation that names it.
//!
//! [`WireOperation::localise`] enforces the first half and is the choke point for it.
//!
//! # The standing rule for the next interned table
//!
//! Any new definition table added to `v1::Definitions` must, in the same change:
//!
//! 1. have the operation that creates an entry **carry the value**, not just the key;
//! 2. mint its key through the session's [`IdSpace`], never through a document-derived one;
//! 3. add its variant to `WireOperation::introduces` — which is an exhaustive match, so
//!    this one is a compile error rather than a review comment;
//! 4. add its table to [`Table`] and to `localise`'s collision check;
//! 5. arrive with **a test in which the receiver already holds a different entry at that
//!    id**. An id that lines up by accident proves nothing, and a test that merely round
//!    trips a value proves less.

use misty_docs_model::v1::Document;

/// The namespace partition that keeps two replicas from minting the same id.
///
/// **It lives in `misty-docs-model`, not here.** Identity is a property of the model, and
/// the live editor has to mint in a partitioned space whether or not it is in a session —
/// so putting the partition in this crate would have made single-user editing depend on the
/// collaboration modules, which `the_live_editor_has_no_collaboration_dependency` forbids
/// for good reason. Re-exported so `wire::IdSpace` keeps resolving.
///
/// In a session the participant's space is [`IdSpace::participant`] applied to the
/// relay-assigned [`ClientId`]; with no session it is [`IdSpace::local`], a space
/// `IdSpace::participant` never returns.
///
/// **Why not re-map on receipt**, which is what the sibling does for an interned value: the
/// id *is* the identity here, so re-mapping would leave the two replicas disagreeing about
/// the name of the same logical node, and a snapshot could never be compared byte for byte
/// across replicas. Doc 150 §9.3 named that as the blocker for persisted collaboration;
/// re-mapping would make it permanent.
pub use misty_docs_model::IdSpace;
