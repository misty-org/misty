//! Tier 1I import: `p:timing` and `p:transition` read whole, in `mc:AlternateContent` with
//! both branches, every limit leaving the deck open, targets by `spid`, nothing read past.

use std::collections::HashSet;

use misty_slides_import::color::Findings as ColorFindings;
use misty_slides_import::properties::{Findings, ImportLimits};
use misty_slides_import::slide::{SlideLimits, import_slide_part};
use misty_slides_model::slide::{SlideKind, SlidePart};
use misty_slides_model::timing::*;
use misty_slides_model::transition::*;
use misty_slides_ooxml::{ElementId, OoxmlLimits, XmlTree};

const PART: &str = "ppt/slides/slide1.xml";

// --- A silent drop fails here (`docs/06`, per-tier gate 6) ---------------------------

type Report = (SlidePart, Vec<String>, Vec<String>);

fn read(xml: &[u8]) -> Option<Report> {
    let tree = XmlTree::parse(xml, PART, &OoxmlLimits::default()).ok()?;
    let import = ImportLimits::default();
    let mut findings = Findings::new(import.max_findings);
    let mut color = ColorFindings::default();
    let part = import_slide_part(
        &tree,
        PART,
        &[],
        SlideKind::Slide,
        0,
        &SlideLimits::default(),
        &import,
        &mut findings,
        &mut color,
    )
    .ok()?;
    let report = findings
        .iter()
        .map(|f| format!("{} {} {:?}", f.kind.code(), f.element, f.attribute))
        .collect();
    let colors = color
        .items
        .iter()
        .map(|f| format!("{} {} {}", f.kind.code(), f.element, f.detail))
        .collect();
    Some((part, report, colors))
}

fn local(name: &str) -> &str {
    name.rsplit(':').next().unwrap_or(name)
}

/// Walk from each `transition`, `timing` or branch at the root. Taking away any element or
/// attribute must change the model or the report, or the reader saw past it.
fn silent_in(xml: &[u8], tried: &mut HashSet<(String, String, String)>) -> Vec<String> {
    let whole = XmlTree::parse(xml, PART, &OoxmlLimits::default()).unwrap();
    let as_read = read(xml).unwrap();
    let mut silent = Vec::new();
    let mut stack: Vec<(ElementId, Vec<String>)> = whole
        .child_elements(whole.root())
        .into_iter()
        .filter(|id| {
            matches!(
                local(whole.qualified_name(*id)),
                "transition" | "timing" | "AlternateContent"
            )
        })
        .map(|id| (id, vec![local(whole.qualified_name(id)).to_owned()]))
        .collect();
    while let Some((parent, above)) = stack.pop() {
        for kid in whole.child_elements(parent) {
            let name = whole.qualified_name(kid).to_owned();
            let held = whole.qualified_name(parent).to_owned();
            let mut path = above.clone();
            path.push(local(&name).to_owned());
            stack.push((kid, path));
            // A colour's own reader has its tier's test.
            if above.iter().any(|a| a == "extLst") {
                continue;
            }
            let attrs = whole.attributes(kid, PART).unwrap();
            if tried.insert((held.clone(), name.clone(), String::new())) {
                let mut gone = whole.clone();
                gone.remove_child(parent, kid);
                if read(&gone.to_bytes()).as_ref() == Some(&as_read) {
                    silent.push(format!("<{name}> in <{held}>"));
                }
            }
            for (attr, _) in attrs {
                if attr == "xmlns" || attr.starts_with("xmlns:") {
                    continue;
                }
                if !tried.insert((held.clone(), name.clone(), attr.clone())) {
                    continue;
                }
                let mut gone = whole.clone();
                gone.remove_attribute(kid, &attr);
                if read(&gone.to_bytes()).as_ref() == Some(&as_read) {
                    silent.push(format!("<{name}>/@{attr} in <{held}>"));
                }
            }
        }
    }
    silent
}

/// The check itself: a timing element nothing knows is noticed, and so is its going.
#[test]
fn the_silent_drop_check_sees_a_real_drop() {
    let slide = |extra: &str| {
        format!(
            r#"<p:sld xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"><p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/></p:spTree></p:cSld><p:timing{extra}><p:tnLst/></p:timing></p:sld>"#
        )
    };
    let plain = read(slide("").as_bytes()).unwrap();
    let extra = read(slide(r#" madeUp="1""#).as_bytes()).unwrap();
    assert_ne!(plain, extra);
    let mut tried = HashSet::new();
    assert_eq!(
        silent_in(slide(r#" madeUp="1""#).as_bytes(), &mut tried),
        Vec::<String>::new()
    );
}

/// Commands, formulas, paths and filters are file content. None reaches a report.
#[test]
fn no_finding_or_message_carries_text_from_timing() {
    let marker = "SECRETMARKER";
    let xml = format!(
        r#"<p:sld xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/></p:spTree></p:cSld><p:transition spd="{marker}"><p:{marker}/></p:transition><p:timing {marker}="1"><p:tnLst><p:par><p:cTn id="{marker}" tmFilter="{marker}" presetClass="{marker}"><p:childTnLst><p:cmd type="{marker}" cmd="{marker}"><p:{marker}/></p:cmd><p:anim by="{marker}"><p:cBhvr rctx="{marker}"><p:attrNameLst><p:attrName>{marker}</p:attrName></p:attrNameLst><p:tgtEl><p:sndTgt r:embed="{marker}" name="{marker}"/></p:tgtEl></p:cBhvr></p:anim><p:animMotion path="{marker}" ptsTypes="{marker}"/></p:childTnLst></p:cTn></p:par></p:tnLst></p:timing></p:sld>"#
    );
    let (_, report, _) = read(xml.as_bytes()).unwrap();
    assert!(!report.is_empty());
    for line in &report {
        assert!(!line.contains(marker), "{line}");
    }
}
