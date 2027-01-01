use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, PartialEq, Eq)]
struct F4Failure {
    deck: String,
    part: String,
    line: String,
}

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
    assert_eq!(
        accepted,
        [
            ("a.pptx", "ppt/slides/slide1.xml"),
            ("a.pptx", "ppt/slides/slide1.xml")
        ]
    );
}
