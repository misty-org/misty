// SPDX-License-Identifier: Apache-2.0
//! (and the export half).
//! `chart_part_writer.rs` closed this for the body: a chart the editor minted
//! unreadable content — the same defect, on the surfaces the body's fix did not
//! reach.
//! The surfaces are enumerated rather than sampled (absence from a

use std::collections::BTreeMap;

use misty_office::docs::export::{
    export_document, write_document, write_document_with_retained_parts,
};
use misty_office::docs::import::{RetainedPart, RetainedParts};
use misty_office::docs::model::NodeId;
use misty_office::docs::model::v1::{
    Axis, AxisKind, AxisPosition, BarDirection, BarGrouping, BlockNode, Chart, ChartCoverage,
    ChartGroup, ChartGroupKind, ChartId, ChartText, ChartValue, Comment, CommentId, DataRange,
    Definitions, DisplayBlanks, Document, EmbeddedKind, EmbeddedObject, EmbeddedPart, Extent,
    ExternalTarget, GroupChild, GroupTextBox, GroupTransform, HeaderFooter, HeaderFooterId,
    HeaderFooterKind, HeaderFooterRef, Hyperlink, HyperlinkTarget, InlineNode, Legend,
    LegendPosition, Note, NoteId, PageMargins, PageSize, Paragraph, ParagraphProperties, PlotArea,
    PointEmu, Run, RunProperties, SectionBoundary, SectionColumns, SectionId, Series,
    ShapeGeometry, WordprocessingGroup,
};
use misty_office::docs::ooxml::{DocxPackage, PackageLimits};

const CHART_PART: &str = "word/charts/chart9.xml";
const CHART_REL_ID: &str = "rId1";
const CHART_CT: &str = "application/vnd.openxmlformats-officedocument.drawingml.chart+xml";
const CHART_REL_TYPE: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/chart";

fn id(counter: u64) -> NodeId {
    NodeId::from_parts(1, counter).expect("a test node id")
}

fn chart_anchor() -> NodeId {
    id(201)
}

fn chart_object(object: NodeId) -> EmbeddedObject {
    EmbeddedObject {
        id: object,
        kind: EmbeddedKind::Chart,
        part: EmbeddedPart {
            relationship_id: CHART_REL_ID.to_owned(),
            relationship_type: CHART_REL_TYPE.to_owned(),
            part_name: CHART_PART.to_owned(),
        },
        extra_parts: Vec::new(),
        preview: None,
        extent: Extent {
            width_emu: 4_572_000,
            height_emu: 2_743_200,
        },
        prog_id: None,
        anchor: None,
        relative_height: None,
    }
}

fn chart_paragraph(seed: u64, extra: Vec<InlineNode>) -> BlockNode {
    let mut inlines = vec![InlineNode::EmbeddedObject(Box::new(chart_object(
        chart_anchor(),
    )))];
    inlines.extend(extra);
    BlockNode::Paragraph(Paragraph {
        id: id(seed),
        properties: ParagraphProperties::default().into(),
        inlines,
    })
}

fn projection(object: NodeId, coverage: ChartCoverage) -> Chart {
    Chart {
        font: None,
        chart_retained: Default::default(),
        namespaces: Default::default(),
        space_retained: Default::default(),
        object,
        coverage,
        title: None,
        auto_title_deleted: true,
        plot_area: PlotArea {
            retained: Default::default(),
            groups: vec![ChartGroup {
                retained: Default::default(),
                kind: ChartGroupKind::Bar {
                    direction: BarDirection::Column,
                    grouping: BarGrouping::Clustered,
                    gap_width: 150,
                    overlap: -27,
                },
                series: vec![Series {
                    index: 0,
                    order: 0,
                    name: Some(ChartText {
                        text: "Series 1".to_owned(),
                        formula: None,
                    }),
                    categories: Some(DataRange {
                        formula: None,
                        point_count: 2,
                        points: vec![
                            (0, ChartValue::Text("1st Qtr".to_owned())),
                            (1, ChartValue::Text("2nd Qtr".to_owned())),
                        ],
                        number_format: None,
                    }),
                    values: DataRange {
                        formula: None,
                        point_count: 2,
                        points: vec![
                            (0, ChartValue::Number("4.3".to_owned())),
                            (1, ChartValue::Number("2.5".to_owned())),
                        ],
                        number_format: None,
                    },
                    ..Series::default()
                }],
                axis_ids: vec![1, 2],
                vary_colors: false,
            }],
            axes: vec![
                Axis {
                    id: 1,
                    kind: AxisKind::Category,
                    position: Some(AxisPosition::Bottom),
                    cross_axis_id: Some(2),
                    ..Axis::default()
                },
                Axis {
                    id: 2,
                    kind: AxisKind::Value,
                    position: Some(AxisPosition::Left),
                    cross_axis_id: Some(1),
                    ..Axis::default()
                },
            ],
        },
        legend: Some(Legend {
            font: None,
            retained: Default::default(),
            position: LegendPosition::Bottom,
            overlay: false,
        }),
        plot_visible_only: true,
        display_blanks_as: DisplayBlanks::Gap,
        vary_colors: false,
        external_data: None,
        dirty: false,
    }
}

fn section(header: Option<HeaderFooterId>, footer: Option<HeaderFooterId>) -> SectionBoundary {
    SectionBoundary {
        id: SectionId::new(id(90)),
        page_size: PageSize {
            width_twips: 12240,
            height_twips: 15840,
        },
        page_margins: PageMargins {
            top_twips: 1440,
            bottom_twips: 1440,
            start_twips: 1440,
            end_twips: 1440,
            header_twips: Some(720),
            footer_twips: Some(720),
            gutter_twips: None,
        },
        columns: SectionColumns {
            count: 1,
            space_twips: None,
            separator: None,
            equal_width: None,
            columns: Vec::new(),
        },
        headers: header
            .map(|reference| {
                vec![HeaderFooterRef {
                    kind: HeaderFooterKind::Default,
                    reference,
                }]
            })
            .unwrap_or_default(),
        footers: footer
            .map(|reference| {
                vec![HeaderFooterRef {
                    kind: HeaderFooterKind::Default,
                    reference,
                }]
            })
            .unwrap_or_default(),
        section_type: None,
        title_page: None,
        vertical_alignment: None,
        page_numbering: Default::default(),
        doc_grid: Default::default(),
        orientation: None,
        paper_source: Default::default(),
        page_borders: Default::default(),
        line_numbering: Default::default(),
        watermark: None,
        footnote_props: Default::default(),
        endnote_props: Default::default(),
        text_direction: None,
        bidi: false,
        section_change: None,
    }
}

fn empty_body() -> Vec<BlockNode> {
    vec![BlockNode::Paragraph(Paragraph {
        id: id(2),
        properties: ParagraphProperties::default().into(),
        inlines: Vec::new(),
    })]
}

struct Surface {
    name: &'static str,
    part: &'static str,
    place: fn(Chart, Vec<InlineNode>) -> Document,
}

const SURFACES: [Surface; 5] = [
    Surface {
        name: "a header",
        part: "word/header1.xml",
        place: place_in_header,
    },
    Surface {
        name: "a footer",
        part: "word/footer1.xml",
        place: place_in_footer,
    },
    Surface {
        name: "a footnote",
        part: "word/footnotes.xml",
        place: place_in_footnote,
    },
    Surface {
        name: "an endnote",
        part: "word/endnotes.xml",
        place: place_in_endnote,
    },
    Surface {
        name: "a comment",
        part: "word/comments.xml",
        place: place_in_comment,
    },
];

fn document_from(definitions: Definitions) -> Document {
    Document::new(id(1), empty_body(), definitions)
        .expect("a chart object plus its projection is a valid document")
}

fn with_projection(projection: Chart) -> Definitions {
    let mut definitions = Definitions::default();
    definitions.charts.insert(ChartId::new(id(4)), projection);
    definitions
}

fn place_in_header(projection: Chart, extra: Vec<InlineNode>) -> Document {
    let header = HeaderFooterId::new(id(100));
    let mut definitions = with_projection(projection);
    definitions.headers.insert(
        header,
        HeaderFooter {
            blocks: vec![chart_paragraph(200, extra)],
        },
    );
    definitions.sections = vec![section(Some(header), None)];
    document_from(definitions)
}

fn place_in_footer(projection: Chart, extra: Vec<InlineNode>) -> Document {
    let footer = HeaderFooterId::new(id(101));
    let mut definitions = with_projection(projection);
    definitions.footers.insert(
        footer,
        HeaderFooter {
            blocks: vec![chart_paragraph(210, extra)],
        },
    );
    definitions.sections = vec![section(None, Some(footer))];
    document_from(definitions)
}

fn place_in_footnote(projection: Chart, extra: Vec<InlineNode>) -> Document {
    let mut definitions = with_projection(projection);
    definitions.footnotes.insert(
        NoteId::new(id(102)),
        Note {
            blocks: vec![chart_paragraph(220, extra)],
        },
    );
    document_from(definitions)
}

fn place_in_endnote(projection: Chart, extra: Vec<InlineNode>) -> Document {
    let mut definitions = with_projection(projection);
    definitions.endnotes.insert(
        NoteId::new(id(103)),
        Note {
            blocks: vec![chart_paragraph(230, extra)],
        },
    );
    document_from(definitions)
}

fn place_in_comment(projection: Chart, extra: Vec<InlineNode>) -> Document {
    let mut definitions = with_projection(projection);
    definitions.comments.insert(
        CommentId::new(id(104)),
        Comment {
            blocks: vec![chart_paragraph(240, extra)],
            ..Comment::default()
        },
    );
    document_from(definitions)
}

fn chart_reference_ids(part: &[u8]) -> Vec<String> {
    use quick_xml::Reader;
    use quick_xml::events::Event;

    let mut reader = Reader::from_reader(part);
    let mut buffer = Vec::new();
    let mut ids = Vec::new();
    loop {
        match reader.read_event_into(&mut buffer) {
            Ok(Event::Eof) => break,
            Ok(Event::Start(element) | Event::Empty(element)) => {
                if element.name().as_ref() == b"c:chart" {
                    for attribute in element.attributes().flatten() {
                        if attribute.key.as_ref() == b"r:id" {
                            ids.push(String::from_utf8_lossy(&attribute.value).into_owned());
                        }
                    }
                }
            }
            Ok(_) => {}
            Err(error) => panic!("the written part must parse: {error}"),
        }
        buffer.clear();
    }
    ids
}

const CHART_CONTENT: [(&str, &str); 5] = [
    ("chart family", "<c:barChart>"),
    ("series", "<c:ser>"),
    ("series name", "Series 1"),
    ("cached categories", "1st Qtr"),
    ("legend", "<c:legend>"),
];

fn assert_chart_resolves_from(package: &mut DocxPackage, surface: &str, part: &str) {
    let bytes = package
        .read_part(part)
        .unwrap_or_else(|_| panic!("{surface}: {part} must be in the package"));

    let referenced = chart_reference_ids(&bytes);
    assert_eq!(
        referenced.len(),
        1,
        "link 1 ({surface}): {part} must carry exactly one `c:chart r:id`, got {referenced:?}"
    );
    let rel_id = &referenced[0];

    let relationships = package
        .part_relationships(part)
        .unwrap_or_else(|error| panic!("link 2 ({surface}): {part}'s rels must resolve: {error}"));
    let resolved = relationships
        .iter()
        .find(|rel| &rel.id == rel_id)
        .unwrap_or_else(|| {
            panic!(
                "link 2 ({surface}): {part} references {rel_id}, which its own relationship part \
                 does not declare — an `r:id` resolving to nothing is what Word reports as \
                 unreadable content. Declared: {:?}",
                relationships.iter().map(|rel| &rel.id).collect::<Vec<_>>()
            )
        });
    assert_eq!(
        resolved.relationship_type, CHART_REL_TYPE,
        "link 2 ({surface}): {rel_id} must be a chart relationship, not whatever else took the id"
    );
    let part_name = resolved.resolved_part.clone().unwrap_or_else(|| {
        panic!("link 2 ({surface}): the target must resolve inside the package")
    });
    assert_eq!(
        part_name, CHART_PART,
        "link 2 ({surface}): the relationship must resolve to the part name the model named, so \
         the part written and the part referenced cannot disagree"
    );

    let chart_part = package
        .read_part(&part_name)
        .unwrap_or_else(|_| panic!("link 3 ({surface}): {part_name} must be in the package"));
    let chart_text = String::from_utf8_lossy(&chart_part);
    assert!(
        chart_text.starts_with("<c:chartSpace"),
        "link 3 ({surface}): the resolved part must be a chart space"
    );
    for (what, needle) in CHART_CONTENT {
        assert!(
            chart_text.contains(needle),
            "link 3 ({surface}): the written chart part carries no {what} — `{needle}` is \
             absent, so the part validates while the chart is empty. Part:\n{chart_text}"
        );
    }

    assert_eq!(
        package.content_type(&part_name),
        Some(CHART_CT),
        "link 4 ({surface}): without the Override the part falls through the `.xml` Default to \
         application/xml and Word refuses the package"
    );
}

#[test]
fn a_chart_on_every_block_container_resolves_to_the_part_the_export_generated() {
    for surface in &SURFACES {
        let document = (surface.place)(
            projection(chart_anchor(), ChartCoverage::Complete),
            Vec::new(),
        );
        let written = write_document(&document, &BTreeMap::new())
            .unwrap_or_else(|error| panic!("{}: the document writes: {error}", surface.name));
        let mut package = DocxPackage::open(&written, PackageLimits::default())
            .unwrap_or_else(|error| panic!("{}: the package opens: {error}", surface.name));
        assert_chart_resolves_from(&mut package, surface.name, surface.part);
    }
}

#[test]
fn a_chart_with_no_part_leaves_no_reference_on_any_block_container() {
    for surface in &SURFACES {
        let document = (surface.place)(
            projection(chart_anchor(), ChartCoverage::Partial),
            Vec::new(),
        );
        let export = export_document(&document, &BTreeMap::new())
            .unwrap_or_else(|error| panic!("{}: the document writes: {error}", surface.name));
        let mut package = DocxPackage::open(&export.bytes, PackageLimits::default())
            .unwrap_or_else(|error| panic!("{}: the package opens: {error}", surface.name));
        let bytes = package
            .read_part(surface.part)
            .unwrap_or_else(|_| panic!("{}: {} must be written", surface.name, surface.part));
        assert!(
            chart_reference_ids(&bytes).is_empty(),
            "{}: {} must not reference a chart part the package does not contain — that \
             dangling `r:id` is the defect itself",
            surface.name,
            surface.part
        );
        let declared = package
            .part_relationships(surface.part)
            .map(|rels| {
                rels.iter()
                    .any(|rel| rel.relationship_type == CHART_REL_TYPE)
            })
            .unwrap_or(false);
        assert!(
            !declared,
            "{}: {} must not declare a chart relationship whose part is absent",
            surface.name, surface.part
        );
        let reported: Vec<&str> = export
            .report
            .entries
            .iter()
            .map(|entry| entry.feature.as_str())
            .collect();
        assert!(
            reported.contains(&"docx.export.chart.partial_coverage_not_regenerated"),
            "{}: the refusal to regenerate must be REPORTED, not silent; got {reported:?}",
            surface.name
        );
    }
}

#[test]
fn a_retained_chart_part_on_a_running_surface_is_copied_and_still_referenced() {
    let verbatim = br#"<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart"><c:chart><c:plotArea><c:layout/></c:plotArea></c:chart><!-- retained --></c:chartSpace>"#;
    let retained = RetainedParts {
        theme: None,
        parts: vec![RetainedPart {
            part_name: CHART_PART.to_owned(),
            content_type: Some(CHART_CT.to_owned()),
            bytes: verbatim.to_vec(),
            rels: None,
        }],
        ..RetainedParts::default()
    };
    for surface in &SURFACES {
        let document = (surface.place)(
            projection(chart_anchor(), ChartCoverage::Complete),
            Vec::new(),
        );
        let written = write_document_with_retained_parts(&document, &BTreeMap::new(), &retained)
            .unwrap_or_else(|error| panic!("{}: the document writes: {error}", surface.name));
        let mut package = DocxPackage::open(&written, PackageLimits::default())
            .unwrap_or_else(|error| panic!("{}: the package opens: {error}", surface.name));
        assert_eq!(
            package.read_part(CHART_PART).expect("the chart part reads"),
            verbatim.to_vec(),
            "{}: a retained chart part must come back byte-identical, not regenerated",
            surface.name
        );
        let bytes = package.read_part(surface.part).expect("the surface reads");
        assert_eq!(
            chart_reference_ids(&bytes).len(),
            1,
            "{}: a retained chart is still referenced from its surface",
            surface.name
        );
        assert!(
            package
                .part_relationships(surface.part)
                .expect("the surface's rels resolve")
                .iter()
                .any(|rel| rel.relationship_type == CHART_REL_TYPE),
            "{}: the surface must declare the relationship for a retained chart too",
            surface.name
        );
    }
}

#[test]
fn a_running_part_does_not_hand_a_charts_id_to_a_hyperlink() {
    let link = InlineNode::Hyperlink(Box::new(Hyperlink {
        id: id(300),
        target: HyperlinkTarget::External(ExternalTarget {
            url: "https://example.invalid/".to_owned(),
            anchor: None,
        }),
        tooltip: None,
        inlines: vec![InlineNode::Run(Run {
            id: id(301),
            properties: RunProperties::default().into(),
            text: "link".to_owned(),
        })],
        history: false,
    }));
    for surface in &SURFACES {
        let document = (surface.place)(
            projection(chart_anchor(), ChartCoverage::Complete),
            vec![link.clone()],
        );
        let written = write_document(&document, &BTreeMap::new())
            .unwrap_or_else(|error| panic!("{}: the document writes: {error}", surface.name));
        let mut package = DocxPackage::open(&written, PackageLimits::default())
            .unwrap_or_else(|error| panic!("{}: the package opens: {error}", surface.name));
        let relationships = package
            .part_relationships(surface.part)
            .expect("the surface's rels resolve");
        let mut ids: Vec<&String> = relationships.iter().map(|rel| &rel.id).collect();
        let total = ids.len();
        ids.sort();
        ids.dedup();
        assert_eq!(
            ids.len(),
            total,
            "{}: {} declares a relationship id twice — the chart writes its id \
             verbatim and the hyperlink minted the same one. Declared: {:?}",
            surface.name,
            surface.part,
            relationships
                .iter()
                .map(|rel| (&rel.id, &rel.relationship_type))
                .collect::<Vec<_>>()
        );
        let holder = relationships
            .iter()
            .find(|rel| rel.id == CHART_REL_ID)
            .unwrap_or_else(|| panic!("{}: {CHART_REL_ID} must be declared", surface.name));
        assert_eq!(
            holder.relationship_type, CHART_REL_TYPE,
            "{}: {CHART_REL_ID} is the chart's verbatim id; a hyperlink minted into it makes the \
             chart's `r:id` resolve to the hyperlink",
            surface.name
        );
        assert!(
            relationships
                .iter()
                .any(|rel| rel.relationship_type.ends_with("/hyperlink")),
            "{}: the hyperlink must still be declared, under a different id",
            surface.name
        );
        assert_chart_resolves_from(&mut package, surface.name, surface.part);
    }
}

#[test]
fn a_chart_inside_a_grouped_text_box_declares_its_relationship() {
    let extent = Extent {
        width_emu: 4_572_000,
        height_emu: 2_743_200,
    };
    let group = WordprocessingGroup {
        id: id(400),
        anchor: None,
        relative_height: None,
        extent,
        transform: GroupTransform {
            offset: PointEmu { x_emu: 0, y_emu: 0 },
            extent,
            child_offset: PointEmu { x_emu: 0, y_emu: 0 },
            child_extent: extent,
            rotation: None,
            flip_h: false,
            flip_v: false,
        },
        hyperlink: None,
        children: vec![GroupChild::TextBox(GroupTextBox {
            id: id(401),
            offset: PointEmu { x_emu: 0, y_emu: 0 },
            extent,
            rotation: None,
            flip_h: false,
            flip_v: false,
            geometry: ShapeGeometry::Rectangle,
            preset: None,
            adjustments: Vec::new(),
            fill: None,
            border: None,
            body_properties: Default::default(),
            hyperlink: None,
            blocks: vec![chart_paragraph(410, Vec::new())],
            shadow: None,
        })],
    };
    let mut definitions = with_projection(projection(chart_anchor(), ChartCoverage::Complete));
    definitions.sections = vec![section(None, None)];
    let document = Document::new(
        id(1),
        vec![BlockNode::Paragraph(Paragraph {
            id: id(2),
            properties: ParagraphProperties::default().into(),
            inlines: vec![InlineNode::Group(Box::new(group))],
        })],
        definitions,
    )
    .expect("a grouped text box holding a chart is a valid document");
    let written = write_document(&document, &BTreeMap::new()).expect("the document writes");
    let mut package =
        DocxPackage::open(&written, PackageLimits::default()).expect("the package opens");
    assert_chart_resolves_from(&mut package, "a grouped text box", "word/document.xml");
}
