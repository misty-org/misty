use std::collections::{BTreeMap, BTreeSet};

use crate::sheets::model::{Sheet, Workbook};

use crate::sheets::layout::GridGeometry;

pub const TWIPS_PER_INCH: i64 = 1440;

const TWIPS_PER_MM: f64 = TWIPS_PER_INCH as f64 / 25.4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Paper {
    pub css: &'static str,
    pub width: i64,
    pub height: i64,
}

const fn inches(w: f64, h: f64, css: &'static str) -> Paper {
    Paper {
        css,
        width: (w * TWIPS_PER_INCH as f64) as i64,
        height: (h * TWIPS_PER_INCH as f64) as i64,
    }
}

fn millimetres(w: f64, h: f64, css: &'static str) -> Paper {
    Paper {
        css,
        width: (w * TWIPS_PER_MM).round() as i64,
        height: (h * TWIPS_PER_MM).round() as i64,
    }
}

#[must_use]
pub fn paper(code: &str) -> Paper {
    match code {
        "1" | "" => inches(8.5, 11.0, "letter"),
        "5" => inches(8.5, 14.0, "legal"),
        "8" => millimetres(297.0, 420.0, "A3"),
        "9" => millimetres(210.0, 297.0, "A4"),
        "11" => millimetres(148.0, 210.0, "A5"),
        _ => Paper {
            css: "auto",
            ..inches(8.5, 11.0, "auto")
        },
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageBox {
    pub width: i64,
    pub height: i64,
}

impl PageBox {
    #[must_use]
    pub fn new(paper: Paper, landscape: bool, margins_in: [f64; 4]) -> Self {
        let (pw, ph) = if landscape {
            (paper.height, paper.width)
        } else {
            (paper.width, paper.height)
        };
        let twips = |v: f64| (v.max(0.0) * TWIPS_PER_INCH as f64).round() as i64;
        let [top, right, bottom, left] = margins_in;
        Self {
            width: (pw - twips(left) - twips(right)).max(1),
            height: (ph - twips(top) - twips(bottom)).max(1),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scaling {
    Percent(u32),
    Fit {
        wide: Option<u32>,
        tall: Option<u32>,
    },
}

impl Scaling {
    #[must_use]
    pub fn from_print(sheet: &Sheet) -> Self {
        let num = |m: &std::collections::BTreeMap<String, String>, k: &str| {
            m.get(k).and_then(|v| v.trim().parse::<u32>().ok())
        };
        let fit_to_page = matches!(
            sheet.print.setup_pr.get("fitToPage").map(String::as_str),
            Some("1") | Some("true")
        );
        if fit_to_page {
            let axis = |k: &str| match num(&sheet.print.page, k) {
                None => Some(1),
                Some(0) => None,
                Some(n) => Some(n),
            };
            Scaling::Fit {
                wide: axis("fitToWidth"),
                tall: axis("fitToHeight"),
            }
        } else {
            Scaling::Percent(num(&sheet.print.page, "scale").unwrap_or(100))
        }
    }
}

pub const MIN_SCALE_PERCENT: u32 = 10;
pub const MAX_SCALE_PERCENT: u32 = 400;

#[must_use]
pub fn effective_scale(scaling: Scaling, content: (i64, i64), page: PageBox) -> f64 {
    match scaling {
        Scaling::Percent(p) => f64::from(p.clamp(MIN_SCALE_PERCENT, MAX_SCALE_PERCENT)) / 100.0,
        Scaling::Fit { wide, tall } => {
            let axis = |pages: Option<u32>, avail: i64, needed: i64| -> Option<f64> {
                let pages = f64::from(pages?.max(1));
                (needed > 0).then(|| avail as f64 * pages / needed as f64)
            };
            let candidates = [
                axis(wide, page.width, content.0),
                axis(tall, page.height, content.1),
            ];
            let fit = candidates
                .into_iter()
                .flatten()
                .fold(f64::INFINITY, f64::min);
            if fit.is_finite() {
                fit.clamp(f64::from(MIN_SCALE_PERCENT) / 100.0, 1.0)
            } else {
                1.0
            }
        }
    }
}

#[must_use]
pub fn content_extent(geometry: &GridGeometry, rows: (u32, u32), cols: (u32, u32)) -> (i64, i64) {
    let width = (cols.0..=cols.1).map(|c| geometry.columns.size(c)).sum();
    let height = (rows.0..=rows.1).map(|r| geometry.rows.size(r)).sum();
    (width, height)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PrintScope {
    pub rows: (u32, u32),
    pub cols: (u32, u32),
    pub title_rows: Option<(u32, u32)>,
    pub title_cols: Option<(u32, u32)>,
    pub extra_areas: u32,
}

fn sheet_name_text(workbook: &Workbook, sheet: &Sheet, name: &str) -> Option<String> {
    workbook
        .defined_names
        .iter()
        .find(|d| d.sheet == Some(sheet.id) && d.name == name)
        .map(|d| d.formula.to_string())
}

fn without_sheet(reference: &str) -> &str {
    reference.rsplit('!').next().unwrap_or(reference).trim()
}

fn a1_range(text: &str) -> Option<((u32, u32), (u32, u32))> {
    let text = without_sheet(text);
    let (a, b) = text.split_once(':').unwrap_or((text, text));
    let start = crate::sheets::formula::parse_a1(a.trim())?;
    let end = crate::sheets::formula::parse_a1(b.trim())?;
    Some((
        (start.row.min(end.row), start.row.max(end.row)),
        (start.col.min(end.col), start.col.max(end.col)),
    ))
}

#[must_use]
pub fn scope(workbook: &Workbook, sheet_index: usize) -> Option<PrintScope> {
    let sheet = workbook.sheets.get(sheet_index)?;

    let mut any = false;
    let (mut last_row, mut last_col) = (0u32, 0u32);
    for (at, _) in sheet.cells.iter() {
        any = true;
        last_row = last_row.max(at.row);
        last_col = last_col.max(at.col);
    }
    for merge in &sheet.merges {
        any = true;
        last_row = last_row.max(merge.start.row.max(merge.end.row));
        last_col = last_col.max(merge.start.col.max(merge.end.col));
    }
    if !any {
        return None;
    }
    let (mut rows, mut cols) = ((0u32, last_row), (0u32, last_col));

    let mut extra_areas = 0;
    if let Some(area) = sheet_name_text(workbook, sheet, "Print_Area") {
        let mut parts = area.split(',');
        if let Some(first) = parts.next()
            && let Some((r, c)) = a1_range(first)
        {
            rows = r;
            cols = c;
            extra_areas =
                u32::try_from(parts.filter(|p| !p.trim().is_empty()).count()).unwrap_or(u32::MAX);
        }
    }

    let (mut title_rows, mut title_cols) = (None, None);
    if let Some(titles) = sheet_name_text(workbook, sheet, "Print_Titles") {
        for part in titles.split(',') {
            let bare = without_sheet(part);
            let Some((a, b)) = bare.split_once(':') else {
                continue;
            };
            let (Some(start), Some(end)) = (
                crate::sheets::formula::parse_a1_axis(a.trim(), false),
                crate::sheets::formula::parse_a1_axis(b.trim(), true),
            ) else {
                continue;
            };
            if start.col_implicit && end.col_implicit {
                title_rows = Some((start.row.min(end.row), start.row.max(end.row)));
            } else if start.row_implicit && end.row_implicit {
                title_cols = Some((start.col.min(end.col), start.col.max(end.col)));
            }
        }
    }

    Some(PrintScope {
        rows,
        cols,
        title_rows,
        title_cols,
        extra_areas,
    })
}

pub const HF_DEFAULT_PT: f32 = 9.0;

pub const HF_LINE_FACTOR: f64 = 1.2;

pub const HF_MAX_LINES: usize = 32;

pub const HF_MAX_CHARS: usize = 4096;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HeaderField {
    Text(String),
    PageNumber(i64),
    PageCount,
    LineBreak,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HeaderPiece {
    pub field: HeaderField,
    pub font: Option<String>,
    pub size_pt: f32,
    pub bold: bool,
    pub italic: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HeaderRun {
    pub text: String,
    pub font: Option<String>,
    pub size_pt: f32,
    pub bold: bool,
    pub italic: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct HeaderFooter {
    pub sections: [Vec<HeaderPiece>; 3],
}

impl HeaderFooter {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.sections.iter().all(|s| {
            s.iter()
                .all(|p| matches!(&p.field, HeaderField::Text(t) if t.is_empty()))
        })
    }

    #[must_use]
    pub fn height_twips(&self) -> i64 {
        if self.is_empty() {
            return 0;
        }
        let section_height = |pieces: &Vec<HeaderPiece>| -> i64 {
            let mut total = 0.0f64;
            let mut line_pt = 0.0f64;
            let mut lines = 1usize;
            let mut any = false;
            for piece in pieces {
                any = true;
                if matches!(piece.field, HeaderField::LineBreak) {
                    if lines >= HF_MAX_LINES {
                        break;
                    }
                    lines += 1;
                    total += line_pt.max(f64::from(HF_DEFAULT_PT));
                    line_pt = 0.0;
                } else {
                    line_pt = line_pt.max(f64::from(piece.size_pt));
                }
            }
            if !any {
                return 0;
            }
            total += line_pt.max(f64::from(HF_DEFAULT_PT));
            (total * HF_LINE_FACTOR * TWIPS_PER_POINT).ceil() as i64
        };
        self.sections.iter().map(section_height).max().unwrap_or(0)
    }

    #[must_use]
    pub fn resolve(&self, page_number: i64, page_count: usize) -> [Vec<Vec<HeaderRun>>; 3] {
        let mut out: [Vec<Vec<HeaderRun>>; 3] = [Vec::new(), Vec::new(), Vec::new()];
        for (section, lines) in self.sections.iter().zip(out.iter_mut()) {
            let mut line: Vec<HeaderRun> = Vec::new();
            let mut budget = HF_MAX_CHARS;
            for piece in section {
                let text = match &piece.field {
                    HeaderField::LineBreak => {
                        if lines.len() + 1 >= HF_MAX_LINES {
                            break;
                        }
                        lines.push(std::mem::take(&mut line));
                        continue;
                    }
                    HeaderField::Text(t) => t.clone(),
                    HeaderField::PageNumber(offset) => {
                        page_number.saturating_add(*offset).to_string()
                    }
                    HeaderField::PageCount => page_count.to_string(),
                };
                if text.is_empty() {
                    continue;
                }
                let text: String = text.chars().take(budget).collect();
                budget -= text.chars().count();
                line.push(HeaderRun {
                    text,
                    font: piece.font.clone(),
                    size_pt: piece.size_pt,
                    bold: piece.bold,
                    italic: piece.italic,
                });
                if budget == 0 {
                    break;
                }
            }
            if !line.is_empty() || lines.is_empty() {
                lines.push(line);
            }
            while lines.last().is_some_and(Vec::is_empty) {
                lines.pop();
            }
        }
        out
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct PrintContext<'a> {
    pub file: &'a str,
    pub now: Option<f64>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct HeaderFooters {
    pub odd_header: HeaderFooter,
    pub odd_footer: HeaderFooter,
    pub even_header: Option<HeaderFooter>,
    pub even_footer: Option<HeaderFooter>,
    pub first_header: Option<HeaderFooter>,
    pub first_footer: Option<HeaderFooter>,
    pub header_margin: i64,
    pub footer_margin: i64,
    pub align_with_margins: bool,
    pub scale_with_doc: bool,
    pub refused: BTreeMap<&'static str, u64>,
}

impl HeaderFooters {
    #[must_use]
    pub fn for_page(&self, index: usize, number: i64) -> (&HeaderFooter, &HeaderFooter) {
        if index == 0
            && let (Some(header), Some(footer)) = (&self.first_header, &self.first_footer)
        {
            return (header, footer);
        }
        if number % 2 == 0
            && let (Some(header), Some(footer)) = (&self.even_header, &self.even_footer)
        {
            return (header, footer);
        }
        (&self.odd_header, &self.odd_footer)
    }

    #[must_use]
    pub fn header_height(&self) -> i64 {
        [
            Some(&self.odd_header),
            self.even_header.as_ref(),
            self.first_header.as_ref(),
        ]
        .into_iter()
        .flatten()
        .map(HeaderFooter::height_twips)
        .max()
        .unwrap_or(0)
    }

    #[must_use]
    pub fn footer_height(&self) -> i64 {
        [
            Some(&self.odd_footer),
            self.even_footer.as_ref(),
            self.first_footer.as_ref(),
        ]
        .into_iter()
        .flatten()
        .map(HeaderFooter::height_twips)
        .max()
        .unwrap_or(0)
    }
}

const TWIPS_PER_POINT: f64 = 20.0;

#[must_use]
pub fn header_footers(sheet: &Sheet, ctx: &PrintContext<'_>) -> HeaderFooters {
    let flags = &sheet.print.header_footer;
    let different_first = flag(flags, "differentFirst");
    let different_odd_even = flag(flags, "differentOddEven");
    let mut refused: BTreeMap<&'static str, u64> = BTreeMap::new();

    let text = |key: &str| {
        sheet
            .print
            .header_footer_text
            .get(key)
            .map(String::as_str)
            .unwrap_or_default()
    };
    let parse = |key: &str, refused: &mut BTreeMap<&'static str, u64>| {
        parse_header_footer(text(key), &sheet.name, ctx, refused)
    };

    let odd_header = parse("oddHeader", &mut refused);
    let odd_footer = parse("oddFooter", &mut refused);
    let even_header = different_odd_even.then(|| parse("evenHeader", &mut refused));
    let even_footer = different_odd_even.then(|| parse("evenFooter", &mut refused));
    let first_header = different_first.then(|| parse("firstHeader", &mut refused));
    let first_footer = different_first.then(|| parse("firstFooter", &mut refused));

    let inches = |key: &str, fallback: f64| {
        sheet
            .print
            .margins
            .get(key)
            .and_then(|v| v.trim().parse::<f64>().ok())
            .unwrap_or(fallback)
            .max(0.0)
    };
    let twips = |v: f64| (v * TWIPS_PER_INCH as f64).round() as i64;

    HeaderFooters {
        odd_header,
        odd_footer,
        even_header,
        even_footer,
        first_header,
        first_footer,
        header_margin: twips(inches("header", 0.3)),
        footer_margin: twips(inches("footer", 0.3)),
        align_with_margins: !off(flags, "alignWithMargins"),
        scale_with_doc: !off(flags, "scaleWithDoc"),
        refused,
    }
}

fn off(map: &BTreeMap<String, String>, key: &str) -> bool {
    matches!(map.get(key).map(String::as_str), Some("0") | Some("false"))
}

#[must_use]
pub fn parse_header_footer(
    raw: &str,
    sheet_name: &str,
    ctx: &PrintContext<'_>,
    refused: &mut BTreeMap<&'static str, u64>,
) -> HeaderFooter {
    let mut out = HeaderFooter::default();
    let mut current = 1usize;
    let mut buf = String::new();
    let mut style = HeaderPiece {
        field: HeaderField::Text(String::new()),
        font: None,
        size_pt: HF_DEFAULT_PT,
        bold: false,
        italic: false,
    };

    macro_rules! flush {
        () => {
            if !buf.is_empty() {
                out.sections[current].push(HeaderPiece {
                    field: HeaderField::Text(std::mem::take(&mut buf)),
                    ..style.clone()
                });
            }
        };
    }
    macro_rules! push_field {
        ($field:expr) => {{
            flush!();
            out.sections[current].push(HeaderPiece {
                field: $field,
                ..style.clone()
            });
        }};
    }
    let refuse = |code: &'static str, refused: &mut BTreeMap<&'static str, u64>| {
        *refused.entry(code).or_insert(0) += 1;
    };

    let stamp = |code: &str| {
        ctx.now
            .map(|serial| crate::sheets::layout::format_number(serial, code))
    };

    let mut chars = raw.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '\n' => {
                flush!();
                out.sections[current].push(HeaderPiece {
                    field: HeaderField::LineBreak,
                    ..style.clone()
                });
                continue;
            }
            '\r' => continue,
            c if c != '&' => {
                buf.push(c);
                continue;
            }
            _ => {}
        }
        let Some(code) = chars.next() else {
            buf.push('&');
            break;
        };
        match code {
            '"' => {
                let mut spec = String::new();
                for c in chars.by_ref() {
                    if c == '"' {
                        break;
                    }
                    spec.push(c);
                }
                flush!();
                let (name, weight) = spec.split_once(',').unwrap_or((spec.as_str(), ""));
                style.font = match name.trim() {
                    "" | "-" => None,
                    n => Some(n.to_owned()),
                };
                style.bold = weight.contains("Bold");
                style.italic = weight.contains("Italic") || weight.contains("Oblique");
            }
            '&' => buf.push('&'),
            d if d.is_ascii_digit() => {
                let mut size = String::from(d);
                while chars.peek().is_some_and(char::is_ascii_digit) {
                    size.push(chars.next().unwrap_or('0'));
                }
                flush!();
                if let Ok(pt) = size.parse::<f32>()
                    && (1.0..=409.0).contains(&pt)
                {
                    style.size_pt = pt;
                }
            }
            'L' | 'C' | 'R' => {
                flush!();
                current = match code {
                    'L' => 0,
                    'C' => 1,
                    _ => 2,
                };
            }
            'P' => {
                let mut offset = 0i64;
                if let Some(sign @ ('+' | '-')) = chars.peek().copied() {
                    let mut digits = String::new();
                    let mut lookahead = chars.clone();
                    lookahead.next();
                    while lookahead.peek().is_some_and(char::is_ascii_digit) {
                        digits.push(lookahead.next().unwrap_or('0'));
                    }
                    if let Ok(n) = digits.parse::<i64>() {
                        offset = if sign == '-' { -n } else { n };
                        chars = lookahead;
                    }
                }
                push_field!(HeaderField::PageNumber(offset));
            }
            'N' => push_field!(HeaderField::PageCount),
            'A' => buf.push_str(sheet_name),
            'B' => {
                flush!();
                style.bold = !style.bold;
            }
            'I' => {
                flush!();
                style.italic = !style.italic;
            }
            'F' => match ctx.file {
                "" => refuse("header/footer file name (&F)", refused),
                file => buf.push_str(file),
            },
            'Z' => match ctx.file {
                "" => refuse("header/footer file path (&Z)", refused),
                file => buf.push_str(file),
            },
            'D' => match stamp("yyyy-mm-dd") {
                Some(text) => buf.push_str(&text),
                None => refuse("header/footer date (&D)", refused),
            },
            'T' => match stamp("hh:mm:ss") {
                Some(text) => buf.push_str(&text),
                None => refuse("header/footer time (&T)", refused),
            },
            'K' => {
                for _ in 0..6 {
                    if chars.peek().is_some_and(char::is_ascii_hexdigit) {
                        chars.next();
                    }
                }
                refuse("header/footer text colour (&K)", refused);
            }
            'G' => refuse("header/footer picture (&G)", refused),
            'U' => refuse("header/footer underline (&U)", refused),
            'E' => refuse("header/footer double underline (&E)", refused),
            'S' => refuse("header/footer strikethrough (&S)", refused),
            'X' => refuse("header/footer superscript (&X)", refused),
            'Y' => refuse("header/footer subscript (&Y)", refused),
            'O' => refuse("header/footer outline (&O)", refused),
            'H' => refuse("header/footer shadow (&H)", refused),
            _ => refuse("header/footer code (unrecognized)", refused),
        }
    }
    flush!();

    for section in &mut out.sections {
        trim_section(section);
    }
    out
}

fn trim_section(pieces: &mut Vec<HeaderPiece>) {
    if let Some(HeaderPiece {
        field: HeaderField::Text(first),
        ..
    }) = pieces.first_mut()
    {
        *first = first.trim_start().to_owned();
    }
    if let Some(HeaderPiece {
        field: HeaderField::Text(last),
        ..
    }) = pieces.last_mut()
    {
        *last = last.trim_end().to_owned();
    }
    pieces.retain(|p| !matches!(&p.field, HeaderField::Text(t) if t.is_empty()));
}

pub const MAX_PAGES: usize = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Page {
    pub rows: (u32, u32),
    pub cols: (u32, u32),
    pub across: usize,
    pub down: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Pagination {
    pub scope: PrintScope,
    pub paper: Paper,
    pub landscape: bool,
    pub page_box: PageBox,
    pub margins: [i64; 4],
    pub scale: f64,
    pub gridlines: bool,
    pub title_width: i64,
    pub title_height: i64,
    pub pages: Vec<Page>,
    pub truncated: bool,
    pub header_footers: HeaderFooters,
    pub header_reserve: i64,
    pub footer_reserve: i64,
    pub first_page_number: i64,
}

impl Pagination {
    #[must_use]
    pub fn header_twips(&self) -> i64 {
        self.header_reserve
    }

    #[must_use]
    pub fn footer_twips(&self) -> i64 {
        self.footer_reserve
    }

    #[must_use]
    pub fn page_number(&self, index: usize) -> i64 {
        self.first_page_number
            .saturating_add(i64::try_from(index).unwrap_or(i64::MAX))
    }

    #[must_use]
    pub fn furniture(&self, index: usize) -> (&HeaderFooter, &HeaderFooter) {
        self.header_footers.for_page(index, self.page_number(index))
    }
}

fn flag(map: &BTreeMap<String, String>, key: &str) -> bool {
    matches!(map.get(key).map(String::as_str), Some("1") | Some("true"))
}

fn manual_breaks(breaks: &[BTreeMap<String, String>], first: u32) -> BTreeSet<u32> {
    breaks
        .iter()
        .filter_map(|b| b.get("id"))
        .filter_map(|id| id.trim().parse::<u32>().ok())
        .filter(|&id| id > first)
        .collect()
}

fn bands(
    axis: &crate::sheets::layout::Axis,
    first: u32,
    last: u32,
    avail: i64,
    breaks: &BTreeSet<u32>,
    limit: usize,
) -> (Vec<(u32, u32)>, bool) {
    let avail = avail.max(1);
    let mut out: Vec<(u32, u32)> = Vec::new();
    let mut start = first;
    loop {
        if out.len() >= limit {
            return (out, true);
        }
        let mut end = start;
        let mut used = axis.size(start);
        while end < last {
            let next = end + 1;
            if breaks.contains(&next) {
                break;
            }
            let size = axis.size(next);
            if used > 0 && used.saturating_add(size) > avail {
                break;
            }
            used = used.saturating_add(size);
            end = next;
        }
        out.push((start, end));
        if end >= last {
            return (out, false);
        }
        start = end + 1;
    }
}

#[must_use]
pub fn paginate(
    workbook: &Workbook,
    sheet_index: usize,
    geometry: &GridGeometry,
) -> Option<Pagination> {
    paginate_with_context(workbook, sheet_index, geometry, &PrintContext::default())
}

#[must_use]
pub fn paginate_with_context(
    workbook: &Workbook,
    sheet_index: usize,
    geometry: &GridGeometry,
    ctx: &PrintContext<'_>,
) -> Option<Pagination> {
    let sheet = workbook.sheets.get(sheet_index)?;
    let scope = scope(workbook, sheet_index)?;

    fn attr<'a>(m: &'a BTreeMap<String, String>, k: &str) -> &'a str {
        m.get(k).map(String::as_str).unwrap_or("")
    }
    let inches = |k: &str, fallback: f64| {
        sheet
            .print
            .margins
            .get(k)
            .and_then(|v| v.parse::<f64>().ok())
            .unwrap_or(fallback)
    };

    let paper = paper(attr(&sheet.print.page, "paperSize"));
    let landscape = attr(&sheet.print.page, "orientation") == "landscape";
    let margins_in = [
        inches("top", 0.75),
        inches("right", 0.7),
        inches("bottom", 0.75),
        inches("left", 0.7),
    ];
    let mut page_box = PageBox::new(paper, landscape, margins_in);
    let mut margins = margins_in.map(|v| (v.max(0.0) * TWIPS_PER_INCH as f64).round() as i64);

    let header_footers = header_footers(sheet, ctx);
    let header_reserve =
        (header_footers.header_margin + header_footers.header_height() - margins[0]).max(0);
    let footer_reserve =
        (header_footers.footer_margin + header_footers.footer_height() - margins[2]).max(0);
    margins[0] = margins[0].saturating_add(header_reserve);
    margins[2] = margins[2].saturating_add(footer_reserve);
    page_box.height = (page_box.height - header_reserve - footer_reserve).max(1);

    let first_page_number = if flag(&sheet.print.page, "useFirstPageNumber") {
        sheet
            .print
            .page
            .get("firstPageNumber")
            .and_then(|v| v.trim().parse::<i64>().ok())
            .unwrap_or(1)
    } else {
        1
    };

    let title_height = scope
        .title_rows
        .map(|(a, b)| (a..=b).map(|r| geometry.rows.size(r)).sum::<i64>())
        .unwrap_or(0);
    let title_width = scope
        .title_cols
        .map(|(a, b)| (a..=b).map(|c| geometry.columns.size(c)).sum::<i64>())
        .unwrap_or(0);

    let mut body_rows = scope.rows;
    let mut body_cols = scope.cols;
    let mut repeat_h = title_height;
    let mut repeat_w = title_width;
    if let Some((t0, t1)) = scope.title_rows
        && t0 <= body_rows.0
        && t1 >= body_rows.0
    {
        body_rows.0 = t1.saturating_add(1);
    }
    if let Some((t0, t1)) = scope.title_cols
        && t0 <= body_cols.0
        && t1 >= body_cols.0
    {
        body_cols.0 = t1.saturating_add(1);
    }
    if body_rows.0 > body_rows.1 {
        body_rows = scope.rows;
        repeat_h = 0;
    }
    if body_cols.0 > body_cols.1 {
        body_cols = scope.cols;
        repeat_w = 0;
    }

    let (body_w, body_h) = content_extent(geometry, body_rows, body_cols);
    let scaling = Scaling::from_print(sheet);
    let scale = effective_scale(
        scaling,
        (
            body_w.saturating_add(repeat_w),
            body_h.saturating_add(repeat_h),
        ),
        page_box,
    );

    let unscale = |v: i64| ((v as f64) / scale.max(f64::MIN_POSITIVE)).floor() as i64;
    let avail_w = unscale(page_box.width).saturating_sub(repeat_w);
    let avail_h = unscale(page_box.height).saturating_sub(repeat_h);

    let row_breaks = manual_breaks(&sheet.print.row_breaks, body_rows.0);
    let col_breaks = manual_breaks(&sheet.print.col_breaks, body_cols.0);
    let (col_bands, col_cut) = bands(
        &geometry.columns,
        body_cols.0,
        body_cols.1,
        avail_w,
        &col_breaks,
        MAX_PAGES,
    );
    let (row_bands, row_cut) = bands(
        &geometry.rows,
        body_rows.0,
        body_rows.1,
        avail_h,
        &row_breaks,
        MAX_PAGES,
    );

    let over_then_down = attr(&sheet.print.page, "pageOrder") == "overThenDown";
    let (outers, inners) = if over_then_down {
        (row_bands.len(), col_bands.len())
    } else {
        (col_bands.len(), row_bands.len())
    };
    let mut pages = Vec::new();
    let mut truncated = col_cut || row_cut;
    'outer: for outer in 0..outers {
        for inner in 0..inners {
            let (across, down) = if over_then_down {
                (inner, outer)
            } else {
                (outer, inner)
            };
            if pages.len() >= MAX_PAGES {
                truncated = true;
                break 'outer;
            }
            pages.push(Page {
                rows: row_bands[down],
                cols: col_bands[across],
                across,
                down,
            });
        }
    }

    Some(Pagination {
        scope,
        paper,
        landscape,
        page_box,
        margins,
        scale,
        gridlines: flag(&sheet.print.options, "gridLines"),
        title_width: repeat_w,
        title_height: repeat_h,
        pages,
        truncated,
        header_footers,
        header_reserve,
        footer_reserve,
        first_page_number,
    })
}
