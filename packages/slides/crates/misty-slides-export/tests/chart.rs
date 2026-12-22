//! Tier 1J export. Edits touch named nodes alone; every row is written from nothing, and
//! removed, and put back; real and generated decks are a fixed point; edited output validates;
//! what the model only names cannot be made.
//!
//! `MISTY_SLIDES_REAL_DECKS` names the fetched decks of `fixtures/real/README.md` where a run has
//! them, and CI has none, so a run without it holds the committed decks only. Edited decks stay
//! under `CHART_EDITED_OUT` where that is set, for Microsoft's validator.

use misty_slides_export::chart::patch_chart_part;
use misty_slides_export::properties::ExportError;
use misty_slides_import::chart::{ChartLimits, NS_C, NS_CS, NS_CX};
use misty_slides_import::properties::ImportLimits;
use misty_slides_model::chart::ChartPart;
use misty_slides_ooxml::{OoxmlLimits, Relationship, TargetMode, XmlTree};

/// The ids the every-row parts name, so a node holding one can be put back.
fn known_rels() -> Vec<Relationship> {
    ["rId1", "rId2", "rId5"]
        .iter()
        .map(|id| Relationship {
            id: (*id).to_owned(),
            rel_type: String::new(),
            target: "x".to_owned(),
            mode: TargetMode::Internal,
        })
        .collect()
}

fn patch(tree: &mut XmlTree, part: &str, after: &ChartPart) -> Result<usize, ExportError> {
    patch_chart_part(
        tree,
        part,
        false,
        &known_rels(),
        after,
        &ChartLimits::default(),
        &ImportLimits::default(),
        &OoxmlLimits::default(),
    )
}

#[test]
fn a_part_is_not_turned_into_another_kind_of_part() {
    let bytes = format!(r#"<c:chartSpace xmlns:c="{}"/>"#, NS_C[0]);
    let mut tree = XmlTree::parse(bytes.as_bytes(), "p", &OoxmlLimits::default()).unwrap();
    let other = ChartPart::Colors(Box::default());
    assert!(matches!(
        patch(&mut tree, "p", &other),
        Err(ExportError::UnsupportedEdit { .. })
    ));
    let _ = (NS_CS, NS_CX);
}
