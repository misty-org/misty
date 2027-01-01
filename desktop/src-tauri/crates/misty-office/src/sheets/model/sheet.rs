use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::sheets::model::author::AuthorId;
use crate::sheets::model::chart::{ChartView, ImageView};
use crate::sheets::model::ids::SheetId;
use crate::sheets::model::store::{CellRange, CellRef, CellStore};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AxisSizing {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<i64>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    #[serde(deserialize_with = "crate::sheets::model::int_keys::deserialize")]
    pub sizes: BTreeMap<u32, i64>,
}

impl AxisSizing {
    pub fn is_empty(&self) -> bool {
        self.default.is_none() && self.sizes.is_empty()
    }

    pub fn size(&self, index: u32, fallback: i64) -> i64 {
        self.sizes
            .get(&index)
            .copied()
            .or(self.default)
            .unwrap_or(fallback)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SheetView {
    #[serde(default, skip_serializing_if = "is_zero")]
    pub frozen_rows: u32,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub frozen_cols: u32,
    #[serde(default, skip_serializing_if = "is_zero_u16")]
    pub zoom: u16,
    #[serde(default, skip_serializing_if = "is_false")]
    pub hide_gridlines: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub hide_headers: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub right_to_left: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub show_formulas: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub hide_zeros: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub tab_selected: bool,
}

fn is_false(value: &bool) -> bool {
    !*value
}

fn is_zero(value: &u32) -> bool {
    *value == 0
}

fn is_zero_u16(value: &u16) -> bool {
    *value == 0
}

impl SheetView {
    pub fn is_default(&self) -> bool {
        self.frozen_rows == 0
            && self.frozen_cols == 0
            && self.zoom == 0
            && !self.hide_gridlines
            && !self.hide_headers
            && !self.right_to_left
            && !self.show_formulas
            && !self.hide_zeros
            && !self.tab_selected
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OutlinePr {
    pub summary_below: bool,
    pub summary_right: bool,
}

impl Default for OutlinePr {
    fn default() -> Self {
        Self {
            summary_below: true,
            summary_right: true,
        }
    }
}

impl OutlinePr {
    pub fn is_default(&self) -> bool {
        self.summary_below && self.summary_right
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Sheet {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub attribution: BTreeMap<CellRef, AuthorId>,

    pub id: SheetId,
    pub name: String,
    #[serde(default, skip_serializing_if = "CellStore::is_empty")]
    pub cells: CellStore,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub merges: Vec<CellRange>,
    #[serde(default, skip_serializing_if = "SheetView::is_default")]
    pub view: SheetView,
    #[serde(default, skip_serializing_if = "AxisSizing::is_empty")]
    pub columns: AxisSizing,
    #[serde(default, skip_serializing_if = "AxisSizing::is_empty")]
    pub rows: AxisSizing,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub hidden_rows: BTreeSet<u32>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub hidden_cols: BTreeSet<u32>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    #[serde(deserialize_with = "crate::sheets::model::int_keys::deserialize")]
    pub row_outline_levels: BTreeMap<u32, u8>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    #[serde(deserialize_with = "crate::sheets::model::int_keys::deserialize")]
    pub col_outline_levels: BTreeMap<u32, u8>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub collapsed_rows: BTreeSet<u32>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub collapsed_cols: BTreeSet<u32>,
    #[serde(default, skip_serializing_if = "OutlinePr::is_default")]
    pub outline: OutlinePr,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tab_color: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub validations: Vec<DataValidation>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub conditional_formats: Vec<ConditionalFormat>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub comments: Vec<CellComment>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hyperlinks: Vec<Hyperlink>,
    #[serde(default, skip_serializing_if = "PrintSetup::is_empty")]
    pub print: PrintSetup,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub charts: Vec<ChartView>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub images: Vec<ImageView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sort_state: Option<SortState>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub format_pr: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub carried: Vec<(String, BTreeMap<String, String>)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ext_lst: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tables: Vec<Table>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pivots: Vec<crate::sheets::model::pivot::PivotTable>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub retained_refs: Vec<(String, BTreeMap<String, String>)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_filter: Option<AutoFilter>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub protection: Option<SheetProtection>,
    #[serde(default, skip_serializing_if = "SheetVisibility::is_visible")]
    pub visibility: SheetVisibility,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub filter_hidden: BTreeSet<u32>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SheetProtection {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub attrs: BTreeMap<String, String>,
}

impl SheetProtection {
    pub fn is_enabled(&self) -> bool {
        self.attrs
            .get("sheet")
            .is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true"))
    }

    #[must_use]
    pub fn permits(&self, action: &str) -> bool {
        self.attrs
            .get(action)
            .is_some_and(|v| v == "0" || v.eq_ignore_ascii_case("false"))
    }

    pub fn enabled() -> Self {
        let mut attrs = BTreeMap::new();
        attrs.insert("sheet".to_owned(), "1".to_owned());
        Self { attrs }
    }

    #[must_use]
    pub fn protect(password: &str, allowed: &[&str]) -> Self {
        let mut p = Self::enabled();
        if let Some(hash) = crate::sheets::model::protection_hash::legacy_password_hash(password) {
            p.attrs.insert("password".to_owned(), hash);
        }
        for &(key, default_protected) in ALLOW_OPTIONS {
            let allow = allowed.contains(&key);
            if allow == default_protected {
                let v = if allow { "0" } else { "1" };
                p.attrs.insert(key.to_owned(), v.to_owned());
            }
        }
        p
    }

    #[must_use]
    pub fn allows(&self, key: &str) -> bool {
        let default_protected = ALLOW_OPTIONS
            .iter()
            .find(|(k, _)| *k == key)
            .is_some_and(|(_, d)| *d);
        let protected = self.attrs.get(key).map_or(default_protected, |v| {
            v == "1" || v.eq_ignore_ascii_case("true")
        });
        !protected
    }

    #[must_use]
    pub fn has_password(&self) -> bool {
        self.attrs.get("password").is_some_and(|v| !v.is_empty())
            || self.attrs.contains_key("hashValue")
    }

    #[must_use]
    pub fn verify_password(&self, password: &str) -> bool {
        use crate::sheets::model::protection_hash::{
            agile_password_hash, base64_decode, legacy_password_hash,
        };
        if let Some(expected) = self.attrs.get("hashValue") {
            let algorithm = self.attrs.get("algorithmName").map_or("", String::as_str);
            if !algorithm.eq_ignore_ascii_case("SHA-512") {
                return false;
            }
            let salt = self.attrs.get("saltValue").and_then(|s| base64_decode(s));
            let spin = self.attrs.get("spinCount").and_then(|s| s.parse().ok());
            let (Some(salt), Some(spin), Some(want)) = (salt, spin, base64_decode(expected)) else {
                return false;
            };
            return agile_password_hash(password, &salt, spin)[..] == want[..];
        }
        match self.attrs.get("password").filter(|v| !v.is_empty()) {
            Some(expected) => {
                let num = |h: &str| u16::from_str_radix(h, 16).ok();
                legacy_password_hash(password).is_some_and(|h| num(&h) == num(expected))
            }
            None => true,
        }
    }
}

pub const ALLOW_OPTIONS: &[(&str, bool)] = &[
    ("selectLockedCells", false),
    ("selectUnlockedCells", false),
    ("formatCells", true),
    ("formatColumns", true),
    ("formatRows", true),
    ("insertColumns", true),
    ("insertRows", true),
    ("insertHyperlinks", true),
    ("deleteColumns", true),
    ("deleteRows", true),
    ("sort", true),
    ("autoFilter", true),
    ("pivotTables", true),
    ("objects", false),
    ("scenarios", false),
];

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SheetVisibility {
    #[default]
    Visible,
    Hidden,
    VeryHidden,
}

impl SheetVisibility {
    pub fn is_visible(&self) -> bool {
        matches!(self, SheetVisibility::Visible)
    }

    pub fn ooxml(&self) -> Option<&'static str> {
        match self {
            SheetVisibility::Visible => None,
            SheetVisibility::Hidden => Some("hidden"),
            SheetVisibility::VeryHidden => Some("veryHidden"),
        }
    }

    pub fn from_ooxml(token: &str) -> Self {
        match token {
            "hidden" => SheetVisibility::Hidden,
            "veryHidden" => SheetVisibility::VeryHidden,
            _ => SheetVisibility::Visible,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AutoFilter {
    pub range: CellRange,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    #[serde(deserialize_with = "crate::sheets::model::int_keys::deserialize")]
    pub rules: BTreeMap<u32, FilterRule>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FilterRule {
    Values(Vec<String>),
    Custom {
        first: CustomFilter,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        second: Option<CustomFilter>,
        #[serde(default)]
        and: bool,
    },
    Unevaluated {
        element: String,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        attrs: BTreeMap<String, String>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomFilter {
    pub op: FilterOp,
    pub value: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FilterOp {
    Equal,
    NotEqual,
    GreaterThan,
    GreaterThanOrEqual,
    LessThan,
    LessThanOrEqual,
}

impl FilterOp {
    pub fn as_ooxml(&self) -> &'static str {
        match self {
            FilterOp::Equal => "equal",
            FilterOp::NotEqual => "notEqual",
            FilterOp::GreaterThan => "greaterThan",
            FilterOp::GreaterThanOrEqual => "greaterThanOrEqual",
            FilterOp::LessThan => "lessThan",
            FilterOp::LessThanOrEqual => "lessThanOrEqual",
        }
    }

    pub fn from_ooxml(s: &str) -> Self {
        match s {
            "notEqual" => FilterOp::NotEqual,
            "greaterThan" => FilterOp::GreaterThan,
            "greaterThanOrEqual" => FilterOp::GreaterThanOrEqual,
            "lessThan" => FilterOp::LessThan,
            "lessThanOrEqual" => FilterOp::LessThanOrEqual,
            _ => FilterOp::Equal,
        }
    }
}

pub fn wildcard_match(pattern: &str, text: &str, fold_case: bool) -> bool {
    let fold = |s: &str| {
        if fold_case {
            s.to_lowercase()
        } else {
            s.to_owned()
        }
    };
    let p: Vec<char> = fold(pattern).chars().collect();
    let t: Vec<char> = fold(text).chars().collect();
    let (mut pi, mut ti) = (0usize, 0usize);
    let (mut star, mut retry) = (usize::MAX, 0usize);
    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = pi;
            retry = ti;
            pi += 1;
        } else if star != usize::MAX {
            retry += 1;
            ti = retry;
            pi = star + 1;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

impl CustomFilter {
    pub fn matches(&self, text: &str, num: Option<f64>) -> bool {
        match self.op {
            FilterOp::Equal => wildcard_match(&self.value, text, true),
            FilterOp::NotEqual => !wildcard_match(&self.value, text, true),
            _ => {
                let ord = match (num, self.value.trim().parse::<f64>()) {
                    (Some(a), Ok(b)) => a.partial_cmp(&b),
                    _ => Some(text.to_lowercase().cmp(&self.value.to_lowercase())),
                };
                let Some(ord) = ord else {
                    return false;
                };
                match self.op {
                    FilterOp::GreaterThan => ord.is_gt(),
                    FilterOp::GreaterThanOrEqual => ord.is_ge(),
                    FilterOp::LessThan => ord.is_lt(),
                    FilterOp::LessThanOrEqual => ord.is_le(),
                    _ => unreachable!("equality handled above"),
                }
            }
        }
    }
}

impl FilterRule {
    pub fn matches(&self, text: &str, num: Option<f64>) -> bool {
        match self {
            FilterRule::Values(vals) => vals.iter().any(|v| v.eq_ignore_ascii_case(text)),
            FilterRule::Custom { first, second, and } => {
                let a = first.matches(text, num);
                match second {
                    Some(b) => {
                        let b = b.matches(text, num);
                        if *and { a && b } else { a || b }
                    }
                    None => a,
                }
            }
            FilterRule::Unevaluated { .. } => true,
        }
    }
}

impl AutoFilter {
    pub fn new(range: CellRange) -> Self {
        Self {
            range,
            rules: BTreeMap::new(),
        }
    }

    pub fn body_start(&self) -> u32 {
        self.range.start.row.saturating_add(1)
    }

    pub fn is_active(&self) -> bool {
        !self.rules.is_empty()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PrintSetup {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub margins: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub page: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub options: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub setup_pr: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub header_footer: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub header_footer_text: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub row_breaks: Vec<BTreeMap<String, String>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub col_breaks: Vec<BTreeMap<String, String>>,
}

impl PrintSetup {
    pub fn is_empty(&self) -> bool {
        self.margins.is_empty()
            && self.page.is_empty()
            && self.options.is_empty()
            && self.setup_pr.is_empty()
            && self.header_footer.is_empty()
            && self.header_footer_text.is_empty()
            && self.row_breaks.is_empty()
            && self.col_breaks.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TableColumn {
    pub id: u32,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub totals_row_function: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub totals_row_label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub calculated_column_formula: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub totals_row_formula: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Table {
    pub id: u32,
    pub name: String,
    pub display_name: String,
    pub range: CellRange,
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub header_row_count: u32,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub totals_row_count: u32,
    pub columns: Vec<TableColumn>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_filter: Option<AutoFilter>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub style: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub attrs: BTreeMap<String, String>,
}

fn is_one(value: &u32) -> bool {
    *value == 1
}

fn one() -> u32 {
    1
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SortState {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub attrs: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub conditions: Vec<BTreeMap<String, String>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Hyperlink {
    pub range: CellRange,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tooltip: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CellComment {
    pub at: CellRef,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created: Option<String>,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub resolved: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub replies: Vec<CommentReply>,
}

impl CellComment {
    pub fn note(at: CellRef, text: impl Into<String>, author: Option<String>) -> Self {
        Self {
            at,
            text: text.into(),
            author,
            created: None,
            resolved: false,
            replies: Vec::new(),
        }
    }

    pub fn is_threaded(&self) -> bool {
        !self.replies.is_empty() || self.created.is_some() || self.resolved
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CommentReply {
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ConditionalFormat {
    pub range: CellRange,
    pub rule: CfRule,
    pub fill: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_color: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub bold: bool,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub priority: u32,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stop_if_true: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CfRule {
    GreaterThan(f64),
    LessThan(f64),
    EqualTo(f64),
    Between(f64, f64),
    GreaterThanOrEqual(f64),
    LessThanOrEqual(f64),
    NotEqualTo(f64),
    NotBetween(f64, f64),
    TextContains(String),
    ColorScale(Vec<String>),
    DataBar(String),
    Top10 {
        rank: u32,
        bottom: bool,
        percent: bool,
    },
    AboveAverage {
        below: bool,
        equal: bool,
    },
    DuplicateValues {
        unique: bool,
    },
    Expression(String),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DataValidation {
    pub range: CellRange,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub values: Vec<String>,
    #[serde(default)]
    pub kind: DvKind,
    #[serde(default)]
    pub operator: DvOperator,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub formula1: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub formula2: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub allow_blank: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_style: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hide_dropdown: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ime_mode: Option<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub error_title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub error_text: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub prompt_title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub prompt_text: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DvKind {
    #[default]
    None,
    List,
    Whole,
    Decimal,
    Date,
    Time,
    TextLength,
    Custom,
}

impl DvKind {
    pub fn ooxml(&self) -> &'static str {
        match self {
            DvKind::None => "none",
            DvKind::List => "list",
            DvKind::Whole => "whole",
            DvKind::Decimal => "decimal",
            DvKind::Date => "date",
            DvKind::Time => "time",
            DvKind::TextLength => "textLength",
            DvKind::Custom => "custom",
        }
    }

    pub fn from_ooxml(token: &str) -> Self {
        match token {
            "list" => DvKind::List,
            "whole" => DvKind::Whole,
            "decimal" => DvKind::Decimal,
            "date" => DvKind::Date,
            "time" => DvKind::Time,
            "textLength" => DvKind::TextLength,
            "custom" => DvKind::Custom,
            _ => DvKind::None,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DvOperator {
    #[default]
    Between,
    NotBetween,
    Equal,
    NotEqual,
    GreaterThan,
    LessThan,
    GreaterThanOrEqual,
    LessThanOrEqual,
}

impl DvOperator {
    pub fn ooxml(&self) -> &'static str {
        match self {
            DvOperator::Between => "between",
            DvOperator::NotBetween => "notBetween",
            DvOperator::Equal => "equal",
            DvOperator::NotEqual => "notEqual",
            DvOperator::GreaterThan => "greaterThan",
            DvOperator::LessThan => "lessThan",
            DvOperator::GreaterThanOrEqual => "greaterThanOrEqual",
            DvOperator::LessThanOrEqual => "lessThanOrEqual",
        }
    }

    pub fn from_ooxml(token: &str) -> Self {
        match token {
            "notBetween" => DvOperator::NotBetween,
            "equal" => DvOperator::Equal,
            "notEqual" => DvOperator::NotEqual,
            "greaterThan" => DvOperator::GreaterThan,
            "lessThan" => DvOperator::LessThan,
            "greaterThanOrEqual" => DvOperator::GreaterThanOrEqual,
            "lessThanOrEqual" => DvOperator::LessThanOrEqual,
            _ => DvOperator::Between,
        }
    }
}

impl DataValidation {
    pub fn none(range: CellRange) -> Self {
        Self {
            range,
            values: Vec::new(),
            kind: DvKind::None,
            operator: DvOperator::Between,
            formula1: String::new(),
            formula2: String::new(),
            allow_blank: true,
            error_style: None,
            hide_dropdown: false,
            ime_mode: None,
            error_title: String::new(),
            error_text: String::new(),
            prompt_title: String::new(),
            prompt_text: String::new(),
        }
    }

    pub fn list(range: CellRange, values: Vec<String>) -> Self {
        Self {
            values,
            kind: DvKind::List,
            ..Self::none(range)
        }
    }

    pub fn accepts(&self, text: &str, number: Option<f64>) -> Option<bool> {
        if text.trim().is_empty() {
            return Some(self.allow_blank);
        }
        match self.kind {
            DvKind::None => Some(true),
            DvKind::Custom => None,
            DvKind::List => Some(self.values.iter().any(|v| v == text.trim())),
            DvKind::TextLength => {
                let len = text.chars().count() as f64;
                Some(self.compare(len))
            }
            DvKind::Whole => match number {
                Some(n) if n.fract() == 0.0 => Some(self.compare(n)),
                Some(_) => Some(false),
                None => Some(false),
            },
            DvKind::Decimal | DvKind::Date | DvKind::Time => match number {
                Some(n) => Some(self.compare(n)),
                None => Some(false),
            },
        }
    }

    fn compare(&self, value: f64) -> bool {
        let a = self.formula1.trim().parse::<f64>().ok();
        let b = self.formula2.trim().parse::<f64>().ok();
        let Some(a) = a else { return true };
        match self.operator {
            DvOperator::Between => b.is_none_or(|b| value >= a.min(b) && value <= a.max(b)),
            DvOperator::NotBetween => b.is_none_or(|b| value < a.min(b) || value > a.max(b)),
            DvOperator::Equal => (value - a).abs() < 1e-9,
            DvOperator::NotEqual => (value - a).abs() >= 1e-9,
            DvOperator::GreaterThan => value > a,
            DvOperator::LessThan => value < a,
            DvOperator::GreaterThanOrEqual => value >= a,
            DvOperator::LessThanOrEqual => value <= a,
        }
    }
}

impl DataValidation {
    pub fn covers(&self, row: u32, col: u32) -> bool {
        row >= self.range.start.row
            && row <= self.range.end.row
            && col >= self.range.start.col
            && col <= self.range.end.col
    }
}

impl Sheet {
    pub fn new(id: SheetId, name: impl Into<String>) -> Self {
        Self {
            attribution: BTreeMap::new(),
            id,
            name: name.into(),
            cells: CellStore::new(),
            merges: Vec::new(),
            view: SheetView::default(),
            columns: AxisSizing::default(),
            rows: AxisSizing::default(),
            hidden_rows: BTreeSet::new(),
            hidden_cols: BTreeSet::new(),
            row_outline_levels: BTreeMap::new(),
            col_outline_levels: BTreeMap::new(),
            collapsed_rows: BTreeSet::new(),
            collapsed_cols: BTreeSet::new(),
            outline: OutlinePr::default(),
            tab_color: None,
            validations: Vec::new(),
            conditional_formats: Vec::new(),
            comments: Vec::new(),
            hyperlinks: Vec::new(),
            print: PrintSetup::default(),
            tables: Vec::new(),
            pivots: Vec::new(),
            charts: Vec::new(),
            images: Vec::new(),
            sort_state: None,
            carried: Vec::new(),
            ext_lst: None,
            format_pr: BTreeMap::new(),
            retained_refs: Vec::new(),
            protection: None,
            visibility: SheetVisibility::Visible,
            auto_filter: None,
            filter_hidden: BTreeSet::new(),
        }
    }

    pub fn row_level(&self, row: u32) -> u8 {
        self.row_outline_levels.get(&row).copied().unwrap_or(0)
    }

    pub fn col_level(&self, col: u32) -> u8 {
        self.col_outline_levels.get(&col).copied().unwrap_or(0)
    }

    pub fn outline_band(&self, index: u32, columns: bool) -> Option<(u32, u32)> {
        let level_of = |i: u32| {
            if columns {
                self.col_level(i)
            } else {
                self.row_level(i)
            }
        };
        let summary_after = if columns {
            self.outline.summary_right
        } else {
            self.outline.summary_below
        };
        let own = level_of(index);
        if summary_after {
            let mut start = index;
            while start > 0 && level_of(start - 1) > own {
                start -= 1;
            }
            (start < index).then(|| (start, index - 1))
        } else {
            let last = if columns {
                self.col_outline_levels.keys().next_back().copied()
            } else {
                self.row_outline_levels.keys().next_back().copied()
            }
            .unwrap_or(index);
            let mut end = index;
            while end < last && level_of(end + 1) > own {
                end += 1;
            }
            (end > index).then(|| (index + 1, end))
        }
    }

    pub fn is_row_hidden(&self, row: u32) -> bool {
        self.hidden_rows.contains(&row) || self.filter_hidden.contains(&row)
    }

    pub fn next_chart_id(&self) -> u32 {
        self.charts.iter().map(|c| c.id).max().unwrap_or(0) + 1
    }

    pub fn assign_chart_ids(&mut self) {
        let mut next = self.next_chart_id();
        for chart in &mut self.charts {
            if chart.id == 0 {
                chart.id = next;
                next += 1;
            }
        }
    }
}

impl ConditionalFormat {
    pub fn new(range: CellRange, rule: CfRule, fill: impl Into<String>) -> Self {
        Self {
            range,
            rule,
            fill: fill.into(),
            font_color: None,
            bold: false,
            priority: 0,
            stop_if_true: false,
        }
    }

    pub fn covers(&self, row: u32, col: u32) -> bool {
        row >= self.range.start.row
            && row <= self.range.end.row
            && col >= self.range.start.col
            && col <= self.range.end.col
    }
}

impl CfRule {
    pub fn matches_number(&self, n: f64) -> bool {
        match self {
            CfRule::GreaterThan(x) => n > *x,
            CfRule::LessThan(x) => n < *x,
            CfRule::EqualTo(x) => (n - *x).abs() < 1e-9,
            CfRule::Between(lo, hi) => n >= *lo && n <= *hi,
            CfRule::GreaterThanOrEqual(x) => n > *x || (n - *x).abs() < 1e-9,
            CfRule::LessThanOrEqual(x) => n < *x || (n - *x).abs() < 1e-9,
            CfRule::NotEqualTo(x) => (n - *x).abs() >= 1e-9,
            CfRule::NotBetween(lo, hi) => n < *lo || n > *hi,
            CfRule::TextContains(_)
            | CfRule::ColorScale(_)
            | CfRule::DataBar(_)
            | CfRule::Top10 { .. }
            | CfRule::AboveAverage { .. }
            | CfRule::DuplicateValues { .. } => false,
            CfRule::Expression(_) => false,
        }
    }

    #[must_use]
    pub fn formula(&self) -> Option<&str> {
        match self {
            CfRule::Expression(f) => Some(f.as_str()),
            _ => None,
        }
    }

    #[must_use]
    pub fn needs_range_stats(&self) -> bool {
        matches!(
            self,
            CfRule::ColorScale(_)
                | CfRule::DataBar(_)
                | CfRule::Top10 { .. }
                | CfRule::AboveAverage { .. }
                | CfRule::DuplicateValues { .. }
        )
    }

    #[must_use]
    pub fn has_own_presentation(&self) -> bool {
        matches!(self, CfRule::ColorScale(_) | CfRule::DataBar(_))
    }
    pub fn matches_text(&self, text: &str) -> bool {
        match self {
            CfRule::TextContains(s) => text.to_lowercase().contains(&s.to_lowercase()),
            _ => false,
        }
    }
}
