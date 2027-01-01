use misty_office::slides::ooxml::{OoxmlLimits, XmlTree};

#[test]
fn a_new_element_in_a_strict_deck_takes_the_released_namespace() {
    use misty_office::slides::export::properties::Writer;
    use misty_office::slides::import::drawing::A14;
    use misty_office::slides::import::properties::{Elem, ns};

    const STRICT_PML: &str = "http://purl.oclc.org/ooxml/presentationml/main";
    let xml = format!("<p:sld xmlns:p=\"{STRICT_PML}\"/>");
    let mut tree = XmlTree::parse(xml.as_bytes(), "s", &OoxmlLimits::default()).unwrap();
    let root = Elem::root(&tree, "s").unwrap();
    let mut w = Writer {
        tree: &mut tree,
        part: "s",
        strict: true,
        known_rels: None,
        changes: 0,
    };
    assert_eq!(
        w.uri(A14),
        "http://schemas.microsoft.com/office/drawing/2010/main"
    );
    assert_eq!(w.uri(ns::DML), "http://purl.oclc.org/ooxml/drawingml/main");
    let kid = w.new_child(&root, A14, "a14", "hiddenFill").unwrap();
    let a = w.new_child(&root, ns::DML, "a", "ext").unwrap();
    for id in [kid.id, a.id] {
        tree.insert_child(root.id, None, id);
    }
    let out = String::from_utf8(tree.to_bytes()).unwrap();
    assert!(
        out.contains("xmlns:a14=\"http://schemas.microsoft.com/office/drawing/2010/main\""),
        "{out}"
    );
    assert!(!out.contains("2007/7/7"), "{out}");
    assert!(
        out.contains("xmlns:a=\"http://purl.oclc.org/ooxml/drawingml/main\""),
        "{out}"
    );
    let mut tree = XmlTree::parse(b"<x/>", "t", &OoxmlLimits::default()).unwrap();
    let w = Writer {
        tree: &mut tree,
        part: "t",
        strict: false,
        known_rels: None,
        changes: 0,
    };
    assert_eq!(
        w.uri(A14),
        "http://schemas.microsoft.com/office/drawing/2010/main"
    );
    assert_eq!(
        w.uri(ns::DML),
        "http://schemas.openxmlformats.org/drawingml/2006/main"
    );
}
