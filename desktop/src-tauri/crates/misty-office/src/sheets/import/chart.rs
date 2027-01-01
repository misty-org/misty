use crate::sheets::model::{CellRange, CellRef, ChartGrouping, ChartKind, ChartSeries, Emu};
use quick_xml::Reader;
use quick_xml::events::Event;

use crate::sheets::import::error::ImportError;
use crate::sheets::import::read::text_of;
use crate::sheets::import::read::{read_attr, ref_of, xml_err};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DrawingAnchor {
    pub range: CellRange,
    pub from_offset: Emu,
    pub to_offset: Emu,
    pub rel_id: Option<String>,
    pub extent: Option<Emu>,
}

pub fn parse_drawing(xml: &[u8]) -> Result<Vec<DrawingAnchor>, ImportError> {
    const NOMINAL_COLS: u32 = 8;
    const NOMINAL_ROWS: u32 = 15;

    let mut reader = Reader::from_reader(xml);
    let mut buf = Vec::new();
    let mut out: Vec<DrawingAnchor> = Vec::new();

    let mut corner: Option<bool> = None;
    let mut field: Option<u8> = None;
    let mut text = String::new();
    let (mut fc, mut fr, mut tc, mut tr) = (0u32, 0u32, 0u32, 0u32);
    let (mut fcx, mut fcy, mut tcx, mut tcy) = (0i64, 0i64, 0i64, 0i64);
    let mut have_to = false;
    let mut rel_id: Option<String> = None;
    let mut extent: Option<Emu> = None;
    let mut open = false;

    loop {
        let event = reader.read_event_into(&mut buf).map_err(xml_err)?;
        match event {
            Event::Start(ref e) | Event::Empty(ref e) => match e.local_name().as_ref() {
                b"twoCellAnchor" | b"oneCellAnchor" | b"absoluteAnchor" => {
                    open = true;
                    have_to = false;
                    rel_id = None;
                    extent = None;
                    (fc, fr, tc, tr) = (0, 0, 0, 0);
                    (fcx, fcy, tcx, tcy) = (0, 0, 0, 0);
                }
                b"from" => corner = Some(true),
                b"to" => {
                    corner = Some(false);
                    have_to = true;
                }
                b"col" => {
                    field = Some(0);
                    text.clear();
                }
                b"row" => {
                    field = Some(1);
                    text.clear();
                }
                b"colOff" => {
                    field = Some(2);
                    text.clear();
                }
                b"rowOff" => {
                    field = Some(3);
                    text.clear();
                }
                b"ext" => {
                    let cx = read_attr(e, b"cx")?.and_then(|v| v.parse().ok());
                    let cy = read_attr(e, b"cy")?.and_then(|v| v.parse().ok());
                    if let (Some(x), Some(y)) = (cx, cy) {
                        extent = Some(Emu { x, y });
                    }
                }
                b"chart" | b"blip" => {
                    if let Some(id) = read_attr(e, b"id")?.or(read_attr(e, b"embed")?) {
                        rel_id = Some(id);
                    }
                }
                _ => {}
            },
            Event::Text(ref e) => {
                if field.is_some() {
                    text.push_str(&text_of(e)?);
                }
            }
            Event::GeneralRef(ref e) => {
                if field.is_some() {
                    text.push_str(&ref_of(e)?);
                }
            }
            Event::End(ref e) => match e.local_name().as_ref() {
                b"col" | b"row" | b"colOff" | b"rowOff" => {
                    let raw = text.trim();
                    let cells: u32 = raw.parse().unwrap_or(0);
                    let emu: i64 = raw.parse().unwrap_or(0);
                    match (corner, field) {
                        (Some(true), Some(0)) => fc = cells,
                        (Some(true), Some(1)) => fr = cells,
                        (Some(true), Some(2)) => fcx = emu,
                        (Some(true), Some(3)) => fcy = emu,
                        (Some(false), Some(0)) => tc = cells,
                        (Some(false), Some(1)) => tr = cells,
                        (Some(false), Some(2)) => tcx = emu,
                        (Some(false), Some(3)) => tcy = emu,
                        _ => {}
                    }
                    field = None;
                }
                b"from" | b"to" => corner = None,
                b"twoCellAnchor" | b"oneCellAnchor" | b"absoluteAnchor" if open => {
                    let (end_c, end_r) = if have_to {
                        (tc.saturating_sub(1), tr.saturating_sub(1))
                    } else {
                        (fc + NOMINAL_COLS - 1, fr + NOMINAL_ROWS - 1)
                    };
                    let degenerate = end_c < fc || end_r < fr;
                    out.push(DrawingAnchor {
                        range: CellRange::new(
                            CellRef::new(fr, fc),
                            CellRef::new(end_r.max(fr), end_c.max(fc)),
                        ),
                        from_offset: Emu { x: fcx, y: fcy },
                        to_offset: if degenerate || !have_to {
                            Emu::default()
                        } else {
                            Emu { x: tcx, y: tcy }
                        },
                        extent: if have_to { None } else { extent },
                        rel_id: rel_id.take(),
                    });
                    open = false;
                }
                _ => {}
            },
            Event::Eof => break,
            _ => {}
        }
        buf.clear();
    }
    Ok(out)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ChartGap {
    Type,
    ThreeD,
    PerGroupGrouping,
    LabelKind,
    PerPointLabel,
    Trendline,
    ErrorBars,
    AxisScale,
}

impl ChartGap {
    #[must_use]
    pub fn feature(self) -> &'static str {
        match self {
            Self::Type => "chart/unsupportedType",
            Self::ThreeD => "chart/3d",
            Self::PerGroupGrouping => "chart/grouping/perGroup",
            Self::LabelKind => "chart/dLbls/kind",
            Self::PerPointLabel => "chart/dLbls/perPoint",
            Self::Trendline => "chart/trendline",
            Self::ErrorBars => "chart/errBars",
            Self::AxisScale => "chart/axisScale",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ChartSpec {
    pub kind: Option<ChartKind>,
    pub grouping: Option<ChartGrouping>,
    pub title: String,
    pub series: Vec<ChartSeries>,
    pub legend: Option<String>,
    pub x_title: String,
    pub y_title: String,
    pub gaps: Vec<ChartGap>,
}

#[derive(Debug, Default)]
struct Group {
    element: String,
    bar_dir: Option<String>,
    grouping: Option<String>,
    ax_ids: Vec<String>,
    show_val: bool,
    from: usize,
}

pub fn parse_chart(xml: &[u8]) -> Result<ChartSpec, ImportError> {
    let mut reader = Reader::from_reader(xml);
    let mut buf = Vec::new();
    let mut spec = ChartSpec::default();

    let mut group: Option<String> = None;
    let mut groups: Vec<Group> = Vec::new();
    let mut open_group: Option<Group> = None;
    let mut gaps: Vec<ChartGap> = Vec::new();
    let mut dlbls_depth = 0usize;
    let mut in_scaling = false;
    let mut in_dlbl = false;
    let mut series: Option<ChartSeries> = None;
    let mut slot: Option<&'static str> = None;
    let mut in_formula = false;
    let mut in_title = false;
    let mut text = String::new();
    let mut title_text = String::new();
    let mut in_value = false;
    let mut axis: Option<&'static str> = None;

    loop {
        let event = reader.read_event_into(&mut buf).map_err(xml_err)?;
        match event {
            Event::Start(ref e) | Event::Empty(ref e) => {
                let name = e.local_name();
                match name.as_ref() {
                    b"barDir" => {
                        let val = read_attr(e, b"val")?;
                        if let Some(g) = open_group.as_mut() {
                            g.bar_dir = val;
                        }
                    }
                    b"grouping" => {
                        let val = read_attr(e, b"val")?;
                        if let Some(g) = open_group.as_mut() {
                            g.grouping = val;
                        }
                    }
                    b"axId" => {
                        if axis.is_none()
                            && let Some(g) = open_group.as_mut()
                            && let Some(val) = read_attr(e, b"val")?
                        {
                            g.ax_ids.push(val);
                        }
                    }
                    b"dLbls" => dlbls_depth += 1,
                    b"dLbl" if dlbls_depth > 0 => {
                        in_dlbl = true;
                        gaps.push(ChartGap::PerPointLabel);
                    }
                    b"showVal" if dlbls_depth == 1 && !in_dlbl => {
                        if read_attr(e, b"val")?.as_deref().is_some_and(is_true) {
                            match series.as_mut() {
                                Some(s) => s.data_labels = true,
                                None => {
                                    if let Some(g) = open_group.as_mut() {
                                        g.show_val = true;
                                    }
                                }
                            }
                        }
                    }
                    b"showCatName" | b"showSerName" | b"showPercent" | b"showLegendKey"
                    | b"showBubbleSize"
                        if dlbls_depth > 0 && !in_dlbl =>
                    {
                        if read_attr(e, b"val")?.as_deref().is_some_and(is_true) {
                            gaps.push(ChartGap::LabelKind);
                        }
                    }
                    b"trendline" => gaps.push(ChartGap::Trendline),
                    b"errBars" => gaps.push(ChartGap::ErrorBars),
                    b"scaling" => in_scaling = true,
                    b"min" | b"max" | b"logBase" if in_scaling => {
                        gaps.push(ChartGap::AxisScale);
                    }
                    b"catAx" => axis = Some("cat"),
                    b"valAx" | b"dateAx" | b"serAx" => {
                        axis = Some(
                            if axis.is_none()
                                && spec.x_title.is_empty()
                                && matches!(group.as_deref(), Some("scatterChart"))
                            {
                                "cat"
                            } else {
                                "val"
                            },
                        );
                    }
                    b"legendPos" => spec.legend = read_attr(e, b"val")?,
                    b"title" => in_title = true,
                    b"ser" => series = Some(ChartSeries::default()),
                    b"tx" => slot = Some("tx"),
                    b"cat" | b"xVal" => slot = Some("cat"),
                    b"val" | b"yVal" => slot = Some("val"),
                    b"f" => {
                        in_formula = true;
                        text.clear();
                    }
                    b"v" if slot == Some("tx") => {
                        in_value = true;
                        text.clear();
                    }
                    b"t" if in_title => {
                        in_formula = false;
                        text.clear();
                        in_value = true;
                    }
                    other => {
                        let n = String::from_utf8_lossy(other).into_owned();
                        if n.ends_with("Chart") {
                            group.get_or_insert(n.clone());
                            if let Some(previous) = open_group.take() {
                                groups.push(previous);
                            }
                            open_group = Some(Group {
                                element: n,
                                from: spec.series.len(),
                                ..Group::default()
                            });
                        }
                    }
                }
            }
            Event::Text(ref e) => {
                if in_formula || in_value {
                    text.push_str(&text_of(e)?);
                }
            }
            Event::GeneralRef(ref e) => {
                if in_formula || in_value {
                    text.push_str(&ref_of(e)?);
                }
            }
            Event::End(ref e) => match e.local_name().as_ref() {
                b"f" => {
                    in_formula = false;
                    if let Some(s) = series.as_mut() {
                        match slot {
                            Some("tx") if s.name.is_empty() => s.name = text.clone(),
                            Some("cat") => s.categories = Some(text.clone()),
                            Some("val") => s.values = text.clone(),
                            _ => {}
                        }
                    }
                }
                b"v" => {
                    if in_value
                        && slot == Some("tx")
                        && let Some(s) = series.as_mut()
                    {
                        s.name = text.clone();
                    }
                    in_value = false;
                }
                b"t" if in_title => {
                    let slot = match axis {
                        Some("cat") => &mut spec.x_title,
                        Some("val") => &mut spec.y_title,
                        _ => &mut title_text,
                    };
                    if slot.is_empty() {
                        *slot = text.clone();
                    }
                    in_value = false;
                }
                b"title" => in_title = false,
                b"catAx" | b"valAx" | b"dateAx" | b"serAx" => axis = None,
                b"tx" | b"cat" | b"val" | b"xVal" | b"yVal" => slot = None,
                b"ser" => {
                    if let Some(s) = series.take() {
                        spec.series.push(s);
                    }
                }
                b"dLbls" => dlbls_depth = dlbls_depth.saturating_sub(1),
                b"dLbl" => in_dlbl = false,
                b"scaling" => in_scaling = false,
                other => {
                    let n = String::from_utf8_lossy(other);
                    if n.ends_with("Chart")
                        && let Some(mut g) = open_group.take()
                    {
                        g.element = n.into_owned();
                        groups.push(g);
                    }
                }
            },
            Event::Eof => break,
            _ => {}
        }
        buf.clear();
    }
    if let Some(g) = open_group.take() {
        groups.push(g);
    }

    spec.title = title_text;
    let first_bar_dir = groups.first().and_then(|g| g.bar_dir.clone());
    spec.kind = group.map(|g| ChartKind::from_element(&g, first_bar_dir.as_deref()));
    stamp_groups(&mut spec, &groups, &mut gaps);

    gaps.sort_unstable();
    gaps.dedup();
    spec.gaps = gaps;
    Ok(spec)
}

fn is_true(val: &str) -> bool {
    matches!(val, "1" | "true")
}

fn stamp_groups(spec: &mut ChartSpec, groups: &[Group], gaps: &mut Vec<ChartGap>) {
    let Some(first) = groups.first() else {
        return;
    };
    let chart_kind = spec.kind.unwrap_or(ChartKind::Unsupported);
    spec.grouping = first
        .grouping
        .as_deref()
        .and_then(|v| ChartGrouping::from_val(&first.element, v));
    let first_stacked = effective_grouping(first).is_some_and(ChartGrouping::is_stacked);

    for (i, g) in groups.iter().enumerate() {
        if g.element.contains("3D") {
            gaps.push(ChartGap::ThreeD);
        }
        if i > 0 && effective_grouping(g).is_some_and(ChartGrouping::is_stacked) != first_stacked {
            gaps.push(ChartGap::PerGroupGrouping);
        }
        let kind = ChartKind::from_element(&g.element, g.bar_dir.as_deref());
        let secondary = !g.ax_ids.is_empty() && g.ax_ids != first.ax_ids;
        let to = groups.get(i + 1).map_or(spec.series.len(), |n| n.from);
        for s in &mut spec.series[g.from.min(to)..to] {
            if kind != chart_kind {
                s.kind = Some(kind);
            }
            s.secondary_axis = secondary;
            s.data_labels |= g.show_val;
        }
    }
}

fn effective_grouping(g: &Group) -> Option<ChartGrouping> {
    if let Some(stated) = g
        .grouping
        .as_deref()
        .and_then(|v| ChartGrouping::from_val(&g.element, v))
    {
        return Some(stated);
    }
    match g.element.as_str() {
        "barChart" | "bar3DChart" => Some(ChartGrouping::Clustered),
        "lineChart" | "line3DChart" | "areaChart" | "area3DChart" => Some(ChartGrouping::Standard),
        _ => None,
    }
}

#[cfg(test)]
mod chart_shape_tests {
    use super::{ChartGap, parse_chart};
    use crate::sheets::model::{ChartGrouping, ChartKind};

    fn ser(name: &str, col: &str, dlbls: &str) -> String {
        format!(
            "<c:ser><c:tx><c:v>{name}</c:v></c:tx>{dlbls}\
<c:cat><c:strRef><c:f>S!$A$2:$A$4</c:f></c:strRef></c:cat>\
<c:val><c:numRef><c:f>S!${col}$2:${col}$4</c:f></c:numRef></c:val></c:ser>"
        )
    }

    fn part(plot: &str) -> Vec<u8> {
        format!(
            "<c:chartSpace xmlns:c=\"http://schemas.openxmlformats.org/drawingml/2006/chart\">\
<c:chart><c:plotArea>{plot}</c:plotArea></c:chart></c:chartSpace>"
        )
        .into_bytes()
    }

    #[test]
    fn a_stacked_group_is_read_as_stacked() {
        let xml = part(&format!(
            "<c:barChart><c:barDir val=\"col\"/><c:grouping val=\"stacked\"/>{}{}\
<c:axId val=\"1\"/><c:axId val=\"2\"/></c:barChart>",
            ser("Rev", "B", ""),
            ser("Cost", "C", "")
        ));
        let spec = parse_chart(&xml).unwrap();
        assert_eq!(spec.kind, Some(ChartKind::Column));
        assert_eq!(spec.grouping, Some(ChartGrouping::Stacked));

        let xml = part(&format!(
            "<c:barChart><c:barDir val=\"col\"/><c:grouping val=\"percentStacked\"/>{}\
<c:axId val=\"1\"/><c:axId val=\"2\"/></c:barChart>",
            ser("Rev", "B", "")
        ));
        assert_eq!(
            parse_chart(&xml).unwrap().grouping,
            Some(ChartGrouping::PercentStacked)
        );
    }

    #[test]
    fn a_line_group_cannot_be_clustered() {
        let xml = part(&format!(
            "<c:lineChart><c:grouping val=\"clustered\"/>{}\
<c:axId val=\"1\"/><c:axId val=\"2\"/></c:lineChart>",
            ser("Rev", "B", "")
        ));
        assert_eq!(parse_chart(&xml).unwrap().grouping, None);
    }

    #[test]
    fn a_second_group_gives_its_series_their_own_kind() {
        let xml = part(&format!(
            "<c:barChart><c:barDir val=\"col\"/><c:grouping val=\"clustered\"/>{}{}\
<c:axId val=\"1\"/><c:axId val=\"2\"/></c:barChart>\
<c:lineChart><c:grouping val=\"standard\"/>{}\
<c:axId val=\"1\"/><c:axId val=\"2\"/></c:lineChart>",
            ser("Rev", "B", ""),
            ser("Cost", "C", ""),
            ser("Margin", "D", "")
        ));
        let spec = parse_chart(&xml).unwrap();
        assert_eq!(spec.kind, Some(ChartKind::Column));
        assert_eq!(spec.series.len(), 3);
        assert_eq!(spec.series[0].kind, None);
        assert_eq!(spec.series[1].kind, None);
        assert_eq!(spec.series[2].kind, Some(ChartKind::Line));
        assert!(spec.series.iter().all(|s| !s.secondary_axis));
    }

    #[test]
    fn a_group_with_its_own_axis_pair_is_secondary() {
        let xml = part(&format!(
            "<c:barChart><c:barDir val=\"col\"/><c:grouping val=\"clustered\"/>{}\
<c:axId val=\"111\"/><c:axId val=\"222\"/></c:barChart>\
<c:lineChart><c:grouping val=\"standard\"/>{}\
<c:axId val=\"333\"/><c:axId val=\"444\"/></c:lineChart>",
            ser("Rev", "B", ""),
            ser("Margin", "D", "")
        ));
        let spec = parse_chart(&xml).unwrap();
        assert!(!spec.series[0].secondary_axis);
        assert!(spec.series[1].secondary_axis, "{:?}", spec.series[1]);
    }

    #[test]
    fn data_labels_are_read_per_series_and_per_group() {
        let show = "<c:dLbls><c:showVal val=\"1\"/></c:dLbls>";
        let xml = part(&format!(
            "<c:barChart><c:barDir val=\"col\"/>{}{}\
<c:axId val=\"1\"/><c:axId val=\"2\"/></c:barChart>",
            ser("Rev", "B", show),
            ser("Cost", "C", "")
        ));
        let spec = parse_chart(&xml).unwrap();
        assert!(spec.series[0].data_labels);
        assert!(!spec.series[1].data_labels);

        let xml = part(&format!(
            "<c:barChart><c:barDir val=\"col\"/>{}{}{show}\
<c:axId val=\"1\"/><c:axId val=\"2\"/></c:barChart>",
            ser("Rev", "B", ""),
            ser("Cost", "C", "")
        ));
        let spec = parse_chart(&xml).unwrap();
        assert!(spec.series.iter().all(|s| s.data_labels));
    }

    #[test]
    fn what_cannot_be_drawn_is_reported() {
        let xml = part(
            "<c:barChart><c:barDir val=\"col\"/><c:grouping val=\"clustered\"/>\
<c:ser><c:tx><c:v>Rev</c:v></c:tx>\
<c:dLbls><c:showVal val=\"1\"/><c:showPercent val=\"1\"/></c:dLbls>\
<c:trendline><c:trendlineType val=\"linear\"/></c:trendline>\
<c:errBars><c:errBarType val=\"both\"/></c:errBars>\
<c:val><c:numRef><c:f>S!$B$2:$B$4</c:f></c:numRef></c:val></c:ser>\
<c:axId val=\"1\"/><c:axId val=\"2\"/></c:barChart>\
<c:valAx><c:axId val=\"2\"/><c:scaling><c:max val=\"500\"/></c:scaling></c:valAx>",
        );
        let spec = parse_chart(&xml).unwrap();
        let gaps = spec.gaps;
        assert!(gaps.contains(&ChartGap::LabelKind), "{gaps:?}");
        assert!(gaps.contains(&ChartGap::Trendline), "{gaps:?}");
        assert!(gaps.contains(&ChartGap::ErrorBars), "{gaps:?}");
        assert!(gaps.contains(&ChartGap::AxisScale), "{gaps:?}");
        assert!(spec.series[0].data_labels);
        let mut sorted = gaps.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(gaps, sorted);
    }

    #[test]
    fn an_unsupported_and_a_3d_group_are_both_named() {
        let xml = part("<c:radarChart><c:radarStyle val=\"marker\"/></c:radarChart>");
        let spec = parse_chart(&xml).unwrap();
        assert_eq!(spec.kind, Some(ChartKind::Unsupported));

        let xml = part("<c:bar3DChart><c:barDir val=\"col\"/></c:bar3DChart>");
        let spec = parse_chart(&xml).unwrap();
        assert_eq!(spec.kind, Some(ChartKind::Column));
        assert!(spec.gaps.contains(&ChartGap::ThreeD), "{:?}", spec.gaps);
    }

    #[test]
    fn two_groups_stacking_differently_is_reported() {
        let xml = part(&format!(
            "<c:barChart><c:barDir val=\"col\"/><c:grouping val=\"stacked\"/>{}\
<c:axId val=\"1\"/><c:axId val=\"2\"/></c:barChart>\
<c:areaChart><c:grouping val=\"standard\"/>{}\
<c:axId val=\"1\"/><c:axId val=\"2\"/></c:areaChart>",
            ser("Rev", "B", ""),
            ser("Cost", "C", "")
        ));
        let spec = parse_chart(&xml).unwrap();
        assert!(
            spec.gaps.contains(&ChartGap::PerGroupGrouping),
            "{:?}",
            spec.gaps
        );
    }
}
