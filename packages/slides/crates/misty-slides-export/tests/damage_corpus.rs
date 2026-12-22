//! The damage corpus (`REC-05`, `docs/29-RECOVERY.md`). Real decks from `fixtures/real`, each
//! damaged deterministically in every way docs/29 names, at test time, so the repository
//! stays small. Every damaged deck must:
//!
//! - open, or be refused only by docs/29's rules;
//! - never panic, and never hang;
//! - give the input back byte for byte from an unedited save;
//! - read through import, with slides that could not be read marked and in their places;
//! - after an edit, write a file the writer's preflight passes, that opens under `strict`,
//!   and that `tools/f4/validate.py` passes.
//!
//! `DAMAGE_FULL=1` runs every deck at every offset, and is what the numbers in docs/29 come
//! from; the default samples the smaller ones, so `cargo test` stays usable. Counts are
//! printed: run with `--nocapture` to read them. A deck is seeded by name, so a failure
//! found in a run is found again.

use std::collections::{BTreeMap, BTreeSet};

/// One line F4 failed: the output, the part (empty for the whole deck), and the line.
#[derive(Debug, Clone, PartialEq, Eq)]
struct F4Failure {
    deck: String,
    part: String,
    line: String,
}

/// F4's text output, reduced to what failed: `deck: part: first message`, each with its deck
/// and part. A deck's line says `name: PASS` or `name: FAIL`; a part's is indented two, as
/// `status  part  [schema]`, and a message six.
fn failures_in(stdout: &str) -> Vec<F4Failure> {
    let mut deck = "";
    let mut part = "";
    let mut failing_part = false;
    let mut out = Vec::new();
    for line in stdout.lines() {
        let mut found = None;
        if !line.starts_with(' ') {
            deck = line.split(':').next().unwrap_or_default();
            part = "";
            if line.contains("(refused") {
                found = Some(line.to_owned());
            }
            failing_part = false;
        } else if line.starts_with("      ") {
            if failing_part {
                found = Some(format!("{deck}:   {}", line.trim()));
                failing_part = false;
            }
        } else if let Some(body) = line.strip_prefix("  ") {
            let mut words = body.split_whitespace();
            let status = words.next().unwrap_or_default();
            part = words.next().unwrap_or_default();
            failing_part =
                !matches!(status, "valid" | "no-schema" | "recorded") && !body.starts_with('(');
            if failing_part {
                found = Some(format!("{deck}: {}", body.trim()));
            }
        }
        if let Some(line) = found {
            out.push(F4Failure {
                deck: deck.to_owned(),
                part: part.to_owned(),
                line,
            });
        }
    }
    out
}

/// Whether an F4 failure is one owner instruction 34 accepts: in a part that this output's
/// own report names as kept as it arrived. A failure anywhere else, or in no part, is not.
fn is_kept_as_arrived(failure: &F4Failure, kept: &BTreeMap<String, BTreeSet<String>>) -> bool {
    !failure.part.is_empty()
        && kept
            .get(&failure.deck)
            .is_some_and(|parts| parts.contains(failure.part.trim_start_matches('/')))
}

#[test]
fn only_a_failure_in_a_part_reported_as_kept_is_accepted() {
    let stdout = "a.pptx: FAIL\n  invalid  ppt/slides/slide1.xml  [pml.xsd]\n      2: bad\n  \
                  invalid  ppt/slides/slide2.xml  [pml.xsd]\n      3: worse\nb.pptx: FAIL\n  \
                  invalid  ppt/slides/slide1.xml  [pml.xsd]\n      2: bad\n";
    let failures = failures_in(stdout);
    assert_eq!(failures.len(), 6);
    let kept = BTreeMap::from([(
        "a.pptx".to_owned(),
        BTreeSet::from(["ppt/slides/slide1.xml".to_owned()]),
    )]);
    let accepted: Vec<(&str, &str)> = failures
        .iter()
        .filter(|f| is_kept_as_arrived(f, &kept))
        .map(|f| (f.deck.as_str(), f.part.as_str()))
        .collect();
    // The reported part's two lines; never slide2 of the same output, nor slide1 of another.
    assert_eq!(
        accepted,
        [
            ("a.pptx", "ppt/slides/slide1.xml"),
            ("a.pptx", "ppt/slides/slide1.xml")
        ]
    );
}
