//! Steps for a spreadsheet. The engine takes much without a word that isn't there or isn't right, such as a table's ID
//! or a color, so each step is looked at here before it gets there.

use misty_office::sheets;
use misty_office::sheets::address::{parse_cell_address, parse_col_spec, parse_range_with_sheet};
use serde_json::{json, Map, Value};

use super::fields::{as_words, color, must_be, one_of, whole_number, Op, Wrong};
use super::{Done, Engine};

const MAX_ROWS: u32 = 1_048_576;
const MAX_COLS: u32 = 16_384;
/// The most cells a step may go through one by one.
const MOST_CELLS: u64 = 200_000;
const CHART_KINDS: [&str; 7] = [
    "column", "bar", "line", "area", "pie", "doughnut", "scatter",
];

/// Cells of a sheet, from 0 and with the last ones in it.
#[derive(Clone, Copy, PartialEq)]
struct Area {
    r1: u32,
    c1: u32,
    r2: u32,
    c2: u32,
}

impl Area {
    fn rows(self) -> usize {
        (self.r2 - self.r1 + 1) as usize
    }

    fn cols(self) -> usize {
        (self.c2 - self.c1 + 1) as usize
    }

    fn touches(self, other: Self) -> bool {
        self.r1 <= other.r2 && other.r1 <= self.r2 && self.c1 <= other.c2 && other.c1 <= self.c2
    }

    /// Where the engine says a table or a filter is.
    fn of(value: &Value) -> Option<Self> {
        let part = |key: &str| value[key].as_u64().and_then(|n| u32::try_from(n).ok());
        Some(Self {
            r1: part("r1")?,
            c1: part("c1")?,
            r2: part("r2")?,
            c2: part("c2")?,
        })
    }

    fn payload(self, tab: usize) -> Value {
        json!({ "sheet": tab, "r1": self.r1, "c1": self.c1, "r2": self.r2, "c2": self.c2 })
    }
}

/// What a field of `style`, `rule` or `validation` may be.
#[derive(Clone, Copy)]
enum Kind {
    Flag,
    Number,
    Words,
    Color,
    Colors,
    Texts,
    One(&'static [&'static str]),
}

const STYLE: &[(&str, Kind)] = &[
    ("bold", Kind::Flag),
    ("italic", Kind::Flag),
    ("underline", Kind::Flag),
    ("strike", Kind::Flag),
    ("wrap", Kind::Flag),
    ("locked", Kind::Flag),
    ("formulaHidden", Kind::Flag),
    ("clearStyle", Kind::Flag),
    ("fontName", Kind::Words),
    ("fontSize", Kind::Number),
    ("fontColor", Kind::Color),
    ("fillColor", Kind::Color),
    (
        "align",
        Kind::One(&["left", "center", "right", "justify", "fill", "general"]),
    ),
    ("valign", Kind::One(&["top", "center", "bottom", "justify"])),
    ("numberFormat", Kind::Words),
    (
        "border",
        Kind::One(&[
            "none", "all", "outer", "inner", "top", "bottom", "left", "right",
        ]),
    ),
    (
        "borderStyle",
        Kind::One(&[
            "thin", "medium", "thick", "dashed", "dotted", "double", "hair",
        ]),
    ),
    ("borderColor", Kind::Color),
    ("rotation", Kind::Number),
    ("indent", Kind::Number),
    ("decimalsDelta", Kind::Number),
];

const RULE: &[(&str, Kind)] = &[
    (
        "ruleType",
        Kind::One(&[
            "greaterThan",
            "lessThan",
            "equalTo",
            "notEqualTo",
            "greaterThanOrEqual",
            "lessThanOrEqual",
            "between",
            "notBetween",
            "textContains",
            "top10",
            "aboveAverage",
            "duplicateValues",
            "dataBar",
            "colorScale",
            "expression",
        ]),
    ),
    ("value1", Kind::Number),
    ("value2", Kind::Number),
    ("text", Kind::Words),
    ("rank", Kind::Number),
    ("bottom", Kind::Flag),
    ("percent", Kind::Flag),
    ("below", Kind::Flag),
    ("unique", Kind::Flag),
    ("fill", Kind::Color),
    ("fontColor", Kind::Color),
    ("bold", Kind::Flag),
    ("stopIfTrue", Kind::Flag),
    ("barColor", Kind::Color),
    ("colors", Kind::Colors),
];

const VALIDATION: &[(&str, Kind)] = &[
    (
        "kind",
        Kind::One(&[
            "list",
            "whole",
            "decimal",
            "date",
            "time",
            "textLength",
            "custom",
        ]),
    ),
    ("values", Kind::Texts),
    (
        "operator",
        Kind::One(&[
            "between",
            "notBetween",
            "equal",
            "notEqual",
            "greaterThan",
            "lessThan",
            "greaterThanOrEqual",
            "lessThanOrEqual",
        ]),
    ),
    ("formula1", Kind::Words),
    ("formula2", Kind::Words),
    ("allowBlank", Kind::Flag),
    ("hideDropdown", Kind::Flag),
    ("errorStyle", Kind::One(&["stop", "warning", "information"])),
    ("errorTitle", Kind::Words),
    ("errorText", Kind::Words),
    ("promptTitle", Kind::Words),
    ("promptText", Kind::Words),
];

/// The fields inside `style`, `rule` or `validation`, each as the engine takes it.
fn inside(op: &Op, key: &str, known: &[(&str, Kind)]) -> Result<Map<String, Value>, Wrong> {
    let fields = op.object(key)?.ok_or_else(|| op.missing(key))?;
    let mut out = Map::new();
    for (name, value) in fields {
        let at = format!("{key}.{name}");
        let Some((_, kind)) = known.iter().find(|(known, _)| known == name) else {
            let names: Vec<&str> = known.iter().map(|(name, _)| *name).collect();
            return Err(Wrong::Shape(format!(
                "`{key}` has no `{name}`. It has: {}.",
                names.join(", ")
            )));
        };
        if value.is_null() {
            continue;
        }
        let checked = match (kind, value) {
            (Kind::Flag, Value::Bool(_)) | (Kind::Number, Value::Number(_)) => value.clone(),
            (Kind::Flag, _) => return Err(must_be(&at, "true or false", value)),
            (Kind::Number, _) => return Err(must_be(&at, "a number", value)),
            (Kind::Words, _) => match as_words(value) {
                Some(text) => json!(text),
                None => return Err(must_be(&at, "text", value)),
            },
            (Kind::Color, Value::String(text)) => json!(color(&at, text)?),
            (Kind::One(allowed), Value::String(text)) => json!(one_of(&at, text, allowed)?),
            (Kind::Color | Kind::One(_), _) => return Err(must_be(&at, "text", value)),
            (Kind::Texts, _) => json!(texts(&at, value)?),
            (Kind::Colors, _) => {
                let colors: Result<Vec<String>, Wrong> = texts(&at, value)?
                    .iter()
                    .map(|text| color(&at, text))
                    .collect();
                json!(colors?)
            }
        };
        out.insert(name.clone(), checked);
    }
    if out.is_empty() {
        return Err(Wrong::Shape(format!("`{key}` is empty.")));
    }
    Ok(out)
}

fn texts(key: &str, value: &Value) -> Result<Vec<String>, Wrong> {
    let wrong = || must_be(key, "a list of texts", value);
    let list = value.as_array().ok_or_else(wrong)?;
    let texts: Option<Vec<String>> = list.iter().map(as_words).collect();
    texts.ok_or_else(|| Wrong::Shape(format!("`{key}` has to be a list of texts.")))
}

/// A cell's new content, as someone would type it.
fn typed(at: &str, value: &Value) -> Result<String, Wrong> {
    match value {
        Value::Bool(true) => Ok("TRUE".to_owned()),
        Value::Bool(false) => Ok("FALSE".to_owned()),
        _ => as_words(value).ok_or_else(|| {
            Wrong::Shape(format!(
                "{at} has to be a number, text, true, false or null, not a list or an object."
            ))
        }),
    }
}

/// Excel takes 1 to 31 characters and none of these.
fn sheet_title<'a>(key: &str, title: &'a str) -> Result<&'a str, Wrong> {
    let title = title.trim();
    let bad = title.contains(['\\', '/', '?', '*', '[', ']', ':'])
        || title.starts_with('\'')
        || title.ends_with('\'');
    if title.is_empty() || title.chars().count() > 31 || bad {
        return Err(Wrong::Shape(format!(
            "`{key}` has to be 1 to 31 characters, without \\ / ? * [ ] : and without ' at either end."
        )));
    }
    Ok(title)
}

pub(super) struct Editor {
    session: String,
    /// The workbook as the engine last showed it, with the cells and objects of the active sheet.
    seen: Value,
}

impl Editor {
    pub fn new(session: &str) -> Self {
        Self {
            session: session.to_owned(),
            seen: Value::Null,
        }
    }

    fn act(&mut self, action: &str, payload: Value) -> Result<Value, String> {
        let mut result = sheets::action(self.session.clone(), action.to_owned(), payload)?;
        self.seen = result["snapshot"].take();
        Ok(result)
    }

    fn see(&mut self) -> Result<&Value, String> {
        if self.seen.is_null() {
            self.seen = sheets::snapshot(self.session.clone())?;
        }
        Ok(&self.seen)
    }

    fn names(&mut self) -> Result<Vec<String>, String> {
        let sheets = self.see()?["sheets"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        Ok(sheets
            .iter()
            .map(|sheet| sheet["name"].as_str().unwrap_or_default().to_owned())
            .collect())
    }

    fn active(&mut self) -> Result<usize, String> {
        Ok(self.see()?["activeSheet"].as_u64().unwrap_or(0) as usize)
    }

    /// What is on a sheet, which the engine only shows of the active one.
    fn view(&mut self, tab: usize) -> Result<Value, String> {
        let active = self.active()?;
        if tab == active {
            return Ok(self.seen.clone());
        }
        self.act("setActiveSheet", json!({ "sheet": tab }))?;
        let view = self.seen.clone();
        self.act("setActiveSheet", json!({ "sheet": active }))?;
        Ok(view)
    }

    fn tab_named(&mut self, key: &str, name: &str) -> Result<usize, Wrong> {
        let names = self.names()?;
        let wanted = name.trim();
        names
            .iter()
            .position(|name| name == wanted)
            .or_else(|| {
                names
                    .iter()
                    .position(|name| name.to_lowercase() == wanted.to_lowercase())
            })
            .ok_or_else(|| {
                Wrong::Failed(format!(
                    "there is no sheet `{wanted}` for `{key}`. There are: {}.",
                    names.join(", ")
                ))
            })
    }

    /// The sheet a step names, if it names one.
    fn named_tab(&mut self, op: &Op) -> Result<Option<usize>, Wrong> {
        for key in ["tab", "sheet", "sheetName"] {
            let Some(value) = op.get(key) else { continue };
            if let Some(name) = value.as_str() {
                return self.tab_named(key, name).map(Some);
            }
            let count = self.names()?.len();
            let index = whole_number(value)
                .ok_or_else(|| must_be(key, "a sheet's name or its index from 0", value))?;
            if index as usize >= count {
                return Err(Wrong::Failed(format!(
                    "there is no sheet {index}. There are {count}, counted from 0."
                )));
            }
            return Ok(Some(index as usize));
        }
        Ok(None)
    }

    fn tab(&mut self, op: &Op) -> Result<usize, Wrong> {
        match self.named_tab(op)? {
            Some(tab) => Ok(tab),
            None => Ok(self.active()?),
        }
    }

    /// A step on a whole sheet says which one, so that it never hits another.
    fn need_tab(&mut self, op: &Op) -> Result<usize, Wrong> {
        self.named_tab(op)?.ok_or_else(|| op.missing("tab"))
    }

    /// A range and the sheet it is on, which may stand in front of it, as in Sheet2!A1:B4.
    fn area(&mut self, op: &Op, key: &str) -> Result<(usize, Area), Wrong> {
        let text = op.need_words(key)?;
        let (sheet, r1, c1, r2, c2) = parse_range_with_sheet(text).map_err(|why| {
            Wrong::Shape(format!("{} `{key}` is a range like A1:C9.", why.trim()))
        })?;
        let area = Area { r1, c1, r2, c2 };
        let named = self.named_tab(op)?;
        let tab = match sheet {
            Some(name) => self.tab_named(key, &name)?,
            None => named.map_or_else(|| self.active(), Ok)?,
        };
        if named.is_some_and(|named| named != tab) {
            return Err(Wrong::Shape(format!(
                "`{key}` is on another sheet than `tab`."
            )));
        }
        Ok((tab, area))
    }

    /// A range for a step that goes through its cells one by one.
    fn small_area(&mut self, op: &Op, key: &str) -> Result<(usize, Area), Wrong> {
        let (tab, area) = self.area(op, key)?;
        let cells = area.rows() as u64 * area.cols() as u64;
        if cells > MOST_CELLS {
            return Err(Wrong::Failed(format!(
                "`{key}` has {cells} cells. The most for one step is {MOST_CELLS}."
            )));
        }
        Ok((tab, area))
    }

    fn cell(&mut self, op: &Op, key: &str) -> Result<(usize, u32, u32), Wrong> {
        let (tab, area) = self.area(op, key)?;
        if area.rows() * area.cols() != 1 {
            return Err(Wrong::Shape(format!(
                "`{key}` has to be one cell, like B3."
            )));
        }
        Ok((tab, area.r1, area.c1))
    }

    fn set_cells(&mut self, op: &Op, done: &mut Done) -> Result<(), Wrong> {
        let mut edits = Vec::new();
        let tab = if let Some(cells) = op.object("cells")? {
            for (address, value) in cells {
                let at = parse_cell_address(address)
                    .map_err(|why| Wrong::Shape(format!("{why} `cells` is like {{\"B3\": 5}}.")))?;
                let input = typed(&format!("`cells.{address}`"), value)?;
                edits.push(json!({ "row": at.row, "col": at.col, "input": input }));
            }
            self.tab(op)?
        } else {
            let rows = op.list("rows")?.ok_or_else(|| {
                Wrong::Shape("It needs `cells`, or `range` and `rows`.".to_owned())
            })?;
            let (tab, area) = self.area(op, "range")?;
            let mut widest = 0;
            for (r, row) in rows.iter().enumerate() {
                let row = row.as_array().ok_or_else(|| {
                    Wrong::Shape(
                        "`rows` has to be a list of rows, each a list of values.".to_owned(),
                    )
                })?;
                widest = widest.max(row.len());
                for (c, value) in row.iter().enumerate() {
                    let (row, col) = (area.r1 as usize + r, area.c1 as usize + c);
                    let input = typed(&format!("`rows[{r}][{c}]`"), value)?;
                    edits.push(json!({ "row": row, "col": col, "input": input }));
                }
            }
            // One cell is where the rows start, and a bigger range has to be the size of them.
            let one = area.rows() * area.cols() == 1;
            if !one && (rows.len(), widest) != (area.rows(), area.cols()) {
                return Err(Wrong::Shape(format!(
                    "`range` is {} rows by {} columns, and `rows` is {} by {widest}. Give only the first cell, or a range of the same size.",
                    area.rows(),
                    area.cols(),
                    rows.len()
                )));
            }
            tab
        };
        if edits.is_empty() {
            return Err(Wrong::Shape("There are no cells to set.".to_owned()));
        }
        let result = self.act("setCells", json!({ "sheet": tab, "edits": edits }))?;
        done.add(&result);
        self.formulas_landed(tab, &edits)
    }

    /// The engine keeps a formula it can't read as text, and nobody would see that something is wrong with it.
    fn formulas_landed(&mut self, tab: usize, edits: &[Value]) -> Result<(), Wrong> {
        let is_formula = |edit: &&Value| {
            let input = edit["input"].as_str().unwrap_or_default();
            input.starts_with('=') && input.len() > 1
        };
        if !edits.iter().any(|edit| is_formula(&edit)) {
            return Ok(());
        }
        let view = self.view(tab)?;
        for edit in edits.iter().filter(is_formula) {
            let key = format!("{}:{}", edit["row"], edit["col"]);
            if view["cells"][&key]["isFormula"] != json!(true) {
                return Err(Wrong::Shape(format!(
                    "{} can't be read as a formula. Put ' in front to keep it as text.",
                    edit["input"]
                )));
            }
        }
        Ok(())
    }

    fn copy(&mut self, op: &Op, done: &mut Done) -> Result<(), Wrong> {
        let (from_tab, from) = self.small_area(op, "from")?;
        let text = op.need_words("to")?;
        let (sheet, row, col, ..) = parse_range_with_sheet(text)
            .map_err(|why| Wrong::Shape(format!("{why} `to` is its first cell, like E1.")))?;
        let to_tab = match sheet {
            Some(name) => self.tab_named("to", &name)?,
            None => from_tab,
        };
        let fits = row as usize + from.rows() <= MAX_ROWS as usize
            && col as usize + from.cols() <= MAX_COLS as usize;
        if !fits {
            return Err(Wrong::Failed("it doesn't fit there.".to_owned()));
        }
        self.act("copyRange", from.payload(from_tab))?;
        let to = json!({ "sheet": to_tab, "startRow": row, "startCol": col, "mode": "all" });
        let result = self.act("pasteSpecial", to)?;
        done.add(&result);
        Ok(())
    }

    fn replace(&mut self, op: &Op, done: &mut Done) -> Result<(), Wrong> {
        let find = op.need_words("find")?;
        let with = op.need_text("replace")?;
        let all = op.flag("all")?.unwrap_or(true);
        let tab = self.tab(op)?;
        // The exact words first, and with any case when they aren't there.
        for exact in [true, false] {
            let result = self.act(
                "replace",
                json!({ "sheet": tab, "query": find, "replacement": with, "all": all, "matchCase": exact }),
            )?;
            if result["count"].as_u64().unwrap_or(0) > 0 {
                done.add(&result);
                return Ok(());
            }
        }
        Err(Wrong::Failed(format!("`{find}` isn't on that sheet.")))
    }

    /// Where rows or columns go in or out: a number from 0, or an address.
    fn line(&self, op: &Op, key: &str, row: bool) -> Result<u32, Wrong> {
        let value = op.get(key).ok_or_else(|| op.missing(key))?;
        let what = if row {
            "a row from 0, or an address like A5"
        } else {
            "a column from 0, or its letter"
        };
        let line = match value.as_str() {
            Some(text) => match parse_cell_address(text) {
                Ok(cell) if row => Some(cell.row),
                Ok(cell) => Some(cell.col),
                Err(_) if row => None,
                Err(_) => parse_col_spec(value).ok(),
            },
            None => whole_number(value),
        };
        let limit = if row { MAX_ROWS } else { MAX_COLS };
        line.filter(|line| *line < limit)
            .ok_or_else(|| Wrong::Shape(format!("`{key}` has to be {what}, not {value}.")))
    }

    fn lines(&mut self, op: &Op, action: &str, row: bool, done: &mut Done) -> Result<(), Wrong> {
        let at = self.line(op, "at", row)?;
        let count = op.whole("count")?.unwrap_or(1);
        let limit = if row { MAX_ROWS } else { MAX_COLS };
        if count == 0 || at + count > limit {
            return Err(Wrong::Shape(
                "`count` has to be 1 or more, and fit.".to_owned(),
            ));
        }
        let tab = self.tab(op)?;
        let result = self.act(action, json!({ "sheet": tab, "at": at, "count": count }))?;
        done.add(&result);
        Ok(())
    }

    /// A title no other sheet has.
    fn free_title(&mut self, title: &str, except: Option<usize>) -> Result<(), Wrong> {
        let taken = self.names()?.iter().enumerate().any(|(index, name)| {
            Some(index) != except && name.to_lowercase() == title.to_lowercase()
        });
        if taken {
            return Err(Wrong::Failed(format!(
                "there is already a sheet `{title}`."
            )));
        }
        Ok(())
    }

    fn made_active(&mut self, done: &mut Done) -> Result<(), String> {
        let (active, names) = (self.active()?, self.names()?);
        done.made.push(json!({ "tab": names.get(active) }));
        Ok(())
    }

    fn sheet(&mut self, op: &Op, done: &mut Done) -> Result<(), Wrong> {
        let result = match op.name() {
            "sheet_add" => {
                let title = op
                    .text("title")?
                    .map(|title| sheet_title("title", title))
                    .transpose()?;
                if let Some(title) = title {
                    self.free_title(title, None)?;
                }
                self.act("addSheet", json!({ "name": title }))?
            }
            "sheet_rename" => {
                let tab = self.need_tab(op)?;
                let title = sheet_title("title", op.need_words("title")?)?;
                self.free_title(title, Some(tab))?;
                self.act("renameSheet", json!({ "index": tab, "name": title }))?
            }
            "sheet_delete" => {
                let tab = self.need_tab(op)?;
                let active = self.active()?;
                let result = self.act("deleteSheet", json!({ "index": tab }))?;
                // The active sheet stays the same one when another goes.
                if tab < active {
                    self.act("setActiveSheet", json!({ "sheet": active - 1 }))?;
                }
                result
            }
            "sheet_duplicate" => {
                let tab = self.need_tab(op)?;
                self.act("duplicateSheet", json!({ "index": tab }))?
            }
            _ => {
                let tab = self.need_tab(op)?;
                let to = op.whole("toIndex")?.ok_or_else(|| op.missing("toIndex"))? as usize;
                let count = self.names()?.len();
                if to >= count {
                    return Err(Wrong::Failed(format!(
                        "`toIndex` is 0 to {} here.",
                        count - 1
                    )));
                }
                self.act("moveSheet", json!({ "from": tab, "to": to }))?
            }
        };
        done.add(&result);
        match op.name() {
            "sheet_add" | "sheet_duplicate" => self.made_active(done)?,
            "sheet_rename" | "sheet_delete" => {
                let names = self.names()?;
                let to = op.text("title")?.map(str::trim);
                done.made.retain_mut(|made| {
                    let Some(tab) = made["tab"].as_str().map(str::to_owned) else {
                        return true;
                    };
                    let there = names.contains(&tab);
                    if let (false, Some(to)) = (there, to) {
                        made["tab"] = json!(to);
                    }
                    there || to.is_some()
                });
            }
            _ => {}
        }
        Ok(())
    }

    fn resize(&mut self, op: &Op, done: &mut Done) -> Result<(), Wrong> {
        let is_row = op.get("row").is_some();
        if is_row == op.get("col").is_some() {
            return Err(Wrong::Shape(
                "It needs `row` or `col`, and not both.".to_owned(),
            ));
        }
        let key = if is_row { "row" } else { "col" };
        let at = self.line(op, key, is_row)?;
        let size = op.number("size")?;
        let auto = op.flag("autoFit")?.unwrap_or(size.is_none());
        let tab = self.tab(op)?;
        let (action, size_key) = match (auto, is_row) {
            (true, true) => ("autoFitRow", ""),
            (true, false) => ("autoFitCol", ""),
            (false, true) => ("setRowHeight", "heightPx"),
            (false, false) => ("setColWidth", "widthPx"),
        };
        let mut payload = json!({ "sheet": tab, key: at });
        if !auto {
            let size = size
                .filter(|size| *size > 0.0)
                .ok_or_else(|| Wrong::Shape("`size` has to be a number of pixels.".to_owned()))?;
            payload[size_key] = json!(size);
        }
        let result = self.act(action, payload)?;
        done.add(&result);
        Ok(())
    }

    fn sort(&mut self, op: &Op, done: &mut Done) -> Result<(), Wrong> {
        let (tab, area) = self.small_area(op, "range")?;
        let col = match op.get("col") {
            Some(_) => self.line(op, "col", false)?,
            None => area.c1,
        };
        if !(area.c1..=area.c2).contains(&col) {
            return Err(Wrong::Shape(
                "`col` has to be a column of `range`.".to_owned(),
            ));
        }
        let mut payload = area.payload(tab);
        payload["col"] = json!(col);
        payload["ascending"] = json!(op.flag("ascending")?.unwrap_or(true));
        payload["hasHeaders"] = json!(op.flag("hasHeader")?.unwrap_or(true));
        let result = self.act("sortRange", payload)?;
        done.add(&result);
        Ok(())
    }

    fn filter(&mut self, op: &Op, done: &mut Done) -> Result<(), Wrong> {
        let area = match op.get("range") {
            Some(_) => Some(self.area(op, "range")?),
            None => None,
        };
        let tab = match area {
            Some((tab, _)) => tab,
            None => self.tab(op)?,
        };
        let now = Area::of(&self.view(tab)?["autoFilter"]);
        // The engine has one switch for on and off, and it turns the old one off first.
        let switch = |this: &mut Self, done: &mut Done, area: Area| {
            let result = this.act("toggleAutoFilter", area.payload(tab))?;
            done.add(&result);
            Ok::<(), String>(())
        };
        if op.flag("clear")?.unwrap_or(false) {
            let now =
                now.ok_or_else(|| Wrong::Failed("there is no filter on that sheet.".to_owned()))?;
            self.act("clearAllFilters", json!({ "sheet": tab }))?;
            return Ok(switch(self, done, now)?);
        }
        match (area, now) {
            (Some((_, area)), now) if now != Some(area) => {
                if let Some(now) = now {
                    switch(self, done, now)?;
                }
                switch(self, done, area)?;
            }
            (None, None) => return Err(op.missing("range")),
            _ => {}
        }
        if op.get("col").is_none() {
            return Ok(());
        }
        let col = self.line(op, "col", false)?;
        let values = op.get("values").ok_or_else(|| op.missing("values"))?;
        let values = texts("values", values)?;
        let result = self.act(
            "setFilterColumn",
            json!({ "sheet": tab, "col": col, "values": values }),
        )?;
        done.add(&result);
        Ok(())
    }

    fn table_create(&mut self, op: &Op, done: &mut Done) -> Result<(), Wrong> {
        let (tab, area) = self.area(op, "range")?;
        let name = op
            .text("name")?
            .map(|name| defined_name("name", name))
            .transpose()?;
        let tables = self.view(tab)?["tables"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        if tables
            .iter()
            .filter_map(Area::of)
            .any(|table| table.touches(area))
        {
            return Err(Wrong::Failed("there is already a table there.".to_owned()));
        }
        let mut payload = area.payload(tab);
        payload["name"] = json!(name);
        let result = self.act("createTable", payload)?;
        done.add(&result);
        let tables = self.view(tab)?["tables"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        let id = tables.iter().filter_map(|table| table["id"].as_u64()).max();
        done.made.push(json!({ "tableId": id }));
        Ok(())
    }

    /// An error unless a table, a chart or a name with this ID is there.
    fn known(list: &Value, key: &str, id: &Value, what: &str) -> Result<(), Wrong> {
        let list = list.as_array().cloned().unwrap_or_default();
        if list.iter().any(|entry| entry[key] == *id) {
            return Ok(());
        }
        let there: Vec<String> = list.iter().map(|entry| entry[key].to_string()).collect();
        Err(Wrong::Failed(if there.is_empty() {
            format!("there is no {what} on that sheet.")
        } else {
            format!(
                "there is no {what} {id} on that sheet. There are: {}.",
                there.join(", ")
            )
        }))
    }

    fn chart(&mut self, op: &Op, done: &mut Done) -> Result<(), Wrong> {
        let kind = op.choice("kind", &CHART_KINDS)?;
        let title = op.text("title")?;
        let result = if op.name() == "chart_create" {
            let (tab, area) = self.area(op, "range")?;
            let mut payload = area.payload(tab);
            payload["kind"] = json!(kind.unwrap_or("column"));
            payload["title"] = json!(title);
            self.act("createChart", payload)?
        } else {
            let id = op.whole("chartId")?.ok_or_else(|| op.missing("chartId"))?;
            let tab = self.tab(op)?;
            Self::known(&self.view(tab)?["charts"], "id", &json!(id), "chart")?;
            if op.name() == "chart_delete" {
                self.act("deleteChart", json!({ "sheet": tab, "id": id }))?
            } else {
                if kind.is_none() && title.is_none() {
                    return Err(Wrong::Shape("It needs `title` or `kind`.".to_owned()));
                }
                self.act(
                    "updateChart",
                    json!({ "sheet": tab, "id": id, "kind": kind, "title": title }),
                )?
            }
        };
        done.add(&result);
        Ok(())
    }

    fn conditional_format(&mut self, op: &Op, done: &mut Done) -> Result<(), Wrong> {
        let (tab, area) = self.area(op, "range")?;
        let mut payload = area.payload(tab);
        let action = if op.flag("clear")?.unwrap_or(false) {
            "clearCfRules"
        } else {
            let rule = inside(op, "rule", RULE)?;
            let kind = rule.get("ruleType").and_then(Value::as_str);
            let needs: &[&str] = match kind {
                None => &["ruleType"],
                Some("between" | "notBetween") => &["value1", "value2"],
                Some("textContains" | "expression") => &["text"],
                Some("top10" | "aboveAverage" | "duplicateValues" | "dataBar" | "colorScale") => {
                    &[]
                }
                Some(_) => &["value1"],
            };
            if let Some(missing) = needs.iter().find(|key| !rule.contains_key(**key)) {
                return Err(Wrong::Shape(format!("`rule.{missing}` is missing.")));
            }
            for (key, value) in rule {
                payload[key] = value;
            }
            "addCfRule"
        };
        let result = self.act(action, payload)?;
        done.add(&result);
        Ok(())
    }

    fn data_validation(&mut self, op: &Op, done: &mut Done) -> Result<(), Wrong> {
        let (tab, area) = self.area(op, "range")?;
        let mut payload = area.payload(tab);
        let action = if op.flag("clear")?.unwrap_or(false) {
            "clearDataValidation"
        } else {
            let rule = inside(op, "validation", VALIDATION)?;
            let has = |key: &str| rule.contains_key(key);
            let list = matches!(
                rule.get("kind").and_then(Value::as_str),
                None | Some("list")
            );
            let two = matches!(
                rule.get("operator").and_then(Value::as_str),
                None | Some("between" | "notBetween")
            ) && rule.get("kind").and_then(Value::as_str) != Some("custom");
            if list && !has("values") && !has("formula1") {
                return Err(Wrong::Shape("`validation.values` is missing.".to_owned()));
            }
            if !list && !has("formula1") {
                return Err(Wrong::Shape("`validation.formula1` is missing.".to_owned()));
            }
            if !list && two && !has("formula2") {
                return Err(Wrong::Shape(
                    "`validation.formula2` is missing, or `operator` when there is one limit."
                        .to_owned(),
                ));
            }
            for (key, value) in rule {
                // The file keeps these formulas without their =.
                payload[&key] = match value.as_str().filter(|_| key.starts_with("formula")) {
                    Some(text) => json!(text.trim().trim_start_matches('=')),
                    None => value,
                };
            }
            "setDataValidation"
        };
        let result = self.act(action, payload)?;
        done.add(&result);
        Ok(())
    }

    fn named_range(&mut self, op: &Op, done: &mut Done) -> Result<(), Wrong> {
        let name = defined_name("name", op.need_words("name")?)?;
        let result = if op.flag("remove")?.unwrap_or(false) {
            let names = self.see()?["definedNames"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            let there = |entry: &Value| {
                entry["name"]
                    .as_str()
                    .is_some_and(|there| there.eq_ignore_ascii_case(name))
            };
            if !names.iter().any(there) {
                return Err(Wrong::Failed(format!("there is no name `{name}`.")));
            }
            self.act("deleteDefinedName", json!({ "name": name }))?
        } else {
            let formula = op.need_words("formula")?;
            self.act(
                "setDefinedName",
                json!({ "name": name, "formula": formula }),
            )?
        };
        done.add(&result);
        Ok(())
    }

    fn comment(&mut self, op: &Op, done: &mut Done) -> Result<(), Wrong> {
        let how = op
            .how(&["set", "reply", "resolve", "delete"])?
            .unwrap_or("set");
        let (tab, row, col) = self.cell(op, "cell")?;
        if how != "set" {
            let comments = self.view(tab)?["comments"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            let here = |entry: &Value| entry["row"] == json!(row) && entry["col"] == json!(col);
            if !comments.iter().any(here) {
                return Err(Wrong::Failed(
                    "there is no comment on that cell.".to_owned(),
                ));
            }
        }
        let mut payload = json!({ "sheet": tab, "row": row, "col": col });
        let action = match how {
            "set" | "reply" => {
                payload["text"] = json!(op.need_words("text")?);
                if how == "set" {
                    "setComment"
                } else {
                    "replyComment"
                }
            }
            "resolve" => {
                payload["resolved"] = json!(true);
                "resolveComment"
            }
            _ => "deleteComment",
        };
        let result = self.act(action, payload)?;
        done.add(&result);
        Ok(())
    }

    fn step_back(&mut self, op: &Op, done: &mut Done) -> Result<(), Wrong> {
        let undo = op.name() == "undo";
        let possible = if undo { "canUndo" } else { "canRedo" };
        if self.see()?[possible] != json!(true) {
            return Err(Wrong::Failed(format!(
                "there is nothing to {} in this call.",
                op.name()
            )));
        }
        let session = self.session.clone();
        let mut result = if undo {
            sheets::undo(session)?
        } else {
            sheets::redo(session)?
        };
        self.seen = result["snapshot"].take();
        done.made.clear();
        done.changed = true;
        done.count += 1;
        Ok(())
    }
}

/// A name for a table or a range, as a formula can use it.
fn defined_name<'a>(key: &str, name: &'a str) -> Result<&'a str, Wrong> {
    let name = name.trim();
    let starts = name.starts_with(|c: char| c.is_alphabetic() || c == '_' || c == '\\');
    let rest = name
        .chars()
        .all(|c| c.is_alphanumeric() || matches!(c, '_' | '.' | '\\'));
    if !starts || !rest || name.chars().count() > 255 || parse_cell_address(name).is_ok() {
        return Err(Wrong::Shape(format!(
            "`{key}` has to start with a letter, have no spaces, and not look like a cell: `{name}`."
        )));
    }
    Ok(name)
}

impl Engine for Editor {
    fn raw(&mut self, action: &str, payload: &Value, done: &mut Done) -> Result<(), String> {
        let result = self.act(action, payload.clone())?;
        done.add(&result);
        Ok(())
    }

    fn step(&mut self, op: &Op, done: &mut Done) -> Result<(), Wrong> {
        match op.name() {
            "set_cells" => self.set_cells(op, done),
            "clear_range" => {
                let (tab, area) = self.small_area(op, "range")?;
                let result = self.act("clearRange", area.payload(tab))?;
                done.add(&result);
                Ok(())
            }
            "copy_range" => self.copy(op, done),
            "replace" => self.replace(op, done),
            "insert_rows" => self.lines(op, "insertRows", true, done),
            "delete_rows" => self.lines(op, "deleteRows", true, done),
            "insert_cols" => self.lines(op, "insertCols", false, done),
            "delete_cols" => self.lines(op, "deleteCols", false, done),
            "sheet_add" | "sheet_rename" | "sheet_delete" | "sheet_duplicate" | "sheet_move" => {
                self.sheet(op, done)
            }
            "format" => {
                let (tab, area) = self.small_area(op, "range")?;
                let mut payload = area.payload(tab);
                payload["patch"] = Value::Object(inside(op, "style", STYLE)?);
                let result = self.act("applyStyle", payload)?;
                done.add(&result);
                Ok(())
            }
            "merge" => {
                let (tab, area) = self.area(op, "range")?;
                let unmerge = op.flag("unmerge")?.unwrap_or(false);
                if !unmerge && area.rows() * area.cols() == 1 {
                    return Err(Wrong::Shape(
                        "`range` has to be more than one cell.".to_owned(),
                    ));
                }
                let action = if unmerge {
                    "unmergeCells"
                } else {
                    "mergeCells"
                };
                let result = self.act(action, area.payload(tab))?;
                done.add(&result);
                Ok(())
            }
            "freeze" => {
                let (rows, cols) = (op.whole("rows")?, op.whole("cols")?);
                if rows.is_none() && cols.is_none() {
                    return Err(Wrong::Shape("It needs `rows` or `cols`.".to_owned()));
                }
                let tab = self.tab(op)?;
                let (rows, cols) = (rows.unwrap_or(0), cols.unwrap_or(0));
                let result = self.act(
                    "setFreeze",
                    json!({ "sheet": tab, "rows": rows, "cols": cols }),
                )?;
                done.add(&result);
                Ok(())
            }
            "resize" => self.resize(op, done),
            "sort" => self.sort(op, done),
            "filter" => self.filter(op, done),
            "remove_duplicates" => {
                let (tab, area) = self.small_area(op, "range")?;
                let result = self.act("removeDuplicates", area.payload(tab))?;
                done.add(&result);
                done.made
                    .push(json!({ "removed": result["extra"]["removed"] }));
                Ok(())
            }
            "table_create" => self.table_create(op, done),
            "table_delete" => {
                let id = op.whole("tableId")?.ok_or_else(|| op.missing("tableId"))?;
                let tab = self.tab(op)?;
                Self::known(&self.view(tab)?["tables"], "id", &json!(id), "table")?;
                let result = self.act("deleteTable", json!({ "sheet": tab, "id": id }))?;
                done.add(&result);
                Ok(())
            }
            "chart_create" | "chart_update" | "chart_delete" => self.chart(op, done),
            "conditional_format" => self.conditional_format(op, done),
            "data_validation" => self.data_validation(op, done),
            "named_range" => self.named_range(op, done),
            "comment_set" => self.comment(op, done),
            "recalculate" => {
                self.act("recalculate", Value::Null)?;
                // The numbers in the file are the old ones until it is written again.
                done.changed = true;
                done.count += 1;
                Ok(())
            }
            "undo" | "redo" => self.step_back(op, done),
            other => Err(Wrong::Failed(format!("`{other}` can't be done here."))),
        }
    }
}
