use std::collections::BTreeMap;

use crate::sheets::model::{ChartGrouping, ChartKind, ChartSeries, ChartView, Sheet, Workbook};

use crate::sheets::export::retained_rel_xml as rel_xml;
use crate::sheets::export::xml::{escape_attr, escape_text};

const DECL: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>";
const NS_C: &str = "http://schemas.openxmlformats.org/drawingml/2006/chart";
const NS_A: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const NS_XDR: &str = "http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing";
const NS_R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const NS_REL: &str = "http://schemas.openxmlformats.org/package/2006/relationships";

pub const CHART_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.drawingml.chart+xml";
pub const DRAWING_CONTENT_TYPE: &str = "application/vnd.openxmlformats-officedocument.drawing+xml";

const CAT_AX_ID: u32 = 111_111_111;
const VAL_AX_ID: u32 = 222_222_222;
const CAT2_AX_ID: u32 = 333_333_333;
const VAL2_AX_ID: u32 = 444_444_444;

pub struct SheetCharts {
    pub drawing_part: String,
    pub drawing_xml: String,
    pub chart_parts: Vec<(String, String)>,
    pub drawing_rels: String,
    pub sheet_rel: Option<(String, String)>,
    pub drawing_is_new: bool,
}

impl SheetCharts {
    pub fn none() -> Self {
        Self {
            drawing_part: String::new(),
            drawing_xml: String::new(),
            chart_parts: Vec::new(),
            drawing_rels: String::new(),
            sheet_rel: None,
            drawing_is_new: false,
        }
    }
}

pub fn authored(sheet: &Sheet) -> Vec<&ChartView> {
    sheet.charts.iter().filter(|c| c.part.is_none()).collect()
}

fn retained_drawing(workbook: &Workbook, sheet_part: &str) -> Option<(String, String)> {
    workbook
        .retained_rels
        .iter()
        .find(|r| r.source == sheet_part && !r.external && r.rel_type.ends_with("/drawing"))
        .map(|r| (resolve_rel_target(&r.source, &r.target), r.id.clone()))
}

fn resolve_rel_target(source: &str, target: &str) -> String {
    if let Some(absolute) = target.strip_prefix('/') {
        return absolute.to_owned();
    }
    let mut parts: Vec<&str> = source
        .rsplit_once('/')
        .map_or(Vec::new(), |(dir, _)| dir.split('/').collect());
    for segment in target.split('/') {
        match segment {
            "." | "" => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    parts.join("/")
}

pub fn build(
    workbook: &Workbook,
    sheet: &Sheet,
    sheet_index: usize,
    first_chart: usize,
) -> Option<SheetCharts> {
    let charts = authored(sheet);
    let sheet_part = format!("xl/worksheets/sheet{}.xml", sheet_index + 1);
    let existing = retained_drawing(workbook, &sheet_part);
    let drawing_part = existing.as_ref().map_or_else(
        || format!("xl/drawings/drawing{}.xml", sheet_index + 1),
        |(path, _)| path.clone(),
    );

    let taken: Vec<&str> = workbook
        .retained_rels
        .iter()
        .filter(|r| r.source == drawing_part)
        .map(|r| r.id.as_str())
        .collect();
    let mut next = 1;
    let mut rel_ids: Vec<String> = Vec::new();
    for _ in &charts {
        loop {
            let candidate = format!("rId{next}");
            next += 1;
            if !taken.contains(&candidate.as_str()) {
                rel_ids.push(candidate);
                break;
            }
        }
    }

    let mut chart_parts = Vec::new();
    let mut anchors = String::new();
    for (i, chart) in charts.iter().enumerate() {
        let n = first_chart + i;
        chart_parts.push((format!("xl/charts/chart{n}.xml"), chart_xml(chart)));
        anchors.push_str(&anchor_xml(chart, &rel_ids[i], n));
    }

    for chart in &sheet.charts {
        let Some(path) = chart.part.as_deref() else {
            continue;
        };
        let Some(bytes) = retained_bytes(workbook, path) else {
            continue;
        };
        let tuned = retune_grouping(&retune_series(&bytes, chart), chart);
        if tuned != bytes {
            chart_parts.push((path.to_owned(), tuned));
        }
    }

    // The relationships the retained drawing can still name. The new ones are not
    // among them: one may reuse the id an edited chart has just given up.
    let known: Vec<String> = workbook
        .retained_rels
        .iter()
        .filter(|r| r.source == drawing_part)
        .map(|r| r.id.clone())
        .collect();
    let retained = retained_bytes(workbook, &drawing_part);
    let drawing_xml = match &retained {
        Some(bytes) => splice(
            &retune_anchors(
                &strip_dangling_anchors(bytes, &known),
                workbook,
                &drawing_part,
                sheet,
            ),
            &anchors,
        ),
        None => format!(
            "{DECL}<xdr:wsDr xmlns:xdr=\"{NS_XDR}\" xmlns:a=\"{NS_A}\">{anchors}</xdr:wsDr>"
        ),
    };
    if charts.is_empty()
        && chart_parts.is_empty()
        && retained.as_deref() == Some(drawing_xml.as_str())
    {
        return None;
    }
    if charts.is_empty() && chart_parts.is_empty() && retained.is_none() {
        return None;
    }

    let mut rels = format!("{DECL}<Relationships xmlns=\"{NS_REL}\">");
    for rel in workbook
        .retained_rels
        .iter()
        .filter(|r| r.source == drawing_part)
    {
        rels.push_str(&rel_xml(rel));
    }
    for (i, id) in rel_ids.iter().enumerate() {
        rels.push_str(&format!(
            "<Relationship Id=\"{}\" Type=\"{NS_R}/chart\" Target=\"../charts/chart{}.xml\"/>",
            escape_attr(id),
            first_chart + i
        ));
    }
    rels.push_str("</Relationships>");

    Some(SheetCharts {
        sheet_rel: match &existing {
            Some(_) => None,
            None => Some((drawing_rel_id(sheet), drawing_part.clone())),
        },
        drawing_is_new: existing.is_none(),
        drawing_part,
        drawing_xml,
        chart_parts,
        drawing_rels: rels,
    })
}

pub fn drawing_rel_id(sheet: &Sheet) -> String {
    format!("rIdDrawing{}", sheet.tables.len())
}

fn retained_bytes(workbook: &Workbook, path: &str) -> Option<String> {
    workbook
        .retained_parts
        .iter()
        .find(|p| p.path == path)
        .and_then(|p| String::from_utf8(p.bytes.clone()).ok())
}

fn strip_dangling_anchors(existing: &str, known: &[String]) -> String {
    const OPENERS: [&str; 3] = ["twoCellAnchor", "oneCellAnchor", "absoluteAnchor"];
    let mut out = String::with_capacity(existing.len());
    let mut rest = existing;
    let next_anchor = |haystack: &str| -> Option<(usize, &'static str)> {
        OPENERS
            .iter()
            .filter_map(|n| haystack.find(&format!("<{n}")).map(|i| (i, *n)))
            .chain(
                OPENERS
                    .iter()
                    .filter_map(|n| haystack.find(&format!(":{n}")).map(|i| (i, *n))),
            )
            .min_by_key(|(i, _)| *i)
    };
    while let Some((start, name)) = next_anchor(rest) {
        let Some(open) = rest[..=start].rfind('<') else {
            break;
        };
        let Some(gt) = rest[open..].find('>') else {
            break;
        };
        let after_open = open + gt + 1;
        let Some(end_rel) = rest[after_open..].find(&format!("{name}>")) else {
            break;
        };
        let end = after_open + end_rel + name.len() + 1;
        let block = &rest[open..end];
        let dangling = anchor_rel_ids(block)
            .iter()
            .any(|id| !known.iter().any(|k| k == id));
        out.push_str(&rest[..open]);
        if !dangling {
            out.push_str(block);
        }
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

fn anchor_rel_ids(block: &str) -> Vec<String> {
    let mut ids = Vec::new();
    for key in ["r:id=\"", "r:embed=\""] {
        let mut rest = block;
        while let Some(at) = rest.find(key) {
            let after = &rest[at + key.len()..];
            match after.find('"') {
                Some(close) => {
                    ids.push(after[..close].to_owned());
                    rest = &after[close..];
                }
                None => break,
            }
        }
    }
    ids
}

fn retune_grouping(existing: &str, chart: &ChartView) -> String {
    let Some(wanted) = chart.grouping else {
        return existing.to_owned();
    };
    let mut out = existing.to_owned();
    let mut cursor = 0;
    while let Some((open, body, _, _)) = element_span(&out, "grouping", cursor) {
        let element = out[..open]
            .rfind("Chart")
            .and_then(|end| {
                let start = out[..end].rfind('<')?;
                let name = &out[start + 1..end + "Chart".len()];
                name.rsplit(':').next().map(str::to_owned)
            })
            .unwrap_or_default();
        let Some(token) = ChartGrouping::from_val(&element, wanted.as_str()) else {
            cursor = body;
            continue;
        };
        let head = &out[open..body];
        let Some(v) = head.find("val=\"") else {
            cursor = body;
            continue;
        };
        let value_start = open + v + 5;
        let Some(close) = out[value_start..body].find('"') else {
            cursor = body;
            continue;
        };
        let value_end = value_start + close;
        out.replace_range(value_start..value_end, token.as_str());
        cursor = value_start + token.as_str().len();
    }
    out
}

fn retune_series(existing: &str, chart: &ChartView) -> String {
    let mut out = String::with_capacity(existing.len());
    let mut cursor = 0;
    for series in &chart.series {
        let Some((_, body, body_end, _)) = element_span(existing, "ser", cursor) else {
            break;
        };
        let mut inner = String::new();
        let mut at = body;
        for (names, replacement) in [
            (["cat", "xVal"], series.categories.as_deref()),
            (["val", "yVal"], Some(series.values.as_str())),
        ] {
            let Some(text) = replacement else { continue };
            let Some((_, slot_body, slot_end, _)) = names
                .iter()
                .filter_map(|n| element_span(&existing[..body_end], n, at))
                .min_by_key(|(open, ..)| *open)
            else {
                continue;
            };
            let Some((_, f_body, f_end, _)) = element_span(&existing[..slot_end], "f", slot_body)
            else {
                continue;
            };
            inner.push_str(&existing[at..f_body]);
            inner.push_str(&escape_text(text));
            at = f_end;
        }
        out.push_str(&existing[cursor..body]);
        out.push_str(&inner);
        out.push_str(&existing[at..body_end]);
        cursor = body_end;
    }
    out.push_str(&existing[cursor..]);
    out
}

fn element_span(hay: &str, local: &str, from: usize) -> Option<(usize, usize, usize, usize)> {
    let mut search = from;
    while let Some(rel) = hay[search..].find('<') {
        let lt = search + rel;
        let after = &hay[lt + 1..];
        if after.starts_with(['/', '!', '?']) {
            search = lt + 1;
            continue;
        }
        let name_end = after.find(|c: char| c.is_whitespace() || c == '/' || c == '>')?;
        let qname = &after[..name_end];
        let gt = after.find('>')?;
        let body_start = lt + 1 + gt + 1;
        if qname.rsplit(':').next() != Some(local) {
            search = lt + 1;
            continue;
        }
        if after[..gt].ends_with('/') {
            return Some((lt, body_start, body_start, body_start));
        }
        let body_end = close_of(hay, local, body_start)?;
        let close_gt = hay[body_end..].find('>')?;
        return Some((lt, body_start, body_end, body_end + close_gt + 1));
    }
    None
}

fn close_of(hay: &str, local: &str, from: usize) -> Option<usize> {
    let mut search = from;
    while let Some(rel) = hay[search..].find("</") {
        let lt = search + rel;
        let after = &hay[lt + 2..];
        let gt = after.find('>')?;
        let qname = after[..gt].trim();
        if qname.rsplit(':').next() == Some(local) {
            return Some(lt);
        }
        search = lt + 2 + gt;
    }
    None
}

fn retune_anchors(
    existing: &str,
    workbook: &Workbook,
    drawing_part: &str,
    sheet: &Sheet,
) -> String {
    let mut wanted: BTreeMap<String, Vec<(u32, u32, u32, u32)>> = BTreeMap::new();
    for chart in &sheet.charts {
        if let Some(part) = chart.part.as_deref() {
            let a = chart.anchor;
            wanted.entry(part.to_owned()).or_default().push((
                a.start.col,
                a.start.row,
                a.end.col + 1,
                a.end.row + 1,
            ));
        }
    }
    for image in &sheet.images {
        let a = image.anchor;
        wanted.entry(image.part.clone()).or_default().push((
            a.start.col,
            a.start.row,
            a.end.col + 1,
            a.end.row + 1,
        ));
    }
    if wanted.is_empty() {
        return existing.to_owned();
    }
    let mut taken: BTreeMap<String, usize> = BTreeMap::new();

    const OPENERS: [&str; 2] = ["twoCellAnchor", "oneCellAnchor"];
    let mut out = String::with_capacity(existing.len());
    let mut cursor = 0;
    while let Some((_, body, body_end, close_end)) = OPENERS
        .iter()
        .filter_map(|n| element_span(existing, n, cursor))
        .min_by_key(|(open, ..)| *open)
    {
        let block = &existing[body..body_end];
        let frame = anchor_rel_ids(block).into_iter().find_map(|id| {
            let target = workbook
                .retained_rels
                .iter()
                .find(|r| r.source == drawing_part && r.id == id && !r.external)?;
            let path = resolve_rel_target(drawing_part, &target.target);
            let queue = wanted.get(&path)?;
            let n = taken.entry(path).or_insert(0);
            let frame = queue.get(*n).copied()?;
            *n += 1;
            Some(frame)
        });
        out.push_str(&existing[cursor..body]);
        match frame {
            Some((from_col, from_row, to_col, to_row)) => {
                let with_from = set_corner(block, "from", from_col, from_row);
                out.push_str(&set_corner(&with_from, "to", to_col, to_row));
            }
            None => out.push_str(block),
        }
        out.push_str(&existing[body_end..close_end]);
        cursor = close_end;
    }
    out.push_str(&existing[cursor..]);
    out
}

fn set_corner(block: &str, corner: &str, col: u32, row: u32) -> String {
    let Some((_, body, body_end, _)) = element_span(block, corner, 0) else {
        return block.to_owned();
    };
    let mut inner = block[body..body_end].to_owned();
    for (tag, value) in [("col", col), ("row", row)] {
        let Some((_, at, end, _)) = element_span(&inner, tag, 0) else {
            continue;
        };
        inner.replace_range(at..end, &value.to_string());
    }
    format!("{}{inner}{}", &block[..body], &block[body_end..])
}

fn splice(existing: &str, anchors: &str) -> String {
    match existing.rfind("</xdr:wsDr>").or_else(|| {
        existing
            .rfind("</wsDr>")
            .filter(|_| !existing.contains("</xdr:wsDr>"))
    }) {
        Some(at) => format!("{}{anchors}{}", &existing[..at], &existing[at..]),
        None => existing.to_owned(),
    }
}

fn anchor_xml(chart: &ChartView, rel_id: &str, n: usize) -> String {
    let range = chart.anchor;
    format!(
        "<xdr:twoCellAnchor>\
<xdr:from><xdr:col>{}</xdr:col><xdr:colOff>{}</xdr:colOff><xdr:row>{}</xdr:row><xdr:rowOff>{}</xdr:rowOff></xdr:from>\
<xdr:to><xdr:col>{}</xdr:col><xdr:colOff>{}</xdr:colOff><xdr:row>{}</xdr:row><xdr:rowOff>{}</xdr:rowOff></xdr:to>\
<xdr:graphicFrame macro=\"\">\
<xdr:nvGraphicFramePr><xdr:cNvPr id=\"{n}\" name=\"Chart {n}\"/><xdr:cNvGraphicFramePr/></xdr:nvGraphicFramePr>\
<xdr:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"0\" cy=\"0\"/></xdr:xfrm>\
<a:graphic><a:graphicData uri=\"{NS_C}\">\
<c:chart xmlns:c=\"{NS_C}\" xmlns:r=\"{NS_R}\" r:id=\"{}\"/>\
</a:graphicData></a:graphic>\
</xdr:graphicFrame>\
<xdr:clientData/>\
</xdr:twoCellAnchor>",
        range.start.col,
        chart.from_offset.x,
        range.start.row,
        chart.from_offset.y,
        range.end.col + 1,
        chart.to_offset.x,
        range.end.row + 1,
        chart.to_offset.y,
        escape_attr(rel_id)
    )
}

fn title_xml(text: &str) -> String {
    format!(
        "<c:title><c:tx><c:rich><a:bodyPr/><a:lstStyle/><a:p><a:r><a:t>{}</a:t></a:r></a:p></c:rich></c:tx><c:overlay val=\"0\"/></c:title>",
        escape_text(text)
    )
}

pub fn chart_xml(chart: &ChartView) -> String {
    let mut s = format!(
        "{DECL}<c:chartSpace xmlns:c=\"{NS_C}\" xmlns:a=\"{NS_A}\" xmlns:r=\"{NS_R}\"><c:chart>"
    );
    if chart.title.is_empty() {
        s.push_str("<c:autoTitleDeleted val=\"1\"/>");
    } else {
        s.push_str(&title_xml(&chart.title));
        s.push_str("<c:autoTitleDeleted val=\"0\"/>");
    }
    s.push_str("<c:plotArea><c:layout/>");
    s.push_str(&plot_xml(chart));
    if uses_axes(chart.kind) {
        s.push_str(&axes_xml(chart));
    }
    s.push_str("</c:plotArea>");
    if let Some(pos) = &chart.legend {
        s.push_str(&format!(
            "<c:legend><c:legendPos val=\"{}\"/><c:overlay val=\"0\"/></c:legend>",
            escape_attr(pos)
        ));
    }
    s.push_str("<c:plotVisOnly val=\"1\"/><c:dispBlanksAs val=\"gap\"/>");
    s.push_str("</c:chart></c:chartSpace>");
    s
}

fn uses_axes(kind: ChartKind) -> bool {
    !matches!(kind, ChartKind::Pie | ChartKind::Doughnut)
}

fn combinable(kind: ChartKind) -> bool {
    matches!(
        kind,
        ChartKind::Bar | ChartKind::Column | ChartKind::Line | ChartKind::Area
    )
}

fn series_kind(chart: &ChartView, series: &ChartSeries) -> ChartKind {
    match series.kind {
        Some(k) if combinable(k) && combinable(chart.kind) => k,
        _ => chart.kind,
    }
}

fn group_head(kind: ChartKind, grouping: Option<ChartGrouping>) -> (&'static str, String) {
    let of = |element: &str, default: ChartGrouping| {
        grouping
            .and_then(|g| ChartGrouping::from_val(element, g.as_str()))
            .unwrap_or(default)
            .as_str()
    };
    match kind {
        ChartKind::Bar => (
            "barChart",
            format!(
                "<c:barDir val=\"bar\"/><c:grouping val=\"{}\"/><c:varyColors val=\"0\"/>",
                of("barChart", ChartGrouping::Clustered)
            ),
        ),
        ChartKind::Column | ChartKind::Unsupported => (
            "barChart",
            format!(
                "<c:barDir val=\"col\"/><c:grouping val=\"{}\"/><c:varyColors val=\"0\"/>",
                of("barChart", ChartGrouping::Clustered)
            ),
        ),
        ChartKind::Line => (
            "lineChart",
            format!(
                "<c:grouping val=\"{}\"/><c:varyColors val=\"0\"/>",
                of("lineChart", ChartGrouping::Standard)
            ),
        ),
        ChartKind::Area => (
            "areaChart",
            format!(
                "<c:grouping val=\"{}\"/><c:varyColors val=\"0\"/>",
                of("areaChart", ChartGrouping::Standard)
            ),
        ),
        ChartKind::Pie => ("pieChart", "<c:varyColors val=\"1\"/>".to_owned()),
        ChartKind::Doughnut => ("doughnutChart", "<c:varyColors val=\"1\"/>".to_owned()),
        ChartKind::Scatter => (
            "scatterChart",
            "<c:scatterStyle val=\"lineMarker\"/><c:varyColors val=\"0\"/>".to_owned(),
        ),
    }
}

fn plot_xml(chart: &ChartView) -> String {
    let mut s = String::new();
    let mut at = 0usize;
    while at < chart.series.len() {
        let kind = series_kind(chart, &chart.series[at]);
        let secondary = chart.series[at].secondary_axis && uses_axes(chart.kind);
        let end = chart.series[at..]
            .iter()
            .position(|next| {
                series_kind(chart, next) != kind
                    || (next.secondary_axis && uses_axes(chart.kind)) != secondary
            })
            .map_or(chart.series.len(), |n| at + n);

        let (element, head) = group_head(kind, chart.grouping);
        s.push_str(&format!("<c:{element}>{head}"));
        for (i, series) in chart.series[at..end].iter().enumerate() {
            s.push_str(&series_xml(kind, at + i, series));
        }
        if matches!(kind, ChartKind::Bar | ChartKind::Column)
            && chart.grouping.is_some_and(ChartGrouping::is_stacked)
        {
            s.push_str("<c:overlap val=\"100\"/>");
        }
        if uses_axes(kind) {
            let (cat, val) = if secondary {
                (CAT2_AX_ID, VAL2_AX_ID)
            } else {
                (CAT_AX_ID, VAL_AX_ID)
            };
            s.push_str(&format!("<c:axId val=\"{cat}\"/><c:axId val=\"{val}\"/>"));
        }
        s.push_str(&format!("</c:{element}>"));
        at = end;
    }
    if chart.series.is_empty() {
        let (element, head) = group_head(chart.kind, chart.grouping);
        s.push_str(&format!("<c:{element}>{head}"));
        if uses_axes(chart.kind) {
            s.push_str(&format!(
                "<c:axId val=\"{CAT_AX_ID}\"/><c:axId val=\"{VAL_AX_ID}\"/>"
            ));
        }
        s.push_str(&format!("</c:{element}>"));
    }
    s
}

fn series_xml(kind: ChartKind, idx: usize, series: &ChartSeries) -> String {
    let mut s = format!("<c:ser><c:idx val=\"{idx}\"/><c:order val=\"{idx}\"/>");
    if !series.name.is_empty() {
        s.push_str(&format!(
            "<c:tx><c:v>{}</c:v></c:tx>",
            escape_text(&series.name)
        ));
    }
    if matches!(kind, ChartKind::Line | ChartKind::Scatter) {
        s.push_str("<c:marker><c:symbol val=\"circle\"/></c:marker>");
    }
    if series.data_labels {
        s.push_str(
            "<c:dLbls><c:showLegendKey val=\"0\"/><c:showVal val=\"1\"/>\
<c:showCatName val=\"0\"/><c:showSerName val=\"0\"/><c:showPercent val=\"0\"/>\
<c:showBubbleSize val=\"0\"/></c:dLbls>",
        );
    }
    let (cat_tag, val_tag) = if kind == ChartKind::Scatter {
        ("xVal", "yVal")
    } else {
        ("cat", "val")
    };
    if let Some(categories) = &series.categories {
        let inner = if kind == ChartKind::Scatter {
            "numRef"
        } else {
            "strRef"
        };
        s.push_str(&format!(
            "<c:{cat_tag}><c:{inner}><c:f>{}</c:f></c:{inner}></c:{cat_tag}>",
            escape_text(categories)
        ));
    }
    s.push_str(&format!(
        "<c:{val_tag}><c:numRef><c:f>{}</c:f></c:numRef></c:{val_tag}>",
        escape_text(&series.values)
    ));
    if kind == ChartKind::Line {
        s.push_str("<c:smooth val=\"0\"/>");
    }
    s.push_str("</c:ser>");
    s
}

fn axes_xml(chart: &ChartView) -> String {
    let horizontal = if chart.kind == ChartKind::Scatter {
        "valAx"
    } else {
        "catAx"
    };
    let mut s = format!(
        "<c:{horizontal}><c:axId val=\"{CAT_AX_ID}\"/>\
<c:scaling><c:orientation val=\"minMax\"/></c:scaling><c:delete val=\"0\"/><c:axPos val=\"b\"/>"
    );
    if !chart.x_title.is_empty() {
        s.push_str(&title_xml(&chart.x_title));
    }
    s.push_str(&format!(
        "<c:crossAx val=\"{VAL_AX_ID}\"/></c:{horizontal}>\
<c:valAx><c:axId val=\"{VAL_AX_ID}\"/>\
<c:scaling><c:orientation val=\"minMax\"/></c:scaling><c:delete val=\"0\"/><c:axPos val=\"l\"/>\
<c:majorGridlines/>"
    ));
    if !chart.y_title.is_empty() {
        s.push_str(&title_xml(&chart.y_title));
    }
    s.push_str(&format!("<c:crossAx val=\"{CAT_AX_ID}\"/></c:valAx>"));
    if has_secondary(chart) {
        s.push_str(&format!(
            "<c:{horizontal}><c:axId val=\"{CAT2_AX_ID}\"/>\
<c:scaling><c:orientation val=\"minMax\"/></c:scaling><c:delete val=\"1\"/><c:axPos val=\"b\"/>\
<c:crossAx val=\"{VAL2_AX_ID}\"/></c:{horizontal}>\
<c:valAx><c:axId val=\"{VAL2_AX_ID}\"/>\
<c:scaling><c:orientation val=\"minMax\"/></c:scaling><c:delete val=\"0\"/><c:axPos val=\"r\"/>\
<c:crossAx val=\"{CAT2_AX_ID}\"/><c:crosses val=\"max\"/></c:valAx>"
        ));
    }
    s
}

fn has_secondary(chart: &ChartView) -> bool {
    uses_axes(chart.kind) && chart.series.iter().any(|s| s.secondary_axis)
}

pub fn content_types(built: &[SheetCharts]) -> BTreeMap<String, &'static str> {
    let mut out = BTreeMap::new();
    for sheet in built {
        if sheet.drawing_is_new {
            out.insert(sheet.drawing_part.clone(), DRAWING_CONTENT_TYPE);
        }
        for (path, _) in &sheet.chart_parts {
            out.insert(path.clone(), CHART_CONTENT_TYPE);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{close_of, element_span};

    #[test]
    fn an_element_name_matches_whole_not_as_a_prefix() {
        let xml = "<c:serAx><c:f>axis</c:f></c:serAx><c:ser><c:f>data</c:f></c:ser>";
        let (open, body, body_end, _) = element_span(xml, "ser", 0).expect("finds the series");
        assert_eq!(
            &xml[open..body],
            "<c:ser>",
            "it must skip <c:serAx> and open the real series"
        );
        assert_eq!(&xml[body..body_end], "<c:f>data</c:f>");

        let valish = "<c:valAx>axis</c:valAx><c:val>data</c:val>";
        let (open, body, body_end, _) = element_span(valish, "val", 0).expect("finds the value");
        assert_eq!(&valish[open..body], "<c:val>");
        assert_eq!(&valish[body..body_end], "data");

        let fish = "<c:formatCode>General</c:formatCode><c:f>ref</c:f>";
        let (_, body, body_end, _) = element_span(fish, "f", 0).expect("finds the formula");
        assert_eq!(&fish[body..body_end], "ref");
    }

    #[test]
    fn a_frame_coordinate_is_not_read_out_of_its_offset() {
        let corner = "<xdr:colOff>12700</xdr:colOff><xdr:col>5</xdr:col>";
        let (_, body, body_end, _) = element_span(corner, "col", 0).expect("finds the column");
        assert_eq!(
            &corner[body..body_end],
            "5",
            "the frame's column must not be read out of the offset that positions it"
        );

        let corner = "<xdr:rowOff>19050</xdr:rowOff><xdr:row>4</xdr:row>";
        let (_, body, body_end, _) = element_span(corner, "row", 0).expect("finds the row");
        assert_eq!(&corner[body..body_end], "4");
    }

    #[test]
    fn a_closing_tag_matches_whole_not_as_a_prefix() {
        let xml = "<c:ser>body</c:serAx></c:ser>";
        let at = close_of(xml, "ser", 0).expect("finds a close");
        assert_eq!(
            &xml[at..],
            "</c:ser>",
            "</c:serAx> is not the close of <c:ser>"
        );
    }

    #[test]
    fn a_self_closing_element_has_an_empty_body() {
        let xml = "<c:f/><c:v>after</c:v>";
        let (_, body, body_end, close_end) = element_span(xml, "f", 0).expect("finds it");
        assert_eq!(body, body_end);
        assert_eq!(close_end, body);
    }
}
