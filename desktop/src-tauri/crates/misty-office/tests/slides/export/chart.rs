use misty_office::slides::export::chart::patch_chart_part;
use misty_office::slides::export::properties::ExportError;
use misty_office::slides::import::chart::{ChartLimits, NS_C, NS_CS, NS_CX};
use misty_office::slides::import::properties::ImportLimits;
use misty_office::slides::model::chart::ChartPart;
use misty_office::slides::ooxml::{OoxmlLimits, Relationship, TargetMode, XmlTree};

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
