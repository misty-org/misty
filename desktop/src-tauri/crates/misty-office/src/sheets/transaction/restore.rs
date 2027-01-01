use std::collections::{BTreeMap, BTreeSet};

use crate::sheets::model::{
    Cell, CellRef, CellValue, FormulaHandle, RetainedPart, RetainedRel, Sheet, SheetId, StringId,
    StyleId, Workbook,
};

use crate::sheets::transaction::{Operation, SheetFields, SheetMetadata};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unexpressed {
    pub sheet: Option<usize>,
    pub field: &'static str,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RestoreReport {
    pub op: Operation,
    pub cells_changed: usize,
    pub sheets_added: usize,
    pub sheets_removed: usize,
    pub unexpressed: Vec<Unexpressed>,
}

impl RestoreReport {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        matches!(&self.op, Operation::Batch(ops) if ops.is_empty())
    }
}

#[derive(Default)]
struct Interner {
    strings: BTreeMap<StringId, StringId>,
    styles: BTreeMap<StyleId, StyleId>,
    formulas: BTreeMap<FormulaHandle, FormulaHandle>,
}

impl Interner {
    fn string(&mut self, live: &mut Workbook, from: &Workbook, id: StringId) -> StringId {
        if let Some(&mine) = self.strings.get(&id) {
            return mine;
        }
        let mine = match from.strings.runs(id) {
            Some(runs) => live.intern_rich_text(runs.to_vec()),
            None => live.intern_string(from.strings.get(id).unwrap_or_default()),
        };
        self.strings.insert(id, mine);
        mine
    }

    fn style(&mut self, live: &mut Workbook, from: &Workbook, id: StyleId) -> Option<StyleId> {
        if let Some(&mine) = self.styles.get(&id) {
            return Some(mine);
        }
        let style = from.styles.get(id)?.clone();
        let mine = live.intern_style(style);
        self.styles.insert(id, mine);
        Some(mine)
    }

    fn formula(
        &mut self,
        live: &mut Workbook,
        from: &Workbook,
        handle: FormulaHandle,
    ) -> Option<FormulaHandle> {
        if let Some(&mine) = self.formulas.get(&handle) {
            return Some(mine);
        }
        let expr = from.formula(handle)?.clone();
        let mine = live.store_formula(expr);
        self.formulas.insert(handle, mine);
        Some(mine)
    }

    fn cell(&mut self, live: &mut Workbook, from: &Workbook, cell: &Cell) -> Cell {
        Cell {
            value: match &cell.value {
                CellValue::SharedString(id) => {
                    CellValue::SharedString(self.string(live, from, *id))
                }
                CellValue::InlineString(id) => {
                    CellValue::InlineString(self.string(live, from, *id))
                }
                other => (*other).clone(),
            },
            style: cell.style.and_then(|id| self.style(live, from, id)),
            formula: cell.formula.and_then(|h| self.formula(live, from, h)),
            flags: cell.flags,
        }
    }
}

fn same_value(live: &Workbook, mine: &CellValue, from: &Workbook, theirs: &CellValue) -> bool {
    match (mine, theirs) {
        (CellValue::Number(a), CellValue::Number(b)) => a.to_bits() == b.to_bits(),
        (CellValue::SharedString(a), CellValue::SharedString(b))
        | (CellValue::InlineString(a), CellValue::InlineString(b)) => {
            live.strings.get(*a) == from.strings.get(*b)
                && live.strings.runs(*a) == from.strings.runs(*b)
        }
        _ => mine == theirs,
    }
}

fn same_cell(live: &Workbook, mine: &Cell, from: &Workbook, theirs: &Cell) -> bool {
    if mine.flags != theirs.flags {
        return false;
    }
    if !same_value(live, &mine.value, from, &theirs.value) {
        return false;
    }
    let style = match (mine.style, theirs.style) {
        (None, None) => true,
        (Some(a), Some(b)) => live.styles.get(a) == from.styles.get(b),
        _ => false,
    };
    if !style {
        return false;
    }
    match (mine.formula, theirs.formula) {
        (None, None) => true,
        (Some(a), Some(b)) => live.formula(a) == from.formula(b),
        _ => false,
    }
}

fn unexpressed_sheet_fields(
    index: usize,
    mine: &Sheet,
    theirs: &Sheet,
    out: &mut Vec<Unexpressed>,
) {
    let mut note = |field| {
        out.push(Unexpressed {
            sheet: Some(index),
            field,
        });
    };
    if mine.attribution != theirs.attribution {
        note("attribution");
    }
    if mine.outline != theirs.outline {
        note("outline");
    }
    if mine.images != theirs.images {
        note("images");
    }
    if mine.format_pr != theirs.format_pr {
        note("format_pr");
    }
    if mine.carried != theirs.carried {
        note("carried");
    }
    if mine.ext_lst != theirs.ext_lst {
        note("ext_lst");
    }
    if mine.retained_refs != theirs.retained_refs {
        note("retained_refs");
    }
}

fn unexpressed_workbook_fields(
    mine: &Workbook,
    theirs: &Workbook,
    carried: &BTreeSet<String>,
    out: &mut Vec<Unexpressed>,
) {
    let mut note = |field| {
        out.push(Unexpressed { sheet: None, field });
    };
    if mine.default_font_name != theirs.default_font_name
        || mine.default_font_size_hp != theirs.default_font_size_hp
    {
        note("default_font");
    }
    if mine.theme_colors != theirs.theme_colors {
        note("theme_colors");
    }
    if mine.settings != theirs.settings {
        note("settings");
    }
    if mine.properties != theirs.properties {
        note("properties");
    }
    if mine.cell_styles != theirs.cell_styles {
        note("cell_styles");
    }
    if mine.date1904 != theirs.date1904 {
        note("date1904");
    }
    let here: BTreeSet<&str> = mine
        .retained_parts
        .iter()
        .map(|p| p.path.as_str())
        .collect();
    let there: BTreeSet<&str> = theirs
        .retained_parts
        .iter()
        .map(|p| p.path.as_str())
        .collect();
    let unrecovered = there.difference(&here).any(|path| !carried.contains(*path));
    let unremoved = here.difference(&there).next().is_some();
    if unrecovered || unremoved {
        note("retained_parts");
    }
    if mine.retained_refs != theirs.retained_refs {
        note("retained_refs");
    }
}

fn retained_for_charts(
    live: &Workbook,
    from: &Workbook,
    sheet: &Sheet,
) -> crate::sheets::transaction::RetainedBytes {
    let missing: BTreeSet<&str> = sheet
        .charts
        .iter()
        .filter_map(|c| c.part.as_deref())
        .filter(|path| !live.retained_parts.iter().any(|p| p.path == *path))
        .collect();
    if missing.is_empty() {
        return crate::sheets::transaction::RetainedBytes::default();
    }
    let files: BTreeSet<&str> = missing
        .iter()
        .map(|p| p.rsplit('/').next().unwrap_or(p))
        .collect();
    let parts: Vec<RetainedPart> = from
        .retained_parts
        .iter()
        .filter(|p| missing.contains(p.path.as_str()))
        .cloned()
        .collect();
    let rels: Vec<RetainedRel> = from
        .retained_rels
        .iter()
        .filter(|r| {
            r.target
                .rsplit('/')
                .next()
                .is_some_and(|file| files.contains(file))
        })
        .cloned()
        .collect();
    crate::sheets::transaction::RetainedBytes { parts, rels }
}

#[must_use]
pub fn plan(live: &mut Workbook, snapshot: &Workbook) -> RestoreReport {
    let mut ops = Vec::new();
    let mut interner = Interner::default();
    let mut cells_changed = 0usize;
    let mut sheets_added = 0usize;
    let mut sheets_removed = 0usize;
    let mut unexpressed = Vec::new();
    let mut carried: BTreeSet<String> = BTreeSet::new();

    let target_ids: Vec<SheetId> = snapshot.sheets.iter().map(|s| s.id).collect();
    let wanted: BTreeSet<SheetId> = target_ids.iter().copied().collect();

    let mut order: Vec<SheetId> = live.sheets.iter().map(|s| s.id).collect();

    for index in (0..order.len()).rev() {
        if !wanted.contains(&order[index]) {
            ops.push(Operation::RemoveSheet { index });
            order.remove(index);
            sheets_removed += 1;
        }
    }

    let mut inserted: BTreeSet<SheetId> = BTreeSet::new();
    for (position, id) in target_ids.iter().enumerate() {
        if order.contains(id) {
            continue;
        }
        let source = &snapshot.sheets[position];
        let mut sheet = source.clone();
        let addresses: Vec<CellRef> = source.cells.iter().map(|(at, _)| at).collect();
        for at in addresses {
            let Some(cell) = source.cells.get(at) else {
                continue;
            };
            let localised = interner.cell(live, snapshot, cell);
            sheet.cells.set(at, localised);
            cells_changed += 1;
        }
        let index = position.min(order.len());
        ops.push(Operation::InsertSheet {
            index,
            sheet: Box::new(sheet),
        });
        order.insert(index, *id);
        inserted.insert(*id);
        sheets_added += 1;
    }

    for (position, want) in target_ids.iter().enumerate() {
        let Some(from) = order.iter().position(|id| id == want) else {
            continue;
        };
        if from != position {
            ops.push(Operation::MoveSheet { from, to: position });
            let id = order.remove(from);
            order.insert(position, id);
        }
    }

    for (index, id) in order.iter().enumerate() {
        if inserted.contains(id) {
            continue;
        }
        let Some(theirs) = snapshot.sheets.iter().find(|s| s.id == *id) else {
            continue;
        };
        let Some(mine) = live.sheets.iter().find(|s| s.id == *id) else {
            continue;
        };
        let mine = mine.clone();

        if mine.name != theirs.name {
            ops.push(Operation::RenameSheet {
                index,
                name: theirs.name.clone(),
            });
        }
        if mine.tab_color != theirs.tab_color {
            ops.push(Operation::SetTabColor {
                sheet: index,
                color: theirs.tab_color.clone(),
            });
        }

        let mut addresses: BTreeSet<CellRef> = theirs.cells.iter().map(|(at, _)| at).collect();
        addresses.extend(mine.cells.iter().map(|(at, _)| at));
        for at in addresses {
            let want = theirs.cells.get(at);
            let have = mine.cells.get(at);
            match (have, want) {
                (Some(a), Some(b)) if same_cell(live, a, snapshot, b) => {}
                (None, None) => {}
                (_, Some(b)) => {
                    let cell = interner.cell(live, snapshot, b);
                    ops.push(Operation::SetCell {
                        sheet: index,
                        at,
                        cell: Some(cell),
                    });
                    cells_changed += 1;
                }
                (Some(_), None) => {
                    ops.push(Operation::SetCell {
                        sheet: index,
                        at,
                        cell: None,
                    });
                    cells_changed += 1;
                }
            }
        }

        let data = SheetMetadata::capture(theirs);
        let changed = data.diff(&SheetMetadata::capture(&mine));
        if !changed.is_empty() {
            let restore = retained_for_charts(live, snapshot, theirs);
            carried.extend(restore.parts.iter().map(|part| part.path.clone()));
            ops.push(Operation::SetSheetMetadata {
                sheet: index,
                data: Box::new(data),
                changed: SheetFields::ALL.intersection(changed),
                restore,
            });
        }

        unexpressed_sheet_fields(index, &mine, theirs, &mut unexpressed);
    }

    if live.defined_names != snapshot.defined_names {
        ops.push(Operation::SetDefinedNames(snapshot.defined_names.clone()));
    }
    if live.macros != snapshot.macros {
        ops.push(Operation::SetMacros(snapshot.macros.clone()));
    }
    unexpressed_workbook_fields(live, snapshot, &carried, &mut unexpressed);

    RestoreReport {
        op: Operation::Batch(ops),
        cells_changed,
        sheets_added,
        sheets_removed,
        unexpressed,
    }
}
