use serde::{Deserialize, Serialize};

use crate::sheets::model::ids::SheetId;
use crate::sheets::model::store::{CellRange, CellRef};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PivotAggregate {
    Sum,
    Count,
    CountNums,
    Average,
    Max,
    Min,
    Product,
    StdDev,
    StdDevP,
    Var,
    VarP,
}

impl PivotAggregate {
    #[must_use]
    pub fn token(self) -> &'static str {
        match self {
            Self::Sum => "sum",
            Self::Count => "count",
            Self::CountNums => "countNums",
            Self::Average => "average",
            Self::Max => "max",
            Self::Min => "min",
            Self::Product => "product",
            Self::StdDev => "stdDev",
            Self::StdDevP => "stdDevp",
            Self::Var => "var",
            Self::VarP => "varp",
        }
    }

    #[must_use]
    pub fn from_token(token: &str) -> Self {
        match token {
            "count" => Self::Count,
            "countNums" => Self::CountNums,
            "average" => Self::Average,
            "max" => Self::Max,
            "min" => Self::Min,
            "product" => Self::Product,
            "stdDev" => Self::StdDev,
            "stdDevp" => Self::StdDevP,
            "var" => Self::Var,
            "varp" => Self::VarP,
            _ => Self::Sum,
        }
    }

    #[must_use]
    pub fn caption_prefix(self) -> &'static str {
        match self {
            Self::Sum => "Sum of",
            Self::Count => "Count of",
            Self::CountNums => "Count of",
            Self::Average => "Average of",
            Self::Max => "Max of",
            Self::Min => "Min of",
            Self::Product => "Product of",
            Self::StdDev => "StdDev of",
            Self::StdDevP => "StdDevp of",
            Self::Var => "Var of",
            Self::VarP => "Varp of",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PivotSort {
    #[default]
    Ascending,
    Descending,
    DataSource,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PivotShowAs {
    #[default]
    Normal,
    Difference,
    Percent,
    PercentDiff,
    RunTotal,
    PercentOfRow,
    PercentOfCol,
    PercentOfTotal,
    Index,
}

impl PivotShowAs {
    #[must_use]
    pub fn token(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::Difference => "difference",
            Self::Percent => "percent",
            Self::PercentDiff => "percentDiff",
            Self::RunTotal => "runTotal",
            Self::PercentOfRow => "percentOfRow",
            Self::PercentOfCol => "percentOfCol",
            Self::PercentOfTotal => "percentOfTotal",
            Self::Index => "index",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PivotBaseItem {
    Previous,
    Next,
    Item(u32),
}

impl PivotBaseItem {
    pub const UNSET: u32 = 1_048_832;
    pub const PREVIOUS: u32 = 1_048_828;
    pub const NEXT: u32 = 1_048_829;

    #[must_use]
    pub fn token(self) -> u32 {
        match self {
            Self::Previous => Self::PREVIOUS,
            Self::Next => Self::NEXT,
            Self::Item(index) => index,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PivotGroupBy {
    #[default]
    Range,
    Seconds,
    Minutes,
    Hours,
    Days,
    Months,
    Quarters,
    Years,
}

impl PivotGroupBy {
    #[must_use]
    pub fn token(self) -> &'static str {
        match self {
            Self::Range => "range",
            Self::Seconds => "seconds",
            Self::Minutes => "minutes",
            Self::Hours => "hours",
            Self::Days => "days",
            Self::Months => "months",
            Self::Quarters => "quarters",
            Self::Years => "years",
        }
    }

    #[must_use]
    pub fn caption(self) -> Option<&'static str> {
        match self {
            Self::Range => None,
            Self::Seconds => Some("Seconds"),
            Self::Minutes => Some("Minutes"),
            Self::Hours => Some("Hours"),
            Self::Days => Some("Days"),
            Self::Months => Some("Months"),
            Self::Quarters => Some("Quarters"),
            Self::Years => Some("Years"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PivotGroup {
    pub by: PivotGroupBy,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interval: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PivotCalculatedField {
    pub name: String,
    pub formula: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number_format: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PivotAxisField {
    pub source_column: u32,
    #[serde(default, skip_serializing_if = "is_default_sort")]
    pub sort: PivotSort,
    #[serde(default = "yes", skip_serializing_if = "is_yes")]
    pub subtotal: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PivotFilterField {
    pub source_column: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub selected: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PivotValueField {
    pub source_column: u32,
    pub aggregate: PivotAggregate,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number_format: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PivotTable {
    pub id: u32,
    pub name: String,
    pub source_sheet: SheetId,
    pub source: CellRange,
    pub anchor: CellRef,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rows: Vec<PivotAxisField>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cols: Vec<PivotAxisField>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub filters: Vec<PivotFilterField>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub values: Vec<PivotValueField>,
    #[serde(default = "yes", skip_serializing_if = "is_yes")]
    pub row_grand_totals: bool,
    #[serde(default = "yes", skip_serializing_if = "is_yes")]
    pub col_grand_totals: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub style: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<CellRange>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part: Option<String>,
}

fn yes() -> bool {
    true
}

fn is_yes(value: &bool) -> bool {
    *value
}

fn is_default_sort(sort: &PivotSort) -> bool {
    *sort == PivotSort::Ascending
}

impl PivotTable {
    #[must_use]
    pub fn new(
        id: u32,
        name: String,
        source_sheet: SheetId,
        source: CellRange,
        anchor: CellRef,
    ) -> Self {
        Self {
            id,
            name,
            source_sheet,
            source,
            anchor,
            rows: Vec::new(),
            cols: Vec::new(),
            filters: Vec::new(),
            values: Vec::new(),
            row_grand_totals: true,
            col_grand_totals: true,
            style: String::new(),
            output: None,
            part: None,
        }
    }

    pub fn detach(&mut self) -> Option<String> {
        self.part.take()
    }
}
