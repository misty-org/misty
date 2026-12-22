// SPDX-License-Identifier: Apache-2.0

//! The collaboration wire vocabulary: pure data, no transport, no clock, no I/O.
//!
//! # Why this lives in the engine crate
//!
//! Both ends of a session compile from this module. The browser is this crate through
//! WASM; a relay is a separate workspace member that links it. Nothing here opens a
//! socket, reads a clock or allocates identity — the two facts an engine must not invent
//! are *who you are* and *what time it is*, and both arrive from outside.
//!
//! The sibling engine (`misty-sheets`, `misty_sheets_transaction::protocol`) proves this
//! factoring: no separate client crate, no transport in the core, and a CI rule that
//! nothing under `crates/` may depend on the server. Doc 152 §3 records why we adopt it
//! rather than building a `misty-docs-collab`.
//!
//! # What is deliberately absent
//!
//! Doc 152 §9's list, **kept current rather than left as it was written**. The byte codec
//! (ADR-057), the relay binary, durability (ADR-058) and presence have all landed since, so
//! this paragraph used to say `misty-docs-edit` carries no `serde` dependency — it does, and
//! these types are an encoding now. What is still absent is collaborative undo, and the
//! anchor mapping a typed remote caret waits on (`107` P-4).
//!
//! # The version rule
//!
//! [`PROTOCOL_VERSION`] is checked for **equality** before anything else happens, and a
//! mismatch is [`ServerMessage::Stopped`], never [`ServerMessage::Refused`]: a client that
//! treats a version mismatch as retryable loops for ever.
//!
//! Bump it only when an old and a new peer would read the *same message differently*. An
//! added optional field is not a bump — an old peer skips it and a new peer reading its
//! absence concludes what the sender meant. A new **enum variant** is a hard break, because
//! a tagged enum with an unknown tag does not deserialize at all.

use serde::{Deserialize, Serialize};

/// A participant's identity within one document session.
///
/// **Assigned by the server, never invented by the engine** — the same reason nothing here
/// reads a clock. It is a per-relay, per-document counter and that is all it promises, so a
/// clustered relay must carry its node alongside it; two nodes serving one document would
/// otherwise both believe an edit was theirs.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
pub struct ClientId(u64);

impl ClientId {
    /// Wraps a server-assigned participant number.
    #[must_use]
    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    /// The numeric participant number.
    #[must_use]
    pub const fn get(self) -> u64 {
        self.0
    }
}

/// The server's ordered position in one document's history.
///
/// **Deliberately not [`RevisionId`](crate::RevisionId).** That type is the *local* log's
/// revision — "monotonic session-local", as its own doc comment says — and the two count
/// different things: a remote chunk of five operations becomes one local commit and one
/// local revision, while the server has ordered five. Conflating them is how a client
/// concludes it is up to date while five operations are still owed to it.
///
/// A client only ever names an absolute `Revision` in [`Base::Revision`], and only from a
/// value the server just handed it. Doc 152 §5.2.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
pub struct Revision(u64);

impl Revision {
    /// Wraps an ordered position.
    #[must_use]
    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    /// The numeric position.
    #[must_use]
    pub const fn get(self) -> u64 {
        self.0
    }

    /// The next position, or `None` when the counter is exhausted.
    #[must_use]
    pub const fn next(self) -> Option<Self> {
        match self.0.checked_add(1) {
            Some(value) => Some(Self(value)),
            None => None,
        }
    }
}

/// One client's chunk counter, counted from one.
///
/// `(client, seq)` is the **idempotency key**: a resumed client resends its outstanding
/// chunks with their original sequence numbers and the server answers
/// [`Outcome::Duplicate`] for anything already ordered. Restarting the counter would let a
/// new chunk collide with an old number and be discarded as a duplicate — silently.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
pub struct Seq(u64);

impl Seq {
    /// Wraps a chunk number.
    #[must_use]
    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    /// The numeric chunk number.
    #[must_use]
    pub const fn get(self) -> u64 {
        self.0
    }
}

/// The most bytes a [`Profile`] may take, encoded (`docs/175` §4.4).
///
/// A name of at most 255 bytes, initials, a colour and an avatar URL of at most 1,024 bytes fit
/// with room to spare. A profile is fanned out to every participant on every join, so the bound
/// is what keeps a room's `Welcome` below 256 KiB at [`MAX_PARTICIPANTS`](crate::presence::MAX_PARTICIPANTS).
pub const MAX_PROFILE_BYTES: usize = 2 * 1024;
/// The longest [`Profile::id`], in bytes.
pub const MAX_PROFILE_ID_BYTES: usize = 128;
/// The longest [`Profile::name`], in bytes — the `w:author` bound the model already enforces.
pub const MAX_PROFILE_NAME_BYTES: usize = 255;
/// The most extended grapheme clusters [`Profile::initials`] may hold.
pub const MAX_PROFILE_INITIALS: usize = 8;
/// The longest [`Profile::avatar_url`], in bytes.
pub const MAX_AVATAR_URL_BYTES: usize = 1024;

/// What a participant looks like to everyone else: the wire subset of the host identity
/// (`docs/175` §3, §4.1).
///
/// # Who may say it
///
/// In a room that requires a grant, **only the grant**: the relay takes the profile out of the
/// token it verified and ignores whatever the client sent. In an open room the client may
/// *claim* one, and the relay fans it out marked unverified, with the colour and the avatar
/// dropped ([`Profile::claimed`]), so a claimant cannot borrow somebody else's colour or aim a
/// tracking pixel at every other participant.
///
/// # What it never carries
///
/// The host's `persist` pair (`people.xml`'s provider and user id). That is file data and
/// stays in the participant's own editor; nobody on the wire needs it (`docs/175` §8.2).
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Profile {
    /// The host's opaque, pseudonymous id for the person: never shown, never an e-mail address.
    pub id: String,
    /// The display name, exactly as the host gave it.
    pub name: String,
    /// Initials for a comment and an avatar chip. Absent means "derive from the name".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub initials: Option<String>,
    /// `#rrggbb`. Honoured only when attested.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    /// `https:` or a small `data:image/…` URL. Never fetched without the mount's consent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avatar_url: Option<String>,
}

/// Which [`Profile`] field broke its bound — named, because a bound is a refusal and not a
/// truncation, and the host fixes the field it is told about (`identity-invalid`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProfileField {
    /// [`Profile::id`].
    Id,
    /// [`Profile::name`].
    Name,
    /// [`Profile::initials`].
    Initials,
    /// [`Profile::color`].
    Color,
    /// [`Profile::avatar_url`].
    AvatarUrl,
    /// The whole profile, over [`MAX_PROFILE_BYTES`].
    Size,
}

impl ProfileField {
    /// The field's name as the host contract spells it.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Id => "id",
            Self::Name => "name",
            Self::Initials => "initials",
            Self::Color => "color",
            Self::AvatarUrl => "avatar.url",
            Self::Size => "identity",
        }
    }
}

impl Profile {
    /// A profile with only the two required fields.
    #[must_use]
    pub fn new(id: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            initials: None,
            color: None,
            avatar_url: None,
        }
    }

    /// Checks every bound in `docs/175` §3 and §4.4.
    ///
    /// # Errors
    ///
    /// The first field out of bounds. O(the profile's bytes).
    pub fn check(&self) -> Result<(), ProfileField> {
        if self.id.is_empty() || self.id.len() > MAX_PROFILE_ID_BYTES {
            return Err(ProfileField::Id);
        }
        if self.name.trim().is_empty() || self.name.len() > MAX_PROFILE_NAME_BYTES {
            return Err(ProfileField::Name);
        }
        if let Some(initials) = &self.initials {
            let count =
                unicode_segmentation::UnicodeSegmentation::graphemes(initials.as_str(), true)
                    .count();
            if initials.trim().is_empty() || count > MAX_PROFILE_INITIALS {
                return Err(ProfileField::Initials);
            }
        }
        if let Some(color) = &self.color {
            let hex = color.strip_prefix('#').unwrap_or("");
            if hex.len() != 6 || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
                return Err(ProfileField::Color);
            }
        }
        if let Some(url) = &self.avatar_url
            && !avatar_url_allowed(url)
        {
            return Err(ProfileField::AvatarUrl);
        }
        // The fields are each bounded above; the sum is checked too, so a future field cannot
        // quietly lift the whole past what a `Welcome` was sized for.
        let encoded = self.id.len()
            + self.name.len()
            + self.initials.as_ref().map_or(0, String::len)
            + self.color.as_ref().map_or(0, String::len)
            + self.avatar_url.as_ref().map_or(0, String::len);
        if encoded > MAX_PROFILE_BYTES {
            return Err(ProfileField::Size);
        }
        Ok(())
    }

    /// The initials to write on a comment: the given ones, else derived from the name exactly
    /// as the editor's own active author derives them, so an honest replica and a conforming
    /// one agree byte for byte.
    #[must_use]
    pub fn initials_or_derived(&self) -> String {
        self.initials
            .as_deref()
            .map(str::trim)
            .filter(|initials| !initials.is_empty())
            .map_or_else(
                || misty_docs_edit::authorship::derive_initials(&self.name),
                str::to_owned,
            )
    }
}

/// `https:` of at most [`MAX_AVATAR_URL_BYTES`], with no credentials in it; or a
/// `data:image/{png,jpeg,webp}` URL of at most the same length, which fetches nothing.
fn avatar_url_allowed(url: &str) -> bool {
    if url.len() > MAX_AVATAR_URL_BYTES || url.chars().any(char::is_whitespace) {
        return false;
    }
    if let Some(rest) = url.strip_prefix("https://") {
        let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
        return !authority.is_empty() && !authority.contains('@');
    }
    ["data:image/png", "data:image/jpeg", "data:image/webp"]
        .iter()
        .any(|prefix| {
            url.strip_prefix(prefix)
                .is_some_and(|rest| rest.starts_with(';') || rest.starts_with(','))
        })
}

/// One participant present in a room, as everybody in it is told (`docs/175` §4.3).
///
/// **Who is present is not policy**, so unlike [`Member`] this goes to everyone.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Participant {
    /// The relay's participant number.
    pub client: ClientId,
    /// What they look like, when anybody said. `None` is a participant nobody named, who is
    /// shown as "Participant N" — the honest label, not a defect (`docs/175` §10).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<Profile>,
    /// Whether the host vouched for the profile through a verified grant. `false` is a claim,
    /// shown marked unverified.
    pub attested: bool,
}

/// Why something was refused.
///
/// **Three of these ask the user for opposite things and must not be collapsed.**
/// [`Refusal::Malformed`] means *do not send that again*; [`Refusal::CannotMerge`] means
/// *that one action did not take*; [`Refusal::NotSaving`] means *the document is not being
/// saved, copy your work out*. The sibling engine answered an unparseable message with
/// `CannotMerge` — naming the transform, the one part that was working — and lost a live
/// debugging session to it.
#[derive(Deserialize, Serialize, Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum Refusal {
    /// The two ends do not speak the same protocol. Always terminal.
    ProtocolVersion {
        /// What the server speaks.
        server: u32,
        /// What the client said it speaks.
        client: u32,
    },
    /// The session is not authorised. Deliberately undetailed: detail is useful to an
    /// operator in a log and useful to an attacker in a response.
    NotAuthorised,
    /// This participant may read but not write.
    ReadOnlyAccess,
    /// The ordered session cannot persist work. **Copy it out.**
    NotSaving,
    /// The client is behind the retained history and cannot be caught up by replay. It
    /// needs a fresh snapshot; pending work must be preserved and safely replayed or retained.
    TooFarBehind {
        /// The oldest position replay can still start from.
        oldest: Revision,
        /// Where the document is now.
        current: Revision,
    },
    /// The submission was written against a position the document has moved past. Rebase
    /// it and resubmit with the same `seq`; nothing is lost.
    StaleBase {
        /// Where the document actually is.
        current: Revision,
    },
    /// No transform exists for a pair that met. **That one action did not take.**
    CannotMerge,
    /// An operation introduces an identity the receiver already holds, so applying it would
    /// overwrite a node somebody else minted. See [`IdSpace`](crate::wire::IdSpace).
    IdCollision,
    /// The message could not be read. **Do not send it again.**
    Malformed,
    /// The room already holds as many participants as it admits —
    /// [`MAX_PARTICIPANTS`](crate::presence::MAX_PARTICIPANTS).
    ///
    /// Terminal for *this* connection and deliberately **not** retryable on it: a client that
    /// resent the same `Join` down the same socket would spin. A room's occupancy is a property
    /// of a moment, though, so a later connection may be admitted — and that is a new session
    /// rather than a retry of this one, which is why the distinction lives in
    /// [`Refusal::is_retryable`] rather than in prose a client has to read.
    ///
    /// Separate from [`Refusal::NotAuthorised`] because the two send a reader to different
    /// places: one is about who they are and the other about how busy the room is, and only one
    /// of them is worth waiting out. Checked **after** the grant, so a caller with no grant
    /// cannot use the refusal to measure how full a room it was never admitted to is.
    RoomFull {
        /// How many participants the room admits. Returned rather than left to the client's
        /// own copy of the constant, because the two ends are separately versioned and a
        /// ceiling the client guessed is a ceiling it can report wrongly.
        limit: usize,
    },
    /// A [`ClientMessage::SetAccess`] was refused.
    ///
    /// **Deliberately undetailed**, carrying none of
    /// `misty_docs_edit::access::AccessChangeRefusal`'s five distinctions, and for that enum's own
    /// reason: what an attacker would be enumerating here is a *ceiling*, one request at a time.
    /// It is the same choice `misty_docs_relay::GrantRefusal` already makes, and it costs a reader
    /// nothing because every one of the five is unreachable from an honest chrome — a participant
    /// who may not manage access is not offered the surface, the surface omits the reader's own
    /// row, and it offers no role outside the ceiling the relay told it about.
    ///
    /// **Not terminal and not retryable.** Not terminal because the session is otherwise fine and
    /// dropping a co-editing connection over a refused administrative request would cost the
    /// reader their unsent work. Not retryable because nothing about resending it would change the
    /// answer — which is exactly the distinction [`Refusal::is_retryable`] exists to carry.
    AccessChangeRefused,
}

impl Refusal {
    /// The stable `ODC-7xxx` code for this refusal — the register is `docs/20`.
    ///
    /// Codes are never recycled and their meaning never changes, so this mapping is a
    /// contract and not a formatting choice.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::CannotMerge => "ODC-7001",
            Self::ProtocolVersion { .. } => "ODC-7002",
            Self::NotAuthorised => "ODC-7003",
            Self::ReadOnlyAccess => "ODC-7004",
            Self::NotSaving => "ODC-7005",
            Self::TooFarBehind { .. } => "ODC-7006",
            Self::Malformed => "ODC-7007",
            Self::IdCollision => "ODC-7008",
            Self::StaleBase { .. } => "ODC-7009",
            Self::RoomFull { .. } => "ODC-7010",
            Self::AccessChangeRefused => "ODC-7011",
        }
    }
}
