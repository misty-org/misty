// SPDX-License-Identifier: Apache-2.0

use std::collections::BTreeMap;
use std::io::Cursor;

use crate::docs::import::RetainedParts;
use crate::docs::model::strip_xml_forbidden;
use crate::docs::model::v1::GroupChild;
use crate::docs::model::v1::WordprocessingGroup;
use crate::docs::model::v1::{
    Axis, AxisKind, AxisOrientation, AxisPosition, BarDirection, BarGrouping, BlockNode, Chart,
    ChartGroup, ChartGroupKind, ChartLine, ChartText, ChartTitle, ChartValue, Color,
    DataLabelPosition, DataLabels, DataRange, DisplayBlanks, Document, EmbeddedKind,
    EmbeddedObject, Grouping, InlineNode, Legend, LegendPosition, PlotArea, ScatterStyle, Series,
    ThemeColor, ThemeColorRef, TickLabelPosition, TickMark,
};
use crate::docs::model::{NodeId, v1::EmbeddedPart};
use quick_xml::Writer;
use quick_xml::events::{BytesEnd, BytesText, Event};

use crate::docs::export::ExportError;
use crate::docs::export::chart_workbook::{self, GeneratedWorkbook};
use crate::docs::export::report::{Disposition, Reporter};
use crate::docs::export::semantic::{finish, new_writer, pkg, start};
use crate::docs::model::v1::ChartFont;
use crate::docs::model::v1::{ChartContainer, ChartXml, chart_child_rank};
mod format;
use format::{
    write_body_properties, write_error_bars, write_line, write_run_font, write_series_extras,
    write_text_properties, write_trendline,
};

pub(crate) const CHART_PART_CT: &str =
    "application/vnd.openxmlformats-officedocument.drawingml.chart+xml";

const CHART_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/chart";
const DRAWING_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const RELATIONSHIP_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

pub(crate) struct GeneratedChartPart {
    pub(crate) part_name: String,
    pub(crate) content_type: &'static str,
    pub(crate) bytes: Vec<u8>,
    pub(crate) rels: Option<(String, Vec<u8>)>,
    pub(crate) workbook: Option<GeneratedWorkbook>,
    pub(crate) supersedes: Vec<String>,
}

pub(crate) fn generate_chart_parts(
    document: &Document,
    retained_parts: &RetainedParts,
    reporter: &mut Reporter,
) -> Result<Vec<GeneratedChartPart>, ExportError> {
    let definitions = document.definitions();
    let charts = &definitions.charts;
    if charts.is_empty() {
        return Ok(Vec::new());
    }
    let by_anchor: BTreeMap<NodeId, &Chart> = charts
        .iter()
        .map(|(_, chart)| (chart.object, chart))
        .collect();
    let mut objects: Vec<&EmbeddedObject> = Vec::new();
    let notes = definitions
        .footnotes
        .iter()
        .chain(definitions.endnotes.iter())
        .map(|(_, note)| note.blocks.as_slice());
    let running = definitions
        .headers
        .iter()
        .chain(definitions.footers.iter())
        .map(|(_, part)| part.blocks.as_slice());
    let comments = definitions
        .comments
        .iter()
        .map(|(_, comment)| comment.blocks.as_slice());
    for blocks in std::iter::once(document.body())
        .chain(notes)
        .chain(running)
        .chain(comments)
    {
        for block in blocks {
            collect_chart_objects_in_block(block, &mut objects);
        }
    }
    let mut generated: Vec<GeneratedChartPart> = Vec::new();
    for object in objects {
        if generated
            .iter()
            .any(|part| part.part_name == object.part.part_name)
        {
            continue;
        }
        let retained = retained_parts
            .parts
            .iter()
            .any(|part| part.part_name == object.part.part_name);
        let Some(chart) = by_anchor.get(&object.id) else {
            continue;
        };
        if retained && !chart.dirty {
            continue;
        }
        if !chart.coverage.permits_regeneration() {
            reporter.record_part(
                "docx.export.chart.partial_coverage_not_regenerated",
                &object.part.part_name,
                Disposition::OmittedNotRetained,
            );
            continue;
        }
        let (chart, workbook) =
            match chart_workbook::bind(chart, &object.part.part_name, retained_parts)? {
                Some((bound, workbook)) => (bound, Some(workbook)),
                None => ((*chart).clone(), None),
            };
        let mut supersedes = Vec::new();
        if retained {
            supersedes.push(object.part.part_name.clone());
        }
        if let Some(workbook) = workbook
            .as_ref()
            .filter(|workbook| workbook.replaces_retained)
        {
            reporter.record_part(
                "docx.export.chart.workbook_replaced",
                &workbook.part_name,
                Disposition::DegradedNotRetained,
            );
            supersedes.push(workbook.part_name.clone());
        }
        let (bytes, dropped) = write_chart_part(&chart)?;
        if dropped.fragments > 0 {
            reporter.record_part(
                "docx.export.chart.fragment_dropped",
                &object.part.part_name,
                Disposition::DegradedNotRetained,
            );
        }
        for element in &dropped.elements {
            reporter.record_construct(
                "docx.export.chart.fragment_dropped",
                &object.part.part_name,
                element,
                None,
                Disposition::DegradedNotRetained,
            );
        }
        let rels = chart_part_rels(
            &chart,
            retained_parts,
            workbook
                .as_ref()
                .map(|workbook| workbook.part_name.as_str()),
        )?
        .map(|bytes| (rels_part_name(&object.part.part_name), bytes));
        generated.push(GeneratedChartPart {
            part_name: object.part.part_name.clone(),
            content_type: CHART_PART_CT,
            bytes,
            rels,
            workbook,
            supersedes,
        });
    }
    Ok(generated)
}

fn rels_part_name(part_name: &str) -> String {
    match part_name.rfind('/') {
        Some(slash) => format!(
            "{}/_rels/{}.rels",
            &part_name[..slash],
            &part_name[slash + 1..]
        ),
        None => format!("_rels/{part_name}.rels"),
    }
}

fn collect_chart_objects_in_block<'a>(block: &'a BlockNode, out: &mut Vec<&'a EmbeddedObject>) {
    match block {
        BlockNode::Paragraph(paragraph) => {
            collect_chart_objects_in_inlines(&paragraph.inlines, out);
        }
        BlockNode::Table(table) => {
            for row in &table.rows {
                for cell in &row.cells {
                    for block in &cell.blocks {
                        collect_chart_objects_in_block(block, out);
                    }
                }
            }
        }
        BlockNode::Sdt(sdt) => {
            for block in &sdt.blocks {
                collect_chart_objects_in_block(block, out);
            }
        }
        BlockNode::AltChunk(_) => {}
    }
}

fn collect_chart_objects_in_inlines<'a>(
    inlines: &'a [InlineNode],
    out: &mut Vec<&'a EmbeddedObject>,
) {
    for inline in inlines {
        match inline {
            InlineNode::EmbeddedObject(object) if object.kind == EmbeddedKind::Chart => {
                out.push(object);
            }
            InlineNode::Hyperlink(link) => collect_chart_objects_in_inlines(&link.inlines, out),
            InlineNode::Field(field) => collect_chart_objects_in_inlines(&field.inlines, out),
            InlineNode::Revision(revision) => {
                collect_chart_objects_in_inlines(&revision.inlines, out);
            }
            InlineNode::Sdt(sdt) => collect_chart_objects_in_inlines(&sdt.inlines, out),
            InlineNode::TextBox(text_box) => {
                for block in &text_box.blocks {
                    collect_chart_objects_in_block(block, out);
                }
            }
            InlineNode::Group(group) => collect_chart_objects_in_group(group, out),
            _ => {}
        }
    }
}

fn collect_chart_objects_in_group<'a>(
    group: &'a WordprocessingGroup,
    out: &mut Vec<&'a EmbeddedObject>,
) {
    for child in &group.children {
        match child {
            GroupChild::TextBox(text_box) => {
                for block in &text_box.blocks {
                    collect_chart_objects_in_block(block, out);
                }
            }
            GroupChild::Group(nested) => collect_chart_objects_in_group(nested, out),
            GroupChild::Picture(_) | GroupChild::Shape(_) => {}
        }
    }
}

struct Carry<'a> {
    container: ChartContainer,
    pending: Vec<(usize, &'a ChartXml)>,
    next: usize,
    shadows: &'static [&'static str],
}

impl<'a> Carry<'a> {
    fn new(
        container: ChartContainer,
        fragments: &'a [ChartXml],
        shadows: &'static [&'static str],
        dropped: &mut usize,
    ) -> Self {
        let mut pending: Vec<(usize, &ChartXml)> = Vec::with_capacity(fragments.len());
        for fragment in fragments {
            match chart_child_rank(container, &fragment.name) {
                Some(rank) if is_one_element(&fragment.xml, &fragment.name) => {
                    pending.push((rank, fragment));
                }
                _ => *dropped += 1,
            }
        }
        pending.sort_by_key(|(rank, _)| *rank);
        Self {
            container,
            pending,
            next: 0,
            shadows,
        }
    }

    fn before(&mut self, w: &mut Writer<Cursor<Vec<u8>>>, name: &str) -> Result<(), ExportError> {
        let rank = chart_child_rank(self.container, name).unwrap_or(usize::MAX);
        while let Some((at, fragment)) = self.pending.get(self.next) {
            if *at >= rank {
                break;
            }
            if !self.shadows.contains(&fragment.name.as_str()) {
                raw(w, &fragment.xml)?;
            }
            self.next += 1;
        }
        Ok(())
    }

    fn shadow(&self, name: &str) -> Option<&'a ChartXml> {
        self.pending
            .iter()
            .map(|(_, fragment)| *fragment)
            .find(|fragment| fragment.name == name)
    }

    fn carried(&self, name: &str) -> impl Iterator<Item = &'a ChartXml> + '_ {
        let name = name.to_owned();
        self.pending
            .iter()
            .map(|(_, fragment)| *fragment)
            .filter(move |fragment| fragment.name == name)
    }

    fn rest(&mut self, w: &mut Writer<Cursor<Vec<u8>>>) -> Result<(), ExportError> {
        self.before(w, "\u{0}")
    }
}

fn raw(w: &mut Writer<Cursor<Vec<u8>>>, xml: &str) -> Result<(), ExportError> {
    std::io::Write::write_all(w.get_mut(), xml.as_bytes()).map_err(pkg)
}

fn is_one_element(xml: &str, name: &str) -> bool {
    let mut reader = quick_xml::Reader::from_str(xml);
    let mut depth = 0_usize;
    let mut seen = false;
    loop {
        match reader.read_event() {
            Ok(Event::Start(element)) => {
                if depth == 0 {
                    if seen || element.local_name().as_ref() != name.as_bytes() {
                        return false;
                    }
                    seen = true;
                }
                depth += 1;
            }
            Ok(Event::Empty(element)) => {
                if depth == 0 {
                    if seen || element.local_name().as_ref() != name.as_bytes() {
                        return false;
                    }
                    seen = true;
                }
            }
            Ok(Event::End(_)) => {
                if depth == 0 {
                    return false;
                }
                depth -= 1;
            }
            Ok(Event::Text(text)) => {
                if depth == 0 && !text.iter().all(u8::is_ascii_whitespace) {
                    return false;
                }
            }
            Ok(Event::Eof) => return seen && depth == 0,
            Ok(Event::DocType(_) | Event::PI(_) | Event::Decl(_)) | Err(_) => return false,
            Ok(_) => {}
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct Drops {
    pub(crate) fragments: usize,
    pub(crate) elements: Vec<&'static str>,
}

impl Drops {
    fn element(&mut self, name: &'static str) {
        if !self.elements.contains(&name) {
            self.elements.push(name);
        }
    }
}

pub(crate) fn write_chart_part(chart: &Chart) -> Result<(Vec<u8>, Drops), ExportError> {
    let mut dropped = Drops::default();
    let mut w = new_writer();
    let mut space = start("c:chartSpace");
    space.push_attribute(("xmlns:c", CHART_NS));
    space.push_attribute(("xmlns:a", DRAWING_NS));
    space.push_attribute(("xmlns:r", RELATIONSHIP_NS));
    let extra: Vec<(String, &str)> = chart
        .namespaces
        .iter()
        .filter(|(prefix, _)| !matches!(prefix.as_str(), "c" | "a" | "r"))
        .filter(|(prefix, _)| {
            prefix
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' || ch == '.')
        })
        .map(|(prefix, uri)| {
            (
                if prefix.is_empty() {
                    "xmlns".to_owned()
                } else {
                    format!("xmlns:{prefix}")
                },
                uri.as_str(),
            )
        })
        .collect();
    for (key, uri) in &extra {
        space.push_attribute((key.as_str(), *uri));
    }
    w.write_event(Event::Start(space)).map_err(pkg)?;
    let mut carry = Carry::new(
        ChartContainer::Space,
        &chart.space_retained,
        &["txPr"],
        &mut dropped.fragments,
    );
    carry.before(&mut w, "chart")?;
    write_chart(&mut w, chart, &mut dropped)?;
    carry.before(&mut w, "txPr")?;
    write_text_properties(&mut w, &carry, chart.font.as_ref(), false)?;
    carry.before(&mut w, "externalData")?;
    if let Some(external) = &chart.external_data {
        write_external_data(&mut w, external)?;
    }
    carry.rest(&mut w)?;
    w.write_event(Event::End(BytesEnd::new("c:chartSpace")))
        .map_err(pkg)?;
    Ok((finish(w), dropped))
}

fn chart_part_rels(
    chart: &Chart,
    retained_parts: &RetainedParts,
    generated_workbook: Option<&str>,
) -> Result<Option<Vec<u8>>, ExportError> {
    let Some(external) = &chart.external_data else {
        return Ok(None);
    };
    if generated_workbook != Some(external.part_name.as_str())
        && !retained_parts
            .parts
            .iter()
            .any(|part| part.part_name == external.part_name)
    {
        return Ok(None);
    }
    let mut w = new_writer();
    let mut rels = start("Relationships");
    rels.push_attribute((
        "xmlns",
        "http://schemas.openxmlformats.org/package/2006/relationships",
    ));
    w.write_event(Event::Start(rels)).map_err(pkg)?;
    let mut rel = start("Relationship");
    rel.push_attribute(("Id", external.relationship_id.as_str()));
    rel.push_attribute(("Type", external.relationship_type.as_str()));
    rel.push_attribute((
        "Target",
        chart_relative_target(&external.part_name).as_str(),
    ));
    w.write_event(Event::Empty(rel)).map_err(pkg)?;
    w.write_event(Event::End(BytesEnd::new("Relationships")))
        .map_err(pkg)?;
    Ok(Some(finish(w)))
}

fn chart_relative_target(part_name: &str) -> String {
    match part_name.strip_prefix("word/charts/") {
        Some(inside) => inside.to_owned(),
        None => match part_name.strip_prefix("word/") {
            Some(rest) => format!("../{rest}"),
            None => format!("/{part_name}"),
        },
    }
}

fn write_chart(
    w: &mut Writer<Cursor<Vec<u8>>>,
    chart: &Chart,
    dropped: &mut Drops,
) -> Result<(), ExportError> {
    w.write_event(Event::Start(start("c:chart"))).map_err(pkg)?;
    let mut carry = Carry::new(
        ChartContainer::Chart,
        &chart.chart_retained,
        &[],
        &mut dropped.fragments,
    );
    carry.before(w, "title")?;
    if let Some(title) = &chart.title {
        write_title(w, title, dropped, false)?;
    }
    carry.before(w, "autoTitleDeleted")?;
    if chart.auto_title_deleted {
        write_val(w, "c:autoTitleDeleted", "1")?;
    }
    carry.before(w, "plotArea")?;
    write_plot_area(w, &chart.plot_area, dropped)?;
    carry.before(w, "legend")?;
    if let Some(legend) = &chart.legend {
        write_legend(w, legend, dropped)?;
    }
    carry.before(w, "plotVisOnly")?;
    write_val(w, "c:plotVisOnly", bool_val(chart.plot_visible_only))?;
    write_val(
        w,
        "c:dispBlanksAs",
        match chart.display_blanks_as {
            DisplayBlanks::Gap => "gap",
            DisplayBlanks::Zero => "zero",
            DisplayBlanks::Span => "span",
        },
    )?;
    carry.rest(w)?;
    w.write_event(Event::End(BytesEnd::new("c:chart")))
        .map_err(pkg)
}

fn write_title(
    w: &mut Writer<Cursor<Vec<u8>>>,
    title: &ChartTitle,
    dropped: &mut Drops,
    vertical: bool,
) -> Result<(), ExportError> {
    w.write_event(Event::Start(start("c:title"))).map_err(pkg)?;
    let mut carry = Carry::new(
        ChartContainer::Title,
        &title.retained,
        &["tx", "txPr"],
        &mut dropped.fragments,
    );
    carry.before(w, "tx")?;
    let verbatim = title.text.as_ref().and(carry.shadow("tx"));
    let mut font_in_body = false;
    if let Some(fragment) = verbatim {
        raw(w, &fragment.xml)?;
        font_in_body = fragment.xml.contains("rich");
    } else if let Some(text) = &title.text {
        w.write_event(Event::Start(start("c:tx"))).map_err(pkg)?;
        match &text.formula {
            Some(formula) => write_str_ref(w, formula, std::slice::from_ref(&text.text))?,
            None => {
                write_rich_text(w, &text.text, title.font.as_ref(), vertical)?;
                font_in_body = true;
            }
        }
        w.write_event(Event::End(BytesEnd::new("c:tx")))
            .map_err(pkg)?;
    }
    carry.before(w, "overlay")?;
    write_val(w, "c:overlay", bool_val(title.overlay))?;
    carry.before(w, "txPr")?;
    write_text_properties(
        w,
        &carry,
        title.font.as_ref().filter(|_| !font_in_body),
        vertical,
    )?;
    carry.rest(w)?;
    w.write_event(Event::End(BytesEnd::new("c:title")))
        .map_err(pkg)
}

fn write_rich_text(
    w: &mut Writer<Cursor<Vec<u8>>>,
    text: &str,
    font: Option<&ChartFont>,
    vertical: bool,
) -> Result<(), ExportError> {
    w.write_event(Event::Start(start("c:rich"))).map_err(pkg)?;
    write_body_properties(w, vertical)?;
    w.write_event(Event::Empty(start("a:lstStyle")))
        .map_err(pkg)?;
    w.write_event(Event::Start(start("a:p"))).map_err(pkg)?;
    let font = font.filter(|font| !font.is_empty());
    if let Some(font) = font {
        w.write_event(Event::Start(start("a:pPr"))).map_err(pkg)?;
        write_run_font(w, "a:defRPr", font)?;
        w.write_event(Event::End(BytesEnd::new("a:pPr")))
            .map_err(pkg)?;
    }
    w.write_event(Event::Start(start("a:r"))).map_err(pkg)?;
    if let Some(font) = font {
        write_run_font(w, "a:rPr", font)?;
    }
    write_text_element(w, "a:t", text)?;
    w.write_event(Event::End(BytesEnd::new("a:r")))
        .map_err(pkg)?;
    w.write_event(Event::End(BytesEnd::new("a:p")))
        .map_err(pkg)?;
    w.write_event(Event::End(BytesEnd::new("c:rich")))
        .map_err(pkg)
}

fn write_plot_area(
    w: &mut Writer<Cursor<Vec<u8>>>,
    plot: &PlotArea,
    dropped: &mut Drops,
) -> Result<(), ExportError> {
    w.write_event(Event::Start(start("c:plotArea")))
        .map_err(pkg)?;
    let mut carry = Carry::new(
        ChartContainer::PlotArea,
        &plot.retained,
        &["layout"],
        &mut dropped.fragments,
    );
    match carry.shadow("layout") {
        Some(fragment) => raw(w, &fragment.xml)?,
        None => w
            .write_event(Event::Empty(start("c:layout")))
            .map_err(pkg)?,
    }
    carry.before(w, "*groups")?;
    for group in &plot.groups {
        write_group(w, group, dropped)?;
    }
    carry.before(w, "*axes")?;
    for axis in &plot.axes {
        write_axis(w, axis, plot, dropped)?;
    }
    carry.rest(w)?;
    w.write_event(Event::End(BytesEnd::new("c:plotArea")))
        .map_err(pkg)
}

fn write_group(
    w: &mut Writer<Cursor<Vec<u8>>>,
    group: &ChartGroup,
    dropped: &mut Drops,
) -> Result<(), ExportError> {
    let element = group_element(group.kind);
    w.write_event(Event::Start(start(element))).map_err(pkg)?;
    let mut carry = Carry::new(
        ChartContainer::Group(group.kind),
        &group.retained,
        &[],
        &mut dropped.fragments,
    );
    match group.kind {
        ChartGroupKind::Bar {
            direction,
            grouping,
            ..
        } => {
            write_val(
                w,
                "c:barDir",
                match direction {
                    BarDirection::Column => "col",
                    BarDirection::Bar => "bar",
                },
            )?;
            write_val(
                w,
                "c:grouping",
                match grouping {
                    BarGrouping::Clustered => "clustered",
                    BarGrouping::Stacked => "stacked",
                    BarGrouping::PercentStacked => "percentStacked",
                    BarGrouping::Standard => "standard",
                },
            )?;
        }
        ChartGroupKind::Line { grouping, .. } | ChartGroupKind::Area { grouping } => {
            write_val(w, "c:grouping", grouping_str(grouping))?;
        }
        ChartGroupKind::Scatter { style } => {
            write_val(
                w,
                "c:scatterStyle",
                match style {
                    ScatterStyle::None => "none",
                    ScatterStyle::Line => "line",
                    ScatterStyle::LineMarker => "lineMarker",
                    ScatterStyle::Marker => "marker",
                    ScatterStyle::Smooth => "smooth",
                    ScatterStyle::SmoothMarker => "smoothMarker",
                },
            )?;
        }
        ChartGroupKind::Pie { .. } | ChartGroupKind::Doughnut { .. } => {}
    }
    carry.before(w, "varyColors")?;
    write_val(w, "c:varyColors", bool_val(group.vary_colors))?;
    carry.before(w, "ser")?;
    for series in &group.series {
        write_series(w, series, group.kind, dropped)?;
    }
    match group.kind {
        ChartGroupKind::Bar {
            gap_width, overlap, ..
        } => {
            carry.before(w, "gapWidth")?;
            write_val(w, "c:gapWidth", &gap_width.to_string())?;
            carry.before(w, "overlap")?;
            write_val(w, "c:overlap", &overlap.to_string())?;
        }
        ChartGroupKind::Line { marker, .. } => {
            carry.before(w, "marker")?;
            write_val(w, "c:marker", bool_val(marker))?;
        }
        ChartGroupKind::Pie { first_slice_angle } => {
            carry.before(w, "firstSliceAng")?;
            write_val(w, "c:firstSliceAng", &first_slice_angle.to_string())?;
        }
        ChartGroupKind::Doughnut {
            first_slice_angle,
            hole_size,
        } => {
            carry.before(w, "firstSliceAng")?;
            write_val(w, "c:firstSliceAng", &first_slice_angle.to_string())?;
            carry.before(w, "holeSize")?;
            write_val(w, "c:holeSize", &hole_size.to_string())?;
        }
        ChartGroupKind::Area { .. } | ChartGroupKind::Scatter { .. } => {}
    }
    if group_takes_axes(group.kind) {
        carry.before(w, "axId")?;
        for id in &group.axis_ids {
            write_val(w, "c:axId", &id.to_string())?;
        }
    }
    carry.rest(w)?;
    w.write_event(Event::End(BytesEnd::new(element)))
        .map_err(pkg)
}

const fn group_element(kind: ChartGroupKind) -> &'static str {
    match kind {
        ChartGroupKind::Bar { .. } => "c:barChart",
        ChartGroupKind::Line { .. } => "c:lineChart",
        ChartGroupKind::Area { .. } => "c:areaChart",
        ChartGroupKind::Pie { .. } => "c:pieChart",
        ChartGroupKind::Doughnut { .. } => "c:doughnutChart",
        ChartGroupKind::Scatter { .. } => "c:scatterChart",
    }
}

const fn group_takes_axes(kind: ChartGroupKind) -> bool {
    !matches!(
        kind,
        ChartGroupKind::Pie { .. } | ChartGroupKind::Doughnut { .. }
    )
}

const fn grouping_str(grouping: Grouping) -> &'static str {
    match grouping {
        Grouping::Standard => "standard",
        Grouping::Stacked => "stacked",
        Grouping::PercentStacked => "percentStacked",
    }
}

fn write_series(
    w: &mut Writer<Cursor<Vec<u8>>>,
    series: &Series,
    kind: ChartGroupKind,
    dropped: &mut Drops,
) -> Result<(), ExportError> {
    w.write_event(Event::Start(start("c:ser"))).map_err(pkg)?;
    let mut carry = Carry::new(
        ChartContainer::Series(kind),
        &series.retained,
        &["spPr", "dLbls", "trendline", "errBars"],
        &mut dropped.fragments,
    );
    write_val(w, "c:idx", &series.index.to_string())?;
    write_val(w, "c:order", &series.order.to_string())?;
    carry.before(w, "tx")?;
    if let Some(name) = &series.name {
        write_series_name(w, name)?;
    }
    carry.before(w, "spPr")?;
    match carry.shadow("spPr") {
        Some(fragment) => raw(w, &fragment.xml)?,
        None => write_shape_properties(w, series.fill.as_ref(), series.line.as_ref())?,
    }
    carry.before(w, "dLbls")?;
    if let Some(labels) = &series.data_labels {
        match carry.shadow("dLbls") {
            Some(fragment) => raw(w, &fragment.xml)?,
            None => write_data_labels(w, labels)?,
        }
    }
    carry.before(w, "trendline")?;
    write_series_extras(
        w,
        &carry,
        kind,
        "trendline",
        &series.trendlines,
        dropped,
        write_trendline,
    )?;
    carry.before(w, "errBars")?;
    write_series_extras(
        w,
        &carry,
        kind,
        "errBars",
        &series.error_bars,
        dropped,
        write_error_bars,
    )?;
    let scatter = matches!(kind, ChartGroupKind::Scatter { .. });
    carry.before(w, if scatter { "xVal" } else { "cat" })?;
    if scatter {
        if let Some(x_values) = &series.x_values {
            write_num_source(w, "c:xVal", x_values)?;
        }
        write_num_source(w, "c:yVal", &series.values)?;
    } else {
        if let Some(categories) = &series.categories {
            write_category_source(w, categories)?;
        }
        write_num_source(w, "c:val", &series.values)?;
    }
    let smooth_admitted = scatter || matches!(kind, ChartGroupKind::Line { .. });
    if smooth_admitted {
        carry.before(w, "smooth")?;
    }
    if series.smooth && smooth_admitted {
        write_val(w, "c:smooth", "1")?;
    }
    carry.rest(w)?;
    w.write_event(Event::End(BytesEnd::new("c:ser")))
        .map_err(pkg)
}

fn write_series_name(w: &mut Writer<Cursor<Vec<u8>>>, name: &ChartText) -> Result<(), ExportError> {
    w.write_event(Event::Start(start("c:tx"))).map_err(pkg)?;
    match &name.formula {
        Some(formula) => write_str_ref(w, formula, std::slice::from_ref(&name.text))?,
        None => write_text_element(w, "c:v", &name.text)?,
    }
    w.write_event(Event::End(BytesEnd::new("c:tx")))
        .map_err(pkg)
}

fn write_shape_properties(
    w: &mut Writer<Cursor<Vec<u8>>>,
    fill: Option<&Color>,
    line: Option<&ChartLine>,
) -> Result<(), ExportError> {
    let fill_element = fill.filter(|color| !matches!(color, Color::Auto));
    let has_line = line.is_some_and(|line| {
        line.no_fill || line.color.is_some() || line.width_emu.is_some() || line.dash.is_some()
    });
    if fill_element.is_none() && !has_line {
        return Ok(());
    }
    w.write_event(Event::Start(start("c:spPr"))).map_err(pkg)?;
    if let Some(color) = fill_element {
        write_solid_fill(w, color)?;
    }
    if let Some(line) = line.filter(|_| has_line) {
        write_line(w, line)?;
    }
    w.write_event(Event::End(BytesEnd::new("c:spPr")))
        .map_err(pkg)
}

fn write_solid_fill(w: &mut Writer<Cursor<Vec<u8>>>, color: &Color) -> Result<(), ExportError> {
    w.write_event(Event::Start(start("a:solidFill")))
        .map_err(pkg)?;
    match color {
        Color::Rgb(rgb) => {
            let mut element = start("a:srgbClr");
            let value = format!("{:02X}{:02X}{:02X}", rgb.r, rgb.g, rgb.b);
            element.push_attribute(("val", value.as_str()));
            w.write_event(Event::Empty(element)).map_err(pkg)?;
        }
        Color::Theme(theme) => write_scheme_color(w, theme)?,
        Color::Auto => {}
    }
    w.write_event(Event::End(BytesEnd::new("a:solidFill")))
        .map_err(pkg)
}

fn write_scheme_color(
    w: &mut Writer<Cursor<Vec<u8>>>,
    theme: &ThemeColor,
) -> Result<(), ExportError> {
    let mut element = start("a:schemeClr");
    element.push_attribute(("val", scheme_token(theme.slot)));
    let tint = theme.theme_tint.map(percentage_of_byte);
    let shade = theme.theme_shade.map(percentage_of_byte);
    if tint.is_none() && shade.is_none() {
        return w.write_event(Event::Empty(element)).map_err(pkg);
    }
    w.write_event(Event::Start(element)).map_err(pkg)?;
    if let Some(tint) = tint {
        write_val(w, "a:tint", &tint)?;
    }
    if let Some(shade) = shade {
        write_val(w, "a:shade", &shade)?;
    }
    w.write_event(Event::End(BytesEnd::new("a:schemeClr")))
        .map_err(pkg)
}

fn percentage_of_byte(byte: u8) -> String {
    (u32::from(byte) * 100_000 / 255).to_string()
}

const fn scheme_token(slot: ThemeColorRef) -> &'static str {
    match slot {
        ThemeColorRef::Dark1 => "dk1",
        ThemeColorRef::Light1 => "lt1",
        ThemeColorRef::Dark2 => "dk2",
        ThemeColorRef::Light2 => "lt2",
        ThemeColorRef::Accent1 => "accent1",
        ThemeColorRef::Accent2 => "accent2",
        ThemeColorRef::Accent3 => "accent3",
        ThemeColorRef::Accent4 => "accent4",
        ThemeColorRef::Accent5 => "accent5",
        ThemeColorRef::Accent6 => "accent6",
        ThemeColorRef::Hyperlink => "hlink",
        ThemeColorRef::FollowedHyperlink => "folHlink",
    }
}

fn write_data_labels(
    w: &mut Writer<Cursor<Vec<u8>>>,
    labels: &DataLabels,
) -> Result<(), ExportError> {
    w.write_event(Event::Start(start("c:dLbls"))).map_err(pkg)?;
    if let Some(position) = labels.position {
        write_val(
            w,
            "c:dLblPos",
            match position {
                DataLabelPosition::BestFit => "bestFit",
                DataLabelPosition::Bottom => "b",
                DataLabelPosition::Center => "ctr",
                DataLabelPosition::InsideBase => "inBase",
                DataLabelPosition::InsideEnd => "inEnd",
                DataLabelPosition::Left => "l",
                DataLabelPosition::OutsideEnd => "outEnd",
                DataLabelPosition::Right => "r",
                DataLabelPosition::Top => "t",
            },
        )?;
    }
    write_val(w, "c:showVal", bool_val(labels.show_value))?;
    write_val(w, "c:showCatName", bool_val(labels.show_category_name))?;
    write_val(w, "c:showSerName", bool_val(labels.show_series_name))?;
    write_val(w, "c:showPercent", bool_val(labels.show_percent))?;
    w.write_event(Event::End(BytesEnd::new("c:dLbls")))
        .map_err(pkg)
}

fn write_legend(
    w: &mut Writer<Cursor<Vec<u8>>>,
    legend: &Legend,
    dropped: &mut Drops,
) -> Result<(), ExportError> {
    w.write_event(Event::Start(start("c:legend")))
        .map_err(pkg)?;
    let mut carry = Carry::new(
        ChartContainer::Legend,
        &legend.retained,
        &["txPr"],
        &mut dropped.fragments,
    );
    write_val(
        w,
        "c:legendPos",
        match legend.position {
            LegendPosition::Bottom => "b",
            LegendPosition::Left => "l",
            LegendPosition::Right => "r",
            LegendPosition::Top => "t",
            LegendPosition::TopRight => "tr",
        },
    )?;
    carry.before(w, "overlay")?;
    write_val(w, "c:overlay", bool_val(legend.overlay))?;
    carry.before(w, "txPr")?;
    write_text_properties(w, &carry, legend.font.as_ref(), false)?;
    carry.rest(w)?;
    w.write_event(Event::End(BytesEnd::new("c:legend")))
        .map_err(pkg)
}

fn write_axis(
    w: &mut Writer<Cursor<Vec<u8>>>,
    axis: &Axis,
    plot: &PlotArea,
    dropped: &mut Drops,
) -> Result<(), ExportError> {
    let mut carry = Carry::new(
        ChartContainer::Axis(axis.kind),
        &axis.retained,
        &["majorGridlines", "minorGridlines", "title", "txPr"],
        &mut dropped.fragments,
    );
    let element = match axis.kind {
        AxisKind::Category => "c:catAx",
        AxisKind::Value => "c:valAx",
        AxisKind::Date => "c:dateAx",
    };
    w.write_event(Event::Start(start(element))).map_err(pkg)?;
    write_val(w, "c:axId", &axis.id.to_string())?;
    w.write_event(Event::Start(start("c:scaling")))
        .map_err(pkg)?;
    write_val(
        w,
        "c:orientation",
        match axis.orientation {
            AxisOrientation::MinMax => "minMax",
            AxisOrientation::MaxMin => "maxMin",
        },
    )?;
    if let Some(maximum) = &axis.maximum {
        write_val(w, "c:max", maximum)?;
    }
    if let Some(minimum) = &axis.minimum {
        write_val(w, "c:min", minimum)?;
    }
    w.write_event(Event::End(BytesEnd::new("c:scaling")))
        .map_err(pkg)?;
    write_val(w, "c:delete", bool_val(axis.deleted))?;
    let position = match axis.position {
        Some(AxisPosition::Bottom) => "b",
        Some(AxisPosition::Left) => "l",
        Some(AxisPosition::Right) => "r",
        Some(AxisPosition::Top) => "t",
        None => match axis.kind {
            AxisKind::Value => "l",
            AxisKind::Category | AxisKind::Date => "b",
        },
    };
    write_val(w, "c:axPos", position)?;
    if axis.major_gridlines {
        match carry.shadow("majorGridlines") {
            Some(fragment) => raw(w, &fragment.xml)?,
            None => w
                .write_event(Event::Empty(start("c:majorGridlines")))
                .map_err(pkg)?,
        }
    }
    if axis.minor_gridlines {
        match carry.shadow("minorGridlines") {
            Some(fragment) => raw(w, &fragment.xml)?,
            None => w
                .write_event(Event::Empty(start("c:minorGridlines")))
                .map_err(pkg)?,
        }
    }
    carry.before(w, "title")?;
    match (&axis.title, carry.shadow("title")) {
        (Some(title), carried) => {
            if carried.is_some() {
                dropped.fragments += 1;
            }
            write_title(w, title, dropped, matches!(position, "l" | "r"))?;
        }
        (None, Some(fragment)) => raw(w, &fragment.xml)?,
        (None, None) => {}
    }
    carry.before(w, "numFmt")?;
    if let Some(format) = &axis.number_format {
        let mut element = start("c:numFmt");
        let code = strip_xml_forbidden(format);
        element.push_attribute(("formatCode", &*code));
        element.push_attribute(("sourceLinked", "0"));
        w.write_event(Event::Empty(element)).map_err(pkg)?;
    }
    carry.before(w, "majorTickMark")?;
    write_val(w, "c:majorTickMark", tick_mark_str(axis.major_tick_mark))?;
    write_val(w, "c:minorTickMark", tick_mark_str(axis.minor_tick_mark))?;
    write_val(
        w,
        "c:tickLblPos",
        match axis.tick_label_position {
            TickLabelPosition::NextTo => "nextTo",
            TickLabelPosition::High => "high",
            TickLabelPosition::Low => "low",
            TickLabelPosition::None => "none",
        },
    )?;
    carry.before(w, "txPr")?;
    write_text_properties(w, &carry, axis.font.as_ref(), false)?;
    let cross = axis.cross_axis_id.unwrap_or_else(|| {
        plot.axes
            .iter()
            .find(|other| other.id != axis.id)
            .map_or(axis.id, |other| other.id)
    });
    carry.before(w, "crossAx")?;
    write_val(w, "c:crossAx", &cross.to_string())?;
    carry.rest(w)?;
    w.write_event(Event::End(BytesEnd::new(element)))
        .map_err(pkg)
}

const fn tick_mark_str(mark: TickMark) -> &'static str {
    match mark {
        TickMark::None => "none",
        TickMark::Inside => "in",
        TickMark::Outside => "out",
        TickMark::Cross => "cross",
    }
}

fn write_num_source(
    w: &mut Writer<Cursor<Vec<u8>>>,
    element: &str,
    range: &DataRange,
) -> Result<(), ExportError> {
    w.write_event(Event::Start(start(element))).map_err(pkg)?;
    match &range.formula {
        Some(formula) => {
            w.write_event(Event::Start(start("c:numRef")))
                .map_err(pkg)?;
            write_text_element(w, "c:f", formula)?;
            write_num_data(w, "c:numCache", range)?;
            w.write_event(Event::End(BytesEnd::new("c:numRef")))
                .map_err(pkg)?;
        }
        None => write_num_data(w, "c:numLit", range)?,
    }
    w.write_event(Event::End(BytesEnd::new(element)))
        .map_err(pkg)
}

fn write_category_source(
    w: &mut Writer<Cursor<Vec<u8>>>,
    range: &DataRange,
) -> Result<(), ExportError> {
    w.write_event(Event::Start(start("c:cat"))).map_err(pkg)?;
    let numeric = !range.points.is_empty()
        && range
            .points
            .iter()
            .all(|(_, value)| matches!(value, ChartValue::Number(_) | ChartValue::Blank));
    match (&range.formula, numeric) {
        (Some(formula), true) => {
            w.write_event(Event::Start(start("c:numRef")))
                .map_err(pkg)?;
            write_text_element(w, "c:f", formula)?;
            write_num_data(w, "c:numCache", range)?;
            w.write_event(Event::End(BytesEnd::new("c:numRef")))
                .map_err(pkg)?;
        }
        (Some(formula), false) => {
            w.write_event(Event::Start(start("c:strRef")))
                .map_err(pkg)?;
            write_text_element(w, "c:f", formula)?;
            write_str_data(w, "c:strCache", range)?;
            w.write_event(Event::End(BytesEnd::new("c:strRef")))
                .map_err(pkg)?;
        }
        (None, true) => write_num_data(w, "c:numLit", range)?,
        (None, false) => write_str_data(w, "c:strLit", range)?,
    }
    w.write_event(Event::End(BytesEnd::new("c:cat")))
        .map_err(pkg)
}

fn write_num_data(
    w: &mut Writer<Cursor<Vec<u8>>>,
    element: &str,
    range: &DataRange,
) -> Result<(), ExportError> {
    w.write_event(Event::Start(start(element))).map_err(pkg)?;
    if let Some(format) = &range.number_format {
        write_text_element(w, "c:formatCode", format)?;
    }
    write_val(w, "c:ptCount", &range.point_count.to_string())?;
    write_points(w, range)?;
    w.write_event(Event::End(BytesEnd::new(element)))
        .map_err(pkg)
}

fn write_str_data(
    w: &mut Writer<Cursor<Vec<u8>>>,
    element: &str,
    range: &DataRange,
) -> Result<(), ExportError> {
    w.write_event(Event::Start(start(element))).map_err(pkg)?;
    write_val(w, "c:ptCount", &range.point_count.to_string())?;
    write_points(w, range)?;
    w.write_event(Event::End(BytesEnd::new(element)))
        .map_err(pkg)
}

fn write_points(w: &mut Writer<Cursor<Vec<u8>>>, range: &DataRange) -> Result<(), ExportError> {
    for (index, value) in &range.points {
        let text = match value {
            ChartValue::Number(number) => number.as_str(),
            ChartValue::Text(text) => text.as_str(),
            ChartValue::Blank => "",
        };
        let mut element = start("c:pt");
        element.push_attribute(("idx", index.to_string().as_str()));
        w.write_event(Event::Start(element)).map_err(pkg)?;
        write_text_element(w, "c:v", text)?;
        w.write_event(Event::End(BytesEnd::new("c:pt")))
            .map_err(pkg)?;
    }
    Ok(())
}

fn write_str_ref(
    w: &mut Writer<Cursor<Vec<u8>>>,
    formula: &str,
    values: &[String],
) -> Result<(), ExportError> {
    w.write_event(Event::Start(start("c:strRef")))
        .map_err(pkg)?;
    write_text_element(w, "c:f", formula)?;
    w.write_event(Event::Start(start("c:strCache")))
        .map_err(pkg)?;
    write_val(w, "c:ptCount", &values.len().to_string())?;
    for (index, value) in values.iter().enumerate() {
        let mut element = start("c:pt");
        element.push_attribute(("idx", index.to_string().as_str()));
        w.write_event(Event::Start(element)).map_err(pkg)?;
        write_text_element(w, "c:v", value)?;
        w.write_event(Event::End(BytesEnd::new("c:pt")))
            .map_err(pkg)?;
    }
    w.write_event(Event::End(BytesEnd::new("c:strCache")))
        .map_err(pkg)?;
    w.write_event(Event::End(BytesEnd::new("c:strRef")))
        .map_err(pkg)
}

fn write_external_data(
    w: &mut Writer<Cursor<Vec<u8>>>,
    external: &EmbeddedPart,
) -> Result<(), ExportError> {
    let mut element = start("c:externalData");
    element.push_attribute(("r:id", external.relationship_id.as_str()));
    w.write_event(Event::Start(element)).map_err(pkg)?;
    write_val(w, "c:autoUpdate", "0")?;
    w.write_event(Event::End(BytesEnd::new("c:externalData")))
        .map_err(pkg)
}

fn write_val(w: &mut Writer<Cursor<Vec<u8>>>, name: &str, value: &str) -> Result<(), ExportError> {
    let mut element = start(name);
    element.push_attribute(("val", value));
    w.write_event(Event::Empty(element)).map_err(pkg)
}

fn write_text_element(
    w: &mut Writer<Cursor<Vec<u8>>>,
    name: &str,
    text: &str,
) -> Result<(), ExportError> {
    w.write_event(Event::Start(start(name))).map_err(pkg)?;
    w.write_event(Event::Text(BytesText::new(&strip_xml_forbidden(text))))
        .map_err(pkg)?;
    w.write_event(Event::End(BytesEnd::new(name))).map_err(pkg)
}

const fn bool_val(value: bool) -> &'static str {
    if value { "1" } else { "0" }
}
