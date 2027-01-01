use std::collections::{BTreeMap, BTreeSet};

use crate::sheets::model::{
    Cell, CellRange, CellRef, CellValue, ErrorValue, PivotAggregate, PivotSort, PivotTable,
    PivotValueField, Sheet, Style, Workbook,
};

use crate::sheets::eval::value::{Value, value_from_cell};

pub const ALL_ITEMS: &str = "(All)";
pub const GRAND_TOTAL: &str = "Grand Total";
pub const BLANK_ITEM: &str = "(blank)";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PivotError {
    EmptySource,
    MissingSource,
    NoValues,
    Collision(CellRef),
}

impl core::fmt::Display for PivotError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::EmptySource => f.write_str("the source range has no rows under its header"),
            Self::MissingSource => f.write_str("the source sheet is gone"),
            Self::NoValues => f.write_str("add at least one field to Values"),
            Self::Collision(at) => write!(
                f,
                "the report would overwrite data at row {}, column {}",
                at.row + 1,
                at.col + 1
            ),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
enum PKey {
    Number(f64),
    Text(String),
    Bool(bool),
    Error(ErrorValue),
    Blank,
}

impl PKey {
    fn rank(&self) -> u8 {
        match self {
            Self::Number(_) => 0,
            Self::Text(_) => 1,
            Self::Bool(_) => 2,
            Self::Error(_) => 3,
            Self::Blank => 4,
        }
    }
}

impl Eq for PKey {}

impl Ord for PKey {
    fn cmp(&self, other: &Self) -> core::cmp::Ordering {
        match (self, other) {
            (Self::Number(a), Self::Number(b)) => a.total_cmp(b),
            (Self::Text(a), Self::Text(b)) => a
                .to_lowercase()
                .cmp(&b.to_lowercase())
                .then_with(|| a.cmp(b)),
            (Self::Bool(a), Self::Bool(b)) => a.cmp(b),
            (Self::Error(a), Self::Error(b)) => a.to_string().cmp(&b.to_string()),
            _ => self.rank().cmp(&other.rank()),
        }
    }
}

impl PartialOrd for PKey {
    fn partial_cmp(&self, other: &Self) -> Option<core::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

#[derive(Debug, Clone, Default)]
struct Acc {
    count: f64,
    count_nums: f64,
    sum: f64,
    sum_sq: f64,
    product: f64,
    min: f64,
    max: f64,
}

impl Acc {
    fn add(&mut self, num: Option<f64>, nonempty: bool) {
        if nonempty {
            self.count += 1.0;
        }
        let Some(n) = num else { return };
        if self.count_nums == 0.0 {
            self.min = n;
            self.max = n;
            self.product = 1.0;
        }
        self.count_nums += 1.0;
        self.sum += n;
        self.sum_sq += n * n;
        self.product *= n;
        self.min = self.min.min(n);
        self.max = self.max.max(n);
    }

    fn finish(&self, aggregate: PivotAggregate) -> Value {
        let n = self.count_nums;
        let need_nums = |v: f64| {
            if n == 0.0 {
                Value::Empty
            } else {
                Value::Number(v)
            }
        };
        match aggregate {
            PivotAggregate::Sum => need_nums(self.sum),
            PivotAggregate::Count => Value::Number(self.count),
            PivotAggregate::CountNums => Value::Number(self.count_nums),
            PivotAggregate::Average => {
                if n == 0.0 {
                    Value::Error(ErrorValue::Div0)
                } else {
                    Value::Number(self.sum / n)
                }
            }
            PivotAggregate::Max => need_nums(self.max),
            PivotAggregate::Min => need_nums(self.min),
            PivotAggregate::Product => need_nums(self.product),
            PivotAggregate::StdDev | PivotAggregate::Var => {
                if n < 2.0 {
                    Value::Error(ErrorValue::Div0)
                } else {
                    let var = (self.sum_sq - self.sum * self.sum / n) / (n - 1.0);
                    let var = var.max(0.0);
                    Value::Number(if aggregate == PivotAggregate::Var {
                        var
                    } else {
                        var.sqrt()
                    })
                }
            }
            PivotAggregate::StdDevP | PivotAggregate::VarP => {
                if n == 0.0 {
                    Value::Error(ErrorValue::Div0)
                } else {
                    let var = (self.sum_sq - self.sum * self.sum / n) / n;
                    let var = var.max(0.0);
                    Value::Number(if aggregate == PivotAggregate::VarP {
                        var
                    } else {
                        var.sqrt()
                    })
                }
            }
        }
    }
}

type Prefix = Vec<u32>;

#[derive(Debug, Clone, PartialEq)]
pub struct PivotCell {
    pub at: CellRef,
    pub value: Value,
    pub kind: PivotCellKind,
    pub number_format: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PivotCellKind {
    Filter,
    Header,
    RowLabel,
    Subtotal,
    GrandTotal,
    Value,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PivotReport {
    pub range: CellRange,
    pub cells: Vec<PivotCell>,
    pub first_data_row: u32,
}

#[must_use]
pub fn field_names(workbook: &Workbook, pivot: &PivotTable) -> Vec<String> {
    let Some(sheet) = source_sheet(workbook, pivot) else {
        return Vec::new();
    };
    let header = pivot.source.start.row;
    (pivot.source.start.col..=pivot.source.end.col)
        .enumerate()
        .map(|(i, col)| {
            let text = cell_text(workbook, sheet, CellRef::new(header, col));
            if text.is_empty() {
                format!("Column{}", i + 1)
            } else {
                text
            }
        })
        .collect()
}

#[must_use]
pub fn field_items(workbook: &Workbook, pivot: &PivotTable, source_column: u32) -> Vec<String> {
    let Some(sheet) = source_sheet(workbook, pivot) else {
        return Vec::new();
    };
    let col = pivot.source.start.col + source_column;
    if col > pivot.source.end.col {
        return Vec::new();
    }
    let mut seen: BTreeSet<PKey> = BTreeSet::new();
    for row in (pivot.source.start.row + 1)..=pivot.source.end.row {
        seen.insert(key_at(workbook, sheet, CellRef::new(row, col)));
    }
    let format = column_format(workbook, sheet, pivot, source_column);
    let display = Display::new(format.as_deref(), workbook.date1904);
    seen.into_iter().map(|k| display.text(&k)).collect()
}

fn source_sheet<'a>(workbook: &'a Workbook, pivot: &PivotTable) -> Option<&'a Sheet> {
    workbook.sheets.iter().find(|s| s.id == pivot.source_sheet)
}

fn cell_text(workbook: &Workbook, sheet: &Sheet, at: CellRef) -> String {
    sheet.cells.get(at).map_or_else(String::new, |cell| {
        value_from_cell(&cell.value, &workbook.strings)
            .as_text()
            .unwrap_or_default()
    })
}

fn key_at(workbook: &Workbook, sheet: &Sheet, at: CellRef) -> PKey {
    match sheet.cells.get(at).map(|c| &c.value) {
        None | Some(CellValue::Empty) => PKey::Blank,
        Some(CellValue::Number(n)) => PKey::Number(*n),
        Some(CellValue::Bool(b)) => PKey::Bool(*b),
        Some(CellValue::Error(e)) => PKey::Error(*e),
        Some(CellValue::SharedString(id) | CellValue::InlineString(id)) => {
            let text = workbook.strings.get(*id).unwrap_or_default();
            if text.is_empty() {
                PKey::Blank
            } else {
                PKey::Text(text.to_owned())
            }
        }
    }
}

fn key_text(key: &PKey) -> String {
    match key {
        PKey::Number(n) => crate::sheets::layout::format_general(*n),
        PKey::Text(s) => s.clone(),
        PKey::Bool(b) => if *b { "TRUE" } else { "FALSE" }.to_owned(),
        PKey::Error(e) => e.to_string(),
        PKey::Blank => BLANK_ITEM.to_owned(),
    }
}

#[derive(Debug, Clone, Copy)]
struct Display<'a> {
    format: Option<&'a str>,
    date1904: bool,
}

impl<'a> Display<'a> {
    fn new(format: Option<&'a str>, date1904: bool) -> Self {
        Self { format, date1904 }
    }

    fn text(self, key: &PKey) -> String {
        match (key, self.format) {
            (PKey::Number(n), Some(code)) => self.number(*n, code),
            _ => key_text(key),
        }
    }

    fn names(self, key: &PKey, wanted: &str, ignore_case: bool) -> bool {
        let same = |got: String| {
            if ignore_case {
                got.eq_ignore_ascii_case(wanted)
            } else {
                got == wanted
            }
        };
        same(key_text(key)) || same(self.text(key))
    }

    fn cell(self, key: &PKey) -> (Value, Option<String>) {
        match (key, self.format) {
            (PKey::Number(n), Some(code)) => (Value::Number(*n), Some(code.to_owned())),
            _ => (Value::Text(self.text(key)), None),
        }
    }

    fn number(self, value: f64, code: &str) -> String {
        if self.date1904 {
            crate::sheets::layout::format_number_1904(value, code)
        } else {
            crate::sheets::layout::format_number(value, code)
        }
    }
}

fn column_format(
    workbook: &Workbook,
    sheet: &Sheet,
    pivot: &PivotTable,
    source_column: u32,
) -> Option<String> {
    let col = pivot.source.start.col + source_column;
    if col > pivot.source.end.col {
        return None;
    }
    for row in (pivot.source.start.row + 1)..=pivot.source.end.row {
        let Some(cell) = sheet.cells.get(CellRef::new(row, col)) else {
            continue;
        };
        if matches!(cell.value, CellValue::Empty) {
            continue;
        }
        return cell
            .style
            .and_then(|style| workbook.styles.get(style))
            .and_then(|style| style.number_format.clone());
    }
    None
}

struct Record {
    rows: Vec<u32>,
    cols: Vec<u32>,
    values: Vec<(Option<f64>, bool)>,
}

struct Axis {
    items: Vec<PKey>,
    index: BTreeMap<PKey, u32>,
    format: Option<String>,
}

impl Axis {
    fn display(&self, date1904: bool) -> Display<'_> {
        Display::new(self.format.as_deref(), date1904)
    }

    fn build(
        mut items: Vec<PKey>,
        sort: PivotSort,
        first_seen: &[PKey],
        format: Option<String>,
    ) -> Self {
        match sort {
            PivotSort::Ascending => items.sort(),
            PivotSort::Descending => {
                items.sort();
                items.reverse();
            }
            PivotSort::DataSource => {
                items = first_seen.to_vec();
            }
        }
        let index = items
            .iter()
            .enumerate()
            .map(|(i, k)| (k.clone(), i as u32))
            .collect();
        Self {
            items,
            index,
            format,
        }
    }
}

struct Source {
    records: Vec<Record>,
    row_axes: Vec<Axis>,
    col_axes: Vec<Axis>,
}

fn read_records(workbook: &Workbook, pivot: &PivotTable) -> Result<Source, PivotError> {
    let sheet = source_sheet(workbook, pivot).ok_or(PivotError::MissingSource)?;
    if pivot.source.end.row <= pivot.source.start.row {
        return Err(PivotError::EmptySource);
    }
    let base = pivot.source.start.col;
    let last = pivot.source.end.col;
    let at = |column: u32| -> Option<u32> {
        let col = base + column;
        (col <= last).then_some(col)
    };

    let mut kept: Vec<Vec<PKey>> = Vec::new();
    let mut nums: Vec<Vec<(Option<f64>, bool)>> = Vec::new();
    let axis_fields: Vec<u32> = pivot
        .rows
        .iter()
        .chain(pivot.cols.iter())
        .map(|f| f.source_column)
        .collect();

    let filter_displays: Vec<Option<String>> = pivot
        .filters
        .iter()
        .map(|f| {
            (!f.selected.is_empty())
                .then(|| column_format(workbook, sheet, pivot, f.source_column))
                .flatten()
        })
        .collect();

    for row in (pivot.source.start.row + 1)..=pivot.source.end.row {
        let excluded = pivot.filters.iter().enumerate().any(|(i, f)| {
            if f.selected.is_empty() {
                return false;
            }
            let Some(col) = at(f.source_column) else {
                return false;
            };
            let key = key_at(workbook, sheet, CellRef::new(row, col));
            let display = Display::new(filter_displays[i].as_deref(), workbook.date1904);
            !f.selected
                .iter()
                .any(|want| display.names(&key, want, false))
        });
        if excluded {
            continue;
        }
        kept.push(
            axis_fields
                .iter()
                .map(|c| {
                    at(*c).map_or(PKey::Blank, |col| {
                        key_at(workbook, sheet, CellRef::new(row, col))
                    })
                })
                .collect(),
        );
        nums.push(
            pivot
                .values
                .iter()
                .map(|v| {
                    let Some(col) = at(v.source_column) else {
                        return (None, false);
                    };
                    match sheet.cells.get(CellRef::new(row, col)).map(|c| &c.value) {
                        None | Some(CellValue::Empty) => (None, false),
                        Some(CellValue::Number(n)) => (Some(*n), true),
                        Some(CellValue::Bool(b)) => (Some(if *b { 1.0 } else { 0.0 }), true),
                        Some(_) => (None, true),
                    }
                })
                .collect(),
        );
    }
    if kept.is_empty() {
        return Err(PivotError::EmptySource);
    }

    let mut axes: Vec<Axis> = Vec::new();
    for (slot, field) in pivot.rows.iter().chain(pivot.cols.iter()).enumerate() {
        let mut first_seen: Vec<PKey> = Vec::new();
        let mut distinct: BTreeSet<PKey> = BTreeSet::new();
        for record in &kept {
            let key = record[slot].clone();
            if distinct.insert(key.clone()) {
                first_seen.push(key);
            }
        }
        axes.push(Axis::build(
            distinct.into_iter().collect(),
            field.sort,
            &first_seen,
            column_format(workbook, sheet, pivot, field.source_column),
        ));
    }

    let row_count = pivot.rows.len();
    let records = kept
        .into_iter()
        .zip(nums)
        .map(|(keys, values)| Record {
            rows: (0..row_count)
                .map(|i| axes[i].index[&keys[i]])
                .collect::<Vec<_>>(),
            cols: (row_count..keys.len())
                .map(|i| axes[i].index[&keys[i]])
                .collect::<Vec<_>>(),
            values,
        })
        .collect();

    let col_axes = axes.split_off(row_count);
    Ok(Source {
        records,
        row_axes: axes,
        col_axes,
    })
}

#[must_use]
pub fn value_caption(workbook: &Workbook, pivot: &PivotTable, value: &PivotValueField) -> String {
    if !value.name.is_empty() {
        return value.name.clone();
    }
    let field = field_names(workbook, pivot)
        .get(value.source_column as usize)
        .cloned()
        .unwrap_or_default();
    format!("{} {field}", value.aggregate.caption_prefix())
}

pub fn lookup(
    workbook: &Workbook,
    pivot: &PivotTable,
    measure: &str,
    criteria: &[(String, String)],
) -> Result<Value, ErrorValue> {
    let index = pivot
        .values
        .iter()
        .position(|v| {
            value_caption(workbook, pivot, v).eq_ignore_ascii_case(measure)
                || field_names(workbook, pivot)
                    .get(v.source_column as usize)
                    .is_some_and(|n| n.eq_ignore_ascii_case(measure))
        })
        .ok_or(ErrorValue::Ref)?;
    let value = &pivot.values[index];

    let names = field_names(workbook, pivot);
    let Source {
        records,
        row_axes,
        col_axes,
    } = read_records(workbook, pivot).map_err(|_| ErrorValue::Ref)?;

    let axis_fields: Vec<u32> = pivot
        .rows
        .iter()
        .chain(pivot.cols.iter())
        .map(|f| f.source_column)
        .collect();
    let mut wanted: Vec<(usize, &str)> = Vec::new();
    for (field, item) in criteria {
        let column = names
            .iter()
            .position(|n| n.eq_ignore_ascii_case(field))
            .ok_or(ErrorValue::Ref)?;
        let slot = axis_fields
            .iter()
            .position(|c| *c as usize == column)
            .ok_or(ErrorValue::Ref)?;
        wanted.push((slot, item.as_str()));
    }

    let axes: Vec<&Axis> = row_axes.iter().chain(col_axes.iter()).collect();
    let mut targets: Vec<(usize, u32)> = Vec::new();
    for (slot, item) in wanted {
        let axis = axes.get(slot).ok_or(ErrorValue::Ref)?;
        let display = axis.display(workbook.date1904);
        let found = axis
            .items
            .iter()
            .position(|k| display.names(k, item, true))
            .ok_or(ErrorValue::Ref)?;
        targets.push((slot, found as u32));
    }

    let row_count = pivot.rows.len();
    let mut acc = Acc::default();
    let mut matched = false;
    for record in &records {
        let hit = targets.iter().all(|(slot, want)| {
            let got = if *slot < row_count {
                record.rows[*slot]
            } else {
                record.cols[*slot - row_count]
            };
            got == *want
        });
        if hit {
            matched = true;
            let (num, nonempty) = record.values[index];
            acc.add(num, nonempty);
        }
    }
    if !matched {
        return Err(ErrorValue::Ref);
    }
    Ok(acc.finish(value.aggregate))
}

fn accumulate(records: &[Record], values: usize) -> BTreeMap<(Prefix, Prefix, u32), Acc> {
    let mut acc: BTreeMap<(Prefix, Prefix, u32), Acc> = BTreeMap::new();
    for record in records {
        for r in 0..=record.rows.len() {
            for c in 0..=record.cols.len() {
                for v in 0..values {
                    let key = (
                        record.rows[..r].to_vec(),
                        record.cols[..c].to_vec(),
                        v as u32,
                    );
                    let (num, nonempty) = record.values[v];
                    acc.entry(key).or_default().add(num, nonempty);
                }
            }
        }
    }
    acc
}

#[derive(Debug, Clone, PartialEq)]
enum Line {
    Leaf(Prefix),
    Subtotal(Prefix),
    Grand,
}

fn lines(tuples: &BTreeSet<Prefix>, subtotal_at: &[bool], grand: bool) -> Vec<Line> {
    let depth = subtotal_at.len();
    let mut out: Vec<Line> = Vec::new();
    let mut previous: Option<&Prefix> = None;
    for tuple in tuples {
        if let Some(prev) = previous {
            for level in (1..depth).rev() {
                if prev[..level] != tuple[..level] && subtotal_at[level - 1] {
                    out.push(Line::Subtotal(prev[..level].to_vec()));
                }
            }
        }
        out.push(Line::Leaf(tuple.clone()));
        previous = Some(tuple);
    }
    if let Some(prev) = previous {
        for level in (1..depth).rev() {
            if subtotal_at[level - 1] {
                out.push(Line::Subtotal(prev[..level].to_vec()));
            }
        }
    }
    if grand && depth > 0 {
        out.push(Line::Grand);
    }
    out
}

fn line_prefix(line: &Line) -> Prefix {
    match line {
        Line::Leaf(p) | Line::Subtotal(p) => p.clone(),
        Line::Grand => Vec::new(),
    }
}

pub fn compute(workbook: &Workbook, pivot: &PivotTable) -> Result<PivotReport, PivotError> {
    if pivot.values.is_empty() {
        return Err(PivotError::NoValues);
    }
    let Source {
        records,
        row_axes,
        col_axes,
    } = read_records(workbook, pivot)?;
    let acc = accumulate(&records, pivot.values.len());

    let row_tuples: BTreeSet<Prefix> = records.iter().map(|r| r.rows.clone()).collect();
    let col_tuples: BTreeSet<Prefix> = records.iter().map(|r| r.cols.clone()).collect();
    let row_subs: Vec<bool> = pivot.rows.iter().map(|f| f.subtotal).collect();
    let col_subs: Vec<bool> = pivot.cols.iter().map(|f| f.subtotal).collect();
    let row_lines = lines(&row_tuples, &row_subs, pivot.row_grand_totals);
    let col_lines = lines(&col_tuples, &col_subs, pivot.col_grand_totals);

    let names = field_names(workbook, pivot);
    let caption = |v: &crate::sheets::model::PivotValueField| -> String {
        if !v.name.is_empty() {
            return v.name.clone();
        }
        let field = names
            .get(v.source_column as usize)
            .cloned()
            .unwrap_or_default();
        format!("{} {field}", v.aggregate.caption_prefix())
    };

    let r0 = pivot.anchor.row;
    let c0 = pivot.anchor.col;
    let row_fields = pivot.rows.len() as u32;
    let value_count = pivot.values.len() as u32;
    let mut cells: Vec<PivotCell> = Vec::new();

    let mut top = r0;
    for filter in &pivot.filters {
        let name = names
            .get(filter.source_column as usize)
            .cloned()
            .unwrap_or_default();
        let shown = if filter.selected.is_empty() {
            ALL_ITEMS.to_owned()
        } else if filter.selected.len() == 1 {
            filter.selected[0].clone()
        } else {
            format!("({} items)", filter.selected.len())
        };
        cells.push(PivotCell {
            at: CellRef::new(top, c0),
            value: Value::Text(name),
            kind: PivotCellKind::Filter,
            number_format: None,
        });
        cells.push(PivotCell {
            at: CellRef::new(top, c0 + 1),
            value: Value::Text(shown),
            kind: PivotCellKind::Filter,
            number_format: None,
        });
        top += 1;
    }
    if !pivot.filters.is_empty() {
        top += 1;
    }

    let col_slots: Vec<Prefix> = if pivot.cols.is_empty() {
        vec![Vec::new()]
    } else {
        col_lines.iter().map(line_prefix).collect()
    };
    let data_c0 = c0 + row_fields;

    let head_rows: u32 = if pivot.cols.is_empty() {
        1
    } else {
        1 + pivot.cols.len() as u32 + u32::from(value_count > 1)
    };
    let last_head = top + head_rows - 1;

    if pivot.cols.is_empty() {
        for (i, v) in pivot.values.iter().enumerate() {
            cells.push(PivotCell {
                at: CellRef::new(last_head, data_c0 + i as u32),
                value: Value::Text(caption(v)),
                kind: PivotCellKind::Header,
                number_format: None,
            });
        }
    } else {
        cells.push(PivotCell {
            at: CellRef::new(top, c0),
            value: Value::Text(if value_count == 1 {
                caption(&pivot.values[0])
            } else {
                "Values".to_owned()
            }),
            kind: PivotCellKind::Header,
            number_format: None,
        });
        let outer = names
            .get(pivot.cols[0].source_column as usize)
            .cloned()
            .unwrap_or_default();
        cells.push(PivotCell {
            at: CellRef::new(top, data_c0),
            value: Value::Text(outer),
            kind: PivotCellKind::Header,
            number_format: None,
        });
        for (depth, axis) in col_axes.iter().enumerate() {
            let row = top + 1 + depth as u32;
            let mut previous: Option<&Prefix> = None;
            for (slot, prefix) in col_slots.iter().enumerate() {
                let column = data_c0 + slot as u32 * value_count;
                let ((value, format), kind) = if prefix.len() > depth {
                    let changed = previous
                        .is_none_or(|p| p.len() <= depth || p[..=depth] != prefix[..=depth]);
                    if !changed {
                        previous = Some(prefix);
                        continue;
                    }
                    (
                        axis.display(workbook.date1904)
                            .cell(&axis.items[prefix[depth] as usize]),
                        PivotCellKind::Header,
                    )
                } else if depth == prefix.len() {
                    let label = if prefix.is_empty() {
                        GRAND_TOTAL.to_owned()
                    } else {
                        let outer = &col_axes[prefix.len() - 1];
                        format!(
                            "{} Total",
                            outer
                                .display(workbook.date1904)
                                .text(&outer.items[prefix[prefix.len() - 1] as usize])
                        )
                    };
                    (
                        (Value::Text(label), None),
                        if prefix.is_empty() {
                            PivotCellKind::GrandTotal
                        } else {
                            PivotCellKind::Subtotal
                        },
                    )
                } else {
                    previous = Some(prefix);
                    continue;
                };
                cells.push(PivotCell {
                    at: CellRef::new(row, column),
                    value,
                    kind,
                    number_format: format,
                });
                previous = Some(prefix);
            }
        }
        if value_count > 1 {
            for (slot, _) in col_slots.iter().enumerate() {
                for (i, v) in pivot.values.iter().enumerate() {
                    cells.push(PivotCell {
                        at: CellRef::new(last_head, data_c0 + slot as u32 * value_count + i as u32),
                        value: Value::Text(caption(v)),
                        kind: PivotCellKind::Header,
                        number_format: None,
                    });
                }
            }
        }
    }
    for (i, field) in pivot.rows.iter().enumerate() {
        cells.push(PivotCell {
            at: CellRef::new(last_head, c0 + i as u32),
            value: Value::Text(
                names
                    .get(field.source_column as usize)
                    .cloned()
                    .unwrap_or_default(),
            ),
            kind: PivotCellKind::Header,
            number_format: None,
        });
    }

    let row_slots: Vec<Line> = if pivot.rows.is_empty() {
        vec![Line::Leaf(Vec::new())]
    } else {
        row_lines
    };
    let first_data_row = last_head + 1;
    for (line_index, line) in row_slots.iter().enumerate() {
        let row = first_data_row + line_index as u32;
        let prefix = line_prefix(line);
        match line {
            Line::Leaf(p) => {
                let previous = line_index
                    .checked_sub(1)
                    .and_then(|i| row_slots.get(i))
                    .map(line_prefix);
                for (depth, axis) in row_axes.iter().enumerate() {
                    let same = previous
                        .as_ref()
                        .is_some_and(|q| q.len() > depth && q[..=depth] == p[..=depth]);
                    if same {
                        continue;
                    }
                    let (value, format) = axis
                        .display(workbook.date1904)
                        .cell(&axis.items[p[depth] as usize]);
                    cells.push(PivotCell {
                        at: CellRef::new(row, c0 + depth as u32),
                        value,
                        kind: PivotCellKind::RowLabel,
                        number_format: format,
                    });
                }
            }
            Line::Subtotal(p) => {
                let depth = p.len() - 1;
                let axis = &row_axes[depth];
                cells.push(PivotCell {
                    at: CellRef::new(row, c0 + depth as u32),
                    value: Value::Text(format!(
                        "{} Total",
                        axis.display(workbook.date1904)
                            .text(&axis.items[p[depth] as usize])
                    )),
                    kind: PivotCellKind::Subtotal,
                    number_format: None,
                });
            }
            Line::Grand => {
                cells.push(PivotCell {
                    at: CellRef::new(row, c0),
                    value: Value::Text(GRAND_TOTAL.to_owned()),
                    kind: PivotCellKind::GrandTotal,
                    number_format: None,
                });
            }
        }
        let row_kind = match line {
            Line::Leaf(_) => PivotCellKind::Value,
            Line::Subtotal(_) => PivotCellKind::Subtotal,
            Line::Grand => PivotCellKind::GrandTotal,
        };
        for (slot, col_prefix) in col_slots.iter().enumerate() {
            for (i, v) in pivot.values.iter().enumerate() {
                let key = (prefix.clone(), col_prefix.clone(), i as u32);
                let value = acc
                    .get(&key)
                    .map_or(Value::Empty, |a| a.finish(v.aggregate));
                let kind =
                    if col_prefix.len() < pivot.cols.len() && row_kind == PivotCellKind::Value {
                        if col_prefix.is_empty() {
                            PivotCellKind::GrandTotal
                        } else {
                            PivotCellKind::Subtotal
                        }
                    } else {
                        row_kind
                    };
                cells.push(PivotCell {
                    at: CellRef::new(row, data_c0 + slot as u32 * value_count + i as u32),
                    value,
                    kind,
                    number_format: v.number_format.clone(),
                });
            }
        }
    }

    let last_row = first_data_row + row_slots.len() as u32 - 1;
    let last_col = data_c0 + col_slots.len() as u32 * value_count - 1;
    Ok(PivotReport {
        range: CellRange::new(pivot.anchor, CellRef::new(last_row, last_col.max(c0))),
        cells,
        first_data_row,
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct PivotPlan {
    pub range: CellRange,
    pub cells: Vec<(CellRef, Option<Cell>)>,
    pub widths: Vec<(u32, i64)>,
}

fn width_for_chars(chars: usize) -> i64 {
    (((chars.min(MAX_AUTOFIT_CHARS) as f64) * 7.0 + 5.0) * 15.0).round() as i64
}

const MAX_AUTOFIT_CHARS: usize = 40;

pub fn plan(
    workbook: &mut Workbook,
    sheet_index: usize,
    pivot_index: usize,
) -> Result<PivotPlan, PivotError> {
    let pivot = workbook.sheets[sheet_index].pivots[pivot_index].clone();
    let report = compute(workbook, &pivot)?;

    let previous = pivot.output;
    let inside = |range: Option<CellRange>, at: CellRef| {
        range.is_some_and(|r| {
            at.row >= r.start.row
                && at.row <= r.end.row
                && at.col >= r.start.col
                && at.col <= r.end.col
        })
    };
    for row in report.range.start.row..=report.range.end.row {
        for col in report.range.start.col..=report.range.end.col {
            let at = CellRef::new(row, col);
            if inside(previous, at) {
                continue;
            }
            if workbook.sheets[sheet_index]
                .cells
                .get(at)
                .is_some_and(|c| !c.is_blank())
            {
                return Err(PivotError::Collision(at));
            }
        }
    }

    let mut cells: Vec<(CellRef, Option<Cell>)> = Vec::new();
    if let Some(range) = previous {
        for row in range.start.row..=range.end.row {
            for col in range.start.col..=range.end.col {
                let at = CellRef::new(row, col);
                if !inside(Some(report.range), at) {
                    cells.push((at, None));
                }
            }
        }
    }

    let colors = crate::sheets::layout::table_style::table_style_colors(
        workbook,
        if pivot.style.is_empty() {
            DEFAULT_STYLE
        } else {
            &pivot.style
        },
    );
    let mut filled: BTreeSet<CellRef> = BTreeSet::new();
    for cell in &report.cells {
        filled.insert(cell.at);
        let value = to_cell_value(workbook, &cell.value);
        let banded =
            cell.kind == PivotCellKind::Value && (cell.at.row - report.first_data_row) % 2 == 1;
        let style = Style {
            number_format: cell.number_format.clone(),
            bold: matches!(
                cell.kind,
                PivotCellKind::Header | PivotCellKind::Subtotal | PivotCellKind::GrandTotal
            ),
            fill_color: Some(match cell.kind {
                PivotCellKind::Header => colors.header_fill.clone(),
                PivotCellKind::Subtotal | PivotCellKind::GrandTotal => colors.band_fill.clone(),
                PivotCellKind::Filter => colors.body_fill.clone(),
                PivotCellKind::RowLabel | PivotCellKind::Value => {
                    if banded {
                        colors.band_fill.clone()
                    } else {
                        colors.body_fill.clone()
                    }
                }
            }),
            font_color: Some(match cell.kind {
                PivotCellKind::Header => colors.header_text.clone(),
                _ => colors.body_text.clone(),
            }),
            ..Style::default()
        };
        let style = workbook.intern_style(style);
        cells.push((
            cell.at,
            Some(Cell {
                value,
                style: Some(style),
                formula: None,
                flags: crate::sheets::model::CellFlags::new(),
            }),
        ));
    }
    for row in report.range.start.row..=report.range.end.row {
        for col in report.range.start.col..=report.range.end.col {
            let at = CellRef::new(row, col);
            if !filled.contains(&at) {
                cells.push((at, None));
            }
        }
    }
    cells.sort_by_key(|(at, _)| *at);

    let default_width = workbook.sheets[sheet_index]
        .columns
        .default
        .unwrap_or(crate::sheets::layout::DEFAULT_COL_WIDTH);
    let mut longest: BTreeMap<u32, usize> = BTreeMap::new();
    for cell in &report.cells {
        let text = match &cell.value {
            Value::Text(s) => s.chars().count(),
            Value::Number(n) => match cell.number_format.as_deref() {
                Some(code) => crate::sheets::layout::format_number(*n, code)
                    .chars()
                    .count(),
                None => crate::sheets::layout::format_general(*n).chars().count(),
            },
            _ => 0,
        };
        let slot = longest.entry(cell.at.col).or_default();
        *slot = (*slot).max(text);
    }
    let widths = longest
        .into_iter()
        .map(|(col, chars)| (col, width_for_chars(chars + 2)))
        .filter(|(col, width)| {
            *width
                > workbook.sheets[sheet_index]
                    .columns
                    .size(*col, default_width)
        })
        .collect();

    Ok(PivotPlan {
        range: report.range,
        cells,
        widths,
    })
}

pub const DEFAULT_STYLE: &str = "TableStyleMedium2";

pub fn commit(workbook: &mut Workbook, sheet_index: usize, pivot_index: usize, range: CellRange) {
    workbook.sheets[sheet_index].pivots[pivot_index].output = Some(range);
    detach(workbook, sheet_index, pivot_index);
}

pub fn refresh(
    workbook: &mut Workbook,
    sheet_index: usize,
    pivot_index: usize,
) -> Result<CellRange, PivotError> {
    let plan = plan(workbook, sheet_index, pivot_index)?;
    for (at, cell) in &plan.cells {
        match cell {
            Some(cell) => workbook.sheets[sheet_index].cells.set(*at, cell.clone()),
            None => {
                workbook.sheets[sheet_index].cells.clear(*at);
            }
        }
    }
    for (col, width) in &plan.widths {
        workbook.sheets[sheet_index]
            .columns
            .sizes
            .insert(*col, *width);
    }
    commit(workbook, sheet_index, pivot_index, plan.range);
    Ok(plan.range)
}

pub fn refresh_all(workbook: &mut Workbook) -> Vec<(String, PivotError)> {
    let mut failures = Vec::new();
    for sheet_index in 0..workbook.sheets.len() {
        for pivot_index in 0..workbook.sheets[sheet_index].pivots.len() {
            if workbook.sheets[sheet_index].pivots[pivot_index]
                .part
                .is_some()
            {
                continue;
            }
            if let Err(error) = refresh(workbook, sheet_index, pivot_index) {
                let name = workbook.sheets[sheet_index].pivots[pivot_index]
                    .name
                    .clone();
                failures.push((name, error));
            }
        }
    }
    failures
}

fn resolve_part(source: &str, target: &str) -> String {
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

pub fn detach(workbook: &mut Workbook, sheet_index: usize, pivot_index: usize) -> Vec<String> {
    let Some(part) = workbook.sheets[sheet_index].pivots[pivot_index].detach() else {
        return Vec::new();
    };
    let mut dropped = vec![part.clone()];

    let cache: Option<String> = workbook
        .retained_rels
        .iter()
        .find(|r| r.source == part && r.rel_type.ends_with("/pivotCacheDefinition"))
        .map(|r| resolve_part(&r.source, &r.target));

    workbook
        .retained_rels
        .retain(|r| r.source != part && resolve_part(&r.source, &r.target) != part);
    workbook.retained_parts.retain(|p| p.path != part);

    let Some(cache) = cache else { return dropped };
    let still_used = workbook
        .sheets
        .iter()
        .flat_map(|s| s.pivots.iter())
        .filter_map(|p| p.part.as_deref())
        .any(|other| {
            workbook
                .retained_rels
                .iter()
                .any(|r| r.source == other && resolve_part(&r.source, &r.target) == cache)
        });
    if still_used {
        return dropped;
    }

    let rel_ids: Vec<String> = workbook
        .retained_rels
        .iter()
        .filter(|r| resolve_part(&r.source, &r.target) == cache)
        .map(|r| r.id.clone())
        .collect();
    workbook.retained_refs.retain(|(name, attrs)| {
        name != "pivotCache" || !attrs.get("id").is_some_and(|id| rel_ids.contains(id))
    });
    let records: Vec<String> = workbook
        .retained_rels
        .iter()
        .filter(|r| r.source == cache)
        .map(|r| resolve_part(&r.source, &r.target))
        .collect();
    workbook
        .retained_rels
        .retain(|r| r.source != cache && resolve_part(&r.source, &r.target) != cache);
    workbook
        .retained_parts
        .retain(|p| p.path != cache && !records.contains(&p.path));
    dropped.push(cache);
    dropped.extend(records);
    dropped
}

fn to_cell_value(workbook: &mut Workbook, value: &Value) -> CellValue {
    match value {
        Value::Empty | Value::Lambda(_) | Value::Array { .. } => CellValue::Empty,
        Value::Number(n) => CellValue::Number(*n),
        Value::Bool(b) => CellValue::Bool(*b),
        Value::Error(e) => CellValue::Error(*e),
        Value::Text(s) => CellValue::SharedString(workbook.intern_string(s)),
    }
}
