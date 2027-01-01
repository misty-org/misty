use std::collections::{BTreeMap, BTreeSet};

use crate::docs::model::v1::{
    Axis, AxisKind, AxisOrientation, AxisPosition, BarDirection, BarGrouping, Chart, ChartCoverage,
    ChartGroup, ChartGroupKind, ChartLine, ChartText, ChartTitle, ChartValue, Color,
    DataLabelPosition, DataLabels, DataRange, DisplayBlanks, EmbeddedPart, Grouping, Legend,
    LegendPosition, MAX_CHART_AXES, MAX_CHART_DATA_POINTS, MAX_CHART_FORMULA_BYTES,
    MAX_CHART_GROUPS, MAX_CHART_NUMBER_BYTES, MAX_CHART_SERIES_PER_GROUP, MAX_CHART_TEXT_BYTES,
    PlotArea, ScatterStyle, Series, ThemeColor, ThemeColorRef, TickLabelPosition, TickMark,
};
use crate::docs::model::v1::{BlockNode, ChartId, DefinitionMap, EmbeddedKind, InlineNode};
use crate::docs::model::v1::{
    CHART_FONT_SIZE_RANGE, ChartFont, ErrorBarDirection, ErrorBarType, ErrorBars, ErrorValueType,
    MAX_CHART_ERROR_BARS, MAX_CHART_TRENDLINES, MAX_CHART_TYPEFACE_BYTES, Trendline, TrendlineKind,
};
use crate::docs::model::v1::{
    ChartContainer, ChartXml, MAX_CHART_RETAINED_BYTES, chart_child_rank,
};
use crate::docs::model::{IdGenerator, NodeId};
use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};

use crate::docs::import::body::{EmbeddedRel, parse_dash_style};
use crate::docs::import::config::ImportConfig;
use crate::docs::import::error::ImportError;
use crate::docs::import::properties::{attribute_value, is_true, parse_rgb};

const CHART_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/chart";
const DRAWING_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const RELATIONSHIPS_NS: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

const MAX_UNCONSUMED_NAMES: usize = 256;

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum ChartDecline {
    Malformed,
    OutOfScopeFamily(String),
    OverBound(&'static str),
    NothingToProject,
}

#[derive(Clone, Debug)]
pub(crate) struct ChartRead {
    pub(crate) projection: Option<Chart>,
    pub(crate) declined: Option<ChartDecline>,
    pub(crate) unconsumed: BTreeSet<String>,
}

impl ChartRead {
    fn decline(reason: ChartDecline, unconsumed: BTreeSet<String>) -> Self {
        Self {
            projection: None,
            declined: Some(reason),
            unconsumed,
        }
    }
}

pub(crate) fn read_chart_part(
    xml: &[u8],
    object: NodeId,
    chart_rels: &std::collections::BTreeMap<String, EmbeddedRel>,
    config: ImportConfig,
) -> ChartRead {
    let mut parser = Parser::new(object);
    match parser.run(xml, chart_rels, config) {
        Ok(()) => parser.finish(),
        Err(reason) => ChartRead::decline(reason, std::mem::take(&mut parser.unconsumed)),
    }
}

pub(crate) struct ChartPartSource {
    pub(crate) bytes: Vec<u8>,
    pub(crate) rels: BTreeMap<String, EmbeddedRel>,
}

pub(crate) struct ChartProjections {
    pub(crate) charts: DefinitionMap<ChartId, Chart>,
    pub(crate) parts: Vec<ChartPartOutcome>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct ChartPartOutcome {
    pub(crate) part_name: String,
    pub(crate) projected: bool,
    pub(crate) unconsumed: BTreeSet<String>,
    pub(crate) out_of_scope_family: Option<String>,
}

pub(crate) fn build_charts<'b>(
    containers: impl IntoIterator<Item = &'b [BlockNode]>,
    chart_parts: &BTreeMap<String, ChartPartSource>,
    ids: &mut IdGenerator,
    config: ImportConfig,
) -> Result<ChartProjections, ImportError> {
    let mut anchors = Vec::new();
    for container in containers {
        for block in container {
            collect_chart_anchors(block, &mut anchors);
        }
    }
    let mut charts = DefinitionMap::default();
    let mut parts = Vec::new();
    for (object, part_name) in anchors {
        let Some(source) = chart_parts.get(&part_name) else {
            continue;
        };
        let read = read_chart_part(&source.bytes, object, &source.rels, config);
        let out_of_scope_family = match &read.declined {
            Some(ChartDecline::OutOfScopeFamily(family)) => Some(family.clone()),
            Some(
                ChartDecline::Malformed
                | ChartDecline::OverBound(_)
                | ChartDecline::NothingToProject,
            )
            | None => None,
        };
        let projected = match read.projection {
            Some(chart) => {
                let id = ChartId::new(
                    ids.next_id()
                        .map_err(|_| ImportError::LimitExceeded { limit: "node_ids" })?,
                );
                charts.insert(id, chart);
                true
            }
            None => false,
        };
        parts.push(ChartPartOutcome {
            part_name,
            projected,
            unconsumed: read.unconsumed,
            out_of_scope_family,
        });
    }
    Ok(ChartProjections { charts, parts })
}

fn collect_chart_anchors(block: &BlockNode, found: &mut Vec<(NodeId, String)>) {
    match block {
        BlockNode::Paragraph(paragraph) => {
            for inline in &paragraph.inlines {
                collect_chart_anchors_in_inline(inline, found);
            }
        }
        BlockNode::Table(table) => {
            for row in &table.rows {
                for cell in &row.cells {
                    for nested in &cell.blocks {
                        collect_chart_anchors(nested, found);
                    }
                }
            }
        }
        BlockNode::Sdt(sdt) => {
            for nested in &sdt.blocks {
                collect_chart_anchors(nested, found);
            }
        }
        BlockNode::AltChunk(_) => {}
    }
}

fn collect_chart_anchors_in_inline(inline: &InlineNode, found: &mut Vec<(NodeId, String)>) {
    match inline {
        InlineNode::EmbeddedObject(object) => {
            if object.kind == EmbeddedKind::Chart {
                found.push((object.id, object.part.part_name.clone()));
            }
        }
        InlineNode::Hyperlink(link) => {
            for child in &link.inlines {
                collect_chart_anchors_in_inline(child, found);
            }
        }
        InlineNode::Field(field) => {
            for child in &field.inlines {
                collect_chart_anchors_in_inline(child, found);
            }
        }
        InlineNode::Revision(revision) => {
            for child in &revision.inlines {
                collect_chart_anchors_in_inline(child, found);
            }
        }
        InlineNode::Sdt(sdt) => {
            for child in &sdt.inlines {
                collect_chart_anchors_in_inline(child, found);
            }
        }
        InlineNode::TextBox(text_box) => {
            for block in &text_box.blocks {
                collect_chart_anchors(block, found);
            }
        }
        _ => {}
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Scope {
    ChartSpace,
    Chart,
    Title,
    Text,
    TextSource,
    PlotArea,
    Group,
    Series,
    DataRef(DataSlot),
    DataSource,
    Cache,
    Point,
    ShapeProperties,
    Line,
    SolidFill,
    Axis,
    Scaling,
    Legend,
    Labels,
    ExternalData,
    Trendline,
    ErrorBars,
    TextBody,
    RunProperties,
    Transparent,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum DataSlot {
    Categories,
    Values,
    XValues,
    ErrorPlus,
    ErrorMinus,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum FillTarget {
    SeriesFill,
    SeriesLine,
    Font,
}

fn out_of_scope_family(local: &[u8]) -> bool {
    matches!(
        local,
        b"surfaceChart" | b"stockChart" | b"radarChart" | b"bubbleChart" | b"ofPieChart"
    ) || local.ends_with(b"3DChart")
}

fn chart_noop(local: &[u8], element: &BytesStart<'_>, self_closing: bool) -> bool {
    match local {
        b"extLst" => true,
        b"layout" => self_closing,
        b"roundedCorners" | b"date1904" | b"autoUpdate" | b"invertIfNegative" | b"bubble3D"
        | b"noMultiLvlLbl" | b"showDLblsOverMax" => {
            !is_true(attribute_value(element, b"val").as_deref())
        }
        _ => false,
    }
}

struct Parser {
    object: NodeId,
    scopes: Vec<Scope>,
    unconsumed: BTreeSet<String>,
    skip_depth: u32,

    chart: ChartDraft,
    title: Option<ChartTitle>,
    text: String,
    text_formula: Option<String>,
    group: Option<GroupDraft>,
    series: Option<Series>,
    range: Option<(DataSlot, DataRange)>,
    point_index: Option<u32>,
    string_cache: bool,
    value_text: Option<String>,
    fill_target: Option<FillTarget>,
    line: Option<ChartLine>,
    axis: Option<Axis>,
    legend: Option<Legend>,
    data_labels: Option<DataLabels>,
    captures: Vec<Capture>,
    retained_bytes: usize,
    carried: BTreeSet<String>,
    relationship_prefix: Option<String>,
    font: Option<FontDraft>,
    trendline: Option<TrendlineDraft>,
    error_bars: Option<ErrorBarsDraft>,
    event_start: usize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum CarryTarget {
    Space,
    Chart,
    PlotArea,
    Group,
    Series,
    Axis,
    Legend,
    Title,
    Trendline,
    ErrorBars,
}

impl CarryTarget {
    const fn of(scope: Scope) -> Option<Self> {
        Some(match scope {
            Scope::ChartSpace => Self::Space,
            Scope::Chart => Self::Chart,
            Scope::PlotArea => Self::PlotArea,
            Scope::Group => Self::Group,
            Scope::Series => Self::Series,
            Scope::Axis => Self::Axis,
            Scope::Legend => Self::Legend,
            Scope::Title => Self::Title,
            Scope::Trendline => Self::Trendline,
            Scope::ErrorBars => Self::ErrorBars,
            _ => return None,
        })
    }
}

struct Capture {
    start: usize,
    name: String,
    target: CarryTarget,
    shadow: bool,
    depth: usize,
    lossy: bool,
}

const fn shadowed(scope: Scope, local: &[u8]) -> bool {
    matches!(
        (scope, local),
        (Scope::Series | Scope::Trendline | Scope::ErrorBars, b"spPr")
            | (Scope::Series, b"dLbls")
            | (Scope::Axis, b"majorGridlines" | b"minorGridlines")
            | (Scope::Title, b"tx")
            | (
                Scope::ChartSpace | Scope::Legend | Scope::Axis | Scope::Title,
                b"txPr"
            )
    )
}

#[derive(Default)]
struct ChartDraft {
    title: Option<ChartTitle>,
    auto_title_deleted: bool,
    groups: Vec<ChartGroup>,
    axes: Vec<Axis>,
    legend: Option<Legend>,
    font: Option<ChartFont>,
    plot_visible_only: bool,
    display_blanks_as: DisplayBlanks,
    vary_colors: bool,
    external_data: Option<EmbeddedPart>,
    saw_plot_area: bool,
    namespaces: Vec<(String, String)>,
    space_retained: Vec<ChartXml>,
    chart_retained: Vec<ChartXml>,
    plot_retained: Vec<ChartXml>,
}

struct GroupDraft {
    local: Vec<u8>,
    retained: Vec<ChartXml>,
    series: Vec<Series>,
    axis_ids: Vec<u32>,
    vary_colors: bool,
    bar_direction: BarDirection,
    bar_grouping: BarGrouping,
    grouping: Grouping,
    gap_width: u16,
    overlap: i16,
    marker: bool,
    first_slice_angle: u16,
    hole_size: u8,
    scatter_style: ScatterStyle,
}

impl GroupDraft {
    fn new(local: &[u8]) -> Self {
        Self {
            local: local.to_vec(),
            retained: Vec::new(),
            series: Vec::new(),
            axis_ids: Vec::new(),
            vary_colors: false,
            bar_direction: BarDirection::Column,
            bar_grouping: BarGrouping::Clustered,
            grouping: Grouping::Standard,
            gap_width: 150,
            overlap: 0,
            marker: false,
            first_slice_angle: 0,
            hole_size: 10,
            scatter_style: ScatterStyle::LineMarker,
        }
    }

    fn family_of(local: &[u8]) -> Option<ChartGroupKind> {
        Self::new(local).resolve().map(|group| group.kind)
    }

    fn resolve(self) -> Option<ChartGroup> {
        let kind = match self.local.as_slice() {
            b"barChart" => ChartGroupKind::Bar {
                direction: self.bar_direction,
                grouping: self.bar_grouping,
                gap_width: self.gap_width,
                overlap: self.overlap,
            },
            b"lineChart" => ChartGroupKind::Line {
                grouping: self.grouping,
                marker: self.marker,
            },
            b"areaChart" => ChartGroupKind::Area {
                grouping: self.grouping,
            },
            b"pieChart" => ChartGroupKind::Pie {
                first_slice_angle: self.first_slice_angle,
            },
            b"doughnutChart" => ChartGroupKind::Doughnut {
                first_slice_angle: self.first_slice_angle,
                hole_size: self.hole_size,
            },
            b"scatterChart" => ChartGroupKind::Scatter {
                style: self.scatter_style,
            },
            _ => return None,
        };
        Some(ChartGroup {
            retained: self.retained,
            kind,
            series: self.series,
            axis_ids: self.axis_ids,
            vary_colors: self.vary_colors,
        })
    }
}

impl Parser {
    fn new(object: NodeId) -> Self {
        Self {
            object,
            scopes: Vec::new(),
            unconsumed: BTreeSet::new(),
            skip_depth: 0,
            chart: ChartDraft::default(),
            title: None,
            text: String::new(),
            text_formula: None,
            group: None,
            series: None,
            range: None,
            point_index: None,
            string_cache: false,
            value_text: None,
            fill_target: None,
            line: None,
            axis: None,
            legend: None,
            data_labels: None,
            captures: Vec::new(),
            retained_bytes: 0,
            carried: BTreeSet::new(),
            relationship_prefix: None,
            font: None,
            trendline: None,
            error_bars: None,
            event_start: 0,
        }
    }

    fn run(
        &mut self,
        xml: &[u8],
        chart_rels: &std::collections::BTreeMap<String, EmbeddedRel>,
        config: ImportConfig,
    ) -> Result<(), ChartDecline> {
        let mut reader = Reader::from_reader(xml);
        let mut buffer = Vec::new();
        let mut elements = 0_u64;
        let mut depth = 0_u64;
        let mut saw_root = false;

        loop {
            let before = usize::try_from(reader.buffer_position()).unwrap_or(usize::MAX);
            let event = reader
                .read_event_into(&mut buffer)
                .map_err(|_| ChartDecline::Malformed)?;
            let after = usize::try_from(reader.buffer_position()).unwrap_or(usize::MAX);
            match &event {
                Event::Eof => break,
                Event::DocType(_) => return Err(ChartDecline::Malformed),
                Event::Start(element) => {
                    depth += 1;
                    if depth > config.max_depth {
                        return Err(ChartDecline::Malformed);
                    }
                    elements += 1;
                    if elements > config.max_elements {
                        return Err(ChartDecline::Malformed);
                    }
                    let local = element.local_name();
                    let local = local.as_ref();
                    if !saw_root {
                        if local != b"chartSpace" {
                            return Err(ChartDecline::Malformed);
                        }
                        saw_root = true;
                        self.read_namespaces(element);
                        self.scopes.push(Scope::ChartSpace);
                        buffer.clear();
                        continue;
                    }
                    if self.skip_depth > 0 {
                        self.skip_depth += 1;
                        buffer.clear();
                        continue;
                    }
                    let enclosing = self.scopes.last().copied().unwrap_or(Scope::ChartSpace);
                    let local_name = String::from_utf8_lossy(local).into_owned();
                    self.event_start = before;
                    match self.on_start(local, element, false, chart_rels)? {
                        Step::Push(scope) => {
                            if shadowed(enclosing, local)
                                && let Some(target) = CarryTarget::of(enclosing)
                            {
                                self.captures.push(Capture {
                                    start: before,
                                    name: local_name,
                                    target,
                                    shadow: true,
                                    depth: self.scopes.len(),
                                    lossy: false,
                                });
                            }
                            self.scopes.push(scope);
                        }
                        Step::Leaf => self.scopes.push(Scope::Transparent),
                        Step::Skip => {
                            if let Some(target) = self.carry_target(enclosing, &local_name) {
                                self.captures.push(Capture {
                                    start: before,
                                    name: local_name,
                                    target,
                                    shadow: false,
                                    depth: 0,
                                    lossy: false,
                                });
                            } else {
                                self.record_unconsumed(local);
                            }
                            self.skip_depth = 1;
                        }
                        Step::SilentSkip => self.skip_depth = 1,
                        Step::Lost => {
                            self.record_unconsumed(local);
                            self.skip_depth = 1;
                        }
                    }
                }
                Event::Empty(element) => {
                    elements += 1;
                    if elements > config.max_elements {
                        return Err(ChartDecline::Malformed);
                    }
                    let local = element.local_name();
                    let local = local.as_ref();
                    if !saw_root {
                        return Err(if local == b"chartSpace" {
                            ChartDecline::NothingToProject
                        } else {
                            ChartDecline::Malformed
                        });
                    }
                    if self.skip_depth > 0 {
                        buffer.clear();
                        continue;
                    }
                    let enclosing = self.scopes.last().copied().unwrap_or(Scope::ChartSpace);
                    self.event_start = before;
                    let step = self.on_start(local, element, true, chart_rels)?;
                    if let Step::Lost = step {
                        self.record_unconsumed(local);
                    }
                    if let Step::Skip = step {
                        let name = String::from_utf8_lossy(local).into_owned();
                        match self.carry_target(enclosing, &name) {
                            Some(target) => {
                                self.captures.push(Capture {
                                    start: before,
                                    name,
                                    target,
                                    shadow: false,
                                    depth: 0,
                                    lossy: false,
                                });
                                self.finish_capture(xml, after);
                            }
                            None => self.record_unconsumed(local),
                        }
                    }
                }
                Event::Text(text) => {
                    if self.skip_depth == 0 && self.value_text.is_some() {
                        let raw = text.decode().map_err(|_| ChartDecline::Malformed)?;
                        let decoded = quick_xml::escape::unescape(&raw)
                            .map_err(|_| ChartDecline::Malformed)?;
                        self.push_value_text(&decoded, config)?;
                    }
                }
                Event::GeneralRef(reference) => {
                    if self.skip_depth == 0 && self.value_text.is_some() {
                        let decoded = crate::docs::import::decode_xml_reference(reference)
                            .map_err(|_| ChartDecline::Malformed)?;
                        self.push_value_text(&decoded, config)?;
                    }
                }
                Event::End(element) => {
                    depth = depth.saturating_sub(1);
                    if self.skip_depth > 0 {
                        self.skip_depth -= 1;
                        if self.skip_depth == 0
                            && self.captures.last().is_some_and(|capture| !capture.shadow)
                        {
                            self.finish_capture(xml, after);
                        }
                        buffer.clear();
                        continue;
                    }
                    let local = element.local_name();
                    let local = local.as_ref();
                    if self.captures.last().is_some_and(|capture| {
                        capture.shadow && capture.depth + 1 == self.scopes.len()
                    }) {
                        self.finish_capture(xml, after);
                    }
                    self.on_end(local, xml, after)?;
                    self.scopes.pop();
                }
                _ => {}
            }
            buffer.clear();
        }
        Ok(())
    }

    fn on_start(
        &mut self,
        local: &[u8],
        element: &BytesStart<'_>,
        self_closing: bool,
        chart_rels: &std::collections::BTreeMap<String, EmbeddedRel>,
    ) -> Result<Step, ChartDecline> {
        if chart_noop(local, element, self_closing) {
            return Ok(Step::SilentSkip);
        }
        let scope = self.scopes.last().copied().unwrap_or(Scope::ChartSpace);
        match (scope, local) {
            (Scope::ChartSpace, b"chart") => Ok(Step::Push(Scope::Chart)),
            (Scope::ChartSpace, b"externalData") => {
                if let Some(rid) = attribute_value(element, b"id")
                    && let Some(rel) = chart_rels.get(&rid)
                {
                    self.chart.external_data = Some(EmbeddedPart {
                        relationship_id: rid,
                        relationship_type: rel.relationship_type.clone(),
                        part_name: rel.part_name.clone(),
                    });
                }
                Ok(Step::Push(Scope::ExternalData))
            }
            (Scope::ChartSpace | Scope::Legend | Scope::Axis | Scope::Title, b"txPr") => {
                let font_taken = scope == Scope::Title
                    && self
                        .title
                        .as_ref()
                        .is_some_and(|title| title.font.is_some());
                if self_closing || font_taken || self.font.is_some() {
                    return Ok(Step::Skip);
                }
                self.font = Some(FontDraft::new(false));
                Ok(Step::Push(Scope::TextBody))
            }
            (Scope::Chart, b"title") => {
                self.title = Some(ChartTitle::default());
                Ok(Step::Push(Scope::Title))
            }
            (Scope::Chart, b"autoTitleDeleted") => {
                self.chart.auto_title_deleted =
                    is_true(attribute_value(element, b"val").as_deref());
                Ok(Step::Leaf)
            }
            (Scope::Chart, b"plotArea") => {
                self.chart.saw_plot_area = true;
                Ok(Step::Push(Scope::PlotArea))
            }
            (Scope::Chart, b"legend") => {
                self.legend = Some(Legend::default());
                Ok(Step::Push(Scope::Legend))
            }
            (Scope::Chart, b"plotVisOnly") => {
                self.chart.plot_visible_only = is_true(attribute_value(element, b"val").as_deref());
                Ok(Step::Leaf)
            }
            (Scope::Chart, b"dispBlanksAs") => {
                self.chart.display_blanks_as =
                    match attribute_value(element, b"val").as_deref().unwrap_or("gap") {
                        "zero" => DisplayBlanks::Zero,
                        "span" => DisplayBlanks::Span,
                        _ => DisplayBlanks::Gap,
                    };
                Ok(Step::Leaf)
            }
            (Scope::Chart, b"varyColors") => {
                self.chart.vary_colors = is_true(attribute_value(element, b"val").as_deref());
                Ok(Step::Leaf)
            }
            (Scope::Title, b"tx") => {
                self.text.clear();
                self.text_formula = None;
                Ok(Step::Push(Scope::Text))
            }
            (Scope::Title, b"overlay") => {
                if let Some(title) = self.title.as_mut() {
                    title.overlay = is_true(attribute_value(element, b"val").as_deref());
                }
                Ok(Step::Leaf)
            }
            (Scope::Text, b"strRef") => Ok(Step::Push(Scope::TextSource)),
            (Scope::Text, b"rich") => {
                self.font = Some(FontDraft::new(true));
                Ok(Step::Push(Scope::TextBody))
            }
            (Scope::Text, b"v") => {
                self.value_text = Some(String::new());
                Ok(Step::Leaf)
            }
            (Scope::TextSource, b"f") => {
                self.value_text = Some(String::new());
                Ok(Step::Leaf)
            }
            (Scope::TextSource, b"strCache") => Ok(Step::Push(Scope::TextSource)),
            (Scope::TextSource, b"ptCount") => Ok(Step::Leaf),
            (Scope::TextSource, b"pt") => Ok(Step::Push(Scope::TextSource)),
            (Scope::TextSource, b"v" | b"t") => {
                self.value_text = Some(String::new());
                Ok(Step::Leaf)
            }
            (Scope::TextBody | Scope::RunProperties | Scope::Trendline | Scope::ErrorBars, _) => {
                self.on_format_start(scope, local, element)
            }
            (Scope::PlotArea, _) if out_of_scope_family(local) => Err(
                ChartDecline::OutOfScopeFamily(String::from_utf8_lossy(local).into_owned()),
            ),
            (
                Scope::PlotArea,
                b"barChart" | b"lineChart" | b"areaChart" | b"pieChart" | b"doughnutChart"
                | b"scatterChart",
            ) => {
                if self.chart.groups.len() >= MAX_CHART_GROUPS {
                    return Err(ChartDecline::OverBound("chart.plotArea.groups"));
                }
                self.group = Some(GroupDraft::new(local));
                Ok(Step::Push(Scope::Group))
            }
            (Scope::PlotArea, b"catAx" | b"valAx" | b"dateAx") => {
                if self.chart.axes.len() >= MAX_CHART_AXES {
                    return Err(ChartDecline::OverBound("chart.plotArea.axes"));
                }
                self.axis = Some(Axis {
                    kind: match local {
                        b"valAx" => AxisKind::Value,
                        b"dateAx" => AxisKind::Date,
                        _ => AxisKind::Category,
                    },
                    ..Axis::default()
                });
                Ok(Step::Push(Scope::Axis))
            }
            (Scope::Group, b"ser") => {
                let Some(group) = self.group.as_ref() else {
                    return Ok(Step::Skip);
                };
                if group.series.len() >= MAX_CHART_SERIES_PER_GROUP {
                    return Err(ChartDecline::OverBound("chart.group.series"));
                }
                self.series = Some(Series::default());
                Ok(Step::Push(Scope::Series))
            }
            (Scope::Group, b"barDir") => {
                if let Some(group) = self.group.as_mut()
                    && attribute_value(element, b"val").as_deref() == Some("bar")
                {
                    group.bar_direction = BarDirection::Bar;
                }
                Ok(Step::Leaf)
            }
            (Scope::Group, b"grouping") => {
                if let Some(group) = self.group.as_mut() {
                    let value = attribute_value(element, b"val").unwrap_or_default();
                    group.bar_grouping = match value.as_str() {
                        "stacked" => BarGrouping::Stacked,
                        "percentStacked" => BarGrouping::PercentStacked,
                        "standard" => BarGrouping::Standard,
                        _ => BarGrouping::Clustered,
                    };
                    group.grouping = match value.as_str() {
                        "stacked" => Grouping::Stacked,
                        "percentStacked" => Grouping::PercentStacked,
                        _ => Grouping::Standard,
                    };
                }
                Ok(Step::Leaf)
            }
            (Scope::Group, b"varyColors") => {
                if let Some(group) = self.group.as_mut() {
                    group.vary_colors = is_true(attribute_value(element, b"val").as_deref());
                }
                Ok(Step::Leaf)
            }
            (Scope::Group, b"gapWidth") => {
                if let Some(group) = self.group.as_mut()
                    && let Some(value) = unsigned(element)
                {
                    group.gap_width = value.min(500) as u16;
                }
                Ok(Step::Leaf)
            }
            (Scope::Group, b"overlap") => {
                if let Some(group) = self.group.as_mut()
                    && let Some(value) = signed(element)
                {
                    group.overlap = value.clamp(-100, 100) as i16;
                }
                Ok(Step::Leaf)
            }
            (Scope::Group, b"firstSliceAng") => {
                if let Some(group) = self.group.as_mut()
                    && let Some(value) = unsigned(element)
                {
                    group.first_slice_angle = value.min(360) as u16;
                }
                Ok(Step::Leaf)
            }
            (Scope::Group, b"holeSize") => {
                if let Some(group) = self.group.as_mut()
                    && let Some(value) = unsigned(element)
                {
                    group.hole_size = value.clamp(1, 90) as u8;
                }
                Ok(Step::Leaf)
            }
            (Scope::Group, b"scatterStyle") => {
                if let Some(group) = self.group.as_mut() {
                    group.scatter_style =
                        match attribute_value(element, b"val").as_deref().unwrap_or("") {
                            "none" => ScatterStyle::None,
                            "line" => ScatterStyle::Line,
                            "marker" => ScatterStyle::Marker,
                            "smooth" => ScatterStyle::Smooth,
                            "smoothMarker" => ScatterStyle::SmoothMarker,
                            _ => ScatterStyle::LineMarker,
                        };
                }
                Ok(Step::Leaf)
            }
            (Scope::Group, b"marker") => {
                if let Some(group) = self.group.as_mut() {
                    group.marker = is_true(attribute_value(element, b"val").as_deref());
                }
                Ok(Step::Leaf)
            }
            (Scope::Group, b"axId") => {
                if let Some(group) = self.group.as_mut()
                    && let Some(value) = unsigned(element)
                {
                    if group.axis_ids.len() >= MAX_CHART_AXES {
                        return Err(ChartDecline::OverBound("chart.group.axisIds"));
                    }
                    group.axis_ids.push(value);
                }
                Ok(Step::Leaf)
            }
            (Scope::Series, b"idx") => {
                if let Some(series) = self.series.as_mut()
                    && let Some(value) = unsigned(element)
                {
                    series.index = value;
                }
                Ok(Step::Leaf)
            }
            (Scope::Series, b"order") => {
                if let Some(series) = self.series.as_mut()
                    && let Some(value) = unsigned(element)
                {
                    series.order = value;
                }
                Ok(Step::Leaf)
            }
            (Scope::Series, b"tx") => {
                self.text.clear();
                self.text_formula = None;
                Ok(Step::Push(Scope::Text))
            }
            (Scope::Series, b"cat") => {
                self.range = Some((DataSlot::Categories, DataRange::default()));
                Ok(Step::Push(Scope::DataRef(DataSlot::Categories)))
            }
            (Scope::Series, b"val" | b"yVal") => {
                self.range = Some((DataSlot::Values, DataRange::default()));
                Ok(Step::Push(Scope::DataRef(DataSlot::Values)))
            }
            (Scope::Series, b"xVal") => {
                self.range = Some((DataSlot::XValues, DataRange::default()));
                Ok(Step::Push(Scope::DataRef(DataSlot::XValues)))
            }
            (Scope::Series, b"smooth") => {
                if let Some(series) = self.series.as_mut() {
                    series.smooth = is_true(attribute_value(element, b"val").as_deref());
                }
                Ok(Step::Leaf)
            }
            (Scope::Series, b"spPr") => {
                self.fill_target = Some(FillTarget::SeriesFill);
                Ok(Step::Push(Scope::ShapeProperties))
            }
            (Scope::Series, b"dLbls") => {
                self.data_labels = Some(DataLabels::default());
                Ok(Step::Push(Scope::Labels))
            }
            (Scope::Series, b"trendline" | b"errBars") => {
                Ok(self.begin_series_extra(local, self_closing))
            }
            (Scope::ShapeProperties, b"solidFill") => {
                if self.line_owner() == Some(LineOwner::Series) {
                    self.fill_target = Some(FillTarget::SeriesFill);
                    Ok(Step::Push(Scope::SolidFill))
                } else {
                    Ok(Step::Skip)
                }
            }
            (Scope::ShapeProperties, b"ln") => {
                let mut line = ChartLine::default();
                if let Some(width) = attr_u32(element, b"w") {
                    line.width_emu = Some(width);
                }
                let unread = element.attributes().any(|attribute| {
                    attribute.map_or(true, |attribute| attribute.key.as_ref() != b"w")
                });
                if unread {
                    self.record_unconsumed(local);
                }
                self.line = Some(line);
                self.fill_target = Some(FillTarget::SeriesLine);
                Ok(Step::Push(Scope::Line))
            }
            (Scope::Line, b"prstDash") => {
                match attribute_value(element, b"val")
                    .as_deref()
                    .and_then(parse_dash_style)
                {
                    Some(dash) => {
                        if let Some(line) = self.line.as_mut() {
                            line.dash = Some(dash);
                        }
                        Ok(Step::Leaf)
                    }
                    None => Ok(Step::Skip),
                }
            }
            (Scope::Line, b"solidFill") => Ok(Step::Push(Scope::SolidFill)),
            (Scope::Line, b"noFill") => {
                if let Some(line) = self.line.as_mut() {
                    line.no_fill = true;
                }
                Ok(Step::Leaf)
            }
            (Scope::SolidFill, b"srgbClr" | b"schemeClr") => match chart_color(local, element) {
                Some(color) => {
                    match self.fill_target {
                        Some(FillTarget::SeriesLine) => {
                            if let Some(line) = self.line.as_mut() {
                                line.color = Some(color);
                            }
                        }
                        Some(FillTarget::SeriesFill) => {
                            if let Some(series) = self.series.as_mut() {
                                series.fill = Some(color);
                            }
                        }
                        Some(FillTarget::Font) => {
                            if let Some(font) = self.font.as_mut() {
                                font.current().color = Some(color);
                            }
                        }
                        None => {}
                    }
                    Ok(Step::Push(Scope::Transparent))
                }
                None => Ok(Step::Skip),
            },
            (Scope::DataRef(_), b"numRef" | b"strRef" | b"numLit" | b"strLit") => {
                self.string_cache = matches!(local, b"strRef" | b"strLit");
                Ok(Step::Push(Scope::DataSource))
            }
            (Scope::DataRef(_), b"multiLvlStrRef") => Ok(Step::Skip),
            (Scope::DataSource, b"f") => {
                self.value_text = Some(String::new());
                Ok(Step::Leaf)
            }
            (Scope::DataSource, b"numCache" | b"strCache") => {
                self.string_cache = local == b"strCache";
                Ok(Step::Push(Scope::Cache))
            }
            (Scope::DataSource, b"ptCount") => {
                if let Some((_, range)) = self.range.as_mut()
                    && let Some(value) = unsigned(element)
                {
                    range.point_count = value;
                }
                Ok(Step::Leaf)
            }
            (Scope::DataSource, b"formatCode") => {
                self.value_text = Some(String::new());
                Ok(Step::Leaf)
            }
            (Scope::DataSource, b"pt") => self.begin_point(element),
            (Scope::Cache, b"ptCount") => {
                if let Some((_, range)) = self.range.as_mut()
                    && let Some(value) = unsigned(element)
                {
                    range.point_count = value;
                }
                Ok(Step::Leaf)
            }
            (Scope::Cache, b"formatCode") => {
                self.value_text = Some(String::new());
                Ok(Step::Leaf)
            }
            (Scope::Cache, b"pt") => self.begin_point(element),
            (Scope::Point, b"v") => {
                self.value_text = Some(String::new());
                Ok(Step::Leaf)
            }
            (Scope::Axis, b"axId") => {
                if let Some(axis) = self.axis.as_mut()
                    && let Some(value) = unsigned(element)
                {
                    axis.id = value;
                }
                Ok(Step::Leaf)
            }
            (Scope::Axis, b"scaling") => Ok(Step::Push(Scope::Scaling)),
            (Scope::Axis, b"title") => {
                self.title = Some(ChartTitle::default());
                Ok(Step::Push(Scope::Title))
            }
            (Scope::Scaling, b"orientation") => {
                if let Some(axis) = self.axis.as_mut()
                    && attribute_value(element, b"val").as_deref() == Some("maxMin")
                {
                    axis.orientation = AxisOrientation::MaxMin;
                }
                Ok(Step::Leaf)
            }
            (Scope::Scaling, b"min" | b"max") => {
                if let Some(axis) = self.axis.as_mut()
                    && let Some(raw) = attribute_value(element, b"val")
                    && !raw.is_empty()
                    && raw.len() <= MAX_CHART_NUMBER_BYTES
                {
                    if local == b"min" {
                        axis.minimum = Some(raw);
                    } else {
                        axis.maximum = Some(raw);
                    }
                }
                Ok(Step::Leaf)
            }
            (Scope::Axis, b"delete") => {
                if let Some(axis) = self.axis.as_mut() {
                    axis.deleted = is_true(attribute_value(element, b"val").as_deref());
                }
                Ok(Step::Leaf)
            }
            (Scope::Axis, b"axPos") => {
                if let Some(axis) = self.axis.as_mut() {
                    axis.position = match attribute_value(element, b"val").as_deref() {
                        Some("b") => Some(AxisPosition::Bottom),
                        Some("l") => Some(AxisPosition::Left),
                        Some("r") => Some(AxisPosition::Right),
                        Some("t") => Some(AxisPosition::Top),
                        _ => None,
                    };
                }
                Ok(Step::Leaf)
            }
            (Scope::Axis, b"majorGridlines" | b"minorGridlines") => {
                if let Some(axis) = self.axis.as_mut() {
                    if local == b"majorGridlines" {
                        axis.major_gridlines = true;
                    } else {
                        axis.minor_gridlines = true;
                    }
                }
                Ok(Step::Push(Scope::Transparent))
            }
            (Scope::Axis, b"majorTickMark" | b"minorTickMark") => {
                if let Some(axis) = self.axis.as_mut() {
                    let mark = match attribute_value(element, b"val").as_deref() {
                        Some("none") => TickMark::None,
                        Some("in") => TickMark::Inside,
                        Some("cross") => TickMark::Cross,
                        _ => TickMark::Outside,
                    };
                    if local == b"majorTickMark" {
                        axis.major_tick_mark = mark;
                    } else {
                        axis.minor_tick_mark = mark;
                    }
                }
                Ok(Step::Leaf)
            }
            (Scope::Axis, b"tickLblPos") => {
                if let Some(axis) = self.axis.as_mut() {
                    axis.tick_label_position = match attribute_value(element, b"val").as_deref() {
                        Some("high") => TickLabelPosition::High,
                        Some("low") => TickLabelPosition::Low,
                        Some("none") => TickLabelPosition::None,
                        _ => TickLabelPosition::NextTo,
                    };
                }
                Ok(Step::Leaf)
            }
            (Scope::Axis, b"numFmt") => {
                if let Some(axis) = self.axis.as_mut()
                    && let Some(code) = attribute_value(element, b"formatCode")
                    && !code.is_empty()
                    && code.len() <= MAX_CHART_TEXT_BYTES
                {
                    axis.number_format = Some(code);
                }
                Ok(Step::Leaf)
            }
            (Scope::Axis, b"crossAx") => {
                if let Some(axis) = self.axis.as_mut()
                    && let Some(value) = unsigned(element)
                {
                    axis.cross_axis_id = Some(value);
                }
                Ok(Step::Leaf)
            }
            (Scope::Legend, b"legendPos") => {
                if let Some(legend) = self.legend.as_mut() {
                    legend.position = match attribute_value(element, b"val").as_deref() {
                        Some("l") => LegendPosition::Left,
                        Some("r") => LegendPosition::Right,
                        Some("t") => LegendPosition::Top,
                        Some("tr") => LegendPosition::TopRight,
                        _ => LegendPosition::Bottom,
                    };
                }
                Ok(Step::Leaf)
            }
            (Scope::Legend, b"overlay") => {
                if let Some(legend) = self.legend.as_mut() {
                    legend.overlay = is_true(attribute_value(element, b"val").as_deref());
                }
                Ok(Step::Leaf)
            }
            (Scope::Labels, b"showVal" | b"showCatName" | b"showSerName" | b"showPercent") => {
                if let Some(labels) = self.data_labels.as_mut() {
                    let on = is_true(attribute_value(element, b"val").as_deref());
                    match local {
                        b"showVal" => labels.show_value = on,
                        b"showCatName" => labels.show_category_name = on,
                        b"showSerName" => labels.show_series_name = on,
                        _ => labels.show_percent = on,
                    }
                }
                Ok(Step::Leaf)
            }
            (Scope::Labels, b"dLblPos") => {
                if let Some(labels) = self.data_labels.as_mut() {
                    labels.position = match attribute_value(element, b"val").as_deref() {
                        Some("b") => Some(DataLabelPosition::Bottom),
                        Some("ctr") => Some(DataLabelPosition::Center),
                        Some("inBase") => Some(DataLabelPosition::InsideBase),
                        Some("inEnd") => Some(DataLabelPosition::InsideEnd),
                        Some("l") => Some(DataLabelPosition::Left),
                        Some("outEnd") => Some(DataLabelPosition::OutsideEnd),
                        Some("r") => Some(DataLabelPosition::Right),
                        Some("t") => Some(DataLabelPosition::Top),
                        Some("bestFit") => Some(DataLabelPosition::BestFit),
                        _ => None,
                    };
                }
                Ok(Step::Leaf)
            }
            _ => Ok(Step::Skip),
        }
    }

    fn push_value_text(&mut self, decoded: &str, config: ImportConfig) -> Result<(), ChartDecline> {
        if let Some(open) = self.value_text.as_mut() {
            if open.len().saturating_add(decoded.len()) > config.max_text_bytes {
                return Err(ChartDecline::OverBound("chart.text"));
            }
            open.push_str(decoded);
        }
        Ok(())
    }

    fn begin_point(&mut self, element: &BytesStart<'_>) -> Result<Step, ChartDecline> {
        if let Some((_, range)) = self.range.as_ref()
            && range.points.len() >= MAX_CHART_DATA_POINTS
        {
            return Err(ChartDecline::OverBound("chart.dataRange.points"));
        }
        self.point_index = attr_u32(element, b"idx");
        Ok(Step::Push(Scope::Point))
    }

    fn on_end(&mut self, local: &[u8], xml: &[u8], end: usize) -> Result<(), ChartDecline> {
        if let Some(text) = self.value_text.take() {
            self.commit_text(local, text)?;
        }
        let scope = self.scopes.last().copied();
        match local {
            b"title" => {
                if let Some(mut title) = self.title.take() {
                    if title.text.is_none() && !self.text.is_empty() {
                        title.text = Some(ChartText {
                            text: std::mem::take(&mut self.text),
                            formula: self.text_formula.take(),
                        });
                    }
                    match self.axis.as_mut() {
                        Some(axis) => axis.title = Some(title),
                        None => self.chart.title = Some(title),
                    }
                }
            }
            b"txPr" | b"rich" if scope == Some(Scope::TextBody) => self.commit_text_font(local),
            b"defRPr" | b"rPr" if scope == Some(Scope::RunProperties) => {
                self.fill_target = None;
            }
            b"trendline" if scope == Some(Scope::Trendline) => self.settle_trendline(xml, end),
            b"errBars" if scope == Some(Scope::ErrorBars) => self.settle_error_bars(xml, end),
            b"tx" => {
                let text = std::mem::take(&mut self.text);
                let formula = self.text_formula.take();
                if text.is_empty() && formula.is_none() {
                    return Ok(());
                }
                let cached = ChartText { text, formula };
                if let Some(title) = self.title.as_mut() {
                    title.text = Some(cached);
                } else if let Some(series) = self.series.as_mut() {
                    series.name = Some(cached);
                }
            }
            b"ser" => {
                if let Some(series) = self.series.take()
                    && let Some(group) = self.group.as_mut()
                {
                    group.series.push(series);
                }
            }
            b"cat" | b"val" | b"yVal" | b"xVal" | b"plus" | b"minus" => {
                if let Some((slot, range)) = self.range.take() {
                    match slot {
                        DataSlot::ErrorPlus | DataSlot::ErrorMinus => {
                            if let Some(draft) = self.error_bars.as_mut() {
                                if slot == DataSlot::ErrorPlus {
                                    draft.bars.plus = Some(range);
                                } else {
                                    draft.bars.minus = Some(range);
                                }
                            }
                        }
                        DataSlot::Categories | DataSlot::Values | DataSlot::XValues => {
                            if let Some(series) = self.series.as_mut() {
                                match slot {
                                    DataSlot::Categories => series.categories = Some(range),
                                    DataSlot::XValues => series.x_values = Some(range),
                                    _ => series.values = range,
                                }
                            }
                        }
                    }
                }
            }
            b"ln" if scope == Some(Scope::Line) => self.commit_line(),
            b"spPr" => self.fill_target = None,
            b"dLbls" => {
                if let Some(labels) = self.data_labels.take()
                    && let Some(series) = self.series.as_mut()
                {
                    series.data_labels = Some(labels);
                }
            }
            b"catAx" | b"valAx" | b"dateAx" => {
                if let Some(axis) = self.axis.take() {
                    self.chart.axes.push(axis);
                }
            }
            b"legend" => {
                if let Some(legend) = self.legend.take() {
                    self.chart.legend = Some(legend);
                }
            }
            b"barChart" | b"lineChart" | b"areaChart" | b"pieChart" | b"doughnutChart"
            | b"scatterChart" => {
                if let Some(draft) = self.group.take()
                    && let Some(group) = draft.resolve()
                {
                    self.chart.groups.push(group);
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn commit_text(&mut self, local: &[u8], text: String) -> Result<(), ChartDecline> {
        match local {
            b"f" => {
                if text.len() > MAX_CHART_FORMULA_BYTES {
                    return Err(ChartDecline::OverBound("chart.dataRange.formula"));
                }
                if text.is_empty() {
                    return Ok(());
                }
                match self.range.as_mut() {
                    Some((_, range)) => range.formula = Some(text),
                    None => self.text_formula = Some(text),
                }
            }
            b"formatCode" => {
                if text.len() > MAX_CHART_TEXT_BYTES {
                    return Err(ChartDecline::OverBound("chart.dataRange.numberFormat"));
                }
                if let Some((_, range)) = self.range.as_mut()
                    && !text.is_empty()
                {
                    range.number_format = Some(text);
                }
            }
            b"v" => match self.range.as_mut() {
                Some((_, range)) => {
                    let index = self.point_index.unwrap_or(0);
                    let value = if self.string_cache {
                        if text.len() > MAX_CHART_TEXT_BYTES {
                            return Err(ChartDecline::OverBound("chart.dataRange.point.text"));
                        }
                        ChartValue::Text(text)
                    } else if text.trim().is_empty() {
                        ChartValue::Blank
                    } else {
                        if text.len() > MAX_CHART_NUMBER_BYTES {
                            return Err(ChartDecline::OverBound("chart.dataRange.point.number"));
                        }
                        ChartValue::Number(text)
                    };
                    range.points.push((index, value));
                }
                None => self.append_cached_text(&text),
            },
            b"t" => self.append_cached_text(&text),
            b"name" => {
                if let Some(draft) = self.trendline.as_mut() {
                    if text.is_empty() || text.len() > MAX_CHART_TEXT_BYTES {
                        draft.malformed = true;
                    } else {
                        draft.line.name = Some(text);
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn append_cached_text(&mut self, text: &str) {
        if self.text.len().saturating_add(text.len()) <= MAX_CHART_TEXT_BYTES {
            self.text.push_str(text);
        }
    }

    fn record_unconsumed(&mut self, local: &[u8]) {
        if let Some(shadow) = self
            .captures
            .iter_mut()
            .rev()
            .find(|capture| capture.shadow)
        {
            shadow.lossy = true;
            self.record_carried(local);
            return;
        }
        if self.unconsumed.len() >= MAX_UNCONSUMED_NAMES {
            return;
        }
        self.unconsumed
            .insert(String::from_utf8_lossy(local).into_owned());
    }

    fn record_carried(&mut self, local: &[u8]) {
        if self.carried.len() < MAX_UNCONSUMED_NAMES {
            self.carried
                .insert(String::from_utf8_lossy(local).into_owned());
        }
    }

    fn read_namespaces(&mut self, element: &BytesStart<'_>) {
        for attribute in element.attributes().flatten() {
            let key = attribute.key.as_ref();
            let prefix = if key == b"xmlns" {
                String::new()
            } else if let Some(prefix) = key.strip_prefix(b"xmlns:") {
                String::from_utf8_lossy(prefix).into_owned()
            } else {
                continue;
            };
            let uri = String::from_utf8_lossy(&attribute.value).into_owned();
            if uri == RELATIONSHIPS_NS {
                self.relationship_prefix = Some(prefix.clone());
            }
            self.chart.namespaces.push((prefix, uri));
        }
    }

    fn carry_target(&self, scope: Scope, name: &str) -> Option<CarryTarget> {
        if self.captures.iter().any(|capture| capture.shadow) {
            return None;
        }
        let target = CarryTarget::of(scope)?;
        let container = self.container_of(target)?;
        chart_child_rank(container, name)?;
        let conflicting = self.chart.namespaces.iter().any(|(prefix, uri)| {
            matches!(
                (prefix.as_str(), uri.as_str()),
                ("c", other) if other != CHART_NS
            ) || matches!((prefix.as_str(), uri.as_str()), ("a", other) if other != DRAWING_NS)
                || matches!((prefix.as_str(), uri.as_str()), ("r", other) if other != RELATIONSHIPS_NS)
        });
        (!conflicting).then_some(target)
    }

    fn container_of(&self, target: CarryTarget) -> Option<ChartContainer> {
        let family = || {
            self.group
                .as_ref()
                .and_then(|group| GroupDraft::family_of(&group.local))
        };
        Some(match target {
            CarryTarget::Space => ChartContainer::Space,
            CarryTarget::Chart => ChartContainer::Chart,
            CarryTarget::PlotArea => ChartContainer::PlotArea,
            CarryTarget::Group => ChartContainer::Group(family()?),
            CarryTarget::Series => ChartContainer::Series(family()?),
            CarryTarget::Axis => ChartContainer::Axis(self.axis.as_ref()?.kind),
            CarryTarget::Legend => ChartContainer::Legend,
            CarryTarget::Title => ChartContainer::Title,
            CarryTarget::Trendline => ChartContainer::Trendline,
            CarryTarget::ErrorBars => ChartContainer::ErrorBars,
        })
    }

    fn finish_capture(&mut self, xml: &[u8], end: usize) {
        let Some(capture) = self.captures.pop() else {
            return;
        };
        let carried = xml
            .get(capture.start..end)
            .and_then(|bytes| std::str::from_utf8(bytes).ok())
            .map(str::trim)
            .filter(|fragment| {
                self.retained_bytes.saturating_add(fragment.len()) <= MAX_CHART_RETAINED_BYTES
            })
            .filter(|fragment| {
                self.relationship_prefix.as_deref().is_none_or(|prefix| {
                    !["id", "embed", "link", "pict"]
                        .iter()
                        .any(|attr| fragment.contains(&format!("{prefix}:{attr}=")))
                })
            })
            .map(str::to_owned);
        let Some(fragment) = carried else {
            self.record_unconsumed(capture.name.as_bytes());
            return;
        };
        if capture.shadow && !capture.lossy {
            return;
        }
        if capture.target == CarryTarget::Trendline
            && capture.name == "trendlineLbl"
            && self
                .trendline
                .as_ref()
                .is_some_and(|draft| draft.line.display_equation || draft.line.display_r_squared)
            && format::is_default_trendline_label(&fragment)
        {
            return;
        }
        let size = fragment.len();
        let item = ChartXml {
            name: capture.name.clone(),
            xml: fragment,
        };
        let slot = match capture.target {
            CarryTarget::Space => Some(&mut self.chart.space_retained),
            CarryTarget::Chart => Some(&mut self.chart.chart_retained),
            CarryTarget::PlotArea => Some(&mut self.chart.plot_retained),
            CarryTarget::Group => self.group.as_mut().map(|group| &mut group.retained),
            CarryTarget::Series => self.series.as_mut().map(|series| &mut series.retained),
            CarryTarget::Axis => self.axis.as_mut().map(|axis| &mut axis.retained),
            CarryTarget::Legend => self.legend.as_mut().map(|legend| &mut legend.retained),
            CarryTarget::Title => self.title.as_mut().map(|title| &mut title.retained),
            CarryTarget::Trendline => self
                .trendline
                .as_mut()
                .map(|draft| &mut draft.line.retained),
            CarryTarget::ErrorBars => self
                .error_bars
                .as_mut()
                .map(|draft| &mut draft.bars.retained),
        };
        match slot {
            Some(slot) => {
                slot.push(item);
                self.retained_bytes += size;
                if !capture.shadow {
                    self.record_carried(capture.name.as_bytes());
                }
            }
            None => self.record_unconsumed(capture.name.as_bytes()),
        }
    }

    fn finish(&mut self) -> ChartRead {
        let lost = std::mem::take(&mut self.unconsumed);
        if self.retained_bytes == 0 {
            self.chart.namespaces.clear();
        }
        self.chart.namespaces.retain(|(prefix, uri)| {
            !matches!(
                (prefix.as_str(), uri.as_str()),
                ("c", CHART_NS) | ("a", DRAWING_NS) | ("r", RELATIONSHIPS_NS)
            )
        });
        let mut unconsumed = lost.clone();
        unconsumed.extend(std::mem::take(&mut self.carried));
        if !self.chart.saw_plot_area || self.chart.groups.is_empty() {
            return ChartRead::decline(ChartDecline::NothingToProject, unconsumed);
        }
        let coverage = if lost.is_empty() {
            ChartCoverage::Complete
        } else {
            ChartCoverage::Partial
        };
        let draft = std::mem::take(&mut self.chart);
        ChartRead {
            projection: Some(Chart {
                font: draft.font,
                chart_retained: draft.chart_retained,
                namespaces: draft.namespaces,
                space_retained: draft.space_retained,
                object: self.object,
                coverage,
                title: draft.title,
                auto_title_deleted: draft.auto_title_deleted,
                plot_area: PlotArea {
                    retained: draft.plot_retained,
                    groups: draft.groups,
                    axes: draft.axes,
                },
                legend: draft.legend,
                plot_visible_only: draft.plot_visible_only,
                display_blanks_as: draft.display_blanks_as,
                vary_colors: draft.vary_colors,
                external_data: draft.external_data,
                dirty: false,
            }),
            declined: None,
            unconsumed,
        }
    }
}

enum Step {
    Push(Scope),
    Leaf,
    Skip,
    SilentSkip,
    Lost,
}

fn chart_color(local: &[u8], element: &BytesStart<'_>) -> Option<Color> {
    let value = attribute_value(element, b"val")?;
    match local {
        b"srgbClr" => parse_rgb(&value).map(Color::Rgb),
        b"schemeClr" => scheme_slot(&value).map(|slot| {
            Color::Theme(ThemeColor {
                slot,
                theme_tint: None,
                theme_shade: None,
            })
        }),
        _ => None,
    }
}

fn scheme_slot(name: &str) -> Option<ThemeColorRef> {
    Some(match name {
        "dk1" | "tx1" => ThemeColorRef::Dark1,
        "lt1" | "bg1" => ThemeColorRef::Light1,
        "dk2" | "tx2" => ThemeColorRef::Dark2,
        "lt2" | "bg2" => ThemeColorRef::Light2,
        "accent1" => ThemeColorRef::Accent1,
        "accent2" => ThemeColorRef::Accent2,
        "accent3" => ThemeColorRef::Accent3,
        "accent4" => ThemeColorRef::Accent4,
        "accent5" => ThemeColorRef::Accent5,
        "accent6" => ThemeColorRef::Accent6,
        "hlink" => ThemeColorRef::Hyperlink,
        "folHlink" => ThemeColorRef::FollowedHyperlink,
        _ => return None,
    })
}

fn attr_u32(element: &BytesStart<'_>, name: &[u8]) -> Option<u32> {
    attribute_value(element, name).and_then(|value| value.trim().parse::<u32>().ok())
}

fn unsigned(element: &BytesStart<'_>) -> Option<u32> {
    attr_u32(element, b"val")
}

fn signed(element: &BytesStart<'_>) -> Option<i32> {
    attribute_value(element, b"val").and_then(|value| value.trim().parse::<i32>().ok())
}

#[cfg(test)]
#[path = "chart_tests.rs"]
mod tests;

#[path = "chart_format.rs"]
mod format;
use format::{ErrorBarsDraft, FontDraft, LineOwner, TrendlineDraft};

#[cfg(test)]
#[path = "chart_format_tests.rs"]
mod format_tests;
