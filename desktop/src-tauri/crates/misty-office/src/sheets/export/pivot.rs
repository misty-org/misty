use std::collections::{BTreeMap, BTreeSet};

use crate::sheets::model::{
    PivotBaseItem, PivotCalculatedField, PivotGroup, PivotGroupBy, PivotShowAs, PivotTable, Sheet,
    Workbook,
};

use crate::sheets::export::xml::escape_attr;

const NS_MAIN: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const NS_R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

pub const CT_TABLE: &str =
    "application/vnd.openxmlformats-officedocument.spreadsheetml.pivotTable+xml";
pub const CT_CACHE: &str =
    "application/vnd.openxmlformats-officedocument.spreadsheetml.pivotCacheDefinition+xml";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum PivotAxisKind {
    Rows,
    Cols,
    Filters,
}

impl PivotAxisKind {
    fn token(self) -> &'static str {
        match self {
            Self::Rows => "axisRow",
            Self::Cols => "axisCol",
            Self::Filters => "axisPage",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PivotValueDerived {
    pub show_as: Option<PivotShowAs>,
    pub base_field: Option<u32>,
    pub base_item: Option<PivotBaseItem>,
    pub calculated: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct PivotDerived {
    pub groups: BTreeMap<(PivotAxisKind, usize), PivotGroup>,
    pub values: BTreeMap<usize, PivotValueDerived>,
    pub calculated: Vec<PivotCalculatedField>,
}

impl PivotDerived {
    #[must_use]
    pub fn of(pivot: &PivotTable) -> Self {
        let _ = pivot;
        Self::default()
    }
}

#[derive(Debug, Default)]
pub struct SheetPivots {
    pub parts: Vec<(String, String)>,
    pub rels: Vec<(String, String)>,
    pub sheet_rels: Vec<(String, String)>,
    pub caches: Vec<(String, String, u32)>,
}

pub fn authored(sheet: &Sheet) -> Vec<&PivotTable> {
    sheet.pivots.iter().filter(|p| p.part.is_none()).collect()
}

pub fn build(workbook: &Workbook, sheet: &Sheet, first: usize, first_rel: usize) -> SheetPivots {
    build_with(workbook, sheet, first, first_rel, &[])
}

pub fn number_formats(workbook: &Workbook) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for sheet in &workbook.sheets {
        for pivot in authored(sheet) {
            for value in &pivot.values {
                if let Some(code) = value.number_format.as_deref()
                    && !out.iter().any(|c| c == code)
                {
                    out.push(code.to_owned());
                }
            }
        }
    }
    out
}

pub fn build_with(
    workbook: &Workbook,
    sheet: &Sheet,
    first: usize,
    first_rel: usize,
    derived: &[PivotDerived],
) -> SheetPivots {
    let mut out = SheetPivots::default();
    let num_fmts = number_formats(workbook);
    for (i, pivot) in authored(sheet).iter().enumerate() {
        let n = first + i;
        let table_path = format!("xl/pivotTables/pivotTable{n}.xml");
        let cache_path = format!("xl/pivotCache/pivotCacheDefinition{n}.xml");
        let owned;
        let derivation = match derived.get(i) {
            Some(d) => d,
            None => {
                owned = PivotDerived::of(pivot);
                &owned
            }
        };
        let layout = CacheLayout::of(workbook, pivot, derivation);

        out.parts.push((
            cache_path.clone(),
            cache_xml(workbook, pivot, &layout, derivation),
        ));
        out.parts.push((
            table_path.clone(),
            table_xml(pivot, &layout, derivation, &num_fmts),
        ));
        out.rels.push((
            format!("xl/pivotTables/_rels/pivotTable{n}.xml.rels"),
            format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
<Relationship Id=\"rId1\" Type=\"{NS_R}/pivotCacheDefinition\" Target=\"../pivotCache/pivotCacheDefinition{n}.xml\"/>\
</Relationships>"
            ),
        ));
        out.sheet_rels.push((
            format!("rIdPvt{}", first_rel + i),
            format!("../pivotTables/pivotTable{n}.xml"),
        ));
        out.caches.push((
            format!("rIdCache{n}"),
            format!("pivotCache/pivotCacheDefinition{n}.xml"),
            pivot.id,
        ));
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum FieldKind {
    Source,
    Calculated(usize),
    Group { base: u32, group: PivotGroup },
}

#[derive(Debug)]
struct CacheLayout {
    names: Vec<String>,
    kinds: Vec<FieldKind>,
    slots: BTreeMap<(PivotAxisKind, usize), u32>,
    values: Vec<u32>,
    width: usize,
}

impl CacheLayout {
    fn of(workbook: &Workbook, pivot: &PivotTable, derived: &PivotDerived) -> Self {
        let names = cache_fields(workbook, pivot);
        let width = names.len();
        let mut taken: BTreeSet<String> = names.iter().cloned().collect();
        let mut kinds = vec![FieldKind::Source; width];
        let mut names = names;

        for (i, field) in derived.calculated.iter().enumerate() {
            let candidate = if field.name.trim().is_empty() {
                format!("Calculated{}", i + 1)
            } else {
                field.name.clone()
            };
            names.push(unique_name(&mut taken, &candidate));
            kinds.push(FieldKind::Calculated(i));
        }

        let mut slots = BTreeMap::new();
        let axes = [
            (
                PivotAxisKind::Rows,
                pivot
                    .rows
                    .iter()
                    .map(|f| f.source_column)
                    .collect::<Vec<_>>(),
            ),
            (
                PivotAxisKind::Cols,
                pivot.cols.iter().map(|f| f.source_column).collect(),
            ),
            (
                PivotAxisKind::Filters,
                pivot.filters.iter().map(|f| f.source_column).collect(),
            ),
        ];
        for (axis, columns) in axes {
            for (slot, base) in columns.into_iter().enumerate() {
                let Some(group) = derived.groups.get(&(axis, slot)) else {
                    slots.insert((axis, slot), base);
                    continue;
                };
                let candidate = group
                    .by
                    .caption()
                    .map(str::to_owned)
                    .unwrap_or_else(|| names.get(base as usize).cloned().unwrap_or_default());
                names.push(unique_name(&mut taken, &candidate));
                kinds.push(FieldKind::Group {
                    base,
                    group: *group,
                });
                slots.insert((axis, slot), names.len() as u32 - 1);
            }
        }

        let values = pivot
            .values
            .iter()
            .enumerate()
            .map(|(i, f)| {
                derived
                    .values
                    .get(&i)
                    .and_then(|v| v.calculated)
                    .filter(|c| (*c as usize) < derived.calculated.len())
                    .map(|c| width as u32 + c)
                    .unwrap_or(f.source_column)
            })
            .collect();

        Self {
            names,
            kinds,
            slots,
            values,
            width,
        }
    }

    fn axis_of(&self, field: u32) -> Option<PivotAxisKind> {
        self.slots
            .iter()
            .find(|(_, at)| **at == field)
            .map(|((axis, _), _)| *axis)
    }
}

fn unique_name(taken: &mut BTreeSet<String>, candidate: &str) -> String {
    let base = if candidate.trim().is_empty() {
        "Field"
    } else {
        candidate
    };
    if taken.insert(base.to_owned()) {
        return base.to_owned();
    }
    for n in 2u32.. {
        let tried = format!("{base}{n}");
        if taken.insert(tried.clone()) {
            return tried;
        }
    }
    unreachable!("u32 exhausted")
}

fn cache_fields(workbook: &Workbook, pivot: &PivotTable) -> Vec<String> {
    let sheet = workbook.sheets.iter().find(|s| s.id == pivot.source_sheet);
    let row = pivot.source.start.row;
    (pivot.source.start.col..=pivot.source.end.col)
        .map(|col| {
            let text = sheet
                .and_then(|s| s.cells.get(crate::sheets::model::CellRef::new(row, col)))
                .map(|cell| header_text(workbook, &cell.value))
                .unwrap_or_default();
            if text.trim().is_empty() {
                format!("Column{}", col - pivot.source.start.col + 1)
            } else {
                text
            }
        })
        .collect()
}

fn header_text(workbook: &Workbook, value: &crate::sheets::model::CellValue) -> String {
    use crate::sheets::model::CellValue as V;
    match value {
        V::SharedString(id) | V::InlineString(id) => {
            workbook.strings.get(*id).unwrap_or("").to_owned()
        }
        V::Number(n) => {
            let mut buf = ryu_like(*n);
            buf.truncate(buf.trim_end().len());
            buf
        }
        V::Bool(b) => if *b { "TRUE" } else { "FALSE" }.to_owned(),
        V::Empty | V::Error(_) => String::new(),
    }
}

fn ryu_like(n: f64) -> String {
    if n.fract() == 0.0 && n.abs() < 1e15 {
        format!("{}", n as i64)
    } else {
        format!("{n}")
    }
}

fn cache_xml(
    workbook: &Workbook,
    pivot: &PivotTable,
    layout: &CacheLayout,
    derived: &PivotDerived,
) -> String {
    let source_name = workbook
        .sheets
        .iter()
        .find(|s| s.id == pivot.source_sheet)
        .map(|s| s.name.as_str())
        .unwrap_or_default();
    let mut s = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<pivotCacheDefinition xmlns=\"{NS_MAIN}\" xmlns:r=\"{NS_R}\" \
saveData=\"0\" refreshOnLoad=\"1\" recordCount=\"0\">\
<cacheSource type=\"worksheet\"><worksheetSource ref=\"{}\" sheet=\"{}\"/></cacheSource>\
<cacheFields count=\"{}\">",
        crate::sheets::export::range_a1(&pivot.source),
        escape_attr(source_name),
        layout.names.len()
    );
    for (name, kind) in layout.names.iter().zip(&layout.kinds) {
        let attrs = match kind {
            FieldKind::Source => String::new(),
            FieldKind::Calculated(_) => " databaseField=\"0\"".to_owned(),
            FieldKind::Group { .. } => " databaseField=\"0\"".to_owned(),
        };
        let formula = match kind {
            FieldKind::Calculated(i) => format!(
                " formula=\"{}\"",
                escape_attr(
                    derived
                        .calculated
                        .get(*i)
                        .map_or("", |field| field.formula.as_str())
                )
            ),
            _ => String::new(),
        };
        s.push_str(&format!(
            "<cacheField name=\"{}\" numFmtId=\"0\"{formula}{attrs}><sharedItems/>",
            escape_attr(name)
        ));
        if let FieldKind::Group { base, group } = kind {
            s.push_str(&field_group_xml(*base, group));
        }
        s.push_str("</cacheField>");
    }
    s.push_str("</cacheFields></pivotCacheDefinition>");
    s
}

fn field_group_xml(base: u32, group: &PivotGroup) -> String {
    let mut range = String::new();
    if group.by == PivotGroupBy::Range {
        if let Some(start) = group.start {
            range.push_str(&format!(
                " autoStart=\"0\" startNum=\"{}\"",
                ryu_like(start)
            ));
        }
        if let Some(end) = group.end {
            range.push_str(&format!(" autoEnd=\"0\" endNum=\"{}\"", ryu_like(end)));
        }
    }
    if let Some(interval) = group.interval {
        range.push_str(&format!(" groupInterval=\"{}\"", ryu_like(interval)));
    }
    format!(
        "<fieldGroup base=\"{base}\"><rangePr groupBy=\"{}\"{range}/></fieldGroup>",
        group.by.token()
    )
}

fn table_xml(
    pivot: &PivotTable,
    layout: &CacheLayout,
    derived: &PivotDerived,
    num_fmts: &[String],
) -> String {
    let location = pivot.output.unwrap_or(crate::sheets::model::CellRange::new(
        pivot.anchor,
        pivot.anchor,
    ));
    let mut s = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<pivotTableDefinition xmlns=\"{NS_MAIN}\" name=\"{}\" cacheId=\"{}\" \
dataCaption=\"Values\" \
dataOnRows=\"0\" applyNumberFormats=\"0\" applyBorderFormats=\"0\" \
applyFontFormats=\"0\" applyPatternFormats=\"0\" applyAlignmentFormats=\"0\" \
applyWidthHeightFormats=\"1\" useAutoFormatting=\"1\" itemPrintTitles=\"1\" \
indent=\"0\" outline=\"1\" outlineData=\"1\" multipleFieldFilters=\"0\" \
rowGrandTotals=\"{}\" colGrandTotals=\"{}\">\
<location ref=\"{}\" firstHeaderRow=\"1\" firstDataRow=\"1\" firstDataCol=\"{}\"/>\
<pivotFields count=\"{}\">",
        escape_attr(&pivot.name),
        pivot.id,
        u8::from(pivot.row_grand_totals),
        u8::from(pivot.col_grand_totals),
        crate::sheets::export::range_a1(&location),
        pivot.rows.len().max(1),
        layout.names.len()
    );
    for i in 0..layout.names.len() as u32 {
        let is_value = layout.values.contains(&i);
        match (layout.axis_of(i), is_value) {
            (Some(axis), _) => s.push_str(&format!(
                "<pivotField axis=\"{}\" showAll=\"0\"><items count=\"1\"><item t=\"default\"/></items></pivotField>",
                axis.token()
            )),
            (None, true) => s.push_str("<pivotField dataField=\"1\" showAll=\"0\"/>"),
            (None, false) => s.push_str("<pivotField showAll=\"0\"/>"),
        }
    }
    s.push_str("</pivotFields>");

    let axis_block = |tag: &str, axis: PivotAxisKind, count: usize| -> String {
        if count == 0 {
            return String::new();
        }
        let mut b = format!("<{tag}Fields count=\"{count}\">");
        for slot in 0..count {
            b.push_str(&format!(
                "<field x=\"{}\"/>",
                layout.slots.get(&(axis, slot)).copied().unwrap_or_default()
            ));
        }
        b.push_str(&format!("</{tag}Fields>"));
        b
    };
    s.push_str(&axis_block("row", PivotAxisKind::Rows, pivot.rows.len()));
    s.push_str(&axis_block("col", PivotAxisKind::Cols, pivot.cols.len()));

    if !pivot.filters.is_empty() {
        s.push_str(&format!("<pageFields count=\"{}\">", pivot.filters.len()));
        for slot in 0..pivot.filters.len() {
            s.push_str(&format!(
                "<pageField fld=\"{}\" hier=\"-1\"/>",
                layout
                    .slots
                    .get(&(PivotAxisKind::Filters, slot))
                    .copied()
                    .unwrap_or_default()
            ));
        }
        s.push_str("</pageFields>");
    }
    if !pivot.values.is_empty() {
        s.push_str(&format!("<dataFields count=\"{}\">", pivot.values.len()));
        for (i, f) in pivot.values.iter().enumerate() {
            let field = layout.values[i];
            let calculated = field as usize >= layout.width;
            let name = if f.name.is_empty() {
                layout
                    .names
                    .get(field as usize)
                    .cloned()
                    .unwrap_or_default()
            } else {
                f.name.clone()
            };
            let subtotal = if calculated { "sum" } else { subtotal_token(f) };
            let num_fmt = f
                .number_format
                .as_deref()
                .and_then(|code| num_fmts.iter().position(|c| c == code))
                .map(|idx| {
                    format!(
                        " numFmtId=\"{}\"",
                        crate::sheets::export::FIRST_CUSTOM_NUM_FMT + idx as u32
                    )
                })
                .unwrap_or_default();
            s.push_str(&format!(
                "<dataField name=\"{}\" fld=\"{field}\" subtotal=\"{subtotal}\"{num_fmt}{}/>",
                escape_attr(&name),
                show_data_as_attrs(derived.values.get(&i), layout.width)
            ));
        }
        s.push_str("</dataFields>");
    }
    if !pivot.style.is_empty() {
        s.push_str(&format!(
            "<pivotTableStyleInfo name=\"{}\" showRowHeaders=\"1\" showColHeaders=\"1\"/>",
            escape_attr(&pivot.style)
        ));
    }
    s.push_str("</pivotTableDefinition>");
    s
}

fn show_data_as_attrs(derived: Option<&PivotValueDerived>, width: usize) -> String {
    let derived = derived.copied().unwrap_or_default();
    let show_as = derived.show_as.filter(|m| *m != PivotShowAs::Normal);
    let base_field = derived
        .base_field
        .filter(|c| (*c as usize) < width)
        .unwrap_or(0);
    let base_item = match derived.base_item {
        Some(item) => item.token(),
        None if show_as.is_some() => PivotBaseItem::UNSET,
        None => 0,
    };
    match show_as {
        Some(mode) => format!(
            " showDataAs=\"{}\" baseField=\"{base_field}\" baseItem=\"{base_item}\"",
            mode.token()
        ),
        None => format!(" baseField=\"{base_field}\" baseItem=\"{base_item}\""),
    }
}

fn subtotal_token(field: &crate::sheets::model::PivotValueField) -> &'static str {
    use crate::sheets::model::PivotAggregate as A;
    match field.aggregate {
        A::Sum => "sum",
        A::Count => "count",
        A::Average => "average",
        A::Max => "max",
        A::Min => "min",
        A::Product => "product",
        A::CountNums => "countNums",
        A::StdDev => "stdDev",
        A::StdDevP => "stdDevp",
        A::Var => "var",
        A::VarP => "varp",
    }
}
