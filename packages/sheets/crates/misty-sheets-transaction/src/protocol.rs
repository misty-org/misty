//! What a client and a server say to each other.
//!
//! Plain data, in the engine rather than in the server crate, because **both
//! ends speak it** — the browser client is compiled to WebAssembly from these
//! same crates, and a protocol defined only on the server is a protocol the
//! client has to reimplement and keep in step by hand.
//!
//! There is no transport here. These are the messages; carrying them is
//! somebody else's job, and deliberately so — a WebSocket, a long poll and a
//! test harness passing values between two structs should all be moving the
//! same things.
//!
//! # Versioning
//!
//! [`PROTOCOL_VERSION`] is sent on the first message and checked before
//! anything else. Two peers that disagree stop immediately with
//! [`Refusal::ProtocolVersion`] rather than proceeding until a field is missing
//! and something more confusing goes wrong. It is separate from the model's
//! schema version: a document format can change without the conversation
//! changing, and the reverse.

use serde::{Deserialize, Serialize};

use crate::session::{ClientId, Submission};
use crate::wire::WireOperation;

/// The conversation's version. Bumped when a message changes shape.
///
/// 2 added [`Resume`] and [`ServerMessage::Resumed`]
/// ([ADR-015](../../../docs/61-COLLABORATION-RESUME.md)). 3 added
/// [`ClientMessage::Ping`] and [`ServerMessage::Pong`]. 4 added
/// [`ServerMessage::Opening`]. 5 made [`ServerMessage::Ack`] cumulative and
/// `Submission`'s base a [`Base`](crate::session::Base)
/// ([ADR-016](../../../docs/62-COLLABORATION-PIPELINING.md)).
///
/// **[`Draft`] did not move it, and that is a claim rather than an oversight.**
/// The rule in [62](../../../docs/62-COLLABORATION-PIPELINING.md) is to bump
/// when an old and a new peer would interpret the same message *differently*.
/// `editing` is an optional field on a message neither side reads with
/// `deny_unknown_fields`: an old peer skips it and reads the rest exactly as
/// before, and a new peer reading a message without it concludes "not typing",
/// which is what the sender means. Nobody is misled, so nobody is refused —
/// which matters, because a bump costs every unupgraded tab its session, and
/// spending that to add a cursor decoration would be the wrong trade. Verified,
/// both directions, by `a_peer_that_has_never_heard_of_drafts_still_reads_a_message_carrying_one`.
///
/// **8 is a chart change, and that is not a contradiction of the paragraph
/// above** (`CHT-07`). `Draft` did not move it because an old peer skipping an
/// optional field still reads the message the sender meant. Charts are the
/// other case: `SheetMetadata` field 19 `CHARTS` is a **whole-vector replace**,
/// so an old client that cannot see `grouping` does not merely ignore it — it
/// **writes the vector back without it on its next submit**, and the sender's
/// stacked chart becomes clustered for everyone. That is the *quiet* break 62's
/// rule is about: the two peers interpret the same message differently, and the
/// one that loses says nothing. `COL-54`'s new enum variant was the loud kind,
/// and loud is better. So the version moves for a change that does not look
/// like a wire change at all, which is exactly when this rule earns its keep.
///
/// **9 is a defined-name change** (`COL-65`, with `XL-FEAT-124`'s attributes
/// under the same bump). `DefinedName` gained `comment` and then the rest of
/// `<definedName>`'s attributes, and it is `deny_unknown_fields` — deliberately,
/// because `SetDefinedNames` is a whole-list replace, so a peer that skipped
/// the field would write the list back without it and erase the comment or the
/// `hidden` flag for everyone (the `CHT-07` quiet break). Kept loud, a
/// protocol-8 peer refused the *whole batch* — but only on the first edit to a
/// commented name, mid-session with work in flight. Moving the version moves
/// that refusal to the handshake. Pinned by
/// `a_new_defined_name_field_is_a_protocol_change`.
///
/// **10 is the macro library** (`MACRO-02`). `Operation` gained `SetMacros`,
/// a tag a protocol-9 peer cannot read, so its whole batch would fail to parse
/// on the first macro edit — the loud break, moved to the handshake. The
/// library is `deny_unknown_fields` and a whole-list replace, so its key set is
/// pinned by `a_macro_library_on_the_wire_is_a_protocol_change` exactly as the
/// defined name's is.
///
/// **11 is `#BUSY!`** (`MACRO-04`). `ErrorValue` gained `Busy`, the value of a
/// custom function whose answer has not arrived. A cell's value crosses the
/// wire in `SetValue` (a paste of values copies what a cell shows), so a
/// protocol-10 peer would refuse the whole batch on the first one. Pinned by
/// `a_new_error_value_is_a_protocol_change`.
///
/// **12 is the formula grammar** (`XL-FEAT-014`, `XL-FEAT-017`). A formula
/// crosses the wire *as its tree* (`WireOperation::formulas`), and `Expr`
/// gained `array` (an array constant, `{1,2;3,4}`) and `reference3d`
/// (`Sheet1:Sheet3!A1`). A protocol-11 peer cannot read either tag, so its
/// whole batch would fail to parse on the first such formula — the loud break,
/// moved to the handshake. Whole-row references and `A1#`/`@` did not need it:
/// the first was already a `StoredRef` shape and the second are function
/// calls. Pinned by `a_new_formula_variant_is_a_protocol_change`.
///
/// **13 is Insert/Delete Cells** (`XL-UX-173`). `Operation` gained
/// `ShiftCells`, so that a block shift rewrites references the way a
/// whole-line insert does and every replica rewrites them identically. A
/// protocol-12 peer cannot read the tag and would refuse the whole batch on
/// the first one — the loud break, moved to the handshake.
pub const PROTOCOL_VERSION: u32 = 13;

/// What somebody is typing, before they have decided to keep it.
///
/// **Presence, not an operation** — the line ADR-011 draws, and the reason this
/// type is here rather than in the op set. A half-typed cell has no inverse,
/// nothing depends on its history, and losing it costs nothing; putting it on
/// the operation wire would mean transforming it, ordering it, keeping it in
/// the applied log and offering to undo it, all for a string that will be
/// replaced by the next keystroke.
///
/// # Why the text travels, and not merely the cell
///
/// The cheaper design broadcasts only *where* somebody is editing, and peers
/// show "Ada is in B4". It is a real feature and it answers "am I about to
/// collide with somebody" — but it does not answer what was actually asked for,
/// which was to see the value appear while it is being typed. Watching a
/// colleague fill a column is the thing people mean by co-editing a
/// spreadsheet; being told they are busy in a cell is a lock indicator.
///
/// It costs a throttled message per keystroke instead of one per cell, which is
/// the same order as the selection presence already being sent while somebody
/// drags. And it means half-typed, possibly-abandoned text is visible to
/// others, which is a *product* decision made deliberately: it is what every
/// spreadsheet a user has met does, and a draft that vanishes on Escape is
/// exactly as ephemeral as the presence entry carrying it.
///
/// Two consequences fall out and are handled where they arise: the text is
/// bounded here, and it is untrusted everywhere it is displayed (SEC-001 — the
/// editor draws it onto the canvas and never into markup).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Draft {
    /// The cell being typed into, as `[row, col]`, on the sheet the presence
    /// message names.
    ///
    /// Carried rather than inferred from the selection: while a formula is
    /// being written the selection wanders off to pick references, and the
    /// draft belongs to the cell the edit started in.
    pub at: [u32; 2],
    /// What has been typed so far, bounded by [`Self::MAX_TEXT`].
    pub text: String,
}

impl Draft {
    /// The most text a draft carries, in characters.
    ///
    /// A cell holds far more than this — the point is that a *preview* does
    /// not need to. Past a couple of hundred characters nothing is legible in a
    /// peer's cell anyway, while the message is sent again on every keystroke
    /// by a party nobody is obliged to trust.
    pub const MAX_TEXT: usize = 256;

    /// A draft of `text` at `row`, `col`, bounded.
    ///
    /// The only constructor, so there is no way to build one that is too long
    /// and then forget to check it.
    #[must_use]
    pub fn new(row: u32, col: u32, text: impl Into<String>) -> Self {
        Self {
            at: [row, col],
            text: text.into(),
        }
        .bounded()
    }

    /// The same draft, with over-long text cut back to [`Self::MAX_TEXT`].
    ///
    /// Applied again wherever one arrives from the network: a peer that does
    /// not bound its own is not a peer that gets to decide how much memory the
    /// roster spends, or how much text everybody else's grid has to draw.
    ///
    /// Cut on a **character** boundary. `String::truncate` panics mid-codepoint,
    /// so a byte-counted bound is a crash triggerable by typing an accent.
    #[must_use]
    pub fn bounded(mut self) -> Self {
        if let Some((end, _)) = self.text.char_indices().nth(Self::MAX_TEXT) {
            self.text.truncate(end);
        }
        self
    }
}

/// What a participant may do, as it travels on the wire.
///
/// Mirrors the server's own `Access`, and the two are kept in step by a `From`
/// implementation written as an **exhaustive match**: adding a variant to
/// either without deciding its counterpart will not compile. A duplicated enum
/// that can silently disagree is a shape this codebase has been bitten by.
///
/// Ordered `View < Comment < Edit`, which is what lets "reduce, never raise" be
/// expressed as a minimum rather than as a table somebody has to keep right.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WireAccess {
    /// Read only.
    View,
    /// Read, and attach comments.
    Comment,
    /// Change it.
    Edit,
}

/// Client to server.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum ClientMessage {
    /// Reduce what another participant may do, for the life of this session.
    ///
    /// Only an **owner** — the token's `owner` claim — is obeyed; anyone else
    /// is refused. And it may only ever *reduce* what that participant's own
    /// token grants: the server takes the minimum of the two, so a compromised
    /// or buggy client cannot promote itself and the token stays the ceiling.
    /// Granting more access means minting a token, which is the existing path
    /// and involves the system of record (docs/72).
    ///
    /// Ephemeral by design. It lives as long as the document is resident; a
    /// document evicted for idleness comes back with the token's own
    /// permissions. Durable policy belongs to the host — ADR-012 is explicit
    /// that the server holds no per-document state — and the alternative is a
    /// collaboration server that has quietly become a permissions database
    /// with no backup, no audit and no owner.
    SetAccess {
        /// Whose access to reduce.
        client: ClientId,
        /// What they may do from now on.
        access: WireAccess,
    },
    /// The opening message. Nothing else is accepted before it.
    Join {
        /// The protocol the client speaks.
        protocol: u32,
        /// The host-signed token: who, which document, what permission, and
        /// where the server may fetch and send back. The server holds no
        /// per-document state, so the token is the whole contract.
        token: String,
        /// Set when this is a reconnect rather than a first join.
        ///
        /// Optional so a client that never disconnected, and a host that has
        /// not implemented resumption, both still work — they simply always
        /// start afresh, which is what happened before ADR-015.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        resume: Option<Resume>,
    },
    /// A chunk of the client's own edits.
    ///
    /// One in flight at a time — the server does not require it, but a client
    /// that ignores the rule makes its own bookkeeping wrong, not the
    /// server's.
    Submit(Submission),
    /// Still here. Presence entries expire on silence, so this is what keeps
    /// one alive.
    ///
    /// Distinct from [`Ping`](Self::Ping), which they are easily confused with.
    /// A heartbeat is about **this participant** — it keeps a cursor on other
    /// people's screens while its user reads rather than types — and expects no
    /// answer. A ping is about **the connection**, and its whole purpose is the
    /// answer.
    Heartbeat,
    /// Is this connection still alive?
    ///
    /// The client's own liveness check, and the only one it has. The server
    /// already pings at the WebSocket level and a browser answers those without
    /// the page being told, which detects a dead client — and leaves the
    /// opposite case entirely uncovered.
    ///
    /// That case is not exotic. A **half-open** connection — a laptop that
    /// slept, a network that vanished, a load balancer that dropped the flow
    /// without a FIN — looks perfectly open to the browser holding it, for as
    /// long as the operating system takes to give up on the socket, which is
    /// measured in minutes. For all of those minutes the editor works, accepts
    /// typing, and sends into nothing. Nothing else notices: not the socket,
    /// not the heartbeat, not the flush, which cannot tell a message that was
    /// delivered from one that was written to a socket nobody is reading.
    ///
    /// So the client asks, and starts a clock. Silence past the deadline is the
    /// signal to reconnect — which, since ADR-015, costs nothing and loses
    /// nothing.
    Ping {
        /// Matched by the answer.
        ///
        /// Without it a late pong for an earlier ping satisfies the current
        /// one, and a connection that is dying slowly reads as healthy — which
        /// is precisely the connection this exists to catch.
        nonce: u64,
    },
    /// Where this participant is looking.
    ///
    /// Not an edit and never transformed: it is ephemeral, nothing depends on
    /// its history, and losing it costs nothing.
    Presence {
        /// The sheet being viewed.
        sheet: usize,
        /// The selected range, as `[r0, c0, r1, c1]`.
        selection: [u32; 4],
        /// What this participant is typing, if anything.
        ///
        /// Optional in the wire sense and in the human one. Absent means "not
        /// editing", which is also what a client too old to know about drafts
        /// says by omission — and it is how an **abandoned** edit is cleared:
        /// each participant owns exactly one presence entry that is overwritten
        /// wholesale, so a message with no draft in it leaves no ghost behind
        /// for anybody to have to remember to remove.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        editing: Option<Draft>,
    },
    /// Leaving deliberately, rather than by disconnecting.
    Leave,
}

/// A reconnecting client's claim to be who it was.
///
/// Not a credential. The token authorises; this only says *which participant*
/// of that user's this connection continues, so the server can hand back the
/// same [`ClientId`] and its duplicate suppression keeps working across the
/// gap. The server checks the recorded user matches the token's before honouring
/// it, which is what keeps a guessed key from being worth guessing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Resume {
    /// The client's own opaque key, stable for the life of one editor.
    pub key: String,
    /// The revision it last saw, which is where its catch-up starts.
    pub revision: u64,
}

#[cfg(test)]
mod tests {
    use misty_sheets_model::{Cell, CellRef, CellValue, Id, Sheet, SheetId, Workbook};

    use super::*;
    use crate::Operation;
    use crate::session::Base;

    fn workbook() -> Workbook {
        let mut wb = Workbook::new(Id::from_parts(1, 1));
        wb.sheets
            .push(Sheet::new(SheetId(Id::from_parts(1, 2)), "S"));
        wb
    }

    fn round_trip<T>(value: &T) -> T
    where
        T: Serialize + for<'de> Deserialize<'de>,
    {
        let json = serde_json::to_string(value).expect("serializes");
        serde_json::from_str(&json).expect("deserializes")
    }

    #[test]
    fn a_submission_survives_the_wire_with_its_formula() {
        let mut wb = workbook();
        let handle = wb.store_formula(misty_sheets_formula::parse("1+2").unwrap());
        let mut cell = Cell::value(CellValue::Number(3.0));
        cell.formula = Some(handle);

        let submission = Submission {
            client: ClientId(7),
            seq: 3,
            base: Base::Revision(12),
            ops: vec![WireOperation::of(
                Operation::SetCell {
                    sheet: 0,
                    at: CellRef::new(1, 1),
                    cell: Some(cell),
                },
                &wb,
            )],
        };

        let back: Submission = round_trip(&submission);
        assert_eq!(back, submission, "including the expression it carries");

        // And it still localises on the far side.
        let mut receiver = workbook();
        let op = back.ops[0].clone().localise(&mut receiver);
        let Operation::SetCell {
            cell: Some(cell), ..
        } = op
        else {
            panic!("still a cell edit")
        };
        assert_eq!(
            cell.formula.and_then(|h| receiver.formula(h)).cloned(),
            Some(misty_sheets_formula::parse("1+2").unwrap())
        );
    }

    #[test]
    fn structural_and_metadata_operations_survive_the_wire() {
        let mut data = crate::SheetMetadata::default();
        data.hidden_rows.insert(4);
        data.columns.sizes.insert(2, 140);
        let batch = Operation::Batch(vec![
            Operation::InsertRows {
                sheet: 0,
                at: 3,
                count: 2,
            },
            Operation::set_sheet_metadata(0, data),
        ]);
        let wire = WireOperation::of(batch, &workbook());
        assert_eq!(round_trip(&wire), wire);
    }

    /// `Submit` is the one variant whose tagging is not obvious, and it was the
    /// one variant this test did not cover.
    ///
    /// It is a *newtype* variant in an internally-tagged enum, so the tag has
    /// to be folded in beside the `Submission`'s own fields rather than
    /// wrapping them. That works only because a `Submission` serializes as a
    /// map, and nothing states that requirement anywhere it could be checked —
    /// so it is checked here.
    ///
    /// The absence of this cost a real bug: the WebAssembly binding handed the
    /// browser a bare `Submission`, which is a `ClientMessage::Submit` with the
    /// tag missing, and the server could not parse a single edit any browser
    /// ever made. Both sides were individually correct and no test put them in
    /// a room together.
    #[test]
    fn a_submission_on_the_wire_is_a_tagged_message_not_a_bare_submission() {
        let submission = Submission {
            client: ClientId(3),
            seq: 1,
            base: Base::Revision(0),
            ops: vec![],
        };
        let json = serde_json::to_string(&ClientMessage::Submit(submission.clone())).unwrap();
        assert!(json.contains("\"type\":\"submit\""), "{json}");
        // Folded in beside the submission's fields, not nested under a key.
        assert!(json.contains("\"seq\":1"), "{json}");
        assert_eq!(
            serde_json::from_str::<ClientMessage>(&json).unwrap(),
            ClientMessage::Submit(submission.clone())
        );

        // And the bare form — what the binding used to send — is not accepted,
        // which is what makes the assertion above worth making.
        let bare = serde_json::to_string(&submission).unwrap();
        assert!(
            serde_json::from_str::<ClientMessage>(&bare).is_err(),
            "an untagged submission must not parse as a message"
        );
    }

    /// **Every operation that carries an integer-keyed map, through text.**
    ///
    /// The sibling test below closed this gap for `StyleId`/`StringId`, which
    /// wrap a `NonZeroU32`. It did not close it for the plain `u32`-keyed maps,
    /// and those failed for a different reason that the fix for newtype keys
    /// does not touch.
    ///
    /// [`ClientMessage`] is `#[serde(tag = "type")]`. Serde reads an
    /// internally-tagged enum by buffering the value into its private `Content`
    /// type, reading the tag, then re-deserializing the variant *from the
    /// buffer* — a second pass that never reaches `serde_json`, and so has none
    /// of its string-key-to-integer parsing. Every such field came back
    /// `invalid type: string "0", expected u32`, and the entire message was
    /// unreadable.
    ///
    /// What that meant in a real session: **autofilter rules, every column
    /// width, every row height and every outline level were undeliverable.**
    /// The sender applied the change locally and believed it had sent it; the
    /// server could not parse the message and answered `CannotMerge`, naming
    /// the transform — the one part that was working. Found by driving two
    /// browsers against the real server, because every test on both sides
    /// constructed the message rather than parsing one.
    ///
    /// So this test round-trips through a **string**, and asserts each map
    /// still has its contents. Constructing the struct and comparing would
    /// pass against the bug.
    #[test]
    fn a_submission_carrying_integer_keyed_maps_survives_json_in_both_directions() {
        use misty_sheets_model::{AutoFilter, CellRange, FilterRule};

        let wb = workbook();
        let mut data = crate::SheetMetadata {
            // A filter with a rule — keyed by column offset.
            auto_filter: Some(AutoFilter {
                range: CellRange {
                    start: CellRef::new(0, 0),
                    end: CellRef::new(3, 0),
                },
                rules: [(0u32, FilterRule::Values(vec!["1".to_owned()]))]
                    .into_iter()
                    .collect(),
            }),
            ..crate::SheetMetadata::default()
        };
        // A column width and a row height — `AxisSizing::sizes`.
        data.columns.sizes.insert(1, 2800);
        data.rows.sizes.insert(4, 400);
        // Outline levels, on both axes.
        data.row_outline_levels.insert(6, 2);
        data.col_outline_levels.insert(3, 1);

        let message = ClientMessage::Submit(Submission {
            client: ClientId(1),
            seq: 1,
            base: Base::Revision(0),
            ops: vec![WireOperation::of(
                Operation::SetSheetMetadata {
                    sheet: 0,
                    data: Box::new(data.clone()),
                    changed: crate::SheetFields::ALL,
                    restore: Default::default(),
                },
                &wb,
            )],
        });

        let json = serde_json::to_string(&message).expect("serializes");
        // The shape that broke it, asserted so a later change to how keys are
        // written does not silently make this test about something else.
        assert!(
            json.contains(r#""rules":{"0":"#),
            "keys are JSON strings: {json}"
        );

        let back: ClientMessage = serde_json::from_str(&json).unwrap_or_else(|e| {
            panic!("a message carrying an integer-keyed map must be readable: {e}\n{json}")
        });
        assert_eq!(back, message, "and it must mean the same thing");

        // Named individually, so a partial fix cannot pass.
        let ClientMessage::Submit(back) = back else {
            panic!("still a submission")
        };
        let mut receiver = workbook();
        let Operation::SetSheetMetadata { data: got, .. } =
            back.ops[0].clone().localise(&mut receiver)
        else {
            panic!("still a metadata edit")
        };
        assert_eq!(
            got.auto_filter.as_ref().map(|f| f.rules.len()),
            Some(1),
            "the filter rule survived"
        );
        assert_eq!(
            got.columns.sizes.get(&1),
            Some(&2800),
            "the column width survived"
        );
        assert_eq!(
            got.rows.sizes.get(&4),
            Some(&400),
            "the row height survived"
        );
        assert_eq!(
            got.row_outline_levels.get(&6),
            Some(&2),
            "the row outline survived"
        );
        assert_eq!(
            got.col_outline_levels.get(&3),
            Some(&1),
            "the column outline survived"
        );
    }

    /// A submission carrying every interned table, through JSON, both ways.
    ///
    /// The gap this closes: the round-trip tests above went through JSON with
    /// these tables *empty*, and the tests that filled them went through
    /// `localise` rather than through serde. So the one thing no test did was
    /// send a populated table through the format it actually travels in — and
    /// it did not survive. `StyleId` and `StringId` wrap a `NonZeroU32`, JSON
    /// object keys are strings, and `serde_json` parses integer keys back for
    /// the primitive integer types only.
    ///
    /// The result was a message that serialized perfectly and could not be
    /// read by anyone, for every text edit and every style edit there is.
    #[test]
    fn a_submission_carrying_text_and_style_survives_json_in_both_directions() {
        use misty_sheets_model::Style;

        let mut wb = workbook();
        let text = wb.intern_string("typed by a person");
        let style = wb.intern_style(Style::default());
        let handle = wb.store_formula(misty_sheets_formula::parse("1+2").unwrap());

        let mut cell = Cell::value(CellValue::SharedString(text));
        cell.style = Some(style);
        cell.formula = Some(handle);

        let message = ClientMessage::Submit(Submission {
            client: ClientId(1),
            seq: 1,
            base: Base::Revision(0),
            ops: vec![WireOperation::of(
                Operation::SetCell {
                    sheet: 0,
                    at: CellRef::new(4, 1),
                    cell: Some(cell),
                },
                &wb,
            )],
        });

        let json = serde_json::to_string(&message).unwrap();
        assert!(
            json.contains("typed by a person"),
            "the text is carried: {json}"
        );
        let back: ClientMessage = serde_json::from_str(&json)
            .expect("a populated interned table must survive the format it travels in");
        assert_eq!(back, message);

        // And it still means the same thing on the far side, which is the point
        // of carrying the tables at all.
        let ClientMessage::Submit(back) = back else {
            panic!("still a submission")
        };
        let mut receiver = workbook();
        let op = back.ops[0].clone().localise(&mut receiver);
        let Operation::SetCell {
            cell: Some(cell), ..
        } = op
        else {
            panic!("still a cell edit")
        };
        let CellValue::SharedString(id) = cell.value else {
            panic!("still shared text")
        };
        assert_eq!(receiver.strings.get(id), Some("typed by a person"));
    }

    /// **Not editing is the absent field, not an empty one.**
    ///
    /// Which is what makes an abandoned edit clearable: a participant who
    /// pressed Escape sends the same message with no draft in it, and each
    /// participant owns exactly one presence entry that is overwritten
    /// wholesale — so the ghost goes without anything having to remember it was
    /// there.
    #[test]
    fn a_participant_who_is_not_typing_carries_no_draft_at_all() {
        let json = serde_json::to_string(&ClientMessage::Presence {
            sheet: 0,
            selection: [0, 0, 0, 0],
            editing: None,
        })
        .unwrap();
        assert!(!json.contains("editing"), "{json}");
        assert_eq!(
            serde_json::from_str::<ClientMessage>(&json).unwrap(),
            ClientMessage::Presence {
                sheet: 0,
                selection: [0, 0, 0, 0],
                editing: None,
            }
        );
    }

    /// **The length is bounded where the text is built, not where it is drawn.**
    ///
    /// A draft arrives once per keystroke from a party the server does not
    /// trust, and a cell holds tens of thousands of characters. Truncated on a
    /// character boundary, because slicing a `String` by bytes panics in the
    /// middle of anything that is not ASCII — which is to say, in front of the
    /// users least likely to be in the test suite.
    #[test]
    fn a_draft_is_bounded_and_truncates_on_a_character_and_not_a_byte() {
        let long = "é".repeat(Draft::MAX_TEXT * 3);
        let draft = Draft::new(0, 0, &long);
        assert_eq!(draft.text.chars().count(), Draft::MAX_TEXT);
        assert!(long.starts_with(&draft.text), "a prefix of what was typed");

        // And a short one is left exactly as it was typed.
        let short = Draft::new(0, 0, "hello");
        assert_eq!(short.text, "hello");
    }
}
