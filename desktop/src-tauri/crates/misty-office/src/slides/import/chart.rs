use std::collections::{BTreeSet, HashSet};
use std::fmt;

use crate::slides::model::chart::{
    AlternateContentPart, AlternateStyle, AxisId, ChartPart, ChartReference, Retained, c,
};
use crate::slides::model::color::Color;
use crate::slides::model::drawing::ShapeProperties;
use crate::slides::model::properties::Lexical;
use crate::slides::model::text::TextBody;
use crate::slides::ooxml::{
    OoxmlError, PresentationPackage, Relationship, TargetMode, XmlTree, part_names_equivalent,
    resolve_internal,
};

use crate::slides::import::color::{Findings as ColorFindings, read_color};
use crate::slides::import::drawing::{Ctx, DrawingLimits, note_dag_siblings};
pub(crate) use crate::slides::import::properties::ImportFindingKind as K;
use crate::slides::import::properties::{Elem, Findings, ImportError, ImportLimits, Reader, ns};
use crate::slides::import::text::{TextCounts, TextReader};

#[path = "chart/c.rs"]
#[rustfmt::skip]
#[allow(clippy::all)]
mod c_read;
#[path = "chart/c14.rs"]
#[rustfmt::skip]
#[allow(clippy::all)]
mod c14_read;
#[path = "chart/c15.rs"]
#[rustfmt::skip]
#[allow(clippy::all)]
mod c15_read;
#[path = "chart/c16.rs"]
#[rustfmt::skip]
#[allow(clippy::all)]
mod c16_read;
#[path = "chart/c16ac.rs"]
#[rustfmt::skip]
#[allow(clippy::all)]
mod c16ac_read;
#[path = "chart/c16r2.rs"]
#[rustfmt::skip]
#[allow(clippy::all)]
mod c16r2_read;
#[path = "chart/c16r3.rs"]
#[rustfmt::skip]
#[allow(clippy::all)]
mod c16r3_read;
#[path = "chart/cdr.rs"]
#[rustfmt::skip]
#[allow(clippy::all)]
mod cdr_read;
#[path = "chart/cdr14.rs"]
#[rustfmt::skip]
#[allow(clippy::all)]
mod cdr14_read;
#[path = "chart/cs.rs"]
#[rustfmt::skip]
#[allow(clippy::all)]
mod cs_read;
#[path = "chart/cx.rs"]
#[rustfmt::skip]
#[allow(clippy::all)]
mod cx_read;
#[path = "chart/ext.rs"]
#[rustfmt::skip]
#[allow(clippy::all)]
mod ext_read;

pub const NS_C: &[&str] = &[
    "http://schemas.openxmlformats.org/drawingml/2006/chart",
    "http://purl.oclc.org/ooxml/drawingml/chart",
];
pub const NS_CDR: &[&str] = &[
    "http://schemas.openxmlformats.org/drawingml/2006/chartDrawing",
    "http://purl.oclc.org/ooxml/drawingml/chartDrawing",
];
pub const NS_C14: &[&str] = &["http://schemas.microsoft.com/office/drawing/2007/8/2/chart"];
pub const NS_CDR14: &[&str] = &["http://schemas.microsoft.com/office/drawing/2010/chartDrawing"];
pub const NS_C15: &[&str] = &["http://schemas.microsoft.com/office/drawing/2012/chart"];
pub const NS_CS: &[&str] = &["http://schemas.microsoft.com/office/drawing/2012/chartStyle"];
pub const NS_C16: &[&str] = &["http://schemas.microsoft.com/office/drawing/2014/chart"];
pub const NS_C16AC: &[&str] = &["http://schemas.microsoft.com/office/drawing/2014/chart/ac"];
pub const NS_CX: &[&str] = &["http://schemas.microsoft.com/office/drawing/2014/chartex"];
pub const NS_C16R3: &[&str] = &["http://schemas.microsoft.com/office/drawing/2017/03/chart"];
pub const NS_C16R2: &[&str] = &["http://schemas.microsoft.com/office/drawing/2015/06/chart"];
pub const NS_MC: &[&str] = &["http://schemas.openxmlformats.org/markup-compatibility/2006"];

pub const CHART_RELATIONSHIP: &[&str] = &[
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/chart",
    "http://purl.oclc.org/ooxml/officeDocument/relationships/chart",
];
pub const CHART_EX_RELATIONSHIP: &[&str] =
    &["http://schemas.microsoft.com/office/2014/relationships/chartEx"];
pub const CHART_STYLE_RELATIONSHIP: &[&str] =
    &["http://schemas.microsoft.com/office/2011/relationships/chartStyle"];
pub const CHART_COLOR_RELATIONSHIP: &[&str] =
    &["http://schemas.microsoft.com/office/2011/relationships/chartColorStyle"];
pub const CHART_USER_SHAPES_RELATIONSHIP: &[&str] = &[
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/chartUserShapes",
    "http://purl.oclc.org/ooxml/officeDocument/relationships/chartUserShapes",
];
pub const CHART_WORKBOOK_RELATIONSHIP: &[&str] = &[
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/package",
    "http://purl.oclc.org/ooxml/officeDocument/relationships/package",
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/oleObject",
    "http://purl.oclc.org/ooxml/officeDocument/relationships/oleObject",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChartLimits {
    pub max_chart_parts: usize,
    pub max_series: usize,
    pub max_points: usize,
    pub max_data_points: usize,
    pub max_data_labels: usize,
    pub max_levels: usize,
    pub max_anchors: usize,
    pub max_extensions: usize,
    pub max_group_depth: usize,
}

impl Default for ChartLimits {
    fn default() -> Self {
        Self {
            max_chart_parts: 8_192,
            max_series: 4_096,
            max_points: 1_048_576,
            max_data_points: 262_144,
            max_data_labels: 262_144,
            max_levels: 4_096,
            max_anchors: 65_536,
            max_extensions: 262_144,
            max_group_depth: 64,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChartBound {
    ChartParts,
    Series,
    Points,
    DataPoints,
    DataLabels,
    Levels,
    Anchors,
    Extensions,
    GroupDepth,
}

impl ChartBound {
    pub fn code(self) -> &'static str {
        match self {
            Self::ChartParts => "SLIDES-CHT-0001",
            Self::Series => "SLIDES-CHT-0002",
            Self::Points => "SLIDES-CHT-0003",
            Self::DataPoints => "SLIDES-CHT-0004",
            Self::DataLabels => "SLIDES-CHT-0005",
            Self::Levels => "SLIDES-CHT-0006",
            Self::Anchors => "SLIDES-CHT-0007",
            Self::Extensions => "SLIDES-CHT-0008",
            Self::GroupDepth => "SLIDES-CHT-0009",
        }
    }

    fn what(self) -> &'static str {
        match self {
            Self::ChartParts => "chart parts in the deck",
            Self::Series => "series",
            Self::Points => "cached points",
            Self::DataPoints => "point formats",
            Self::DataLabels => "point labels",
            Self::Levels => "levels",
            Self::Anchors => "anchors",
            Self::Extensions => "extensions",
            Self::GroupDepth => "group nesting",
        }
    }

    fn limit(self, limits: &ChartLimits) -> usize {
        match self {
            Self::ChartParts => limits.max_chart_parts,
            Self::Series => limits.max_series,
            Self::Points => limits.max_points,
            Self::DataPoints => limits.max_data_points,
            Self::DataLabels => limits.max_data_labels,
            Self::Levels => limits.max_levels,
            Self::Anchors => limits.max_anchors,
            Self::Extensions => limits.max_extensions,
            Self::GroupDepth => limits.max_group_depth,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ChartFinding {
    SignedAxisId,
    UnknownAxis,
    PointPastCount,
    RepeatedPoint,
    RepeatedSeries,
}

impl ChartFinding {
    pub fn code(self) -> &'static str {
        match self {
            Self::SignedAxisId => "SLIDES-CHF-0001",
            Self::UnknownAxis => "SLIDES-CHF-0002",
            Self::PointPastCount => "SLIDES-CHF-0003",
            Self::RepeatedPoint => "SLIDES-CHF-0004",
            Self::RepeatedSeries => "SLIDES-CHF-0005",
        }
    }
}

#[derive(Debug)]
pub enum ChartError {
    Import(ImportError),
    Bound {
        bound: ChartBound,
        part: String,
        limit: usize,
    },
}

impl ChartError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Import(err) => err.code(),
            Self::Bound { bound, .. } => bound.code(),
        }
    }
}

impl fmt::Display for ChartError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Import(err) => write!(f, "{err}"),
            Self::Bound { bound, part, limit } => write!(
                f,
                "[{}] {part:?}: {} over the limit {limit}",
                bound.code(),
                bound.what()
            ),
        }
    }
}

impl std::error::Error for ChartError {}

impl From<ImportError> for ChartError {
    fn from(err: ImportError) -> Self {
        Self::Import(err)
    }
}

impl From<OoxmlError> for ChartError {
    fn from(err: OoxmlError) -> Self {
        Self::Import(ImportError::Ooxml(err))
    }
}

pub(crate) type Res<T> = Result<T, ChartError>;

#[derive(Debug, Default, Clone, Copy)]
struct ChartCounts {
    series: usize,
    points: usize,
    data_points: usize,
    data_labels: usize,
    levels: usize,
    anchors: usize,
    extensions: usize,
}

pub(crate) fn percent_or_number(value: &str, lo: i64, hi: i64) -> bool {
    let bare = value.strip_suffix('%').unwrap_or(value);
    bare.parse::<i64>().is_ok_and(|v| (lo..=hi).contains(&v))
}

pub(crate) struct ChartReader<'a, 'r> {
    r: &'a mut Reader<'r>,
    rels: &'a [Relationship],
    limits: ChartLimits,
    drawing: DrawingLimits,
    color: &'a mut ColorFindings,
    text_counts: TextCounts,
    counts: ChartCounts,
    depth: usize,
}

impl ChartReader<'_, '_> {
    fn over(&self, bound: ChartBound) -> ChartError {
        ChartError::Bound {
            bound,
            part: self.r.part.to_owned(),
            limit: bound.limit(&self.limits),
        }
    }

    fn charge(&mut self, bound: ChartBound) -> Res<()> {
        let count = match bound {
            ChartBound::Series => &mut self.counts.series,
            ChartBound::Points => &mut self.counts.points,
            ChartBound::DataPoints => &mut self.counts.data_points,
            ChartBound::DataLabels => &mut self.counts.data_labels,
            ChartBound::Levels => &mut self.counts.levels,
            ChartBound::Anchors => &mut self.counts.anchors,
            ChartBound::Extensions => &mut self.counts.extensions,
            ChartBound::ChartParts | ChartBound::GroupDepth => return Ok(()),
        };
        *count = count.saturating_add(1);
        if *count > bound.limit(&self.limits) {
            return Err(self.over(bound));
        }
        Ok(())
    }

    fn enter(&mut self) -> Res<()> {
        self.depth = self.depth.saturating_add(1);
        if self.depth > self.limits.max_group_depth {
            return Err(self.over(ChartBound::GroupDepth));
        }
        Ok(())
    }

    fn leave(&mut self) {
        self.depth = self.depth.saturating_sub(1);
    }

    fn other(&mut self, el: &Elem) {
        self.r.retained(el);
    }

    fn dup(&mut self, el: &Elem) {
        self.r.note(K::DuplicateElement, el, None);
    }

    fn retain(&mut self, el: &Elem) -> Retained {
        self.r.retained(el);
        Retained {
            uri: el.uri.clone(),
            local: el.local.clone(),
        }
    }

    fn rel(&mut self, e: &mut Elem, local: &str, required: bool) -> Res<Option<String>> {
        let id = e.take_ns(ns::REL, local);
        match &id {
            None if required => self.r.note(K::MissingRequired, e, Some(local)),
            Some(id) if !id.is_empty() && !self.rels.iter().any(|r| r.id == *id) => {
                self.r.note(K::DanglingRelationship, e, Some(local));
            }
            _ => {}
        }
        Ok(id)
    }

    fn qualified_attr<T: Lexical>(
        &mut self,
        e: &mut Elem,
        uris: &[&str],
        local: &str,
        required: bool,
    ) -> Res<Option<T>> {
        let Some(raw) = e.take_ns(uris, local).or_else(|| e.take(local)) else {
            if required {
                self.r.note(K::MissingRequired, e, Some(local));
            }
            return Ok(None);
        };
        if raw.len() > self.r.limits.max_value_bytes {
            return Err(ImportError::ValueTooLong {
                part: self.r.part.to_owned(),
                limit: self.r.limits.max_value_bytes,
            }
            .into());
        }
        let value = T::parse_lexical(&raw);
        if value.is_none() {
            self.r.note(K::MalformedValue, e, Some(local));
        }
        Ok(value)
    }

    fn leaf_text(&mut self, el: &Elem) -> Res<Option<String>> {
        self.r.finish(el);
        Ok(self.r.text(el)?)
    }

    fn leaf_typed<T: Lexical>(&mut self, el: &Elem) -> Res<Option<T>> {
        self.r.finish(el);
        Ok(self.r.typed_text(el)?)
    }

    fn choice_text(&mut self, el: &Elem) -> Res<String> {
        Ok(self.leaf_text(el)?.unwrap_or_default())
    }

    fn shape(&mut self, el: &Elem) -> Res<Box<ShapeProperties>> {
        let mut props = ShapeProperties::default();
        let mut seen = HashSet::new();
        self.r.finish(el);
        let drawing = self.drawing;
        let mut ctx = Ctx::new(self.r, self.rels, drawing);
        for child in ctx.r.children(el)? {
            if !ctx.property(&child, &mut props, false, &mut seen)? {
                ctx.r.retained(&child);
            }
        }
        note_dag_siblings(self.r, el, &props);
        Ok(Box::new(props))
    }

    fn text_body(&mut self, el: &Elem) -> Res<Box<TextBody>> {
        let mut text = TextReader {
            r: &mut *self.r,
            rels: self.rels,
            color: &mut *self.color,
            counts: &mut self.text_counts,
            drawing: self.drawing,
        };
        Ok(Box::new(text.body(el)?))
    }

    fn color_value(&mut self, el: &Elem) -> Option<Color> {
        read_color(self.r.tree, el.id, self.color)
    }

    fn axis_id(&mut self, el: &Elem) -> Res<AxisId> {
        let mut e = el.clone();
        let wide = i64::from(i32::MIN)..=i64::from(u32::MAX);
        let val = self
            .r
            .required::<i64>(&mut e, "val", |v| wide.contains(v))?;
        if val.is_some_and(|v| v < 0) {
            self.r
                .note(K::Chart(ChartFinding::SignedAxisId), el, Some("val"));
        }
        self.r.finish(&e);
        for child in self.r.children(el)? {
            self.other(&child);
        }
        Ok(AxisId { val })
    }

    fn alternate_style(&mut self, el: &Elem) -> Res<Option<AlternateStyle>> {
        let mut out = AlternateStyle::default();
        let branches = self.r.children(el)?;
        let expected = branches.iter().all(|branch| {
            self.r.children(branch).is_ok_and(|kids| {
                let holds = |uris, local| kids.len() == 1 && kids.iter().all(|k| k.is(uris, local));
                (branch.is(NS_MC, "Choice") && holds(NS_C14, "style"))
                    || (branch.is(NS_MC, "Fallback") && holds(NS_C, "style"))
            })
        });
        if !expected || branches.is_empty() {
            self.other(el);
            return Ok(None);
        }
        for branch in &branches {
            for kid in self.r.children(branch)? {
                if branch.local == "Choice" {
                    let mut e = branch.clone();
                    out.requires = e.take("Requires");
                    out.choice = Some(Box::new(self.c14_style(&kid)?));
                } else {
                    out.fallback = Some(Box::new(self.c_style(&kid)?));
                }
            }
        }
        Ok(Some(out))
    }

    fn alternate_content_part(&mut self, el: &Elem) -> Res<Option<AlternateContentPart>> {
        let mut out = AlternateContentPart::default();
        let mut known = false;
        for branch in self.r.children(el)? {
            if branch.is(NS_MC, "Choice") {
                let mut e = branch.clone();
                out.requires = e.take("Requires");
                for kid in self.r.children(&branch)? {
                    if kid.is(NS_CDR14, "contentPart") {
                        out.choice = Some(Box::new(self.cdr14_content_part(&kid)?));
                        known = true;
                    } else {
                        self.other(&kid);
                    }
                }
            } else if branch.is(NS_MC, "Fallback") {
                for kid in self.r.children(&branch)? {
                    out.fallback.push(self.retain(&kid));
                }
            } else {
                self.other(&branch);
            }
        }
        if !known {
            self.other(el);
        }
        Ok(known.then_some(out))
    }

    fn check_points(
        &mut self,
        el: &Elem,
        count: Option<u32>,
        points: impl Iterator<Item = Option<u32>>,
    ) {
        let mut seen = HashSet::new();
        let mut past = false;
        let mut repeated = false;
        for idx in points.flatten() {
            past = past || count.is_some_and(|c| idx >= c);
            repeated = repeated || !seen.insert(idx);
        }
        if past {
            self.r
                .note(K::Chart(ChartFinding::PointPastCount), el, Some("idx"));
        }
        if repeated {
            self.r
                .note(K::Chart(ChartFinding::RepeatedPoint), el, Some("idx"));
        }
    }

    fn check_plot_area(&mut self, el: &Elem, plot: &c::PlotArea) {
        let held: HashSet<i64> = plot
            .axes
            .iter()
            .filter_map(|a| a.ids().0.and_then(|id| id.val))
            .collect();
        let unknown = |id: &AxisId| id.val.is_some_and(|v| !held.contains(&v));
        let from_chart = plot
            .charts
            .iter()
            .any(|chart| chart.axis_ids().iter().any(unknown));
        let from_axis = plot
            .axes
            .iter()
            .any(|axis| axis.ids().1.is_some_and(unknown));
        if from_chart || from_axis {
            self.r
                .note(K::Chart(ChartFinding::UnknownAxis), el, Some("axId"));
        }
        let mut seen = BTreeSet::new();
        for chart in &plot.charts {
            for idx in chart_series_indexes(chart) {
                if !seen.insert(idx) {
                    self.r
                        .note(K::Chart(ChartFinding::RepeatedSeries), el, Some("idx"));
                    return;
                }
            }
        }
    }
}

fn chart_series_indexes(chart: &c::PlotAreaCharts) -> Vec<u32> {
    fn of<T>(list: &[T], idx: impl Fn(&T) -> Option<u32>) -> Vec<u32> {
        list.iter().filter_map(idx).collect()
    }
    use c::PlotAreaCharts as P;
    match chart {
        P::AreaChart(x) => of(&x.ser, |s| s.idx.as_ref()?.val),
        P::Area3DChart(x) => of(&x.ser, |s| s.idx.as_ref()?.val),
        P::LineChart(x) => of(&x.ser, |s| s.idx.as_ref()?.val),
        P::Line3DChart(x) => of(&x.ser, |s| s.idx.as_ref()?.val),
        P::StockChart(x) => of(&x.ser, |s| s.idx.as_ref()?.val),
        P::RadarChart(x) => of(&x.ser, |s| s.idx.as_ref()?.val),
        P::ScatterChart(x) => of(&x.ser, |s| s.idx.as_ref()?.val),
        P::PieChart(x) => of(&x.ser, |s| s.idx.as_ref()?.val),
        P::Pie3DChart(x) => of(&x.ser, |s| s.idx.as_ref()?.val),
        P::DoughnutChart(x) => of(&x.ser, |s| s.idx.as_ref()?.val),
        P::BarChart(x) => of(&x.ser, |s| s.idx.as_ref()?.val),
        P::Bar3DChart(x) => of(&x.ser, |s| s.idx.as_ref()?.val),
        P::OfPieChart(x) => of(&x.ser, |s| s.idx.as_ref()?.val),
        P::SurfaceChart(x) => of(&x.ser, |s| s.idx.as_ref()?.val),
        P::Surface3DChart(x) => of(&x.ser, |s| s.idx.as_ref()?.val),
        P::BubbleChart(x) => of(&x.ser, |s| s.idx.as_ref()?.val),
    }
}

#[allow(clippy::too_many_arguments)]
pub fn import_chart_part(
    tree: &XmlTree,
    part: &str,
    rels: &[Relationship],
    limits: &ChartLimits,
    drawing: DrawingLimits,
    import_limits: &ImportLimits,
    findings: &mut Findings,
    color: &mut ColorFindings,
) -> Result<ChartPart, ChartError> {
    let mut reader = Reader::new(tree, part, import_limits, findings);
    let root = Elem::root(tree, part).map_err(ImportError::Ooxml)?;
    let mut chart = ChartReader {
        r: &mut reader,
        rels,
        limits: *limits,
        drawing,
        color,
        text_counts: TextCounts::default(),
        counts: ChartCounts::default(),
        depth: 0,
    };
    let local = root.local.as_str();
    if root.in_namespace(NS_C) && local == "chartSpace" {
        return Ok(ChartPart::Chart(Box::new(chart.c_chart_space(&root)?)));
    }
    if root.in_namespace(NS_C) && local == "userShapes" {
        return Ok(ChartPart::UserShapes(Box::new(chart.cdr_drawing(&root)?)));
    }
    if root.in_namespace(NS_CX) && local == "chartSpace" {
        return Ok(ChartPart::ChartEx(Box::new(chart.cx_chart_space(&root)?)));
    }
    if root.in_namespace(NS_CS) && local == "chartStyle" {
        return Ok(ChartPart::Style(Box::new(chart.cs_chart_style(&root)?)));
    }
    if root.in_namespace(NS_CS) && local == "colorStyle" {
        return Ok(ChartPart::Colors(Box::new(chart.cs_color_style(&root)?)));
    }
    Err(ImportError::WrongRoot {
        part: part.to_owned(),
        expected: "chartSpace",
    }
    .into())
}

pub(crate) fn read_chart_reference(
    r: &mut Reader<'_>,
    rels: &[Relationship],
    el: &Elem,
) -> Option<ChartReference> {
    let extended = if el.is(NS_C, "chart") {
        false
    } else if el.is(NS_CX, "chart") {
        true
    } else {
        return None;
    };
    let mut e = el.clone();
    let rel_id = e.take_ns(ns::REL, "id");
    match &rel_id {
        None => r.note(K::MissingRequired, el, Some("id")),
        Some(id) if !rels.iter().any(|rel| rel.id == *id) => {
            r.note(K::DanglingRelationship, el, Some("id"));
        }
        Some(_) => {}
    }
    r.finish(&e);
    Some(ChartReference { extended, rel_id })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChartStatus {
    Read(ChartPart),
    SetAside { code: &'static str },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeckChart {
    pub part: String,
    pub owner: String,
    pub status: ChartStatus,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChartWorkbook {
    pub chart: String,
    pub part: Option<String>,
    pub external: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DeckCharts {
    pub parts: Vec<DeckChart>,
    pub workbooks: Vec<ChartWorkbook>,
}

impl DeckCharts {
    pub fn get(&self, part: &str) -> Option<&DeckChart> {
        self.parts.iter().find(|p| p.part == part)
    }
}

pub fn read_deck_charts(
    package: &mut PresentationPackage,
    limits: &ChartLimits,
    drawing: DrawingLimits,
    import_limits: &ImportLimits,
    findings: &mut Findings,
    color: &mut ColorFindings,
) -> DeckCharts {
    let mut out = DeckCharts::default();
    let mut seen: HashSet<String> = HashSet::new();
    let names = package.part_names();
    let resolve = |source: &str, rel: &Relationship| -> Option<String> {
        let target = resolve_internal(source, &rel.target)?;
        names
            .iter()
            .find(|n| part_names_equivalent(n, &target))
            .cloned()
    };
    let is_chart = |r: &Relationship| {
        CHART_RELATIONSHIP.contains(&r.rel_type.as_str())
            || CHART_EX_RELATIONSHIP.contains(&r.rel_type.as_str())
    };
    let is_related = |r: &Relationship| {
        CHART_STYLE_RELATIONSHIP.contains(&r.rel_type.as_str())
            || CHART_COLOR_RELATIONSHIP.contains(&r.rel_type.as_str())
            || CHART_USER_SHAPES_RELATIONSHIP.contains(&r.rel_type.as_str())
    };
    let mut queue: Vec<(String, String)> = Vec::new();
    for source in &names {
        for rel in package.relationships_of(source) {
            if !is_chart(rel) {
                continue;
            }
            match resolve(source, rel) {
                Some(part) => {
                    if seen.insert(part.clone()) {
                        queue.push((part, source.clone()));
                    }
                }
                None => findings.note_role(K::UnusableRelationship, source, "chart"),
            }
        }
    }
    let mut at = 0;
    while let Some((part, owner)) = queue.get(at).cloned() {
        at = at.saturating_add(1);
        if out.parts.len() >= limits.max_chart_parts {
            findings.note(K::UnreadablePart, &part, "", None);
            out.parts.push(DeckChart {
                part,
                owner,
                status: ChartStatus::SetAside {
                    code: ChartBound::ChartParts.code(),
                },
            });
            continue;
        }
        let status = match read_one(
            package,
            &part,
            limits,
            drawing,
            import_limits,
            findings,
            color,
        ) {
            Ok(model) => ChartStatus::Read(model),
            Err(err) => {
                findings.note(K::UnreadablePart, &part, "", None);
                ChartStatus::SetAside { code: err.code() }
            }
        };
        let rels = package.relationships_of(&part).to_vec();
        for rel in &rels {
            if CHART_WORKBOOK_RELATIONSHIP.contains(&rel.rel_type.as_str()) {
                out.workbooks.push(ChartWorkbook {
                    chart: part.clone(),
                    part: resolve(&part, rel),
                    external: rel.mode != TargetMode::Internal,
                });
            } else if is_related(rel)
                && let Some(target) = resolve(&part, rel)
                && seen.insert(target.clone())
            {
                queue.push((target, part.clone()));
            }
        }
        out.parts.push(DeckChart {
            part,
            owner,
            status,
        });
    }
    out
}

fn read_one(
    package: &mut PresentationPackage,
    part: &str,
    limits: &ChartLimits,
    drawing: DrawingLimits,
    import_limits: &ImportLimits,
    findings: &mut Findings,
    color: &mut ColorFindings,
) -> Result<ChartPart, ChartError> {
    let bytes = package.read_xml_part(part).map_err(ImportError::Ooxml)?;
    let xml = *package.limits();
    let tree = XmlTree::parse(&bytes, part, &xml).map_err(ImportError::Ooxml)?;
    let rels = package.relationships_of(part).to_vec();
    import_chart_part(
        &tree,
        part,
        &rels,
        limits,
        drawing,
        import_limits,
        findings,
        color,
    )
}

pub fn chart_of(part: &ChartPart) -> Option<&c::ChartSpace> {
    match part {
        ChartPart::Chart(chart) => Some(chart),
        _ => None,
    }
}
