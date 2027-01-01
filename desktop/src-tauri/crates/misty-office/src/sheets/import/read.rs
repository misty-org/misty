use std::collections::{BTreeMap, BTreeSet};

use crate::sheets::model::{
    OutlinePr, PrintSetup, RetainedRef, RunFont, SortState, TableColumn, TextRun, Underline,
    VertAlign, WorkbookSettings,
};
use crate::sheets::ooxml::OoxmlError;
use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};

use crate::sheets::import::error::ImportError;
use crate::sheets::import::theme::{ThemePalette, indexed_color};
use crate::sheets::model::units::{col_width_to_twips, row_height_to_twips};

const MAX_XML_ELEMENTS: usize = 50_000_000;
const MAX_XML_DEPTH: usize = 256;

pub(crate) fn xml_err(err: quick_xml::Error) -> ImportError {
    ImportError::Ooxml(OoxmlError::MalformedXml(err.to_string()))
}

pub(crate) fn ref_of(r: &quick_xml::events::BytesRef<'_>) -> Result<String, ImportError> {
    let name = r
        .decode()
        .map_err(|err| ImportError::Ooxml(OoxmlError::MalformedXml(err.to_string())))?;
    if let Some(resolved) = quick_xml::escape::resolve_predefined_entity(&name) {
        return Ok(resolved.to_owned());
    }
    if let Some(digits) = name.strip_prefix('#') {
        let code = if let Some(hex) = digits.strip_prefix(['x', 'X']) {
            u32::from_str_radix(hex, 16).ok()
        } else {
            digits.parse::<u32>().ok()
        };
        if let Some(ch) = code.and_then(char::from_u32) {
            return Ok(ch.to_string());
        }
    }
    Ok(format!("&{name};"))
}

pub(crate) fn text_of(e: &quick_xml::events::BytesText<'_>) -> Result<String, ImportError> {
    let decoded = e
        .xml_content(quick_xml::XmlVersion::Implicit1_0)
        .map_err(|err| ImportError::Ooxml(OoxmlError::MalformedXml(err.to_string())))?;
    Ok(quick_xml::escape::unescape(&decoded)
        .map_err(|err| ImportError::Ooxml(OoxmlError::MalformedXml(err.to_string())))?
        .into_owned())
}

#[derive(Debug, Default)]
pub struct RawCell {
    pub reference: String,
    pub cell_type: Option<String>,
    pub style_index: Option<u32>,
    pub value: Option<String>,
    pub inline: Option<String>,
    pub formula: Option<String>,
    pub shared_index: Option<u32>,
}

pub(crate) fn read_attr(
    e: &quick_xml::events::BytesStart<'_>,
    local: &[u8],
) -> Result<Option<String>, ImportError> {
    for attr in e.attributes() {
        let attr = attr.map_err(|err| xml_err(err.into()))?;
        if attr.key.local_name().as_ref() == local {
            let value = attr
                .normalized_value(quick_xml::XmlVersion::Implicit1_0)
                .map_err(xml_err)?;
            return Ok(Some(value.into_owned()));
        }
    }
    Ok(None)
}

struct Bounds {
    elements: usize,
    depth: usize,
}

impl Bounds {
    fn new() -> Self {
        Self {
            elements: 0,
            depth: 0,
        }
    }
    fn open(&mut self) -> Result<(), ImportError> {
        self.depth += 1;
        if self.depth > MAX_XML_DEPTH {
            return Err(ImportError::Ooxml(OoxmlError::TooDeep {
                limit: MAX_XML_DEPTH,
            }));
        }
        self.count()
    }
    fn close(&mut self) {
        self.depth = self.depth.saturating_sub(1);
    }
    fn count(&mut self) -> Result<(), ImportError> {
        self.elements += 1;
        if self.elements > MAX_XML_ELEMENTS {
            return Err(ImportError::Ooxml(OoxmlError::TooManyElements {
                limit: MAX_XML_ELEMENTS,
            }));
        }
        Ok(())
    }
}

pub fn parse_shared_strings(xml: &[u8]) -> Result<Vec<Vec<TextRun>>, ImportError> {
    let mut reader = Reader::from_reader(xml);
    let mut buf = Vec::new();
    let mut bounds = Bounds::new();

    let mut strings: Vec<Vec<TextRun>> = Vec::new();
    let mut current: Option<Vec<TextRun>> = None;
    let mut run_font: Option<RunFont> = None;
    let mut in_rpr = false;
    let mut in_run = false;
    let mut in_text = false;
    let mut text = String::new();

    loop {
        let event = reader.read_event_into(&mut buf).map_err(xml_err)?;
        match event {
            Event::Start(ref e) | Event::Empty(ref e) => {
                if matches!(event, Event::Start(_)) {
                    bounds.open()?;
                } else {
                    bounds.count()?;
                }
                match e.local_name().as_ref() {
                    b"si" => {
                        current = Some(Vec::new());
                        if matches!(event, Event::Empty(_)) {
                            strings.push(Vec::new());
                            current = None;
                        }
                    }
                    b"r" => {
                        in_run = true;
                        run_font = None;
                    }
                    b"rPr" => {
                        in_rpr = true;
                        run_font = Some(RunFont::default());
                    }
                    b"t" => {
                        in_text = true;
                        text.clear();
                    }
                    _ if in_rpr => {
                        if let Some(font) = run_font.as_mut() {
                            read_rpr_child(e, font)?;
                        }
                    }
                    _ => {}
                }
            }
            Event::Text(e) => {
                if in_text {
                    text.push_str(&text_of(&e)?);
                }
            }
            Event::GeneralRef(e) => {
                if in_text {
                    text.push_str(&ref_of(&e)?);
                }
            }
            Event::End(e) => {
                bounds.close();
                match e.local_name().as_ref() {
                    b"rPr" => in_rpr = false,
                    b"t" => {
                        in_text = false;
                        if !in_run && let Some(runs) = current.as_mut() {
                            runs.push(TextRun {
                                text: std::mem::take(&mut text),
                                font: None,
                            });
                        }
                    }
                    b"r" => {
                        in_run = false;
                        if let Some(runs) = current.as_mut() {
                            let font = run_font.take().filter(|f| !f.is_empty());
                            runs.push(TextRun {
                                text: std::mem::take(&mut text),
                                font,
                            });
                        }
                    }
                    b"si" => {
                        if let Some(runs) = current.take() {
                            strings.push(runs);
                        }
                    }
                    _ => {}
                }
            }
            Event::Eof => break,
            _ => {}
        }
        buf.clear();
    }
    Ok(strings)
}

fn read_rpr_child(e: &BytesStart<'_>, font: &mut RunFont) -> Result<(), ImportError> {
    let on = |e: &BytesStart<'_>| -> Result<bool, ImportError> {
        Ok(read_attr(e, b"val")?.is_none_or(|v| v == "1" || v.eq_ignore_ascii_case("true")))
    };
    match e.local_name().as_ref() {
        b"b" => font.bold = on(e)?,
        b"i" => font.italic = on(e)?,
        b"strike" => font.strike = on(e)?,
        b"outline" => font.outline = on(e)?,
        b"shadow" => font.shadow = on(e)?,
        b"condense" => font.condense = on(e)?,
        b"extend" => font.extend = on(e)?,
        b"u" => font.underline = Underline::from_ooxml(&read_attr(e, b"val")?.unwrap_or_default()),
        b"vertAlign" => {
            font.vert_align = VertAlign::from_ooxml(&read_attr(e, b"val")?.unwrap_or_default())
        }
        b"sz" => {
            font.size_hp = read_attr(e, b"val")?
                .and_then(|v| v.parse::<f64>().ok())
                .map(|pt| (pt * 2.0).round() as u32);
        }
        b"rFont" => font.name = read_attr(e, b"val")?,
        b"family" => font.family = read_attr(e, b"val")?.and_then(|v| v.parse().ok()),
        b"scheme" => font.scheme = read_attr(e, b"val")?,
        b"charset" => font.charset = read_attr(e, b"val")?.and_then(|v| v.parse().ok()),
        b"color" => {
            if let Some(rgb) = read_attr(e, b"rgb")? {
                font.color = Some(if rgb.len() == 8 {
                    rgb[2..].to_owned()
                } else {
                    rgb
                });
            }
        }
        _ => {}
    }
    Ok(())
}

pub type RawComment = (String, Option<String>, String);

pub fn parse_comments(xml: &[u8]) -> Result<Vec<RawComment>, ImportError> {
    let mut reader = Reader::from_reader(xml);
    let mut buf = Vec::new();
    let mut bounds = Bounds::new();

    let mut authors: Vec<String> = Vec::new();
    let mut out: Vec<RawComment> = Vec::new();
    let mut in_author = false;
    let mut cur_author = String::new();
    let mut cur_ref = String::new();
    let mut cur_aid: usize = 0;
    let mut in_comment = false;
    let mut cur_text = String::new();
    let mut in_t = false;
    let mut runs: Vec<(bool, String)> = Vec::new();
    let mut in_run = false;

    loop {
        match reader.read_event_into(&mut buf).map_err(xml_err)? {
            Event::Start(e) => {
                bounds.open()?;
                match e.local_name().as_ref() {
                    b"author" => {
                        in_author = true;
                        cur_author.clear();
                    }
                    b"comment" => {
                        in_comment = true;
                        cur_ref = read_attr(&e, b"ref")?.unwrap_or_default();
                        cur_aid = read_attr(&e, b"authorId")?
                            .and_then(|s| s.parse().ok())
                            .unwrap_or(0);
                        cur_text.clear();
                        runs.clear();
                    }
                    b"r" if in_comment => {
                        in_run = true;
                        runs.push((false, String::new()));
                    }
                    b"b" if in_run => mark_run_bold(&e, &mut runs)?,
                    b"t" if in_comment => in_t = true,
                    _ => {}
                }
            }
            Event::Empty(e) if in_run && e.local_name().as_ref() == b"b" => {
                mark_run_bold(&e, &mut runs)?;
            }
            Event::Text(e) => {
                if in_author {
                    cur_author.push_str(&text_of(&e)?);
                } else if in_t {
                    let t = text_of(&e)?;
                    if in_run && let Some(run) = runs.last_mut() {
                        run.1.push_str(&t);
                    }
                    cur_text.push_str(&t);
                }
            }
            Event::GeneralRef(e) => {
                if in_author {
                    cur_author.push_str(&ref_of(&e)?);
                } else if in_t {
                    let t = ref_of(&e)?;
                    if in_run && let Some(run) = runs.last_mut() {
                        run.1.push_str(&t);
                    }
                    cur_text.push_str(&t);
                }
            }
            Event::End(e) => {
                bounds.close();
                match e.local_name().as_ref() {
                    b"author" => {
                        in_author = false;
                        authors.push(cur_author.clone());
                    }
                    b"t" => in_t = false,
                    b"r" => in_run = false,
                    b"comment" => {
                        in_comment = false;
                        let author = authors.get(cur_aid).filter(|a| !a.is_empty()).cloned();
                        let text = strip_author_line(&cur_text, &runs, author.as_deref());
                        out.push((cur_ref.clone(), author, text));
                    }
                    _ => {}
                }
            }
            Event::Eof => break,
            _ => {}
        }
        buf.clear();
    }
    Ok(out)
}

fn mark_run_bold(e: &BytesStart<'_>, runs: &mut [(bool, String)]) -> Result<(), ImportError> {
    let on = read_attr(e, b"val")?.is_none_or(|v| v == "1" || v.eq_ignore_ascii_case("true"));
    if let Some(run) = runs.last_mut() {
        run.0 = on;
    }
    Ok(())
}

fn strip_author_line(text: &str, runs: &[(bool, String)], author: Option<&str>) -> String {
    let (Some(author), Some((true, first))) = (author, runs.first()) else {
        return text.to_owned();
    };
    if runs.len() < 2 || *first != format!("{author}:") {
        return text.to_owned();
    }
    let Some(rest) = text.strip_prefix(first.as_str()) else {
        return text.to_owned();
    };
    match rest
        .strip_prefix("\r\n")
        .or_else(|| rest.strip_prefix('\n'))
    {
        Some(body) if !body.is_empty() => body.to_owned(),
        _ => text.to_owned(),
    }
}

#[derive(Debug, Clone)]
pub struct RawThreadedComment {
    pub reference: String,
    pub id: String,
    pub parent_id: Option<String>,
    pub person_id: Option<String>,
    pub date: Option<String>,
    pub done: bool,
    pub text: String,
}

pub fn parse_persons(xml: &[u8]) -> Result<Vec<(String, String)>, ImportError> {
    let mut reader = Reader::from_reader(xml);
    let mut buf = Vec::new();
    let mut bounds = Bounds::new();
    let mut out = Vec::new();
    loop {
        let event = reader.read_event_into(&mut buf).map_err(xml_err)?;
        match event {
            Event::Start(ref e) | Event::Empty(ref e) => {
                if matches!(event, Event::Start(_)) {
                    bounds.open()?;
                }
                if e.local_name().as_ref() == b"person"
                    && let Some(id) = read_attr(e, b"id")?
                {
                    let name = read_attr(e, b"displayName")?.unwrap_or_default();
                    out.push((id, name));
                }
            }
            Event::End(_) => bounds.close(),
            Event::Eof => break,
            _ => {}
        }
        buf.clear();
    }
    Ok(out)
}

pub fn parse_threaded_comments(xml: &[u8]) -> Result<Vec<RawThreadedComment>, ImportError> {
    let mut reader = Reader::from_reader(xml);
    let mut buf = Vec::new();
    let mut bounds = Bounds::new();
    let mut out: Vec<RawThreadedComment> = Vec::new();
    let mut current: Option<RawThreadedComment> = None;
    let mut in_text = false;

    loop {
        match reader.read_event_into(&mut buf).map_err(xml_err)? {
            Event::Start(e) => {
                bounds.open()?;
                match e.local_name().as_ref() {
                    b"threadedComment" => {
                        current = Some(RawThreadedComment {
                            reference: read_attr(&e, b"ref")?.unwrap_or_default(),
                            id: read_attr(&e, b"id")?.unwrap_or_default(),
                            parent_id: read_attr(&e, b"parentId")?,
                            person_id: read_attr(&e, b"personId")?,
                            date: read_attr(&e, b"dT")?,
                            done: read_attr(&e, b"done")?
                                .is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true")),
                            text: String::new(),
                        });
                    }
                    b"text" if current.is_some() => in_text = true,
                    _ => {}
                }
            }
            Event::Text(e) => {
                if in_text && let Some(c) = current.as_mut() {
                    c.text.push_str(&text_of(&e)?);
                }
            }
            Event::GeneralRef(e) => {
                if in_text && let Some(c) = current.as_mut() {
                    c.text.push_str(&ref_of(&e)?);
                }
            }
            Event::End(e) => {
                bounds.close();
                match e.local_name().as_ref() {
                    b"text" => in_text = false,
                    b"threadedComment" => {
                        if let Some(c) = current.take() {
                            out.push(c);
                        }
                    }
                    _ => {}
                }
            }
            Event::Eof => break,
            _ => {}
        }
        buf.clear();
    }
    Ok(out)
}

#[derive(Debug, Clone)]
pub struct RawHyperlink {
    pub reference: String,
    pub rel_id: Option<String>,
    pub location: Option<String>,
    pub tooltip: Option<String>,
    pub display: Option<String>,
}

#[derive(Debug, Default)]
pub struct Worksheet {
    pub cells: Vec<RawCell>,
    pub merges: Vec<String>,
    pub hyperlinks: Vec<RawHyperlink>,
    pub frozen: Option<(u32, u32)>,
    pub col_default: Option<i64>,
    pub row_default: Option<i64>,
    pub col_sizes: BTreeMap<u32, i64>,
    pub row_sizes: BTreeMap<u32, i64>,
    pub hidden_rows: BTreeSet<u32>,
    pub hidden_cols: BTreeSet<u32>,
    pub row_outline_levels: BTreeMap<u32, u8>,
    pub col_outline_levels: BTreeMap<u32, u8>,
    pub collapsed_rows: BTreeSet<u32>,
    pub collapsed_cols: BTreeSet<u32>,
    pub out_of_grid_cols: u32,
    pub out_of_grid_rows: u32,
    pub outline: Option<OutlinePr>,
    pub zoom: Option<u16>,
    pub hide_gridlines: bool,
    pub hide_headers: bool,
    pub tab_color: Option<String>,
    pub validations: Vec<RawDv>,
    pub conditional_formats: Vec<RawCf>,
    pub protection: Option<BTreeMap<String, String>>,
    pub print: PrintSetup,
    pub sort_state: Option<SortState>,
    pub carried: Vec<RetainedRef>,
    pub ext_lst: Option<String>,
    pub ext_lst_unreadable: bool,
    pub format_pr: BTreeMap<String, String>,
    pub right_to_left: bool,
    pub show_formulas: bool,
    pub hide_zeros: bool,
    pub tab_selected: bool,
    pub retained_refs: Vec<RetainedRef>,
    pub auto_filter: Option<String>,
    pub filter_columns: Vec<RawFilterColumn>,
}

#[derive(Debug, Default, Clone)]
pub struct RawFilterColumn {
    pub col_id: u32,
    pub values: Vec<String>,
    pub blank: bool,
    pub saw_filters: bool,
    pub custom: Vec<(String, String)>,
    pub custom_and: bool,
    pub unevaluated: Option<(String, BTreeMap<String, String>)>,
}

#[derive(Debug, Default, Clone)]
pub struct RawDv {
    pub sqref: String,
    pub error_style: Option<String>,
    pub hide_dropdown: bool,
    pub ime_mode: Option<String>,
    pub kind: String,
    pub operator: String,
    pub formula1: String,
    pub formula2: String,
    pub allow_blank: bool,
    pub error_title: String,
    pub error_text: String,
    pub prompt_title: String,
    pub prompt_text: String,
}

#[derive(Debug, Default)]
pub struct RawCf {
    pub sqref: String,
    pub kind: String,
    pub operator: String,
    pub dxf_id: Option<usize>,
    pub text: Option<String>,
    pub formulas: Vec<String>,
    pub colors: Vec<String>,
    pub rank: u32,
    pub bottom: bool,
    pub percent: bool,
    pub above_average: bool,
    pub equal_average: bool,
    pub priority: u32,
    pub stop_if_true: bool,
}

const MAX_COL_SPAN: u32 = 4096;

fn read_cf_rule(e: &BytesStart<'_>, sqref: &str) -> Result<RawCf, ImportError> {
    Ok(RawCf {
        sqref: sqref.to_owned(),
        kind: read_attr(e, b"type")?.unwrap_or_default(),
        operator: read_attr(e, b"operator")?.unwrap_or_default(),
        dxf_id: read_attr(e, b"dxfId")?.and_then(|s| s.parse().ok()),
        text: read_attr(e, b"text")?,
        formulas: Vec::new(),
        colors: Vec::new(),
        rank: parse_u32_attr(e, b"rank")?,
        bottom: read_bool_attr(e, b"bottom")?.unwrap_or(false),
        percent: read_bool_attr(e, b"percent")?.unwrap_or(false),
        above_average: read_bool_attr(e, b"aboveAverage")?.unwrap_or(true),
        equal_average: read_bool_attr(e, b"equalAverage")?.unwrap_or(false),
        priority: parse_u32_attr(e, b"priority")?,
        stop_if_true: read_bool_attr(e, b"stopIfTrue")?.unwrap_or(false),
    })
}

fn read_filter_element(
    e: &BytesStart<'_>,
    name: &[u8],
    auto_filter_ref: &mut Option<String>,
    cur_fc: &mut Option<RawFilterColumn>,
) -> Result<bool, ImportError> {
    match name {
        b"autoFilter" => {
            *auto_filter_ref = read_attr(e, b"ref")?;
        }
        b"filterColumn" => {
            *cur_fc = Some(RawFilterColumn {
                col_id: parse_u32_attr(e, b"colId")?,
                ..RawFilterColumn::default()
            });
        }
        b"filters" if cur_fc.is_some() => {
            if let Some(fc) = cur_fc.as_mut() {
                fc.saw_filters = true;
                fc.blank = read_bool_attr(e, b"blank")?.unwrap_or(false);
            }
        }
        b"filter" if cur_fc.is_some() => {
            if let Some(val) = read_attr(e, b"val")?
                && let Some(fc) = cur_fc.as_mut()
            {
                fc.values.push(val);
            }
        }
        b"top10" | b"dynamicFilter" | b"colorFilter" | b"iconFilter" | b"dateGroupItem"
            if cur_fc.is_some() =>
        {
            let element = String::from_utf8_lossy(e.local_name().as_ref()).into_owned();
            let attrs = read_attrs(e)?;
            if let Some(fc) = cur_fc.as_mut() {
                fc.unevaluated = Some((element, attrs));
            }
        }
        b"customFilters" if cur_fc.is_some() => {
            if let Some(fc) = cur_fc.as_mut() {
                fc.custom_and = read_bool_attr(e, b"and")?.unwrap_or(false);
            }
        }
        b"customFilter" if cur_fc.is_some() => {
            let op = read_attr(e, b"operator")?.unwrap_or_else(|| "equal".to_owned());
            let val = read_attr(e, b"val")?.unwrap_or_default();
            if let Some(fc) = cur_fc.as_mut() {
                fc.custom.push((op, val));
            }
        }
        _ => return Ok(false),
    }
    Ok(true)
}

fn parse_u32_attr(e: &BytesStart<'_>, local: &[u8]) -> Result<u32, ImportError> {
    Ok(read_attr(e, local)?
        .and_then(|s| s.parse().ok())
        .unwrap_or(0))
}

fn read_f64_attr(e: &BytesStart<'_>, local: &[u8]) -> Result<Option<f64>, ImportError> {
    Ok(read_attr(e, local)?
        .and_then(|s| s.parse::<f64>().ok())
        .filter(|value| value.is_finite()))
}

fn read_col(e: &BytesStart<'_>, result: &mut Worksheet) -> Result<(), ImportError> {
    let min = parse_u32_attr(e, b"min")?;
    let mut max = parse_u32_attr(e, b"max")?;
    if min == 0 || max < min {
        return Ok(());
    }
    let last = crate::sheets::model::GRID_MAX_COL + 1;
    if min > last {
        result.out_of_grid_cols = result.out_of_grid_cols.saturating_add(1);
        return Ok(());
    }
    if max > last {
        result.out_of_grid_cols = result.out_of_grid_cols.saturating_add(1);
        max = last;
    }
    let narrow = max.saturating_sub(min) < MAX_COL_SPAN;
    if read_bool_attr(e, b"hidden")?.unwrap_or(false) && narrow {
        for col in min..=max {
            result.hidden_cols.insert(col - 1);
        }
    }
    if let Some(level) = read_attr(e, b"outlineLevel")?.and_then(|s| s.parse::<u8>().ok())
        && level != 0
        && narrow
    {
        for col in min..=max {
            result.col_outline_levels.insert(col - 1, level);
        }
    }
    if read_bool_attr(e, b"collapsed")?.unwrap_or(false) && narrow {
        for col in min..=max {
            result.collapsed_cols.insert(col - 1);
        }
    }
    let Some(width) = read_f64_attr(e, b"width")? else {
        return Ok(());
    };
    let twips = col_width_to_twips(width);
    if !narrow {
        result.col_default = Some(twips);
        return Ok(());
    }
    for col in min..=max {
        result.col_sizes.insert(col - 1, twips);
    }
    Ok(())
}

fn cell_reference(e: &BytesStart<'_>, row: u32, col: &mut u32) -> Result<String, ImportError> {
    if let Some(reference) = read_attr(e, b"r")?
        && !reference.is_empty()
    {
        if let Some(at) = crate::sheets::import::a1::parse_a1(&reference) {
            *col = at.col.saturating_add(1);
        }
        return Ok(reference);
    }
    let here = *col;
    *col = col.saturating_add(1);
    Ok(format!(
        "{}{}",
        crate::sheets::formula::column_to_letters(here),
        row.max(1)
    ))
}

fn read_row(e: &BytesStart<'_>, result: &mut Worksheet) -> Result<(), ImportError> {
    let Some(r) = read_attr(e, b"r")?.and_then(|s| s.parse::<u32>().ok()) else {
        return Ok(());
    };
    if r < 1 {
        return Ok(());
    }
    if r > crate::sheets::model::GRID_MAX_ROW + 1 {
        result.out_of_grid_rows = result.out_of_grid_rows.saturating_add(1);
        return Ok(());
    }
    if let Some(ht) = read_f64_attr(e, b"ht")? {
        result.row_sizes.insert(r - 1, row_height_to_twips(ht));
    }
    if read_bool_attr(e, b"hidden")?.unwrap_or(false) {
        result.hidden_rows.insert(r - 1);
    }
    if let Some(level) = read_attr(e, b"outlineLevel")?.and_then(|s| s.parse::<u8>().ok())
        && level != 0
    {
        result.row_outline_levels.insert(r - 1, level);
    }
    if read_bool_attr(e, b"collapsed")?.unwrap_or(false) {
        result.collapsed_rows.insert(r - 1);
    }
    Ok(())
}

fn read_sheet_format(e: &BytesStart<'_>, result: &mut Worksheet) -> Result<(), ImportError> {
    result.format_pr = read_attrs(e)?;
    result.format_pr.remove("defaultColWidth");
    result.format_pr.remove("defaultRowHeight");
    if let Some(w) = read_f64_attr(e, b"defaultColWidth")? {
        result.col_default = Some(col_width_to_twips(w));
    }
    if let Some(h) = read_f64_attr(e, b"defaultRowHeight")? {
        result.row_default = Some(row_height_to_twips(h));
    }
    Ok(())
}

fn read_cf_color(e: &BytesStart<'_>, cur_cf: &mut Option<RawCf>) -> Result<(), ImportError> {
    if let Some(rgb) = read_attr(e, b"rgb")?
        && let Some(cf) = cur_cf.as_mut()
    {
        let hex = rgb.trim();
        if hex.len() >= 6 {
            cf.colors.push(hex[hex.len() - 6..].to_ascii_uppercase());
        }
    }
    Ok(())
}

pub fn parse_worksheet(xml: &[u8], theme: &ThemePalette) -> Result<Worksheet, ImportError> {
    let mut reader = Reader::from_reader(xml);
    let mut buf = Vec::new();
    let mut bounds = Bounds::new();

    let mut result = Worksheet::default();
    let mut in_col_breaks = false;
    let mut header_footer_tag: Option<String> = None;
    let mut current: Option<RawCell> = None;
    let mut in_value = false;
    let mut in_formula = false;
    let mut in_inline = false;
    let mut in_inline_text = false;
    let mut dv: Option<RawDv> = None;
    let mut in_dv_formula1 = false;
    let mut in_dv_formula2 = false;
    let mut cf_sqref = String::new();
    let mut cur_cf: Option<RawCf> = None;
    let mut cur_fc: Option<RawFilterColumn> = None;
    let mut in_cf_formula = false;
    let mut row_now: u32 = 0;
    let mut col_next: u32 = 0;
    let mut root_namespaces: Vec<(String, String)> = Vec::new();
    let mut ext_lst_from: Option<usize> = None;

    loop {
        let event_at = usize::try_from(reader.buffer_position()).unwrap_or(usize::MAX);
        let event = reader.read_event_into(&mut buf).map_err(xml_err)?;
        if let Some(from) = ext_lst_from {
            match &event {
                Event::Start(_) => bounds.open()?,
                Event::Empty(_) => bounds.count()?,
                Event::End(_) => {
                    bounds.close();
                    if bounds.depth == 1 {
                        ext_lst_from = None;
                        let end = usize::try_from(reader.buffer_position()).unwrap_or(usize::MAX);
                        match xml.get(from..end).map(std::str::from_utf8) {
                            Some(Ok(text)) => {
                                result.ext_lst = Some(self_contained(text, &root_namespaces));
                            }
                            _ => result.ext_lst_unreadable = true,
                        }
                    }
                }
                Event::Eof => break,
                _ => {}
            }
            buf.clear();
            continue;
        }
        match event {
            Event::Start(e) => {
                bounds.open()?;
                if bounds.depth == 1 && e.local_name().as_ref() == b"worksheet" {
                    root_namespaces = namespace_declarations(&e)?;
                }
                match e.local_name().as_ref() {
                    b"extLst" if bounds.depth == 2 => ext_lst_from = Some(event_at),
                    b"c" => {
                        current = Some(RawCell {
                            reference: cell_reference(&e, row_now, &mut col_next)?,
                            cell_type: read_attr(&e, b"t")?,
                            style_index: read_attr(&e, b"s")?.and_then(|s| s.parse().ok()),
                            ..RawCell::default()
                        });
                    }
                    b"v" => in_value = true,
                    b"f" => {
                        in_formula = true;
                        let si = read_attr(&e, b"si")?.and_then(|s| s.parse().ok());
                        if let Some(cell) = current.as_mut() {
                            cell.formula.get_or_insert_with(String::new);
                            cell.shared_index = si;
                        }
                    }
                    b"is" => in_inline = true,
                    b"t" if in_inline => in_inline_text = true,

                    b"hyperlink" => {
                        result.hyperlinks.push(RawHyperlink {
                            reference: read_attr(&e, b"ref")?.unwrap_or_default(),

                            rel_id: read_attr(&e, b"id")?,

                            location: read_attr(&e, b"location")?,

                            tooltip: read_attr(&e, b"tooltip")?,

                            display: read_attr(&e, b"display")?,
                        });
                    }
                    b"drawing" | b"picture" | b"oleObjects" | b"controls" => {
                        result.retained_refs.push((
                            String::from_utf8_lossy(e.local_name().as_ref()).into_owned(),
                            read_attrs(&e)?,
                        ));
                    }
                    b"sortState" => {
                        result.sort_state = Some(SortState {
                            attrs: read_attrs(&e)?,
                            conditions: Vec::new(),
                        });
                    }
                    b"sortCondition" => {
                        if let Some(state) = result.sort_state.as_mut() {
                            state.conditions.push(read_attrs(&e)?);
                        }
                    }
                    b"dimension" | b"selection" | b"sheetCalcPr" | b"ignoredError"
                    | b"protectedRange" => {
                        result.carried.push((
                            String::from_utf8_lossy(e.local_name().as_ref()).into_owned(),
                            read_attrs(&e)?,
                        ));
                    }
                    b"mergeCell" => {
                        if let Some(reference) = read_attr(&e, b"ref")? {
                            result.merges.push(reference);
                        }
                    }
                    b"colBreaks" => in_col_breaks = true,
                    b"rowBreaks" => in_col_breaks = false,
                    b"oddHeader" | b"oddFooter" | b"evenHeader" | b"evenFooter"
                    | b"firstHeader" | b"firstFooter" => {
                        header_footer_tag =
                            Some(String::from_utf8_lossy(e.local_name().as_ref()).into_owned());
                    }
                    b"pageMargins" => result.print.margins = read_attrs(&e)?,
                    b"pageSetup" => result.print.page = read_attrs(&e)?,
                    b"printOptions" => result.print.options = read_attrs(&e)?,
                    b"pageSetUpPr" => result.print.setup_pr = read_attrs(&e)?,
                    b"headerFooter" => result.print.header_footer = read_attrs(&e)?,
                    b"brk" => {
                        let attrs = read_attrs(&e)?;
                        if in_col_breaks {
                            result.print.col_breaks.push(attrs);
                        } else {
                            result.print.row_breaks.push(attrs);
                        }
                    }
                    b"sheetProtection" => {
                        result.protection = Some(read_protection(&e)?);
                    }
                    b"pane" => read_pane(&e, &mut result)?,
                    b"sheetView" => read_sheet_view(&e, &mut result)?,
                    b"row" => {
                        row_now = read_attr(&e, b"r")?
                            .and_then(|r| r.parse::<u32>().ok())
                            .unwrap_or_else(|| row_now.saturating_add(1));
                        col_next = 0;
                        read_row(&e, &mut result)?;
                    }
                    b"col" => read_col(&e, &mut result)?,
                    b"sheetFormatPr" => read_sheet_format(&e, &mut result)?,
                    b"outlinePr" => read_outline_pr(&e, &mut result)?,
                    b"tabColor" => read_tab_color(&e, &mut result, theme)?,
                    b"dataValidation" => {
                        dv = Some(RawDv {
                            sqref: read_attr(&e, b"sqref")?.unwrap_or_default(),
                            error_style: read_attr(&e, b"errorStyle")?,
                            hide_dropdown: read_attr(&e, b"showDropDown")?
                                .is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true")),
                            ime_mode: read_attr(&e, b"imeMode")?,
                            kind: read_attr(&e, b"type")?.unwrap_or_default(),
                            operator: read_attr(&e, b"operator")?.unwrap_or_default(),
                            allow_blank: read_bool_attr(&e, b"allowBlank")?.unwrap_or(false),
                            error_title: read_attr(&e, b"errorTitle")?.unwrap_or_default(),
                            error_text: read_attr(&e, b"error")?.unwrap_or_default(),
                            prompt_title: read_attr(&e, b"promptTitle")?.unwrap_or_default(),
                            prompt_text: read_attr(&e, b"prompt")?.unwrap_or_default(),
                            ..RawDv::default()
                        });
                    }
                    b"formula1" if dv.is_some() => in_dv_formula1 = true,
                    b"formula2" if dv.is_some() => in_dv_formula2 = true,
                    b"conditionalFormatting" => {
                        cf_sqref = read_attr(&e, b"sqref")?.unwrap_or_default();
                    }
                    n if read_filter_element(&e, n, &mut result.auto_filter, &mut cur_fc)? => {}
                    b"cfRule" => {
                        cur_cf = Some(read_cf_rule(&e, &cf_sqref)?);
                    }
                    b"color" if cur_cf.is_some() => read_cf_color(&e, &mut cur_cf)?,
                    b"formula" if cur_cf.is_some() => {
                        in_cf_formula = true;
                        if let Some(cf) = cur_cf.as_mut() {
                            cf.formulas.push(String::new());
                        }
                    }
                    _ => {}
                }
            }
            Event::Empty(e) => {
                bounds.count()?;
                match e.local_name().as_ref() {
                    b"color" if cur_cf.is_some() => read_cf_color(&e, &mut cur_cf)?,
                    b"c" => {
                        result.cells.push(RawCell {
                            reference: cell_reference(&e, row_now, &mut col_next)?,
                            cell_type: read_attr(&e, b"t")?,
                            style_index: read_attr(&e, b"s")?.and_then(|s| s.parse().ok()),
                            ..RawCell::default()
                        });
                    }
                    b"f" => {
                        let si = read_attr(&e, b"si")?.and_then(|s| s.parse().ok());
                        if let Some(cell) = current.as_mut() {
                            cell.formula.get_or_insert_with(String::new);
                            cell.shared_index = si;
                        }
                    }
                    b"hyperlink" => {
                        result.hyperlinks.push(RawHyperlink {
                            reference: read_attr(&e, b"ref")?.unwrap_or_default(),
                            rel_id: read_attr(&e, b"id")?,
                            location: read_attr(&e, b"location")?,
                            tooltip: read_attr(&e, b"tooltip")?,
                            display: read_attr(&e, b"display")?,
                        });
                    }
                    b"pageMargins" => result.print.margins = read_attrs(&e)?,
                    b"pageSetup" => result.print.page = read_attrs(&e)?,
                    b"printOptions" => result.print.options = read_attrs(&e)?,
                    b"pageSetUpPr" => result.print.setup_pr = read_attrs(&e)?,
                    b"headerFooter" => result.print.header_footer = read_attrs(&e)?,
                    b"brk" => {
                        let attrs = read_attrs(&e)?;
                        if in_col_breaks {
                            result.print.col_breaks.push(attrs);
                        } else {
                            result.print.row_breaks.push(attrs);
                        }
                    }
                    b"drawing" | b"picture" | b"oleObjects" | b"controls" => {
                        result.retained_refs.push((
                            String::from_utf8_lossy(e.local_name().as_ref()).into_owned(),
                            read_attrs(&e)?,
                        ));
                    }
                    b"sortState" => {
                        result.sort_state = Some(SortState {
                            attrs: read_attrs(&e)?,
                            conditions: Vec::new(),
                        });
                    }
                    b"sortCondition" => {
                        if let Some(state) = result.sort_state.as_mut() {
                            state.conditions.push(read_attrs(&e)?);
                        }
                    }
                    b"dimension" | b"selection" | b"sheetCalcPr" | b"ignoredError"
                    | b"protectedRange" => {
                        result.carried.push((
                            String::from_utf8_lossy(e.local_name().as_ref()).into_owned(),
                            read_attrs(&e)?,
                        ));
                    }
                    b"mergeCell" => {
                        if let Some(reference) = read_attr(&e, b"ref")? {
                            result.merges.push(reference);
                        }
                    }
                    b"pane" => read_pane(&e, &mut result)?,
                    b"sheetView" => read_sheet_view(&e, &mut result)?,
                    b"row" => {
                        row_now = read_attr(&e, b"r")?
                            .and_then(|r| r.parse::<u32>().ok())
                            .unwrap_or_else(|| row_now.saturating_add(1));
                        col_next = 0;
                        read_row(&e, &mut result)?;
                    }
                    b"col" => read_col(&e, &mut result)?,
                    b"sheetFormatPr" => read_sheet_format(&e, &mut result)?,
                    b"outlinePr" => read_outline_pr(&e, &mut result)?,
                    b"tabColor" => read_tab_color(&e, &mut result, theme)?,
                    b"sheetProtection" => {
                        result.protection = Some(read_protection(&e)?);
                    }
                    b"cfRule" => {
                        result
                            .conditional_formats
                            .push(read_cf_rule(&e, &cf_sqref)?);
                    }
                    n if read_filter_element(&e, n, &mut result.auto_filter, &mut cur_fc)? => {}
                    _ => {}
                }
            }
            ev @ (Event::Text(_) | Event::GeneralRef(_)) => {
                let piece = match &ev {
                    Event::Text(e) => text_of(e)?,
                    Event::GeneralRef(e) => ref_of(e)?,
                    _ => unreachable!(),
                };
                if let Some(tag) = header_footer_tag.clone() {
                    let text = piece.clone();
                    result
                        .print
                        .header_footer_text
                        .entry(tag)
                        .and_modify(|v| v.push_str(&text))
                        .or_insert(text);
                }
                if in_dv_formula1 && let Some(raw) = dv.as_mut() {
                    raw.formula1.push_str(&piece);
                } else if in_dv_formula2 && let Some(raw) = dv.as_mut() {
                    raw.formula2.push_str(&piece);
                } else if in_cf_formula
                    && let Some(cf) = cur_cf.as_mut()
                    && let Some(last) = cf.formulas.last_mut()
                {
                    last.push_str(&piece);
                } else if let Some(cell) = current.as_mut() {
                    if in_value {
                        cell.value.get_or_insert_with(String::new).push_str(&piece);
                    } else if in_formula {
                        cell.formula
                            .get_or_insert_with(String::new)
                            .push_str(&piece);
                    } else if in_inline_text {
                        cell.inline.get_or_insert_with(String::new).push_str(&piece);
                    }
                }
            }
            Event::End(e) => {
                bounds.close();
                if matches!(
                    e.local_name().as_ref(),
                    b"oddHeader"
                        | b"oddFooter"
                        | b"evenHeader"
                        | b"evenFooter"
                        | b"firstHeader"
                        | b"firstFooter"
                ) {
                    header_footer_tag = None;
                }
                match e.local_name().as_ref() {
                    b"v" => in_value = false,
                    b"f" => in_formula = false,
                    b"formula1" => in_dv_formula1 = false,
                    b"formula2" => in_dv_formula2 = false,
                    b"dataValidation" => {
                        if let Some(raw) = dv.take() {
                            result.validations.push(raw);
                        }
                    }
                    b"formula" => in_cf_formula = false,
                    b"cfRule" => {
                        if let Some(cf) = cur_cf.take() {
                            result.conditional_formats.push(cf);
                        }
                    }
                    b"conditionalFormatting" => cf_sqref.clear(),
                    b"filterColumn" => {
                        if let Some(fc) = cur_fc.take() {
                            result.filter_columns.push(fc);
                        }
                    }
                    b"t" if in_inline => in_inline_text = false,
                    b"is" => in_inline = false,
                    b"c" => {
                        if let Some(cell) = current.take() {
                            result.cells.push(cell);
                        }
                    }
                    _ => {}
                }
            }
            Event::Eof => break,
            _ => {}
        }
        buf.clear();
    }
    Ok(result)
}

fn read_pane(e: &BytesStart<'_>, result: &mut Worksheet) -> Result<(), ImportError> {
    let state = read_attr(e, b"state")?.unwrap_or_default();
    if state == "frozen" || state == "frozenSplit" {
        let cols = parse_u32_attr(e, b"xSplit")?;
        let rows = parse_u32_attr(e, b"ySplit")?;
        result.frozen = Some((rows, cols));
    }
    Ok(())
}

fn read_sheet_view(e: &BytesStart<'_>, result: &mut Worksheet) -> Result<(), ImportError> {
    let flag = |name: &[u8]| -> Result<bool, ImportError> {
        Ok(read_attr(e, name)?.is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true")))
    };
    result.right_to_left = flag(b"rightToLeft")?;
    result.show_formulas = flag(b"showFormulas")?;
    result.tab_selected = flag(b"tabSelected")?;
    result.hide_zeros =
        read_attr(e, b"showZeros")?.is_some_and(|v| v == "0" || v.eq_ignore_ascii_case("false"));
    if let Some(zoom) = read_attr(e, b"zoomScale")?.and_then(|s| s.parse::<u16>().ok())
        && zoom != 0
        && zoom != 100
    {
        result.zoom = Some(zoom);
    }
    if read_bool_attr(e, b"showRowColHeaders")? == Some(false) {
        result.hide_headers = true;
    }
    if read_bool_attr(e, b"showGridLines")? == Some(false) {
        result.hide_gridlines = true;
    }
    Ok(())
}

fn read_outline_pr(e: &BytesStart<'_>, result: &mut Worksheet) -> Result<(), ImportError> {
    result.outline = Some(OutlinePr {
        summary_below: read_bool_attr(e, b"summaryBelow")?.unwrap_or(true),
        summary_right: read_bool_attr(e, b"summaryRight")?.unwrap_or(true),
    });
    Ok(())
}

fn read_bool_attr(e: &BytesStart<'_>, local: &[u8]) -> Result<Option<bool>, ImportError> {
    Ok(read_attr(e, local)?.map(|v| v == "1" || v.eq_ignore_ascii_case("true")))
}

fn read_tab_color(
    e: &BytesStart<'_>,
    result: &mut Worksheet,
    theme: &ThemePalette,
) -> Result<(), ImportError> {
    let resolved = match read_attr(e, b"rgb")? {
        Some(v) => Some(v),
        None => match read_attr(e, b"theme")?.and_then(|s| s.parse::<usize>().ok()) {
            Some(slot) => theme.resolve(
                slot,
                read_attr(e, b"tint")?
                    .and_then(|t| t.parse::<f64>().ok())
                    .unwrap_or(0.0),
            ),
            None => read_attr(e, b"indexed")?
                .and_then(|s| s.parse::<usize>().ok())
                .and_then(indexed_color),
        },
    };
    if let Some(rgb) = resolved {
        let hex = rgb.trim();
        if hex.len() >= 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            result.tab_color = Some(hex[hex.len() - 6..].to_ascii_uppercase());
        }
    }
    Ok(())
}

fn read_protection(e: &BytesStart<'_>) -> Result<BTreeMap<String, String>, ImportError> {
    read_attrs(e)
}

fn namespace_declarations(e: &BytesStart<'_>) -> Result<Vec<(String, String)>, ImportError> {
    let mut out = Vec::new();
    for a in e.attributes() {
        let a = a.map_err(|err| xml_err(quick_xml::Error::from(err)))?;
        if let Some(prefix) = a.key.as_ref().strip_prefix(b"xmlns:") {
            out.push((
                String::from_utf8_lossy(prefix).into_owned(),
                String::from_utf8_lossy(&a.value).into_owned(),
            ));
        }
    }
    Ok(out)
}

pub(crate) fn self_contained(fragment: &str, inherited: &[(String, String)]) -> String {
    let first_tag = fragment.find('>').map_or(fragment, |i| &fragment[..i]);
    let mut extra = String::new();
    for (prefix, uri) in inherited {
        let used =
            fragment.contains(&format!("<{prefix}:")) || fragment.contains(&format!(" {prefix}:"));
        let declared = first_tag.contains(&format!("xmlns:{prefix}="));
        if used && !declared {
            extra.push_str(&format!(" xmlns:{prefix}=\"{uri}\""));
        }
    }
    if extra.is_empty() {
        return fragment.to_owned();
    }
    let name_end = fragment
        .char_indices()
        .skip(1)
        .find(|(_, c)| c.is_whitespace() || *c == '/' || *c == '>')
        .map_or(fragment.len(), |(i, _)| i);
    let mut out = String::with_capacity(fragment.len() + extra.len());
    out.push_str(&fragment[..name_end]);
    out.push_str(&extra);
    out.push_str(&fragment[name_end..]);
    out
}

fn read_attrs(e: &BytesStart<'_>) -> Result<BTreeMap<String, String>, ImportError> {
    let mut attrs = BTreeMap::new();
    for a in e.attributes() {
        let a = a.map_err(|err| xml_err(quick_xml::Error::from(err)))?;
        if a.key.as_ref().starts_with(b"xmlns") {
            continue;
        }
        let key = String::from_utf8_lossy(a.key.local_name().as_ref()).into_owned();
        let value = a
            .normalized_value(quick_xml::XmlVersion::Implicit1_0)
            .map_err(xml_err)?
            .into_owned();
        attrs.insert(key, value);
    }
    Ok(attrs)
}

pub fn parse_date1904(xml: &[u8]) -> Result<bool, ImportError> {
    let mut reader = Reader::from_reader(xml);
    let mut buf = Vec::new();
    let mut bounds = Bounds::new();
    loop {
        match reader.read_event_into(&mut buf).map_err(xml_err)? {
            Event::Start(e) | Event::Empty(e) => {
                bounds.count()?;
                if e.local_name().as_ref() == b"workbookPr" {
                    return Ok(read_bool_attr(&e, b"date1904")?.unwrap_or(false));
                }
            }
            Event::Eof => break,
            _ => {}
        }
        buf.clear();
    }
    Ok(false)
}

pub fn parse_workbook_settings(xml: &[u8]) -> Result<WorkbookSettings, ImportError> {
    let mut reader = Reader::from_reader(xml);
    let mut buf = Vec::new();
    let mut bounds = Bounds::new();
    let mut out = WorkbookSettings::default();
    loop {
        match reader.read_event_into(&mut buf).map_err(xml_err)? {
            Event::Start(e) | Event::Empty(e) => {
                bounds.count()?;
                match e.local_name().as_ref() {
                    b"calcPr" => out.calc = read_attrs(&e)?,
                    b"fileVersion" => out.file_version = read_attrs(&e)?,
                    b"workbookPr" => out.workbook_pr = read_attrs(&e)?,
                    b"workbookProtection" => out.protection = read_attrs(&e)?,
                    b"fileSharing" => out.file_sharing = read_attrs(&e)?,
                    b"workbookView" => out.views.push(read_attrs(&e)?),
                    _ => {}
                }
            }
            Event::Eof => break,
            _ => {}
        }
        buf.clear();
    }
    Ok(out)
}

pub fn parse_retained_refs(xml: &[u8]) -> Result<Vec<RetainedRef>, ImportError> {
    let mut reader = Reader::from_reader(xml);
    let mut buf = Vec::new();
    let mut bounds = Bounds::new();
    let mut out = Vec::new();
    loop {
        match reader.read_event_into(&mut buf).map_err(xml_err)? {
            Event::Start(e) | Event::Empty(e) => {
                bounds.count()?;
                match e.local_name().as_ref() {
                    b"externalReference" => {
                        out.push(("externalReference".to_owned(), read_attrs(&e)?));
                    }
                    b"pivotCache" => {
                        out.push(("pivotCache".to_owned(), read_attrs(&e)?));
                    }
                    _ => {}
                }
            }
            Event::Eof => break,
            _ => {}
        }
        buf.clear();
    }
    Ok(out)
}

pub type RawDefinedName = (
    String,
    Option<u32>,
    String,
    Option<String>,
    crate::sheets::model::NameAttributes,
);

fn read_name_attributes(
    e: &BytesStart<'_>,
) -> Result<crate::sheets::model::NameAttributes, ImportError> {
    let flag = |local: &[u8]| -> Result<bool, ImportError> {
        Ok(read_bool_attr(e, local)?.unwrap_or(false))
    };
    Ok(crate::sheets::model::NameAttributes {
        hidden: flag(b"hidden")?,
        function: flag(b"function")?,
        vb_procedure: flag(b"vbProcedure")?,
        xlm: flag(b"xlm")?,
        function_group_id: read_attr(e, b"functionGroupId")?.and_then(|v| v.parse().ok()),
        shortcut_key: read_attr(e, b"shortcutKey")?,
        publish_to_server: flag(b"publishToServer")?,
        workbook_parameter: flag(b"workbookParameter")?,
        custom_menu: read_attr(e, b"customMenu")?,
        description: read_attr(e, b"description")?,
        help: read_attr(e, b"help")?,
        status_bar: read_attr(e, b"statusBar")?,
    })
}

pub fn parse_defined_names(xml: &[u8]) -> Result<Vec<RawDefinedName>, ImportError> {
    let mut reader = Reader::from_reader(xml);
    let mut buf = Vec::new();
    let mut bounds = Bounds::new();

    let mut names = Vec::new();
    let mut current: Option<RawDefinedName> = None;

    loop {
        match reader.read_event_into(&mut buf).map_err(xml_err)? {
            Event::Start(e) => {
                bounds.open()?;
                if e.local_name().as_ref() == b"definedName" {
                    let name = read_attr(&e, b"name")?.unwrap_or_default();
                    let local = read_attr(&e, b"localSheetId")?.and_then(|s| s.parse().ok());
                    let comment = read_attr(&e, b"comment")?.filter(|c| !c.is_empty());
                    let attributes = read_name_attributes(&e)?;
                    current = Some((name, local, String::new(), comment, attributes));
                }
            }
            Event::Text(e) => {
                if let Some((_, _, text, _, _)) = current.as_mut() {
                    text.push_str(&text_of(&e)?);
                }
            }
            Event::GeneralRef(e) => {
                if let Some((_, _, text, _, _)) = current.as_mut() {
                    text.push_str(&ref_of(&e)?);
                }
            }
            Event::End(e) => {
                bounds.close();
                if e.local_name().as_ref() == b"definedName"
                    && let Some(entry) = current.take()
                {
                    names.push(entry);
                }
            }
            Event::Eof => break,
            _ => {}
        }
        buf.clear();
    }
    Ok(names)
}

pub fn parse_table(xml: &[u8]) -> Result<Option<RawTable>, ImportError> {
    let mut reader = Reader::from_reader(xml);
    let mut buf = Vec::new();
    let mut bounds = Bounds::new();
    let mut table: Option<RawTable> = None;
    let mut column: Option<TableColumn> = None;
    let mut cur_fc: Option<RawFilterColumn> = None;
    let mut in_text: Option<&'static str> = None;
    let mut text = String::new();

    loop {
        let event = reader.read_event_into(&mut buf).map_err(xml_err)?;
        match event {
            Event::Start(ref e) | Event::Empty(ref e) => {
                if matches!(event, Event::Start(_)) {
                    bounds.open()?;
                } else {
                    bounds.count()?;
                }
                match e.local_name().as_ref() {
                    b"table" => {
                        table = Some(RawTable {
                            attrs: read_attrs(e)?,
                            ..Default::default()
                        })
                    }
                    n if table.is_some()
                        && read_filter_element(
                            e,
                            n,
                            &mut table.as_mut().expect("checked").auto_filter_ref,
                            &mut cur_fc,
                        )? => {}
                    b"tableStyleInfo" => {
                        if let Some(t) = table.as_mut() {
                            t.style = read_attrs(e)?;
                        }
                    }
                    b"tableColumn" => {
                        let attrs = read_attrs(e)?;
                        column = Some(TableColumn {
                            id: attrs.get("id").and_then(|v| v.parse().ok()).unwrap_or(0),
                            name: attrs.get("name").cloned().unwrap_or_default(),
                            totals_row_function: attrs.get("totalsRowFunction").cloned(),
                            totals_row_label: attrs.get("totalsRowLabel").cloned(),
                            calculated_column_formula: None,
                            totals_row_formula: None,
                        });
                    }
                    b"calculatedColumnFormula" => {
                        in_text = Some("calc");
                        text.clear();
                    }
                    b"totalsRowFormula" => {
                        in_text = Some("totals");
                        text.clear();
                    }
                    _ => {}
                }
                if matches!(event, Event::Empty(_))
                    && e.local_name().as_ref() == b"tableColumn"
                    && let (Some(t), Some(c)) = (table.as_mut(), column.take())
                {
                    t.columns.push(c);
                }
            }
            Event::Text(ref e) => {
                if in_text.is_some() {
                    text.push_str(&text_of(e)?);
                }
            }
            Event::GeneralRef(ref e) => {
                if in_text.is_some() {
                    text.push_str(&ref_of(e)?);
                }
            }
            Event::End(ref e) => {
                bounds.close();
                match e.local_name().as_ref() {
                    b"filterColumn" => {
                        if let (Some(t), Some(fc)) = (table.as_mut(), cur_fc.take()) {
                            t.filter_columns.push(fc);
                        }
                    }
                    b"calculatedColumnFormula" | b"totalsRowFormula" => {
                        if let Some(c) = column.as_mut() {
                            match in_text {
                                Some("calc") => {
                                    c.calculated_column_formula = Some(std::mem::take(&mut text))
                                }
                                Some("totals") => {
                                    c.totals_row_formula = Some(std::mem::take(&mut text))
                                }
                                _ => {}
                            }
                        }
                        in_text = None;
                    }
                    b"tableColumn" => {
                        if let (Some(t), Some(c)) = (table.as_mut(), column.take()) {
                            t.columns.push(c);
                        }
                    }
                    _ => {}
                }
            }
            Event::Eof => break,
            _ => {}
        }
        buf.clear();
    }
    Ok(table)
}

#[derive(Debug, Default, Clone)]
pub struct RawTable {
    pub attrs: BTreeMap<String, String>,
    pub columns: Vec<TableColumn>,
    pub auto_filter_ref: Option<String>,
    pub filter_columns: Vec<RawFilterColumn>,
    pub style: BTreeMap<String, String>,
}

pub fn parse_table_parts(xml: &[u8]) -> Result<Vec<String>, ImportError> {
    let mut reader = Reader::from_reader(xml);
    let mut buf = Vec::new();
    let mut bounds = Bounds::new();
    let mut out = Vec::new();
    loop {
        match reader.read_event_into(&mut buf).map_err(xml_err)? {
            Event::Start(e) | Event::Empty(e) => {
                bounds.count()?;
                if e.local_name().as_ref() == b"tablePart"
                    && let Some(id) = read_attr(&e, b"id")?
                {
                    out.push(id);
                }
            }
            Event::Eof => break,
            _ => {}
        }
        buf.clear();
    }
    Ok(out)
}
