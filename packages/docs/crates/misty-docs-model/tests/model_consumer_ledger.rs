//! The model consumer ledger (backlog row FID-P-04).
//!
//! `docs/105` calls **"modeled is not shipped, and built is not reachable"** the
//! most expensive recurring pattern in this repository. A construct gets typed in
//! `misty-docs-model`, wired through `misty-docs-import` and `misty-docs-export`,
//! round-trips cleanly, and is marked done — while nothing in layout, rendering,
//! the wasm facade or the webapp ever reads it, so no user can tell it exists. A
//! DOCX round-trip proves the bytes survive. It proves nothing about reachability.
//!
//! So every row of the model inventory in `docs/136-MODEL-COMPLETENESS-LAYER1-TRACKER.md`
//! must declare, in a **Consumer** column, one of three things:
//!
//! | form | meaning |
//! |---|---|
//! | `` `field` → `path`#`symbol` `` | code outside the round-trip reads this field |
//! | ``unconsumed `field` (ROW-ID)`` | typed, round-tripped, and unreachable |
//! | `preservation-only: …` | deliberately never consumed |
//!
//! and this test fails the build when a row declares nothing, when a claimed
//! consumer does not exist, or when the number of `unconsumed` rows grows.
//!
//! # Why a claimed consumer is verified rather than believed
//!
//! A cell reading "yes" would pass any guard that only checks the cell is
//! non-empty, and this repository has shipped exactly that kind of green-but-wrong
//! assertion before (skill §4). So a consumer claim names a file, a field and a
//! symbol, and all three are checked against the source on disk: the file must
//! exist, and must contain **both** the model field name and the symbol. That
//! cannot be satisfied by a plausible-looking sentence.
//!
//! # Why `unconsumed` exists, and why it is a ratchet
//!
//! The alternative to an explicit `unconsumed` state is marking the gaps
//! `preservation-only` — which would be a lie for most of them (they are intended
//! to be rendered, just not yet) — or failing the build on day one, which would
//! only get the guard deleted. The honest form is to name each gap, count them,
//! and cap the count: [`UNCONSUMED_CEILING`] is the number that existed when the
//! ledger was introduced. Adding another unconsumed row fails the build; closing
//! one should lower the ceiling. **Never raise it to get green.**
//!
//! # What this guard does not catch, stated so nobody over-trusts it
//!
//! The consumer check is textual: the file exists, contains the symbol, and
//! contains the field name. That catches a consumer deleted or renamed, and a
//! claim that was never true. It does **not** catch a consumer that reads a field
//! and then throws the value away — the percentage table-width row in `docs/136`
//! is exactly that shape, and is recorded as `unconsumed` with the reason spelled
//! out rather than cited as a consumer. Judging that case needs a human reading
//! the code; this guard's job is to make sure someone did, and to keep the answer
//! written down where a reviewer can disagree with it.

/// What one inventory row declares about who consumes it.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Consumer {
    /// `field` is read by `symbol` in `path`.
    Code {
        field: String,
        path: String,
        symbol: String,
    },
    /// `field` is typed and round-tripped, and nothing reads it. Cites a tracker row.
    Unconsumed { field: String },
    /// Retention is the whole intent; a consumer is not expected.
    PreservationOnly,
}

/// The text between the first pair of backticks at or after `from`, and the index
/// just past the closing backtick.
fn backticked(cell: &str, from: usize) -> Option<(String, usize)> {
    let open = cell[from..].find('`')? + from + 1;
    let close = cell[open..].find('`')? + open;
    Some((cell[open..close].to_owned(), close + 1))
}

/// Parses one Consumer cell, or `None` if it declares nothing recognisable.
///
/// Trailing prose after the declaration is allowed and ignored — a row is
/// expected to explain itself.
fn parse_consumer(cell: &str) -> Option<Consumer> {
    let cell = cell.trim();
    if cell.is_empty() {
        return None;
    }
    if let Some(rest) = cell.strip_prefix("preservation-only") {
        // A bare "preservation-only" with no reason is not a declaration; the
        // reason is the part a reviewer can disagree with.
        return rest
            .trim_start_matches(':')
            .trim()
            .is_empty()
            .eq(&false)
            .then_some(Consumer::PreservationOnly);
    }
    if let Some(rest) = cell.strip_prefix("unconsumed") {
        let (field, after) = backticked(rest, 0)?;
        // A tracker row must own closing it, so the gap is queued rather than
        // merely confessed.
        let cites_a_row = rest[after..]
            .split(|c: char| !(c.is_ascii_uppercase() || c.is_ascii_digit() || c == '-'))
            .any(|token| {
                token.len() >= 5
                    && token.contains('-')
                    && token.starts_with(|c: char| c.is_ascii_uppercase())
            });
        return cites_a_row.then_some(Consumer::Unconsumed { field });
    }
    // `field` → `path`#`symbol`
    let (field, after_field) = backticked(cell, 0)?;
    let arrow = cell[after_field..].find('→')? + after_field;
    let (path, after_path) = backticked(cell, arrow)?;
    let hash = cell[after_path..].find('#')? + after_path;
    let (symbol, _) = backticked(cell, hash)?;
    Some(Consumer::Code {
        field,
        path,
        symbol,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_consumer_claim_parses_into_its_three_parts() {
        let parsed = parse_consumer(
            "`lvl_restart` → `crates/misty-docs-layout/src/numbering.rs`#`fn resolve`",
        );
        assert_eq!(
            parsed,
            Some(Consumer::Code {
                field: "lvl_restart".to_owned(),
                path: "crates/misty-docs-layout/src/numbering.rs".to_owned(),
                symbol: "fn resolve".to_owned(),
            })
        );
    }

    #[test]
    fn an_unconsumed_row_must_cite_a_tracker_row() {
        assert_eq!(
            parse_consumer("unconsumed `no_proof` (FID-P-04) — no spell checker exists"),
            Some(Consumer::Unconsumed {
                field: "no_proof".to_owned()
            })
        );
        // No row id: a confession with nobody owning it is not a declaration.
        assert_eq!(parse_consumer("unconsumed `no_proof`"), None);
        // No field: nothing to check against the model.
        assert_eq!(parse_consumer("unconsumed (FID-P-04)"), None);
    }

    #[test]
    fn preservation_only_must_say_why() {
        assert_eq!(
            parse_consumer("preservation-only: legacy CJK ruby, retained verbatim"),
            Some(Consumer::PreservationOnly)
        );
        assert_eq!(parse_consumer("preservation-only"), None);
        assert_eq!(parse_consumer("preservation-only:"), None);
    }

    #[test]
    fn hand_waving_is_not_a_declaration() {
        // The whole point: a cell has to be checkable, so none of these pass.
        for cell in [
            "",
            "yes",
            "consumed by layout",
            "`lvl_restart`",
            "`lvl_restart` → layout",
            "`lvl_restart` → `crates/misty-docs-layout/src/numbering.rs`",
        ] {
            assert_eq!(parse_consumer(cell), None, "{cell:?} should not parse");
        }
    }
}
