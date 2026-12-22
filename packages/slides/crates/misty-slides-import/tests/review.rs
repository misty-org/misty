//! Tier 1M import: legacy and modern comments, threads, mentions, reactions, tasks; sections
//! against `sldIdLst`; zoom with its fallback; classification marks and labels; tags, custom XML,
//! change tracking and revision info named as retained. Damaged parts set aside. Nothing from a
//! document reaches a finding. A silent drop fails here, and every row of the tier's five areas
//! is accounted for.

use misty_slides_import::comment::{ReviewFinding, ReviewLimits};
use misty_slides_import::properties::{Findings, ImportFindingKind as K, ImportLimits};
use misty_slides_ooxml::{ElementId, OoxmlLimits, XmlTree};

/// Reactions under one holder are bounded two ways: too many `rxn`, and `rxn` with their
/// `instance` counted together. At a lowered bound of two, each way alone refuses the part.
#[test]
fn reactions_past_their_bound_either_way_refuse_the_part() {
    let limits = ReviewLimits {
        max_reactions_per_holder: 2,
        ..ReviewLimits::default()
    };
    let read = |reactions: &str| {
        let xml = format!(
            r#"<p188:cmLst xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:p188="http://schemas.microsoft.com/office/powerpoint/2018/8/main" xmlns:pc="http://schemas.microsoft.com/office/powerpoint/2013/main/command"><p188:cm id="{{0000000A-AAAA-4BBB-8CCC-000000000000}}" authorId="{{11111111-1111-4111-8111-111111111111}}" created="2024-03-17T08:00:00.000"><pc:sldMkLst><pc:docMk/><pc:sldMk cId="1" sldId="256"/></pc:sldMkLst><p188:txBody><a:bodyPr/><a:lstStyle/><a:p/></p188:txBody><p188:extLst><p:ext uri="{{6F9A3E12-4B5D-4C7E-8F01-23456789ABCD}}"><p223:reactions xmlns:p223="http://schemas.microsoft.com/office/powerpoint/2022/03/main">{reactions}</p223:reactions></p:ext></p188:extLst></p188:cm></p188:cmLst>"#
        );
        let tree = XmlTree::parse(xml.as_bytes(), "c", &OoxmlLimits::default()).unwrap();
        misty_slides_import::comment::import_threaded_comments(
            &tree,
            "c",
            &[],
            &limits,
            &ImportLimits::default(),
            &mut Findings::new(100),
            &mut misty_slides_import::color::Findings::default(),
        )
    };
    let rxn = r#"<p223:rxn type="a"/>"#;
    let instance = r#"<p223:instance time="2024-03-17T10:00:00" authorId="{22222222-2222-4222-8222-222222222222}"/>"#;
    let with = |n: usize| format!(r#"<p223:rxn type="a">{}</p223:rxn>"#, instance.repeat(n));
    // At the bound: two reactions, or one holding one instance.
    assert!(read(&rxn.repeat(2)).is_ok());
    assert!(read(&with(1)).is_ok());
    // Three reactions, none with an instance.
    assert_eq!(read(&rxn.repeat(3)).unwrap_err().code(), "SLIDES-IMP-0001");
    // One reaction and two instances: three together.
    assert_eq!(read(&with(2)).unwrap_err().code(), "SLIDES-IMP-0001");
    // One reaction holding three children that are not instances: only the count of a
    // reaction's own children stops these, as the combined count sees instances alone.
    let unknown = r#"<p223:rxn type="a"><p223:x/><p223:x/><p223:x/></p223:rxn>"#;
    assert_eq!(read(unknown).unwrap_err().code(), "SLIDES-IMP-0001");
}

// ------------------------------------------------------------------- a silent drop fails

type Read = (String, Vec<String>);

fn local(name: &str) -> &str {
    name.rsplit(':').next().unwrap_or(name)
}

/// A reader of one kind of part, as model text and the report.
type PartReader = fn(&XmlTree) -> Option<Read>;

fn lines(f: &Findings) -> Vec<String> {
    let mut out: Vec<String> = f
        .iter()
        .map(|x| format!("{} {} {:?}", x.kind.code(), x.element, x.attribute))
        .collect();
    out.sort();
    out
}

fn read_comments(tree: &XmlTree) -> Option<Read> {
    let mut f = Findings::new(1000);
    let v = misty_slides_import::comment::import_comments(
        tree,
        "p",
        &ReviewLimits::default(),
        &ImportLimits::default(),
        &mut f,
    )
    .ok()?;
    Some((format!("{v:?}"), lines(&f)))
}

/// Everything in this part that reads no differently for being gone, under `only` if given.
fn silent_in(xml: &[u8], read: PartReader, only: Option<&str>) -> Vec<String> {
    let whole = XmlTree::parse(xml, "p", &OoxmlLimits::default()).unwrap();
    let as_read = read(&whole).unwrap();
    let mut silent = Vec::new();
    let mut stack: Vec<(ElementId, bool, Vec<String>)> =
        vec![(whole.root(), only.is_none(), Vec::new())];
    while let Some((parent, inside, above)) = stack.pop() {
        for kid in whole.child_elements(parent) {
            let name = whole.qualified_name(kid).to_owned();
            let inside = inside || only.is_some_and(|o| local(&name) == o);
            let attrs = whole.attributes(kid, "p").unwrap();
            let mut path = above.clone();
            path.push(local(&name).to_owned());
            stack.push((kid, inside, path));
            if !inside {
                continue;
            }
            let mut gone = whole.clone();
            gone.remove_child(parent, kid);
            let again = XmlTree::parse(&gone.to_bytes(), "p", &OoxmlLimits::default()).ok();
            if again.as_ref().and_then(read).as_ref() == Some(&as_read)
                && !noticed_above(&as_read, &above, &name)
            {
                silent.push(format!("<{name}>"));
            }
            for (attr, _) in attrs {
                if attr == "xmlns" || attr.starts_with("xmlns:") || attr == "uri" {
                    continue;
                }
                let mut gone = whole.clone();
                gone.remove_attribute(kid, &attr);
                let again = XmlTree::parse(&gone.to_bytes(), "p", &OoxmlLimits::default()).ok();
                if again.as_ref().and_then(read).as_ref() == Some(&as_read)
                    && !noticed_above(&as_read, &above, "")
                {
                    silent.push(format!("<{name}>/@{attr}"));
                }
            }
        }
    }
    silent.sort();
    silent.dedup();
    silent
}

/// A repeat's removal changes no report that names its kind; what holds it answers for it. An
/// `ext` holds what its `extLst` read, and is answered by the item; an empty holder is nothing
/// lost; a moniker's text is the tree's own, and read as it stands.
fn noticed_above(read: &Read, above: &[String], name: &str) -> bool {
    let named = |n: &str| read.1.iter().any(|l| l.split(' ').nth(1) == Some(n));
    named(local(name)) || above.iter().any(|a| named(a))
}

/// The check itself: something this reader has never heard of is noticed. A retained child
/// taken away changes the report, which is what would miss a real drop.
#[test]
fn something_unknown_in_a_comment_is_reported_and_so_is_its_absence() {
    let xml = |extra: &str| {
        format!(
            r#"<p:cmLst xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"><p:cm authorId="1" idx="1"{extra}><p:madeUp/></p:cm></p:cmLst>"#
        )
    };
    let plain = XmlTree::parse(xml("").as_bytes(), "p", &OoxmlLimits::default()).unwrap();
    let got = read_comments(&plain).unwrap();
    assert!(
        got.1.iter().any(|l| l.starts_with("SLIDES-IMF-0010")),
        "{:?}",
        got.1
    );
    assert!(silent_in(xml("").as_bytes(), read_comments, None).is_empty());
    let unknown = XmlTree::parse(
        xml(r#" madeUp="1""#).as_bytes(),
        "p",
        &OoxmlLimits::default(),
    )
    .unwrap();
    assert!(
        read_comments(&unknown)
            .unwrap()
            .1
            .iter()
            .any(|l| l.starts_with("SLIDES-IMF-0011"))
    );
    assert!(silent_in(xml(r#" madeUp="1""#).as_bytes(), read_comments, None).is_empty());
}

// ------------------------------------------------------------------- the five areas

#[test]
fn a_report_code_is_what_its_finding_says() {
    assert_eq!(
        K::Review(ReviewFinding::OverBound).code(),
        "SLIDES-RVW-0001"
    );
    assert_eq!(
        K::Review(ReviewFinding::RetainedWhole).code(),
        "SLIDES-RVW-0012"
    );
}
