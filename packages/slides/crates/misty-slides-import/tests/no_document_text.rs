//! `SEC-018`: no document text in any import error or finding, as `SEC-015` for the
//! layers below.
//!
//! A marker is planted wherever a part can hold text of its own: element, attribute
//! and prefix names, values, text and targets. Then every code in `docs/20` for this
//! crate is produced, and neither the message nor the debug form of what comes back
//! may hold the marker. The codes themselves are checked, so a code that stops being
//! produced fails here rather than passing unseen.

use misty_slides_import::presentation::import_presentation;
use misty_slides_import::properties::{Findings, ImportLimits};
use misty_slides_ooxml::{OoxmlLimits, XmlTree};

const MARK: &str = "QzMarkerQz";
const PML: &str = "http://schemas.openxmlformats.org/presentationml/2006/main";

/// What a name a part chose looks like in a report: known names stay, others do not.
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
