//! Tier 1F import: every enum value and every row of `docs/spec/TEXT.md`, read from the
//! checklist at test time; stored lexemes; hostile text; nothing from a document in a
//! diagnostic.

use misty_slides_import::color::Findings as ColorFindings;
use misty_slides_import::properties::{Findings, ImportFindingKind as K, ImportLimits};
use misty_slides_import::slide::{SlideLimits, import_slide_part};
use misty_slides_model::slide::SlideKind;
use misty_slides_model::text::{Autofit, CharacterProperties};
use misty_slides_ooxml::{OoxmlLimits, Relationship, TargetMode, XmlTree};

include!("text_tables.inc");

fn rels() -> Vec<Relationship> {
    let make = |id: &str, kind: &str, target: &str, mode| Relationship {
        id: id.to_owned(),
        rel_type: format!("{NS_R}/{kind}"),
        target: target.to_owned(),
        mode,
    };
    vec![
        make(
            "rId2",
            "hyperlink",
            "https://example.invalid/",
            TargetMode::External,
        ),
        make("rId3", "image", "../media/image1.png", TargetMode::Internal),
    ]
}

/// A body, as the shape on a slide reads it, and what was noticed.
fn read(body: &str) -> (TextBody, Findings, ColorFindings) {
    let xml = slide_with_body(body);
    let tree = XmlTree::parse(xml.as_bytes(), "s.xml", &OoxmlLimits::default())
        .unwrap_or_else(|e| panic!("{e}: {body}"));
    let limits = ImportLimits::default();
    let mut findings = Findings::new(limits.max_findings);
    let mut color = ColorFindings::default();
    let part = import_slide_part(
        &tree,
        "s.xml",
        &rels(),
        SlideKind::Slide,
        0,
        &SlideLimits::default(),
        &limits,
        &mut findings,
        &mut color,
    )
    .unwrap();
    let shape = &part.shape_tree().unwrap().children[0];
    (
        (**shape.text_body.as_ref().unwrap()).clone(),
        findings,
        color,
    )
}

#[test]
fn every_enum_value_in_the_text_rows_is_read_and_a_bad_one_is_reported() {
    let rows = enum_rows();
    assert!(rows.len() >= 100, "{} enum values in TEXT", rows.len());
    assert_eq!(
        rows.iter()
            .filter(|(t, _)| t == "ST_TextAutonumberScheme")
            .count(),
        41
    );
    for (simple_type, value) in &rows {
        let case = enum_case(simple_type);
        let (body, findings, _) = read(&(case.xml)(value));
        assert_eq!(
            (case.get)(&body).as_deref(),
            Some(value.as_str()),
            "{simple_type} {value}"
        );
        assert!(
            !findings
                .iter()
                .any(|f| matches!(f.kind, K::MalformedValue | K::OutOfRange)),
            "{simple_type} {value}: {findings:?}"
        );
    }
    let mut types: Vec<&String> = rows.iter().map(|(t, _)| t).collect();
    types.dedup();
    for simple_type in types {
        let case = enum_case(simple_type);
        let (body, findings, _) = read(&(case.xml)("notAValue"));
        assert_eq!((case.get)(&body), None, "{simple_type}");
        assert!(
            findings.iter().any(|f| f.kind == K::MalformedValue),
            "{simple_type}: a value no schema allows is reported"
        );
    }
}

#[test]
fn every_row_of_the_text_area_is_modelled_or_reported() {
    let rows = property_rows();
    assert!(rows.len() >= 130, "{} rows in TEXT", rows.len());
    let mut checked = 0;
    for id in &rows {
        let Some(row) = text_row(id) else { continue };
        checked += 1;
        let (base, _, _) = read(&row.base);
        let (with, findings, color) = read(&row.with);
        assert!(
            !findings.iter().any(|f| matches!(
                f.kind,
                K::MalformedValue | K::OutOfRange | K::RetainedAttribute
            )),
            "{id}: {findings:?}"
        );
        assert_eq!(color.total, 0, "{id}: {:?}", color.items);
        match row.outcome {
            Outcome::Modelled => {
                assert_ne!(base, with, "{id} is not in the model");
                assert!(
                    !findings.iter().any(|f| f.kind == K::RetainedElement),
                    "{id}: {findings:?}"
                );
            }
            Outcome::Reported => {
                assert_eq!(base, with, "{id}");
                assert!(
                    findings.has(K::RetainedElement, row.element),
                    "{id} is not reported: {findings:?}"
                );
            }
        }
    }
    assert!(checked >= 130, "{checked} rows checked");
}

#[test]
fn absent_stays_absent_in_every_text_struct() {
    let (body, findings, _) = read("<a:bodyPr/><a:p><a:pPr/><a:r><a:rPr/><a:t>x</a:t></a:r></a:p>");
    assert!(findings.is_empty(), "{findings:?}");
    assert_eq!(body.properties, Some(Default::default()));
    let p = &body.paragraphs[0];
    assert_eq!(
        p.properties.as_deref(),
        Some(&ParagraphProperties::default())
    );
    let TextItem::Run(run) = &p.items[0] else {
        panic!("not a run");
    };
    assert_eq!(
        run.properties.as_deref(),
        Some(&CharacterProperties::default())
    );
    assert_eq!(p.end_properties, None);
}

#[test]
fn a_percentage_in_either_form_means_the_same() {
    for value in ["62500", "62.5%"] {
        let (body, findings, _) = read(&format!(
            r#"<a:bodyPr><a:normAutofit fontScale="{value}"/></a:bodyPr><a:p/>"#
        ));
        assert!(findings.is_empty(), "{findings:?}");
        let Some(Autofit::Normal { font_scale, .. }) = body.properties.unwrap().autofit else {
            panic!("no autofit");
        };
        let scale = font_scale.unwrap();
        assert_eq!(scale.written(), Some(value), "stored as written");
        assert_eq!(percent_value(&scale), 62_500);
    }
}

#[test]
fn a_value_out_of_its_range_is_reported_and_left_out() {
    for (body, attribute) in [
        (r#"<a:bodyPr numCol="17"/><a:p/>"#, "numCol"),
        (r#"<a:bodyPr numCol="0"/><a:p/>"#, "numCol"),
        (r#"<a:bodyPr spcCol="-1"/><a:p/>"#, "spcCol"),
        (r#"<a:bodyPr lIns="9999999999"/><a:p/>"#, "lIns"),
        (
            r#"<a:bodyPr><a:normAutofit fontScale="999"/></a:bodyPr><a:p/>"#,
            "fontScale",
        ),
        (
            r#"<a:bodyPr><a:normAutofit fontScale="100001"/></a:bodyPr><a:p/>"#,
            "fontScale",
        ),
        (r#"<a:bodyPr/><a:p><a:pPr lvl="9"/></a:p>"#, "lvl"),
        (r#"<a:bodyPr/><a:p><a:pPr marL="-1"/></a:p>"#, "marL"),
        (
            r#"<a:bodyPr/><a:p><a:pPr indent="51206401"/></a:p>"#,
            "indent",
        ),
        (
            r#"<a:bodyPr/><a:p><a:pPr><a:buAutoNum type="arabicPlain" startAt="32768"/></a:pPr></a:p>"#,
            "startAt",
        ),
        (
            r#"<a:bodyPr/><a:p><a:pPr><a:buSzPct val="24999"/></a:pPr></a:p>"#,
            "val",
        ),
        (
            r#"<a:bodyPr/><a:p><a:pPr><a:buSzPts val="99"/></a:pPr></a:p>"#,
            "val",
        ),
        (
            r#"<a:bodyPr/><a:p><a:pPr><a:lnSpc><a:spcPts val="158401"/></a:lnSpc></a:pPr></a:p>"#,
            "val",
        ),
        (
            r#"<a:bodyPr/><a:p><a:r><a:rPr sz="99"/><a:t>x</a:t></a:r></a:p>"#,
            "sz",
        ),
        (
            r#"<a:bodyPr/><a:p><a:r><a:rPr kern="400001"/><a:t>x</a:t></a:r></a:p>"#,
            "kern",
        ),
        (
            r#"<a:bodyPr/><a:p><a:r><a:rPr spc="400001"/><a:t>x</a:t></a:r></a:p>"#,
            "spc",
        ),
    ] {
        let (read_body, findings, _) = read(body);
        assert!(
            findings
                .iter()
                .any(|f| matches!(f.kind, K::OutOfRange | K::MalformedValue)
                    && f.attribute.as_deref() == Some(attribute)),
            "{body}: {findings:?}"
        );
        // Left out: the same as if the file had not said it.
        let start = body.find(&format!(r#" {attribute}=""#)).unwrap();
        let open = start + attribute.len() + 3;
        let end = open + body[open..].find('"').unwrap() + 1;
        let (without, _, _) = read(&format!("{}{}", &body[..start], &body[end..]));
        assert_eq!(read_body, without, "{body}");
    }
}

#[test]
fn more_tab_stops_than_the_schema_allows_are_kept_and_reported() {
    let tabs = "<a:tab/>".repeat(33);
    let (body, findings, _) = read(&format!(
        "<a:bodyPr/><a:p><a:pPr><a:tabLst>{tabs}</a:tabLst></a:pPr></a:p>"
    ));
    assert_eq!(first_paragraph(&body).tabs.as_ref().unwrap().len(), 33);
    assert!(findings.has(K::OutOfRange, "tabLst"), "{findings:?}");
}

/// `docs/21` states what a run costs at the bound; this holds the figure.
#[test]
fn a_run_costs_what_the_limits_page_says() {
    assert!(
        size_of::<CharacterProperties>() <= 400,
        "{}",
        size_of::<CharacterProperties>()
    );
    assert!(size_of::<TextItem>() <= 96, "{}", size_of::<TextItem>());
    assert!(
        size_of::<ParagraphProperties>() <= 360,
        "{}",
        size_of::<ParagraphProperties>()
    );
}

#[test]
fn a_universal_measure_on_spc_keeps_its_unit() {
    let (body, findings, _) =
        read(r#"<a:bodyPr/><a:p><a:r><a:rPr spc="-1.5pt"/><a:t>x</a:t></a:r></a:p>"#);
    assert!(findings.is_empty(), "{findings:?}");
    let spacing = first_run(&body).spacing.as_ref().unwrap();
    assert_eq!(
        (spacing.value().0, spacing.written()),
        (-150, Some("-1.5pt"))
    );
}

#[test]
fn a_hyperlinks_colour_extension_is_read_and_its_ext_list_kept() {
    use misty_slides_model::shape::HyperlinkColor;
    let (body, findings, _) = read(
        r#"<a:bodyPr/><a:p><a:r><a:rPr lang="en-US"><a:hlinkClick r:id="rId2"><a:extLst><a:ext uri="{A12FA001-AC4F-418D-AE19-62706E023703}"><ahyp:hlinkClr xmlns:ahyp="http://schemas.microsoft.com/office/drawing/2018/hyperlinkcolor" val="tx"/></a:ext></a:extLst></a:hlinkClick></a:rPr><a:t>link</a:t></a:r></a:p>"#,
    );
    let TextItem::Run(run) = &body.paragraphs[0].items[0] else {
        panic!("not a run");
    };
    let link = run
        .properties
        .as_ref()
        .unwrap()
        .hyperlink_click
        .as_ref()
        .unwrap();
    assert_eq!(link.color, Some(HyperlinkColor::Text));
    assert!(findings.has(K::RetainedElement, "extLst"), "{findings:?}");
}
