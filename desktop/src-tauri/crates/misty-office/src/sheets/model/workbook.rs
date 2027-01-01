use std::collections::{BTreeMap, BTreeSet};

use crate::sheets::formula::Expr;
use crate::sheets::formula::stored::{ABSOLUTE, Origin};
use serde::{Deserialize, Serialize};

use crate::sheets::model::author::AuthorTable;
use crate::sheets::model::cell::Cell;
use crate::sheets::model::custom_functions::CustomFunctionRuntime;
use crate::sheets::model::defined_name::DefinedName;
use crate::sheets::model::error::ModelError;
use crate::sheets::model::ids::{FormulaHandle, Id, StringId, StyleId};
use crate::sheets::model::macros::MacroLibrary;
use crate::sheets::model::sheet::Sheet;
use crate::sheets::model::store::CellRef;
use crate::sheets::model::strings::StringTable;
use crate::sheets::model::style::{Style, StyleTable};
use crate::sheets::model::value::CellValue;

pub const SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RetainedPart {
    pub path: String,
    pub bytes: Vec<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content_type: Option<String>,
}

pub type RetainedRef = (String, BTreeMap<String, String>);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RetainedRel {
    pub source: String,
    pub id: String,
    pub rel_type: String,
    pub target: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub external: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Iteration {
    pub enabled: bool,
    pub max_count: u32,
    pub max_change: f64,
}

impl Default for Iteration {
    fn default() -> Self {
        Self {
            enabled: false,
            max_count: 100,
            max_change: 0.001,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DocumentProperties {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub subject: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keywords: Vec<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub creator: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub last_modified_by: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub created: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub modified: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub language: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub generator: String,
}

impl DocumentProperties {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WorkbookSettings {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub calc: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub file_version: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub workbook_pr: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub protection: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub file_sharing: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub views: Vec<BTreeMap<String, String>>,
}

impl WorkbookSettings {
    #[must_use]
    pub fn iteration(&self) -> Iteration {
        let flag = |key: &str| {
            self.calc
                .get(key)
                .is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        };
        let default = Iteration::default();
        Iteration {
            enabled: flag("iterate"),
            max_count: self
                .calc
                .get("iterateCount")
                .and_then(|v| v.parse().ok())
                .unwrap_or(default.max_count),
            max_change: self
                .calc
                .get("iterateDelta")
                .and_then(|v| v.parse().ok())
                .unwrap_or(default.max_change),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.calc.is_empty()
            && self.file_version.is_empty()
            && self.workbook_pr.is_empty()
            && self.protection.is_empty()
            && self.file_sharing.is_empty()
            && self.views.is_empty()
    }
}

pub const STOCK_THEME_SLOTS: [&str; 12] = [
    "FFFFFF", "000000", "E7E6E6", "44546A", "4472C4", "ED7D31", "A5A5A5", "FFC000", "5B9BD5",
    "70AD47", "0563C1", "954F72",
];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Workbook {
    pub schema_version: u32,
    pub workbook_id: Id,
    #[serde(default, skip_serializing_if = "StringTable::is_empty")]
    pub strings: StringTable,
    #[serde(default, skip_serializing_if = "StyleTable::is_empty")]
    pub styles: StyleTable,
    #[serde(default, skip_serializing_if = "AuthorTable::is_empty")]
    pub authors: AuthorTable,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub formulas: Vec<Expr>,
    #[serde(skip)]
    formula_index: BTreeMap<u64, Vec<u32>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub defined_names: Vec<DefinedName>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sheets: Vec<Sheet>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_font_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_font_size_hp: Option<u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub theme_colors: Vec<String>,
    #[serde(default, skip_serializing_if = "WorkbookSettings::is_empty")]
    pub settings: WorkbookSettings,
    #[serde(default, skip_serializing_if = "DocumentProperties::is_empty")]
    pub properties: DocumentProperties,
    #[serde(skip)]
    pub volatile_now: f64,
    #[serde(skip)]
    pub volatile_seed: u64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub retained_parts: Vec<RetainedPart>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub retained_rels: Vec<RetainedRel>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub retained_refs: Vec<RetainedRef>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cell_styles: Vec<NamedCellStyle>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub date1904: bool,
    #[serde(default, skip_serializing_if = "MacroLibrary::is_empty")]
    pub macros: MacroLibrary,
    #[serde(skip)]
    pub custom: CustomFunctionRuntime,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NamedCellStyle {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub builtin_id: Option<u32>,
    #[serde(default, skip_serializing_if = "Style::is_default")]
    pub style: Style,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SnapshotLimits {
    pub max_bytes: u64,
    pub max_populated_cells: usize,
}

impl Default for SnapshotLimits {
    fn default() -> Self {
        Self {
            max_bytes: 512 << 20,
            max_populated_cells: 8_000_000,
        }
    }
}

fn intern_into(
    arena: &mut Vec<Expr>,
    index: &mut BTreeMap<u64, Vec<u32>>,
    expr: Expr,
) -> FormulaHandle {
    let print = expr.fingerprint();
    if let Some(candidates) = index.get(&print) {
        for &i in candidates {
            if arena.get(i as usize) == Some(&expr) {
                return FormulaHandle(i);
            }
        }
    }
    let at = arena.len() as u32;
    arena.push(expr);
    index.entry(print).or_default().push(at);
    FormulaHandle(at)
}

fn rel_local_name(rel_type: &str) -> &str {
    rel_type.rsplit('/').next().unwrap_or(rel_type)
}

fn is_signature_rel(rel: &RetainedRel) -> bool {
    rel.rel_type
        .rsplit('/')
        .nth(1)
        .is_some_and(|segment| segment == "digital-signature")
}

fn resolve_part_path(source: &str, target: &str) -> String {
    if let Some(absolute) = target.strip_prefix('/') {
        return absolute.to_owned();
    }
    let dir = source.rsplit_once('/').map(|(d, _)| d).unwrap_or("");
    let mut parts: Vec<&str> = dir.split('/').filter(|p| !p.is_empty()).collect();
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

impl Workbook {
    pub fn new(workbook_id: Id) -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            workbook_id,
            strings: StringTable::new(),
            styles: StyleTable::new(),
            authors: AuthorTable::new(),
            formulas: Vec::new(),
            formula_index: BTreeMap::new(),
            defined_names: Vec::new(),
            sheets: Vec::new(),
            default_font_name: None,
            default_font_size_hp: None,
            theme_colors: Vec::new(),
            settings: WorkbookSettings::default(),
            properties: DocumentProperties::default(),
            volatile_now: 0.0,
            volatile_seed: 0,
            retained_parts: Vec::new(),
            retained_rels: Vec::new(),
            retained_refs: Vec::new(),
            cell_styles: Vec::new(),
            date1904: false,
            macros: MacroLibrary::default(),
            custom: CustomFunctionRuntime::default(),
        }
    }

    #[must_use]
    pub fn macro_project(&self) -> Option<&RetainedPart> {
        let target = self
            .retained_rels
            .iter()
            .filter(|rel| !rel.external && rel_local_name(&rel.rel_type) == "vbaProject")
            .map(|rel| resolve_part_path(&rel.source, &rel.target))
            .next()?;
        self.retained_parts
            .iter()
            .find(|part| part.path.eq_ignore_ascii_case(&target))
    }

    pub fn remove_macro_project(&mut self) -> Vec<RetainedPart> {
        let doomed: BTreeSet<String> = self
            .retained_rels
            .iter()
            .filter(|rel| !rel.external && rel_local_name(&rel.rel_type).starts_with("vbaProject"))
            .map(|rel| resolve_part_path(&rel.source, &rel.target))
            .collect();
        if doomed.is_empty() {
            return Vec::new();
        }
        self.retained_rels.retain(|rel| {
            let declared_by_a_survivor = !doomed.contains(&rel.source);
            let names_a_survivor =
                rel.external || !doomed.contains(&resolve_part_path(&rel.source, &rel.target));
            declared_by_a_survivor && names_a_survivor
        });
        let mut taken = Vec::new();
        let mut kept = Vec::with_capacity(self.retained_parts.len());
        for part in std::mem::take(&mut self.retained_parts) {
            if doomed.contains(&part.path) {
                taken.push(part);
            } else {
                kept.push(part);
            }
        }
        self.retained_parts = kept;
        taken
    }

    #[must_use]
    pub fn is_signed(&self) -> bool {
        self.retained_rels.iter().any(is_signature_rel)
    }

    pub fn remove_signature(&mut self) -> Vec<RetainedPart> {
        let doomed: BTreeSet<String> = self
            .retained_rels
            .iter()
            .filter(|rel| !rel.external && is_signature_rel(rel))
            .map(|rel| resolve_part_path(&rel.source, &rel.target))
            .collect();
        self.retained_rels.retain(|rel| {
            !is_signature_rel(rel)
                && !doomed.contains(&rel.source)
                && (rel.external || !doomed.contains(&resolve_part_path(&rel.source, &rel.target)))
        });
        let (taken, kept) = std::mem::take(&mut self.retained_parts)
            .into_iter()
            .partition(|part| doomed.contains(&part.path));
        self.retained_parts = kept;
        taken
    }

    #[must_use]
    pub fn theme_slot(&self, index: usize) -> &str {
        self.theme_colors
            .get(index)
            .filter(|c| !c.is_empty())
            .map_or_else(
                || STOCK_THEME_SLOTS.get(index).copied().unwrap_or("000000"),
                String::as_str,
            )
    }

    pub fn intern_rich_text(
        &mut self,
        runs: Vec<crate::sheets::model::style::TextRun>,
    ) -> StringId {
        self.strings.intern_rich(runs)
    }

    pub fn intern_string(&mut self, value: &str) -> StringId {
        self.strings.intern(value)
    }

    pub fn intern_style(&mut self, style: Style) -> StyleId {
        self.styles.intern(style)
    }

    pub fn store_formula_at(&mut self, expr: Expr, origin: Origin) -> FormulaHandle {
        self.store_formula(crate::sheets::formula::restore_at(&expr, ABSOLUTE, origin))
    }

    pub fn store_formula(&mut self, expr: Expr) -> FormulaHandle {
        intern_into(&mut self.formulas, &mut self.formula_index, expr)
    }

    #[cfg(test)]
    pub(crate) fn plant_collision(&mut self, print: u64, index: u32) {
        self.formula_index.entry(print).or_default().push(index);
    }

    pub(crate) fn reindex_formulas(&mut self) {
        self.formula_index.clear();
        for (i, expr) in self.formulas.iter().enumerate() {
            self.formula_index
                .entry(expr.fingerprint())
                .or_default()
                .push(i as u32);
        }
    }

    fn relativise_formulas(&mut self) {
        let (mut arena, mut index) = (Vec::new(), BTreeMap::new());
        let absolute = std::mem::take(&mut self.formulas);
        for sheet in &mut self.sheets {
            let addresses: Vec<CellRef> = sheet
                .cells
                .iter()
                .filter(|(_, c)| c.formula.is_some())
                .map(|(addr, _)| addr)
                .collect();
            for addr in addresses {
                let Some(cell) = sheet.cells.get(addr) else {
                    continue;
                };
                let Some(expr) = cell.formula.and_then(|h| absolute.get(h.0 as usize)) else {
                    continue;
                };
                let stored = crate::sheets::formula::restore_at(
                    expr,
                    ABSOLUTE,
                    Origin::at(addr.row, addr.col),
                );
                let handle = intern_into(&mut arena, &mut index, stored);
                let mut cell = cell.clone();
                cell.formula = Some(handle);
                sheet.cells.set(addr, cell);
            }
        }
        self.formulas = arena;
        self.formula_index = index;
    }

    pub fn formula(&self, handle: FormulaHandle) -> Option<&Expr> {
        self.formulas.get(handle.0 as usize)
    }

    pub(crate) fn validate_cell(&self, cell: &Cell) -> Result<(), ModelError> {
        if let CellValue::SharedString(id) | CellValue::InlineString(id) = cell.value
            && !self.strings.contains(id)
        {
            return Err(ModelError::Invariant("dangling string reference"));
        }
        if let Some(handle) = cell.formula
            && self.formula(handle).is_none()
        {
            return Err(ModelError::Invariant("dangling formula handle"));
        }
        if let Some(style) = cell.style
            && !self.styles.contains(style)
        {
            return Err(ModelError::Invariant("dangling style reference"));
        }
        Ok(())
    }

    pub fn validate(&self) -> Result<(), ModelError> {
        self.validate_shape()?;
        for sheet in &self.sheets {
            for (_, cell) in sheet.cells.iter() {
                self.validate_cell(cell)?;
            }
        }
        Ok(())
    }

    pub(crate) fn validate_shape(&self) -> Result<(), ModelError> {
        if self.schema_version != SCHEMA_VERSION {
            return Err(ModelError::Invariant("unsupported schema version"));
        }
        let mut seen = BTreeSet::new();
        for sheet in &self.sheets {
            if !seen.insert(sheet.id) {
                return Err(ModelError::Invariant("duplicate sheet id"));
            }
        }
        if self.macros.check().is_err() {
            return Err(ModelError::Invariant("macros over their bounds"));
        }
        Ok(())
    }

    pub fn to_snapshot(&self) -> Result<Vec<u8>, ModelError> {
        Ok(serde_json::to_vec(&self.absolute_view())?)
    }

    fn absolute_view(&self) -> Self {
        let mut out = self.clone();
        out.formulas.clear();
        out.formula_index.clear();
        for sheet in &mut out.sheets {
            let addresses: Vec<CellRef> = sheet
                .cells
                .iter()
                .filter(|(_, c)| c.formula.is_some())
                .map(|(addr, _)| addr)
                .collect();
            for addr in addresses {
                let Some(cell) = sheet.cells.get(addr) else {
                    continue;
                };
                let Some(expr) = cell.formula.and_then(|h| self.formula(h)) else {
                    continue;
                };
                let absolute = crate::sheets::formula::restore_at(
                    expr,
                    Origin::at(addr.row, addr.col),
                    ABSOLUTE,
                );
                let handle = intern_into(&mut out.formulas, &mut out.formula_index, absolute);
                let mut cell = cell.clone();
                cell.formula = Some(handle);
                sheet.cells.set(addr, cell);
            }
        }
        out
    }

    pub fn from_snapshot(bytes: &[u8]) -> Result<Self, ModelError> {
        Self::from_snapshot_with(bytes, SnapshotLimits::default())
    }

    pub fn from_snapshot_with(bytes: &[u8], limits: SnapshotLimits) -> Result<Self, ModelError> {
        let asked = bytes.len() as u64;
        if asked > limits.max_bytes {
            return Err(ModelError::SnapshotTooLarge {
                what: "bytes",
                limit: limits.max_bytes,
                asked,
            });
        }
        let mut workbook: Workbook = serde_json::from_slice(bytes)?;
        workbook.reindex_formulas();
        workbook.relativise_formulas();
        let cells: usize = workbook.sheets.iter().map(|s| s.cells.len()).sum();
        if cells > limits.max_populated_cells {
            return Err(ModelError::SnapshotTooLarge {
                what: "populated cells",
                limit: limits.max_populated_cells as u64,
                asked: cells as u64,
            });
        }
        workbook.validate()?;
        Ok(workbook)
    }
}
