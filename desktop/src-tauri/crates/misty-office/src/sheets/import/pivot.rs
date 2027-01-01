use crate::sheets::model::{
    CellRange, PivotAggregate, PivotAxisField, PivotFilterField, PivotSort, PivotValueField,
};
use quick_xml::Reader;
use quick_xml::events::Event;

use crate::sheets::import::error::ImportError;
use crate::sheets::import::read::{read_attr, xml_err};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct PivotSpec {
    pub name: String,
    pub location: Option<CellRange>,
    pub cache_id: Option<u32>,
    pub rows: Vec<PivotAxisField>,
    pub cols: Vec<PivotAxisField>,
    pub filters: Vec<(u32, Option<u32>)>,
    pub values: Vec<PivotValueField>,
    pub row_grand_totals: bool,
    pub col_grand_totals: bool,
    pub style: String,
    pub shown_as: u64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct CacheSpec {
    pub sheet: Option<String>,
    pub range: Option<CellRange>,
    pub name: Option<String>,
    pub fields: Vec<String>,
    pub items: Vec<Vec<String>>,
    pub calculated: Vec<bool>,
}

pub struct FieldMap {
    slots: Vec<Slot>,
    width: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slot {
    Column(u32),
    Calculated,
    Derived,
}

impl FieldMap {
    #[must_use]
    pub fn build(cache: &CacheSpec, source: CellRange) -> Self {
        let width = source.end.col.saturating_sub(source.start.col) + 1;
        let mut next = 0u32;
        let slots = (0..cache.fields.len())
            .map(|i| {
                if cache.calculated.get(i).copied().unwrap_or(false) {
                    return Slot::Calculated;
                }
                if next >= width {
                    return Slot::Derived;
                }
                let at = next;
                next += 1;
                Slot::Column(at)
            })
            .collect();
        Self { slots, width }
    }

    #[must_use]
    pub fn slot(&self, cache_field: u32) -> Slot {
        if let Some(slot) = self.slots.get(cache_field as usize) {
            return *slot;
        }
        if cache_field < self.width {
            Slot::Column(cache_field)
        } else {
            Slot::Derived
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PivotLosses {
    pub calculated_fields: u64,
    pub group_fields: u64,
    pub shown_as: u64,
}

impl PivotLosses {
    #[must_use]
    pub fn any(self) -> bool {
        self.calculated_fields > 0 || self.group_fields > 0 || self.shown_as > 0
    }
}

enum Axis {
    Row,
    Col,
    Page,
    None,
}

fn axis_of(value: Option<&str>) -> Axis {
    match value {
        Some("axisRow") => Axis::Row,
        Some("axisCol") => Axis::Col,
        Some("axisPage") => Axis::Page,
        _ => Axis::None,
    }
}

fn flag(value: Option<String>, default: bool) -> bool {
    match value.as_deref() {
        Some("1" | "true") => true,
        Some("0" | "false") => false,
        _ => default,
    }
}

pub fn parse_pivot_table(xml: &[u8]) -> Result<PivotSpec, ImportError> {
    let mut reader = Reader::from_reader(xml);
    let mut buf = Vec::new();
    let mut spec = PivotSpec {
        row_grand_totals: true,
        col_grand_totals: true,
        ..PivotSpec::default()
    };

    let mut axes: Vec<(Axis, bool, PivotSort)> = Vec::new();
    let mut in_rows = false;
    let mut in_cols = false;

    loop {
        let event = reader.read_event_into(&mut buf).map_err(xml_err)?;
        match event {
            Event::Start(ref e) | Event::Empty(ref e) => match e.local_name().as_ref() {
                b"pivotTableDefinition" => {
                    spec.name = read_attr(e, b"name")?.unwrap_or_default();
                    spec.cache_id = read_attr(e, b"cacheId")?.and_then(|v| v.parse().ok());
                    spec.row_grand_totals = flag(read_attr(e, b"rowGrandTotals")?, true);
                    spec.col_grand_totals = flag(read_attr(e, b"colGrandTotals")?, true);
                }
                b"location" => {
                    spec.location = read_attr(e, b"ref")?
                        .as_deref()
                        .and_then(crate::sheets::import::a1::parse_range);
                }
                b"pivotField" => {
                    let axis = axis_of(read_attr(e, b"axis")?.as_deref());
                    let subtotal = flag(read_attr(e, b"defaultSubtotal")?, true);
                    let sort = match read_attr(e, b"sortType")?.as_deref() {
                        Some("descending") => PivotSort::Descending,
                        Some("manual") => PivotSort::DataSource,
                        _ => PivotSort::Ascending,
                    };
                    axes.push((axis, subtotal, sort));
                }
                b"rowFields" => in_rows = true,
                b"colFields" => in_cols = true,
                b"field" => {
                    let Some(x) = read_attr(e, b"x")?.and_then(|v| v.parse::<i32>().ok()) else {
                        continue;
                    };
                    let Ok(index) = u32::try_from(x) else {
                        continue;
                    };
                    let (subtotal, sort) = axes
                        .get(index as usize)
                        .map_or((true, PivotSort::Ascending), |(_, s, o)| (*s, *o));
                    let field = PivotAxisField {
                        source_column: index,
                        sort,
                        subtotal,
                    };
                    if in_rows {
                        spec.rows.push(field);
                    } else if in_cols {
                        spec.cols.push(field);
                    }
                }
                b"pageField" => {
                    let Some(fld) = read_attr(e, b"fld")?.and_then(|v| v.parse::<u32>().ok())
                    else {
                        continue;
                    };
                    let item = read_attr(e, b"item")?.and_then(|v| v.parse::<u32>().ok());
                    spec.filters.push((fld, item));
                }
                b"dataField" => {
                    let Some(fld) = read_attr(e, b"fld")?.and_then(|v| v.parse::<u32>().ok())
                    else {
                        continue;
                    };
                    if !matches!(
                        read_attr(e, b"showDataAs")?.as_deref(),
                        None | Some("normal")
                    ) {
                        spec.shown_as += 1;
                    }
                    spec.values.push(PivotValueField {
                        source_column: fld,
                        aggregate: read_attr(e, b"subtotal")?
                            .as_deref()
                            .map_or(PivotAggregate::Sum, PivotAggregate::from_token),
                        name: read_attr(e, b"name")?.unwrap_or_default(),
                        number_format: None,
                    });
                }
                b"pivotTableStyleInfo" => {
                    spec.style = read_attr(e, b"name")?.unwrap_or_default();
                }
                _ => {}
            },
            Event::End(ref e) => match e.local_name().as_ref() {
                b"rowFields" => in_rows = false,
                b"colFields" => in_cols = false,
                _ => {}
            },
            Event::Eof => break,
            _ => {}
        }
        buf.clear();
    }
    Ok(spec)
}

pub fn parse_pivot_cache(xml: &[u8]) -> Result<CacheSpec, ImportError> {
    let mut reader = Reader::from_reader(xml);
    let mut buf = Vec::new();
    let mut spec = CacheSpec::default();
    let mut in_shared = false;

    loop {
        let event = reader.read_event_into(&mut buf).map_err(xml_err)?;
        match event {
            Event::Start(ref e) | Event::Empty(ref e) => match e.local_name().as_ref() {
                b"worksheetSource" => {
                    spec.sheet = read_attr(e, b"sheet")?;
                    spec.name = read_attr(e, b"name")?;
                    spec.range = read_attr(e, b"ref")?
                        .as_deref()
                        .and_then(crate::sheets::import::a1::parse_range);
                }
                b"cacheField" => {
                    spec.fields.push(read_attr(e, b"name")?.unwrap_or_default());
                    spec.items.push(Vec::new());
                    let calculated = read_attr(e, b"formula")?.is_some()
                        || matches!(
                            read_attr(e, b"databaseField")?.as_deref(),
                            Some("0" | "false")
                        );
                    spec.calculated.push(calculated);
                }
                b"sharedItems" => in_shared = true,
                b"s" | b"n" | b"b" | b"d" | b"e" | b"m" if in_shared => {
                    let Some(items) = spec.items.last_mut() else {
                        continue;
                    };
                    let text = match e.local_name().as_ref() {
                        b"m" => "(blank)".to_owned(),
                        b"b" => {
                            let raw = read_attr(e, b"v")?.unwrap_or_default();
                            if raw == "1" || raw == "true" {
                                "TRUE".to_owned()
                            } else {
                                "FALSE".to_owned()
                            }
                        }
                        b"n" => {
                            let raw = read_attr(e, b"v")?.unwrap_or_default();
                            raw.parse::<f64>().map_or(raw, general_number_text)
                        }
                        _ => read_attr(e, b"v")?.unwrap_or_default(),
                    };
                    items.push(text);
                }
                _ => {}
            },
            Event::End(ref e) => {
                if e.local_name().as_ref() == b"sharedItems" {
                    in_shared = false;
                }
            }
            Event::Eof => break,
            _ => {}
        }
        buf.clear();
    }
    Ok(spec)
}

fn general_number_text(value: f64) -> String {
    if value == value.trunc() && value.abs() < 1e15 {
        format!("{}", value as i64)
    } else {
        format!("{value}")
    }
}

pub fn to_model(
    spec: &PivotSpec,
    cache: &CacheSpec,
    id: u32,
    source_sheet: crate::sheets::model::SheetId,
    source: CellRange,
    part: String,
) -> (crate::sheets::model::PivotTable, PivotLosses) {
    let map = FieldMap::build(cache, source);
    let mut losses = PivotLosses {
        shown_as: spec.shown_as,
        ..PivotLosses::default()
    };
    let mut count = |slot: Slot| match slot {
        Slot::Column(at) => Some(at),
        Slot::Calculated => {
            losses.calculated_fields += 1;
            None
        }
        Slot::Derived => {
            losses.group_fields += 1;
            None
        }
    };

    let axis = |fields: &[PivotAxisField], count: &mut dyn FnMut(Slot) -> Option<u32>| {
        fields
            .iter()
            .filter_map(|f| {
                count(map.slot(f.source_column)).map(|at| PivotAxisField {
                    source_column: at,
                    ..f.clone()
                })
            })
            .collect::<Vec<_>>()
    };
    let rows = axis(&spec.rows, &mut count);
    let cols = axis(&spec.cols, &mut count);

    let filters = spec
        .filters
        .iter()
        .filter_map(|(fld, item)| {
            let at = count(map.slot(*fld))?;
            Some(PivotFilterField {
                source_column: at,
                selected: item
                    .and_then(|i| {
                        cache
                            .items
                            .get(*fld as usize)
                            .and_then(|items| items.get(i as usize))
                            .cloned()
                    })
                    .map(|v| vec![v])
                    .unwrap_or_default(),
            })
        })
        .collect();

    let values = spec
        .values
        .iter()
        .filter_map(|v| {
            count(map.slot(v.source_column)).map(|at| PivotValueField {
                source_column: at,
                ..v.clone()
            })
        })
        .collect();

    let anchor = spec
        .location
        .map_or(crate::sheets::model::CellRef::new(0, 0), |range| {
            range.start
        });
    let pivot = crate::sheets::model::PivotTable {
        id,
        name: spec.name.clone(),
        source_sheet,
        source,
        anchor,
        rows,
        cols,
        filters,
        values,
        row_grand_totals: spec.row_grand_totals,
        col_grand_totals: spec.col_grand_totals,
        style: spec.style.clone(),
        output: spec.location,
        part: Some(part),
    };
    (pivot, losses)
}
