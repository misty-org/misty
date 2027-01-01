use misty_office::slides::import::presentation::import_presentation;
use misty_office::slides::import::properties::{Findings, ImportLimits};
use misty_office::slides::ooxml::{OoxmlLimits, XmlTree};

const MARK: &str = "QzMarkerQz";
const PML: &str = "http://schemas.openxmlformats.org/presentationml/2006/main";

#[test]
fn a_schema_name_is_kept_and_any_other_name_is_not() {
    let xml = format!(
        "<p:presentation xmlns:p=\"{PML}\" xmlns:x=\"urn:x\" x:{MARK}=\"1\" bogusAttribute=\"1\" rtl=\"{MARK}\">\
         <p:notAnElement/><p:{MARK}/></p:presentation>"
    );
    let tree = XmlTree::parse(xml.as_bytes(), "part", &OoxmlLimits::default()).unwrap();
    let mut findings = Findings::new(100);
    let limits = ImportLimits::default();
    import_presentation(&tree, "part", &[], &limits, &mut findings).unwrap();
    let text = format!("{findings:?}");
    assert!(!text.contains(MARK), "{text}");
    assert!(!text.contains("notAnElement"), "{text}");
    assert!(!text.contains("bogusAttribute"), "{text}");
    assert!(text.contains("\"presentation\""), "{text}");
    assert!(text.contains("\"rtl\""), "{text}");
}
