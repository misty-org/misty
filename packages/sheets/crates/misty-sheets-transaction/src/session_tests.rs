//! The protocol end to end: several clients, a server, no network.
//!
//! Convergence is asserted over *interleavings*, not over single exchanges.
//! Pairwise TP1 says two operations commute correctly; it says nothing about a
//! client that edits three times while two acknowledgements and someone else's
//! insert are in flight. That is where protocols actually break, and it costs
//! nothing to run here because none of this touches a socket.

use misty_sheets_model::{Cell, CellRef, CellValue, Id, Sheet, SheetId, Workbook};

use crate::session::MAX_FRAME_BYTES;
use crate::{Operation, session::{Base, ClientId, ClientSession}};

fn seed() -> Workbook {
    let mut workbook = Workbook::new(Id::from_parts(1, 1));
    let mut sheet = Sheet::new(SheetId(Id::from_parts(2, 1)), "S");
    for row in 0..8u32 {
        for col in 0..3u32 {
            sheet.cells.set(
                CellRef::new(row, col),
                Cell::value(CellValue::Number(f64::from(row * 10 + col))),
            );
        }
    }
    workbook.sheets.push(sheet);
    workbook
}

fn write(row: u32, col: u32, n: f64) -> Operation {
    Operation::SetCell {
        sheet: 0,
        at: CellRef::new(row, col),
        cell: Some(Cell::value(CellValue::Number(n))),
    }
}

// ---------------------------------------------------------------------------
// Snapshots: the cadence, the retained window, and verification.
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// Idempotency (COL-09): surviving a leader that commits and then dies before
// acknowledging.
// ---------------------------------------------------------------------------

// --- Resuming after a disconnect (ADR-015) ----------------------------------

/// The reason [`ClientSession::resume`] exists rather than reusing
/// [`ClientSession::new`].
///
/// A reconnecting client that started over would arrive with nothing
/// outstanding, silently dropping the edits made in the seconds before the
/// socket died — which are precisely the ones least likely to have been
/// acknowledged, and the ones the user most recently watched themselves type.
#[test]
fn resuming_keeps_the_work_a_fresh_start_would_have_thrown_away() {
    let mut workbook = seed();
    let mut client = ClientSession::new(ClientId(1), 0);

    client
        .edit(
            &mut workbook,
            Operation::SetCell {
                sheet: 0,
                at: CellRef::new(0, 0),
                cell: Some(Cell::value(CellValue::Number(99.0))),
            },
        )
        .unwrap();
    let sent = client.flush(&workbook).expect("a chunk to send");
    assert!(client.has_unacknowledged());

    // The socket dies here: sent, never acknowledged.
    client.resume(ClientId(1), 0);

    assert!(
        client.has_unacknowledged(),
        "the chunk in flight survives the reconnect"
    );
    let outstanding = client.resend(&workbook);
    let again = outstanding.first().expect("the same chunk again");
    assert_eq!(
        again.seq, sent.seq,
        "and with its original sequence number, which is what lets the server \
         recognise it instead of applying it twice"
    );
}

/// The other half: the numbering has to continue, not restart.
///
/// The server suppresses duplicates by `(client, seq)`. If a resumed session
/// numbered its next chunk 1 again, that genuinely new work would be discarded
/// as something already seen — a silent loss caused by the mechanism meant to
/// prevent one.
#[test]
fn resuming_continues_the_numbering_so_new_work_is_not_mistaken_for_old() {
    let mut workbook = seed();
    let mut client = ClientSession::new(ClientId(1), 0);

    let write = |client: &mut ClientSession, workbook: &mut Workbook, row: u32| {
        client
            .edit(
                workbook,
                Operation::SetCell {
                    sheet: 0,
                    at: CellRef::new(row, 0),
                    cell: Some(Cell::value(CellValue::Number(f64::from(row)))),
                },
            )
            .unwrap();
    };

    write(&mut client, &mut workbook, 1);
    let first = client.flush(&workbook).unwrap();
    client.acknowledge(1, 1);

    client.resume(ClientId(1), 1);

    write(&mut client, &mut workbook, 2);
    let after = client.flush(&workbook).expect("a second chunk");
    assert!(
        after.seq > first.seq,
        "a resumed session numbers onward ({} must exceed {})",
        after.seq,
        first.seq
    );
}

// --- Pipelining and cumulative acknowledgement (ADR-016) ---------------------

#[test]
fn an_acknowledgement_covers_every_chunk_up_to_it() {
    let mut workbook = seed();
    let mut client = ClientSession::new(ClientId(1), 0);

    for col in 0..3u32 {
        client.edit(&mut workbook, write(0, col, 1.0)).unwrap();
        client.flush(&workbook).expect("a chunk");
    }
    assert!(client.has_unacknowledged());

    // One acknowledgement, naming the last of them. Cumulative: the two before
    // it are covered without ever being named, which is what makes a lost
    // acknowledgement heal itself instead of stranding a chunk forever.
    client.acknowledge(3, 7);
    assert!(
        !client.has_unacknowledged(),
        "all three are settled by the one that names the last"
    );
    assert_eq!(client.revision(), 7);
}

#[test]
fn an_acknowledgement_that_covers_only_some_leaves_the_rest_outstanding() {
    let mut workbook = seed();
    let mut client = ClientSession::new(ClientId(1), 0);
    for col in 0..3u32 {
        client.edit(&mut workbook, write(0, col, 1.0)).unwrap();
        client.flush(&workbook).expect("a chunk");
    }

    client.acknowledge(1, 4);
    let still = client.resend(&workbook);
    assert_eq!(still.len(), 2, "the two the server has not confirmed");
    assert_eq!(still[0].seq, 2, "oldest first");
    assert_eq!(still[1].seq, 3);
    assert!(
        matches!(still[0].base, Base::Revision(4)),
        "the first names where the client now is: {:?}",
        still[0].base
    );
    assert_eq!(
        still[1].base,
        Base::Chained,
        "and the rest chain, as they did the first time"
    );
}

/// Pipelining without a bound is a client on a bad link turning into unbounded
/// memory here and unbounded queued work at the server.
#[test]
fn a_client_that_is_never_acknowledged_stops_making_new_chunks() {
    let mut workbook = seed();
    let mut client = ClientSession::new(ClientId(1), 0);

    let mut chunks = 0;
    for row in 0..200u32 {
        client.edit(&mut workbook, write(row, 0, 1.0)).unwrap();
        if client.flush(&workbook).is_some() {
            chunks += 1;
        }
    }

    assert!(
        chunks <= 32,
        "the queue is bounded, not merely large: {chunks}"
    );
    // Nothing was dropped: what could not be sent is still waiting to be.
    assert!(client.has_unacknowledged());
    client.acknowledge(chunks, 1);
    assert!(
        client.flush(&workbook).is_some(),
        "and it resumes once there is room"
    );
}

// --- Adopting an already-ordered batch (ADR-017) -----------------------------

/// A paste too large for one frame is split, not sent as one that closes it.
///
/// `COL-63`. `flush` took every pending operation into a single chunk with no
/// byte bound. The transport's frame cap is 4 MiB and a frame over it is not
/// refused — the connection *closes*. At the 84 B per changed cell `SAVE-08`
/// measured, a restore or a paste of more than roughly 50,000 changed cells
/// reached it, and the work was then neither delivered nor kept: the user saw
/// collaboration drop and nothing said why.
///
/// The assertion is about the bytes on the wire, so it measures them. A count
/// of operations would be a restatement of the constant rather than a check of
/// it, and would keep passing if the wire form grew.
#[test]
fn a_submission_never_exceeds_the_frame_the_transport_will_carry() {
    let mut wb = seed();
    let mut client = ClientSession::new(ClientId(1), 0);

    // Comfortably past the cap: at ~84 B a cell this is several times 4 MiB,
    // so a single unbounded chunk could not have fitted under any plausible
    // envelope allowance.
    for i in 0..200_000u32 {
        client
            .edit(&mut wb, write(i % 60_000, i % 40, f64::from(i)))
            .expect("a local edit always applies");
    }

    let mut frames = 0;
    let mut ops_delivered = 0;
    // Acknowledged as they go, because `MAX_OUTSTANDING` would otherwise stop
    // the flush long before the pending edits ran out — this test is about the
    // size bound, and the in-flight bound is a different one.
    while let Some(submission) = client.flush(&wb) {
        let bytes = serde_json::to_vec(&submission).expect("a submission serialises");
        assert!(
            bytes.len() <= MAX_FRAME_BYTES,
            "frame {frames} is {} bytes, over the {MAX_FRAME_BYTES}-byte cap the \
             transport closes the connection for",
            bytes.len(),
        );
        frames += 1;
        ops_delivered += submission.ops.len();
        let seq = submission.seq;
        client.acknowledge(seq, seq);
        assert!(
            frames < 1_000,
            "not converging: {frames} frames and still going"
        );
    }

    assert!(
        frames > 1,
        "the premise is gone: {ops_delivered} operations fitted in one frame, so this \
         test is no longer exercising the split"
    );
    assert_eq!(
        ops_delivered, 200_000,
        "every edit is delivered across the frames, not dropped at the boundary"
    );
}
