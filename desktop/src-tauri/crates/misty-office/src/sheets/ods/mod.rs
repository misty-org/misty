use std::io::{Cursor, Read, Write};

use crate::sheets::formula::stored::Origin;
use crate::sheets::import::{CompatibilityReport, ModelOutcome, RetentionOutcome};
use crate::sheets::model::{Cell, CellRef, CellValue, Id, Sheet, SheetId, Workbook};
use quick_xml::events::Event;

#[derive(Debug)]
pub enum OdsError {
    NotAPackage(String),
    NoContent,
    Malformed(String),
    TooLarge { bytes: u64, limit: u64 },
    TooManyCells { cells: usize, limit: usize },
    Write(String),
}

impl std::fmt::Display for OdsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotAPackage(why) => write!(f, "not an OpenDocument package: {why}"),
            Self::NoContent => write!(f, "the package has no content.xml, so it holds no document"),
            Self::Malformed(why) => write!(f, "content.xml is malformed: {why}"),
            Self::TooLarge { bytes, limit } => {
                write!(
                    f,
                    "content.xml is {bytes} bytes, over the {limit}-byte limit"
                )
            }
            Self::TooManyCells { cells, limit } => {
                write!(
                    f,
                    "the document declares {cells} cells, over the {limit}-cell limit \
                     (a repeat attribute can declare millions from a few hundred bytes)"
                )
            }
            Self::Write(why) => write!(f, "could not write the package: {why}"),
        }
    }
}

impl std::error::Error for OdsError {}

const MAX_CONTENT_BYTES: u64 = 256 * 1024 * 1024;

const MAX_REPEAT: u32 = 4096;

pub const MAX_POPULATED_CELLS: usize = 8_000_000;

pub fn import_ods(bytes: &[u8]) -> Result<(Workbook, CompatibilityReport), OdsError> {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes))
        .map_err(|e| OdsError::NotAPackage(e.to_string()))?;
    let Some(xml) = read_part(&mut zip, "content.xml")? else {
        return Err(OdsError::NoContent);
    };
    let (mut workbook, mut report) = read_content(&xml)?;
    read_document_meta(&mut zip, &mut workbook.properties, &mut report);
    report_unread_parts(&mut zip, &mut report);
    workbook.strings.preserve_all();
    Ok((workbook, report))
}

fn read_part(
    zip: &mut zip::ZipArchive<Cursor<&[u8]>>,
    name: &str,
) -> Result<Option<String>, OdsError> {
    read_part_bounded(zip, name, MAX_CONTENT_BYTES)
}

fn read_part_bounded(
    zip: &mut zip::ZipArchive<Cursor<&[u8]>>,
    name: &str,
    limit: u64,
) -> Result<Option<String>, OdsError> {
    let Ok(mut entry) = zip.by_name(name) else {
        return Ok(None);
    };
    if entry.size() > limit {
        return Err(OdsError::TooLarge {
            bytes: entry.size(),
            limit,
        });
    }
    let mut xml = String::new();
    Read::by_ref(&mut entry)
        .take(limit + 1)
        .read_to_string(&mut xml)
        .map_err(|e| OdsError::Malformed(e.to_string()))?;
    if xml.len() as u64 > limit {
        return Err(OdsError::TooLarge {
            bytes: xml.len() as u64,
            limit,
        });
    }
    Ok(Some(xml))
}

fn read_document_meta(
    zip: &mut zip::ZipArchive<Cursor<&[u8]>>,
    properties: &mut crate::sheets::model::DocumentProperties,
    report: &mut CompatibilityReport,
) {
    let unreadable = |report: &mut CompatibilityReport| {
        report.record(
            "document metadata (unreadable)",
            ModelOutcome::Omitted,
            RetentionOutcome::NotRetained,
        );
    };
    let xml = match read_part(zip, "meta.xml") {
        Ok(Some(xml)) => xml,
        Ok(None) => return,
        Err(_) => return unreadable(report),
    };
    let Ok((read, unmodelled)) = parse_meta(&xml) else {
        return unreadable(report);
    };
    *properties = read;
    for name in unmodelled {
        report.record(
            &format!("document metadata: {name}"),
            ModelOutcome::Omitted,
            RetentionOutcome::NotRetained,
        );
    }
}

fn report_unread_parts(zip: &mut zip::ZipArchive<Cursor<&[u8]>>, report: &mut CompatibilityReport) {
    for (part, feature) in [
        ("styles.xml", "document styles (styles.xml)"),
        ("settings.xml", "view settings (settings.xml)"),
    ] {
        if zip.index_for_name(part).is_some() {
            report.record(
                feature,
                ModelOutcome::Omitted,
                RetentionOutcome::NotRetained,
            );
        }
    }
}

#[allow(clippy::type_complexity)]
fn parse_meta(
    xml: &str,
) -> Result<
    (
        crate::sheets::model::DocumentProperties,
        std::collections::BTreeSet<String>,
    ),
    OdsError,
> {
    let mut reader = quick_xml::Reader::from_str(xml);
    reader.config_mut().trim_text(false);

    let mut properties = crate::sheets::model::DocumentProperties::default();
    let mut unmodelled: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    let mut in_meta = false;
    let mut field: Option<String> = None;
    let mut text = String::new();

    loop {
        match reader
            .read_event()
            .map_err(|e| OdsError::Malformed(e.to_string()))?
        {
            Event::Eof => break,
            Event::Start(e) => {
                let name = local_name(e.name().as_ref());
                if name == "meta" {
                    in_meta = true;
                } else if in_meta && field.is_none() {
                    field = Some(name);
                    text.clear();
                }
            }
            Event::Empty(e) => {
                let name = local_name(e.name().as_ref());
                if in_meta && field.is_none() {
                    store_meta(&mut properties, &mut unmodelled, &name, "");
                }
            }
            Event::Text(t) if field.is_some() => {
                let raw = t.decode().map_err(|e| OdsError::Malformed(e.to_string()))?;
                text.push_str(&unescaped(&raw));
            }
            Event::GeneralRef(r) if field.is_some() => {
                let name = r.decode().map_err(|e| OdsError::Malformed(e.to_string()))?;
                match r.resolve_char_ref() {
                    Ok(Some(c)) => text.push(c),
                    _ => text.push_str(
                        quick_xml::escape::resolve_predefined_entity(&name)
                            .unwrap_or(&format!("&{name};")),
                    ),
                }
            }
            Event::End(e) => {
                let name = local_name(e.name().as_ref());
                if name == "meta" {
                    in_meta = false;
                } else if field.as_deref() == Some(name.as_str()) {
                    store_meta(&mut properties, &mut unmodelled, &name, &text);
                    field = None;
                }
            }
            _ => {}
        }
    }

    if in_meta {
        return Err(OdsError::Malformed(
            "meta.xml ends inside <office:meta>".to_owned(),
        ));
    }

    Ok((properties, unmodelled))
}

fn store_meta(
    properties: &mut crate::sheets::model::DocumentProperties,
    unmodelled: &mut std::collections::BTreeSet<String>,
    name: &str,
    text: &str,
) {
    match name {
        "generator" => properties.generator = text.to_owned(),
        "title" => properties.title = text.to_owned(),
        "description" => properties.description = text.to_owned(),
        "subject" => properties.subject = text.to_owned(),
        "keyword" if !text.is_empty() => properties.keywords.push(text.to_owned()),
        "keyword" => {}
        "initial-creator" => properties.creator = text.to_owned(),
        "creator" => properties.last_modified_by = text.to_owned(),
        "creation-date" => properties.created = text.to_owned(),
        "date" => properties.modified = text.to_owned(),
        "language" => properties.language = text.to_owned(),
        other => {
            unmodelled.insert(other.to_owned());
        }
    }
}

#[derive(Default)]
struct Pending {
    value_type: String,
    value: String,
    text: String,
    formula: String,
    repeat: u32,
}

fn read_content(xml: &str) -> Result<(Workbook, CompatibilityReport), OdsError> {
    let mut reader = quick_xml::Reader::from_str(xml);
    let config = reader.config_mut();
    config.trim_text(false);

    let mut workbook = Workbook::new(Id::from_parts(1, 1));
    let mut report = CompatibilityReport::default();
    let mut cells: usize = 0;

    let mut row: u32 = 0;
    let mut col: u32 = 0;
    let mut row_repeat: u32 = 1;
    let mut pending: Option<Pending> = None;
    let mut in_text = false;
    let mut next_id = 2u64;

    loop {
        match reader
            .read_event()
            .map_err(|e| OdsError::Malformed(e.to_string()))?
        {
            Event::Eof => break,
            ref ev @ (Event::Start(ref e) | Event::Empty(ref e)) => {
                let self_closing = matches!(ev, Event::Empty(_));
                let name = local_name(e.name().as_ref());
                match name.as_str() {
                    "table" => {
                        let title = attr(e, "table:name")
                            .unwrap_or_else(|| format!("Sheet{}", workbook.sheets.len() + 1));
                        workbook
                            .sheets
                            .push(Sheet::new(SheetId(Id::from_parts(next_id, 1)), title));
                        next_id += 1;
                        row = 0;
                        col = 0;
                    }
                    "table-row" => {
                        row_repeat = attr(e, "table:number-rows-repeated")
                            .and_then(|v| v.parse().ok())
                            .unwrap_or(1);
                        col = 0;
                        if self_closing {
                            row = row.saturating_add(row_repeat);
                        }
                    }
                    "table-cell" | "covered-table-cell" => {
                        if name == "covered-table-cell" {
                            report.record(
                                "merged cells",
                                ModelOutcome::Omitted,
                                RetentionOutcome::NotRetained,
                            );
                        }
                        let cell = Pending {
                            value_type: attr(e, "office:value-type").unwrap_or_default(),
                            value: attr(e, "office:value")
                                .or_else(|| attr(e, "office:boolean-value"))
                                .or_else(|| attr(e, "office:date-value"))
                                .unwrap_or_default(),
                            text: String::new(),
                            formula: attr(e, "table:formula").unwrap_or_default(),
                            repeat: attr(e, "table:number-columns-repeated")
                                .and_then(|v| v.parse().ok())
                                .unwrap_or(1),
                        };
                        if self_closing {
                            col = col.saturating_add(place(
                                &mut workbook,
                                &mut report,
                                row,
                                col,
                                row_repeat,
                                &cell,
                                &mut cells,
                            )?);
                        } else {
                            pending = Some(cell);
                        }
                    }
                    "s" if in_text => {
                        if let Some(p) = pending.as_mut() {
                            let n: usize = attr(e, "text:c")
                                .and_then(|v| v.parse().ok())
                                .unwrap_or(1)
                                .min(MAX_REPEAT as usize);
                            p.text.push_str(&" ".repeat(n));
                        }
                    }
                    "tab" if in_text => {
                        if let Some(p) = pending.as_mut() {
                            p.text.push('\t');
                        }
                    }
                    "p" => {
                        in_text = !self_closing;
                        if let Some(p) = pending.as_mut()
                            && !p.text.is_empty()
                        {
                            p.text.push('\n');
                        }
                    }
                    "table-column" => {}
                    "style" | "automatic-styles" => report.record(
                        "styles",
                        ModelOutcome::Omitted,
                        RetentionOutcome::NotRetained,
                    ),
                    "database-ranges" => report.record(
                        "database ranges",
                        ModelOutcome::Omitted,
                        RetentionOutcome::NotRetained,
                    ),
                    "chart" => report.record(
                        "charts",
                        ModelOutcome::Omitted,
                        RetentionOutcome::NotRetained,
                    ),
                    "frame" | "image" => report.record(
                        "images and frames",
                        ModelOutcome::Omitted,
                        RetentionOutcome::NotRetained,
                    ),
                    "conditional-formats" | "conditional-format" => report.record(
                        "conditional formatting",
                        ModelOutcome::Omitted,
                        RetentionOutcome::NotRetained,
                    ),
                    "content-validations" => report.record(
                        "data validation",
                        ModelOutcome::Omitted,
                        RetentionOutcome::NotRetained,
                    ),
                    _ => {}
                }
            }
            Event::Text(t) => {
                if in_text && let Some(p) = pending.as_mut() {
                    let raw = t.decode().map_err(|e| OdsError::Malformed(e.to_string()))?;
                    p.text.push_str(&unescaped(&raw));
                }
            }
            Event::GeneralRef(r) => {
                if in_text && let Some(p) = pending.as_mut() {
                    let name = r.decode().map_err(|e| OdsError::Malformed(e.to_string()))?;
                    match r.resolve_char_ref() {
                        Ok(Some(c)) => p.text.push(c),
                        _ => p.text.push_str(
                            quick_xml::escape::resolve_predefined_entity(&name)
                                .unwrap_or(&format!("&{name};")),
                        ),
                    }
                }
            }
            Event::End(e) => match local_name(e.name().as_ref()).as_str() {
                "p" => in_text = false,
                "table-cell" | "covered-table-cell" => {
                    if let Some(p) = pending.take() {
                        let width = place(
                            &mut workbook,
                            &mut report,
                            row,
                            col,
                            row_repeat,
                            &p,
                            &mut cells,
                        )?;
                        col = col.saturating_add(width);
                    }
                }
                "table-row" => row = row.saturating_add(row_repeat),
                _ => {}
            },
            _ => {}
        }
    }

    if workbook.sheets.is_empty() {
        workbook
            .sheets
            .push(Sheet::new(SheetId(Id::from_parts(2, 1)), "Sheet1"));
    }
    Ok((workbook, report))
}

fn place(
    workbook: &mut Workbook,
    report: &mut CompatibilityReport,
    row: u32,
    col: u32,
    row_repeat: u32,
    p: &Pending,
    cells: &mut usize,
) -> Result<u32, OdsError> {
    if workbook.sheets.is_empty() {
        return Ok(p.repeat.max(1));
    }
    let value = match p.value_type.as_str() {
        "float" | "percentage" | "currency" => p
            .value
            .parse::<f64>()
            .map_or(CellValue::Empty, CellValue::Number),
        "boolean" => CellValue::Bool(p.value.eq_ignore_ascii_case("true")),
        "date" | "time" => {
            report.record(
                "dates as text",
                ModelOutcome::Degraded,
                RetentionOutcome::NotRetained,
            );
            let text = if p.text.is_empty() {
                p.value.clone()
            } else {
                p.text.clone()
            };
            CellValue::InlineString(workbook.strings.intern(&text))
        }
        "string" => CellValue::InlineString(workbook.strings.intern(&p.text)),
        _ if !p.text.is_empty() => CellValue::InlineString(workbook.strings.intern(&p.text)),
        _ => CellValue::Empty,
    };

    let has_formula = !p.formula.is_empty();
    if value == CellValue::Empty && !has_formula {
        return Ok(p.repeat.max(1));
    }

    let handle = has_formula
        .then(|| translate_formula(&p.formula))
        .flatten()
        .map(|expr| workbook.store_formula_at(expr, Origin::at(row, col)));
    if has_formula && handle.is_none() {
        report.record(
            "formulas this converter cannot translate",
            ModelOutcome::Degraded,
            RetentionOutcome::NotRetained,
        );
    }
    let mut outside = 0u64;
    let Some(sheet) = workbook.sheets.last_mut() else {
        return Ok(p.repeat.max(1));
    };
    let rows = row_repeat.clamp(1, MAX_REPEAT);
    let cols = p.repeat.clamp(1, MAX_REPEAT);
    if *cells + (rows as usize).saturating_mul(cols as usize) > MAX_POPULATED_CELLS {
        return Err(OdsError::TooManyCells {
            cells: *cells + (rows as usize).saturating_mul(cols as usize),
            limit: MAX_POPULATED_CELLS,
        });
    }
    *cells += (rows as usize).saturating_mul(cols as usize);
    for dr in 0..rows {
        for dc in 0..cols {
            let at = CellRef::new(row.saturating_add(dr), col.saturating_add(dc));
            if !at.in_grid() {
                outside += 1;
                continue;
            }
            let mut cell = Cell::value(value.clone());
            cell.formula = handle;
            sheet.cells.set(at, cell);
        }
    }
    if outside > 0 {
        report.record_n(
            "cells outside this engine's grid",
            ModelOutcome::Omitted,
            RetentionOutcome::NotRetained,
            outside,
        );
    }
    Ok(p.repeat.max(1))
}

fn translate_formula(raw: &str) -> Option<crate::sheets::formula::Expr> {
    let body = raw
        .split_once(":=")
        .map(|(_, rest)| rest)
        .or_else(|| raw.strip_prefix('='))?;

    let mut out = String::with_capacity(body.len());
    let mut chars = body.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                out.push('"');
                while let Some(d) = chars.next() {
                    out.push(d);
                    if d == '"' {
                        if chars.peek() == Some(&'"') {
                            out.push('"');
                            chars.next();
                            continue;
                        }
                        break;
                    }
                }
            }
            ';' => out.push(','),
            '|' => out.push(';'),
            '[' => {
                let mut inner = String::new();
                for c in chars.by_ref() {
                    if c == ']' {
                        break;
                    }
                    inner.push(c);
                }
                out.push_str(&a1_from_odf(&inner)?);
            }
            _ => out.push(c),
        }
    }
    crate::sheets::formula::parse(&out).ok()
}

fn a1_from_odf(inner: &str) -> Option<String> {
    if inner.contains('#') || inner.starts_with("$$") {
        return None;
    }
    let (first, second) = split_odf_range(inner);
    let (sheet, address) = odf_parts(first)?;
    if let Some(second) = second {
        let (far_sheet, far_address) = odf_parts(second)?;
        if let (Some(near), Some(far)) = (&sheet, &far_sheet)
            && near != far
        {
            let pair = format!("{}:{}", unquoted(near), unquoted(far)).replace('\'', "''");
            let area = if address == far_address {
                address.to_owned()
            } else {
                format!("{address}:{far_address}")
            };
            return Some(format!("'{pair}'!{area}"));
        }
        let mut out = String::new();
        if let Some(name) = &sheet {
            out.push_str(name);
            out.push('!');
        }
        out.push_str(address);
        out.push(':');
        out.push_str(far_address);
        return Some(out);
    }
    let mut out = String::new();
    if let Some(name) = &sheet {
        out.push_str(name);
        out.push('!');
    }
    out.push_str(address);
    Some(out)
}

fn unquoted(name: &str) -> String {
    match name.strip_prefix('\'').and_then(|n| n.strip_suffix('\'')) {
        Some(inner) => inner.replace("''", "'"),
        None => name.to_owned(),
    }
}

fn split_odf_range(inner: &str) -> (&str, Option<&str>) {
    let mut quoted = false;
    for (i, c) in inner.char_indices() {
        match c {
            '\'' => quoted = !quoted,
            ':' if !quoted => return (&inner[..i], Some(&inner[i + 1..])),
            _ => {}
        }
    }
    (inner, None)
}

fn odf_parts(part: &str) -> Option<(Option<String>, &str)> {
    let rest = part.strip_prefix('$').unwrap_or(part);
    if let Some(quoted) = rest.strip_prefix('\'') {
        let mut name = String::new();
        let mut chars = quoted.char_indices();
        while let Some((i, c)) = chars.next() {
            if c != '\'' {
                name.push(c);
                continue;
            }
            if quoted[i + 1..].starts_with('\'') {
                name.push('\'');
                chars.next();
                continue;
            }
            let address = quoted[i + 1..].strip_prefix('.')?;
            return Some((Some(format!("'{}'", name.replace('\'', "''"))), address));
        }
        return None;
    }
    let (name, address) = rest.split_once('.')?;
    if name.is_empty() {
        return Some((None, address));
    }
    Some((Some(name.to_owned()), address))
}

fn unescaped(raw: &str) -> String {
    quick_xml::escape::unescape(raw).map_or_else(|_| raw.to_owned(), |text| text.into_owned())
}

fn local_name(raw: &[u8]) -> String {
    let text = String::from_utf8_lossy(raw);
    text.rsplit(':').next().unwrap_or(&text).to_owned()
}

fn attr(e: &quick_xml::events::BytesStart<'_>, want: &str) -> Option<String> {
    let short = want.rsplit(':').next().unwrap_or(want);
    e.attributes().flatten().find_map(|a| {
        let key = String::from_utf8_lossy(a.key.as_ref()).to_string();
        let matches = key == want || key.rsplit(':').next() == Some(short);
        matches.then(|| unescaped(&String::from_utf8_lossy(&a.value)))
    })
}

pub fn export_ods(workbook: &Workbook) -> Result<Vec<u8>, OdsError> {
    let mut out = Vec::new();
    {
        let mut zip = zip::ZipWriter::new(Cursor::new(&mut out));
        zip.start_file(
            "mimetype",
            zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Stored),
        )
        .map_err(|e| OdsError::Write(e.to_string()))?;
        zip.write_all(b"application/vnd.oasis.opendocument.spreadsheet")
            .map_err(|e| OdsError::Write(e.to_string()))?;

        let deflated = zip::write::SimpleFileOptions::default();
        let meta = (!workbook.properties.is_empty()).then(|| meta_xml(&workbook.properties));

        zip.add_directory("META-INF", deflated)
            .map_err(|e| OdsError::Write(e.to_string()))?;
        zip.start_file("META-INF/manifest.xml", deflated)
            .map_err(|e| OdsError::Write(e.to_string()))?;
        zip.write_all(manifest(meta.is_some()).as_bytes())
            .map_err(|e| OdsError::Write(e.to_string()))?;

        if let Some(meta) = meta {
            zip.start_file("meta.xml", deflated)
                .map_err(|e| OdsError::Write(e.to_string()))?;
            zip.write_all(meta.as_bytes())
                .map_err(|e| OdsError::Write(e.to_string()))?;
        }

        zip.start_file("content.xml", deflated)
            .map_err(|e| OdsError::Write(e.to_string()))?;
        zip.write_all(content_xml(workbook).as_bytes())
            .map_err(|e| OdsError::Write(e.to_string()))?;
        zip.finish().map_err(|e| OdsError::Write(e.to_string()))?;
    }
    Ok(out)
}

fn manifest(with_meta: bool) -> String {
    let mut out = String::from(concat!(
        r#"<?xml version="1.0" encoding="UTF-8"?>"#,
        r#"<manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0" manifest:version="1.2">"#,
        r#"<manifest:file-entry manifest:full-path="/" manifest:version="1.2" manifest:media-type="application/vnd.oasis.opendocument.spreadsheet"/>"#,
        r#"<manifest:file-entry manifest:full-path="content.xml" manifest:media-type="text/xml"/>"#,
    ));
    if with_meta {
        out.push_str(
            r#"<manifest:file-entry manifest:full-path="meta.xml" manifest:media-type="text/xml"/>"#,
        );
    }
    out.push_str("</manifest:manifest>");
    out
}

fn meta_xml(properties: &crate::sheets::model::DocumentProperties) -> String {
    let mut out = String::from(concat!(
        r#"<?xml version="1.0" encoding="UTF-8"?>"#,
        r#"<office:document-meta"#,
        r#" xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0""#,
        r#" xmlns:meta="urn:oasis:names:tc:opendocument:xmlns:meta:1.0""#,
        r#" xmlns:dc="http://purl.org/dc/elements/1.1/""#,
        r#" office:version="1.2">"#,
        r#"<office:meta>"#,
    ));
    let element = |out: &mut String, name: &str, value: &str| {
        if !value.is_empty() {
            out.push_str(&format!("<{name}>{}</{name}>", escape(value)));
        }
    };
    element(&mut out, "meta:generator", &properties.generator);
    element(&mut out, "dc:title", &properties.title);
    element(&mut out, "dc:description", &properties.description);
    element(&mut out, "dc:subject", &properties.subject);
    for keyword in &properties.keywords {
        element(&mut out, "meta:keyword", keyword);
    }
    element(&mut out, "meta:initial-creator", &properties.creator);
    element(&mut out, "meta:creation-date", &properties.created);
    element(&mut out, "dc:creator", &properties.last_modified_by);
    element(&mut out, "dc:date", &properties.modified);
    element(&mut out, "dc:language", &properties.language);
    out.push_str("</office:meta></office:document-meta>");
    out
}

fn content_xml(workbook: &Workbook) -> String {
    let mut out = String::from(concat!(
        r#"<?xml version="1.0" encoding="UTF-8"?>"#,
        r#"<office:document-content"#,
        r#" xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0""#,
        r#" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0""#,
        r#" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0""#,
        r#" xmlns:of="urn:oasis:names:tc:opendocument:xmlns:of:1.2""#,
        r#" office:version="1.2">"#,
        r#"<office:body><office:spreadsheet>"#,
    ));
    for sheet in &workbook.sheets {
        out.push_str(&format!(
            r#"<table:table table:name="{}">"#,
            escape(&sheet.name)
        ));
        let mut open_row: Option<u32> = None;
        let mut next_col = 0u32;
        for (at, cell) in sheet.cells.iter() {
            if open_row != Some(at.row) {
                if open_row.is_some() {
                    out.push_str("</table:table-row>");
                }
                let first_free = open_row.map_or(0, |r| r + 1);
                if at.row > first_free {
                    out.push_str(&repeated("table:table-row", at.row - first_free));
                }
                out.push_str("<table:table-row>");
                open_row = Some(at.row);
                next_col = 0;
            }
            if at.col > next_col {
                out.push_str(&repeated("table:table-cell", at.col - next_col));
            }
            out.push_str(&cell_xml(workbook, cell, Origin::at(at.row, at.col)));
            next_col = at.col + 1;
        }
        if open_row.is_some() {
            out.push_str("</table:table-row>");
        }
        out.push_str("</table:table>");
    }
    out.push_str("</office:spreadsheet></office:body></office:document-content>");
    out
}

fn repeated(element: &str, count: u32) -> String {
    let attribute = if element == "table:table-row" {
        "table:number-rows-repeated"
    } else {
        "table:number-columns-repeated"
    };
    if count == 1 {
        format!("<{element}/>")
    } else {
        format!(r#"<{element} {attribute}="{count}"/>"#)
    }
}

fn cell_xml(workbook: &Workbook, cell: &Cell, origin: Origin) -> String {
    let formula = cell
        .formula
        .and_then(|handle| workbook.formula(handle))
        .and_then(|expr| odf_formula(expr, origin))
        .map(|text| format!(r#" table:formula="{}""#, escape(&text)))
        .unwrap_or_default();

    match &cell.value {
        CellValue::Number(n) => format!(
            r#"<table:table-cell{formula} office:value-type="float" office:value="{n}"><text:p>{n}</text:p></table:table-cell>"#
        ),
        CellValue::Bool(b) => format!(
            r#"<table:table-cell{formula} office:value-type="boolean" office:boolean-value="{b}"><text:p>{b}</text:p></table:table-cell>"#
        ),
        CellValue::SharedString(id) | CellValue::InlineString(id) => format!(
            r#"<table:table-cell{formula} office:value-type="string"><text:p>{}</text:p></table:table-cell>"#,
            escape(workbook.strings.get(*id).unwrap_or_default())
        ),
        CellValue::Error(e) => format!(
            r#"<table:table-cell{formula} office:value-type="string"><text:p>{}</text:p></table:table-cell>"#,
            escape(&e.to_string())
        ),
        CellValue::Empty => format!("<table:table-cell{formula}/>"),
    }
}

fn odf_formula(expr: &crate::sheets::formula::Expr, origin: Origin) -> Option<String> {
    if !writable_in_odf(expr) {
        return None;
    }
    let mut expr = expr.clone();
    let mut three_d: Vec<String> = Vec::new();
    take_3d(&mut expr, &mut three_d, origin)?;
    let text = crate::sheets::formula::print_at(&expr, origin);
    if !three_d.is_empty() && text.matches(MARK).count() != 2 * three_d.len() {
        return None;
    }
    let chars: Vec<char> = text.chars().collect();
    let spans = crate::sheets::formula::reference_spans(&text);

    let mut out = String::from("of:=");
    let mut next = 0usize;
    let mut i = 0usize;
    while i < chars.len() {
        while spans.get(next).is_some_and(|s| s.start < i) {
            next += 1;
        }
        if let Some(span) = spans.get(next).filter(|s| s.start == i) {
            let raw: String = chars[span.start..span.end].iter().collect();
            out.push_str(&odf_reference(&raw)?);
            i = span.end;
            next += 1;
            continue;
        }
        match chars[i] {
            '"' => {
                out.push('"');
                i += 1;
                while i < chars.len() {
                    out.push(chars[i]);
                    if chars[i] == '"' {
                        if chars.get(i + 1) == Some(&'"') {
                            out.push('"');
                            i += 2;
                            continue;
                        }
                        i += 1;
                        break;
                    }
                    i += 1;
                }
            }
            ',' => {
                out.push(';');
                i += 1;
            }
            ';' => {
                out.push('|');
                i += 1;
            }
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    for (i, odf) in three_d.iter().enumerate() {
        out = out.replace(&format!("\"{MARK}{i}{MARK}\""), odf);
    }
    Some(out)
}

const MARK: char = '\u{E000}';

fn take_3d(
    expr: &mut crate::sheets::formula::Expr,
    spans: &mut Vec<String>,
    origin: Origin,
) -> Option<()> {
    use crate::sheets::formula::Expr;
    match expr {
        Expr::Reference3d(r) => {
            let start = r.start.at(origin)?;
            let end = match &r.end {
                Some(end) => end.at(origin)?,
                None => start.clone(),
            };
            let qualified = |sheet: &str, at: &crate::sheets::formula::CellReference| {
                let mut at = at.clone();
                at.sheet = Some(sheet.to_owned());
                let text = at.to_string();
                let (sheet, address) = text.rsplit_once('!').unwrap_or(("", &text));
                format!("${sheet}.{address}")
            };
            spans.push(format!(
                "[{}:{}]",
                qualified(&r.first, &start),
                qualified(&r.last, &end)
            ));
            *expr = Expr::Text(format!("{MARK}{}{MARK}", spans.len() - 1));
            Some(())
        }
        Expr::Unary { operand, .. } => take_3d(operand, spans, origin),
        Expr::Binary { left, right, .. } => {
            take_3d(left, spans, origin)?;
            take_3d(right, spans, origin)
        }
        Expr::Function { args, .. } | Expr::Call { args, .. } => {
            args.iter_mut().try_for_each(|a| take_3d(a, spans, origin))
        }
        _ => Some(()),
    }
}

fn writable_in_odf(expr: &crate::sheets::formula::Expr) -> bool {
    use crate::sheets::formula::Expr;
    match expr {
        Expr::Number(_) | Expr::Bool(_) | Expr::Text(_) | Expr::Error(_) | Expr::Empty => true,
        Expr::Array(_) => true,
        Expr::Reference(r) => !r.col_implicit && !r.row_implicit,
        Expr::Range(a, b) => {
            !a.col_implicit && !a.row_implicit && !b.col_implicit && !b.row_implicit
        }
        Expr::Reference3d(r) => {
            let open =
                |s: &crate::sheets::formula::stored::StoredRef| s.col_implicit || s.row_implicit;
            !open(&r.start) && !r.end.as_ref().is_some_and(open)
        }
        Expr::Name(_) | Expr::Raw(_) | Expr::StructuredRef { .. } | Expr::Call { .. } => false,
        Expr::Unary { operand, .. } => writable_in_odf(operand),
        Expr::Binary { left, right, .. } => writable_in_odf(left) && writable_in_odf(right),
        Expr::Function { name, .. }
            if name == crate::sheets::formula::parse::ANCHORARRAY
                || name == crate::sheets::formula::parse::SINGLE =>
        {
            false
        }
        Expr::Function { args, .. } => args.iter().all(writable_in_odf),
    }
}

fn odf_reference(raw: &str) -> Option<String> {
    let (sheet, address) = match raw.rfind('!') {
        Some(at) => (Some(&raw[..at]), &raw[at + 1..]),
        None => (None, raw),
    };
    let qualifier = match sheet {
        None => ".".to_owned(),
        Some(name) => format!("${name}."),
    };
    match address.split_once(':') {
        Some((near, far)) => Some(format!("[{qualifier}{near}:.{far}]")),
        None => Some(format!("[{qualifier}{address}]")),
    }
}

#[must_use]
pub fn export_loss(workbook: &Workbook) -> CompatibilityReport {
    let mut report = CompatibilityReport::default();
    let mut gone = |feature: &str, count: usize| {
        report.record_n(
            feature,
            ModelOutcome::Omitted,
            RetentionOutcome::NotRetained,
            count as u64,
        );
    };

    gone("defined names", workbook.defined_names.len());
    // This writer has no place for the workbook's macros. (A `jsaProject.bin` can
    // sit at the root of an ODF package; until it is carried, the loss is named
    // here.)
    gone(
        "macros",
        workbook.macros.macros.len() + workbook.macros.custom_functions.len(),
    );

    let mut formatted = 0usize;
    let mut untranslatable = 0usize;
    let mut errors = 0usize;
    for sheet in &workbook.sheets {
        gone("merged cells", sheet.merges.len());
        gone("column widths", usize::from(!sheet.columns.is_empty()));
        gone("row heights", usize::from(!sheet.rows.is_empty()));
        gone("hidden rows", sheet.hidden_rows.len());
        gone("hidden columns", sheet.hidden_cols.len());
        gone(
            "outline groups",
            sheet.row_outline_levels.len() + sheet.col_outline_levels.len(),
        );
        gone(
            "frozen panes",
            usize::from(sheet.view.frozen_rows > 0 || sheet.view.frozen_cols > 0),
        );
        let view_settings = crate::sheets::model::SheetView {
            frozen_rows: 0,
            frozen_cols: 0,
            tab_selected: false,
            ..sheet.view
        };
        gone(
            "sheet view settings",
            usize::from(view_settings != Default::default()),
        );
        gone("tab colour", usize::from(sheet.tab_color.is_some()));
        gone("data validation", sheet.validations.len());
        gone("conditional formatting", sheet.conditional_formats.len());
        gone("comments", sheet.comments.len());
        gone("hyperlinks", sheet.hyperlinks.len());
        gone(
            "print setup",
            usize::from(sheet.print != Default::default()),
        );
        gone("charts", sheet.charts.len());
        gone("images", sheet.images.len());
        gone("sort state", usize::from(sheet.sort_state.is_some()));
        gone("sheet format", sheet.format_pr.len());

        for (at, cell) in sheet.cells.iter() {
            if cell.style.is_some() {
                formatted += 1;
            }
            if matches!(cell.value, CellValue::Error(_)) {
                errors += 1;
            }
            if cell
                .formula
                .and_then(|handle| workbook.formula(handle))
                .is_some_and(|expr| odf_formula(expr, Origin::at(at.row, at.col)).is_none())
            {
                untranslatable += 1;
            }
        }
    }
    gone("cell formatting", formatted);

    report.record_n(
        "formulas this converter cannot write as ODF",
        ModelOutcome::Degraded,
        RetentionOutcome::NotRetained,
        untranslatable as u64,
    );
    report.record_n(
        "error values written as text",
        ModelOutcome::Degraded,
        RetentionOutcome::NotRetained,
        errors as u64,
    );
    report
}

fn escape(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for c in raw.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sheets::formula::stored::ABSOLUTE;

    #[test]
    fn a_libreoffice_documents_padding_is_not_silently_trimmed() {
        let bytes = include_bytes!("../../../tests/sheets/ods/fixtures/libreoffice-spaces.ods");
        let (wb, _) = import_ods(bytes).expect("read the LibreOffice document");
        let text = |r: u32| {
            wb.sheets[0]
                .cells
                .get(CellRef::new(r, 0))
                .map(|c| match &c.value {
                    CellValue::SharedString(id) | CellValue::InlineString(id) => {
                        wb.strings.get(*id).unwrap_or_default().to_owned()
                    }
                    other => format!("{other:?}"),
                })
                .unwrap_or_default()
        };

        assert_eq!(text(1), "  padded  ", "the padding was trimmed away");
        assert_eq!(text(2), " ", "a cell holding one space came back empty");
        assert_eq!(text(3), "plain", "an ordinary cell was disturbed");
    }

    #[test]
    fn a_repeat_product_cannot_amplify_a_tiny_file_into_gigabytes() {
        let xml = format!(
            r#"<?xml version="1.0"?><office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0"><office:body><office:spreadsheet><table:table table:name="S"><table:table-row table:number-rows-repeated="{r}"><table:table-cell table:number-columns-repeated="{c}" office:value-type="float" office:value="1"/></table:table-row></table:table></office:spreadsheet></office:body></office:document-content>"#,
            r = MAX_REPEAT,
            c = MAX_REPEAT,
        );
        let package = package_of(&xml);
        assert!(
            package.len() < 2_000,
            "the reproducer must be tiny, or it proves nothing: {} bytes",
            package.len()
        );

        match import_ods(&package) {
            Err(OdsError::TooManyCells { cells, limit }) => {
                assert!(cells > limit, "refused without exceeding the limit");
                assert_eq!(limit, MAX_POPULATED_CELLS);
            }
            Err(other) => panic!("refused for the wrong reason: {other}"),
            Ok(_) => panic!(
                "{} bytes materialised {} cells unchecked",
                package.len(),
                MAX_REPEAT as u64 * MAX_REPEAT as u64
            ),
        }
    }

    #[test]
    fn an_ordinary_repeat_run_is_still_admitted() {
        let xml = r#"<?xml version="1.0"?><office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0"><office:body><office:spreadsheet><table:table table:name="S"><table:table-row table:number-rows-repeated="20"><table:table-cell table:number-columns-repeated="50" office:value-type="float" office:value="7"/></table:table-row></table:table></office:spreadsheet></office:body></office:document-content>"#;
        let wb = import_ods(&package_of(xml)).expect("an ordinary wide fill was refused");
        assert_eq!(
            wb.0.sheets[0]
                .cells
                .get(CellRef::new(19, 49))
                .map(|c| c.value.clone()),
            Some(CellValue::Number(7.0)),
            "the fill did not reach its far corner"
        );
    }

    #[test]
    fn every_prefix_the_writer_uses_is_declared() {
        let mut wb = Workbook::new(Id::from_parts(1, 1));
        let mut sheet = Sheet::new(SheetId(Id::from_parts(9, 1)), "S");
        sheet
            .cells
            .set(CellRef::new(0, 0), Cell::value(CellValue::Number(2.0)));
        let handle = wb.store_formula(crate::sheets::formula::parse("SUM(A1:A1)").unwrap());
        let mut total = Cell::value(CellValue::Number(2.0));
        total.formula = Some(handle);
        sheet.cells.set(CellRef::new(1, 0), total);
        wb.sheets.push(sheet);

        let bytes = export_ods(&wb).expect("write");
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).expect("zip");
        for part in ["content.xml", "meta.xml"] {
            let Ok(mut entry) = zip.by_name(part) else {
                continue;
            };
            let mut xml = String::new();
            std::io::Read::read_to_string(&mut entry, &mut xml).expect("read");

            let declared: std::collections::BTreeSet<&str> = xml
                .match_indices(" xmlns:")
                .filter_map(|(at, _)| {
                    let name = xml[at + 7..].split('=').next()?;
                    name.chars()
                        .all(|c| c.is_ascii_alphanumeric())
                        .then_some(name)
                })
                .collect();
            let mut used: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
            for (at, _) in xml.match_indices(':') {
                let before = &xml[..at];
                let Some(start) = before.rfind(['<', ' ', '/']) else {
                    continue;
                };
                let prefix = &before[start + 1..];
                if prefix.is_empty() || !prefix.chars().all(|c| c.is_ascii_lowercase()) {
                    continue;
                }
                let after = &xml[at + 1..];
                if after.starts_with(|c: char| c.is_ascii_alphabetic()) && prefix != "xmlns" {
                    let name: String = after
                        .chars()
                        .take_while(|c| c.is_ascii_alphanumeric() || *c == '-')
                        .collect();
                    let rest = &after[name.len()..];
                    if rest.starts_with('=') || rest.starts_with(' ') || rest.starts_with('>') {
                        used.insert(prefix.to_owned());
                    }
                }
            }
            for prefix in &used {
                assert!(
                    declared.contains(prefix.as_str()),
                    "{part} uses the prefix `{prefix}:` and never declares it, so the \
                     document is not well-formed and LibreOffice will not read it; \
                     declared: {declared:?}"
                );
            }
            assert!(
                used.contains("office"),
                "{part}: the scan found no prefixes at all"
            );

            for (attr, prefix) in [("table:formula=\"", "of:")] {
                if let Some(at) = xml.find(attr) {
                    let value = &xml[at + attr.len()..];
                    if value.starts_with(prefix) {
                        assert!(
                            declared.contains(prefix.trim_end_matches(':')),
                            "{part} writes {attr}{prefix}…\" and never declares `{prefix}`, so \
                         LibreOffice answers Err:510 for every formula cell; declared: {declared:?}"
                        );
                    }
                }
            }
        }
    }

    const REAL: &[u8] = include_bytes!("../../../tests/sheets/ods/fixtures/libreoffice-basic.ods");

    fn text_at(wb: &Workbook, sheet: usize, row: u32, col: u32) -> String {
        wb.sheets[sheet]
            .cells
            .get(CellRef::new(row, col))
            .map(|c| match &c.value {
                CellValue::SharedString(id) | CellValue::InlineString(id) => {
                    wb.strings.get(*id).unwrap_or_default().to_owned()
                }
                CellValue::Number(n) => n.to_string(),
                CellValue::Bool(b) => b.to_string(),
                _ => String::new(),
            })
            .unwrap_or_default()
    }

    #[test]
    fn a_real_libreoffice_document_reads() {
        let (wb, _) = import_ods(REAL).expect("LibreOffice's own output must open");
        assert_eq!(wb.sheets.len(), 1);
        assert_eq!(wb.sheets[0].name, "seed", "the sheet name was not carried");

        assert_eq!(text_at(&wb, 0, 0, 0), "Item");
        assert_eq!(text_at(&wb, 0, 0, 3), "Total");
        assert_eq!(text_at(&wb, 0, 1, 0), "Widget");
        assert_eq!(text_at(&wb, 0, 1, 1), "3");
        assert_eq!(text_at(&wb, 0, 2, 0), "Gadget");
    }

    #[test]
    fn a_repeated_run_places_the_cells_after_it_correctly() {
        let (wb, _) = import_ods(REAL).expect("opens");
        assert_eq!(
            text_at(&wb, 0, 3, 2),
            "Sum",
            "the repeated run was ignored, so everything after it shifted left"
        );
        assert_eq!(
            text_at(&wb, 0, 3, 0),
            "",
            "something was placed in the blank run"
        );
    }

    #[test]
    fn formulas_are_translated_from_odf_syntax() {
        let (wb, _) = import_ods(REAL).expect("opens");
        let cell = wb.sheets[0]
            .cells
            .get(CellRef::new(1, 3))
            .expect("D2 holds the row's total");
        assert!(cell.formula.is_some(), "the formula was dropped entirely");

        let total = wb.sheets[0]
            .cells
            .get(CellRef::new(3, 3))
            .expect("D4 holds the sum");
        assert!(total.formula.is_some(), "SUM([.D2:.D3]) did not translate");
    }

    #[test]
    fn what_is_not_carried_is_reported() {
        let (_, report) = import_ods(REAL).expect("opens");
        assert!(
            !report.is_empty(),
            "a real document carried styles and column widths, and nothing was reported"
        );
    }

    #[test]
    fn the_written_package_leads_with_an_uncompressed_mimetype() {
        let mut wb = Workbook::new(Id::from_parts(1, 1));
        wb.sheets
            .push(Sheet::new(SheetId(Id::from_parts(2, 1)), "S"));
        let bytes = export_ods(&wb).expect("writes");

        let mut zip = zip::ZipArchive::new(Cursor::new(&bytes[..])).expect("a zip");
        let first = zip.by_index(0).expect("at least one entry");
        assert_eq!(
            first.name().unwrap(),
            "mimetype",
            "mimetype is not the first entry"
        );
        assert_eq!(
            first.compression(),
            zip::CompressionMethod::Stored,
            "mimetype is compressed, so the format cannot be sniffed"
        );
    }

    fn package_of(content: &str) -> Vec<u8> {
        let mut out = Vec::new();
        {
            let mut zip = zip::ZipWriter::new(Cursor::new(&mut out));
            zip.start_file("content.xml", zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(content.as_bytes()).unwrap();
            zip.finish().unwrap();
        }
        out
    }

    fn sheet_of(body: &str) -> Vec<u8> {
        package_of(&format!(
            concat!(
                r#"<?xml version="1.0" encoding="UTF-8"?>"#,
                r#"<office:document-content"#,
                r#" xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0""#,
                r#" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0""#,
                r#" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0">"#,
                r#"<office:body><office:spreadsheet>"#,
                r#"<table:table table:name="s">{}</table:table>"#,
                r#"</office:spreadsheet></office:body></office:document-content>"#,
            ),
            body
        ))
    }

    fn cell(text: &str) -> String {
        format!(
            r#"<table:table-cell office:value-type="string"><text:p>{text}</text:p></table:table-cell>"#
        )
    }

    #[test]
    fn a_long_empty_run_does_not_shift_what_follows_it() {
        let rows = sheet_of(&format!(
            concat!(
                r#"<table:table-row>{}</table:table-row>"#,
                r#"<table:table-row table:number-rows-repeated="9000"/>"#,
                r#"<table:table-row>{}</table:table-row>"#,
            ),
            cell("top"),
            cell("bottom")
        ));
        let (wb, _) = import_ods(&rows).expect("opens");
        assert_eq!(text_at(&wb, 0, 0, 0), "top");
        assert_eq!(
            text_at(&wb, 0, 9001, 0),
            "bottom",
            "the row gap was clamped, so everything after it moved up"
        );

        let cols = sheet_of(&format!(
            r#"<table:table-row>{}<table:table-cell table:number-columns-repeated="9000"/>{}</table:table-row>"#,
            cell("left"),
            cell("right")
        ));
        let (wb, _) = import_ods(&cols).expect("opens");
        assert_eq!(
            text_at(&wb, 0, 0, 9001),
            "right",
            "the column gap was clamped, so everything after it moved left"
        );
    }

    #[test]
    fn cells_beyond_the_grid_are_named_rather_than_stored() {
        let body = format!(
            r#"<table:table-row><table:table-cell table:number-columns-repeated="20000"/>{}</table:table-row>"#,
            cell("far")
        );
        let (wb, report) = import_ods(&sheet_of(&body)).expect("opens");
        assert!(
            wb.sheets[0].cells.iter().all(|(at, _)| at.in_grid()),
            "a cell was stored outside the grid"
        );
        assert!(
            report
                .entries()
                .iter()
                .any(|e| e.feature == "cells outside this engine's grid"),
            "a cell was dropped and nothing said so: {:?}",
            report.entries()
        );
    }

    #[test]
    fn odf_argument_separators_are_translated() {
        let expr = translate_formula("of:=IF([.A1]>0;[.B1];0)")
            .expect("a multi-argument function is the common case, not an exotic one");
        assert_eq!(format!("{expr}"), "IF(A1>0,B1,0)");

        let expr = translate_formula(r#"of:=IF([.A1];"a;b";"c")"#).expect("translates");
        assert_eq!(format!("{expr}"), r#"IF(A1,"a;b","c")"#);
    }

    #[test]
    fn xml_entities_survive_the_round_trip() {
        let mut wb = Workbook::new(Id::from_parts(1, 1));
        wb.sheets
            .push(Sheet::new(SheetId(Id::from_parts(2, 1)), "P&L <2024>"));
        let text = wb.strings.intern("Ada & Co <ltd>");
        wb.sheets[0].cells.set(
            CellRef::new(0, 0),
            Cell::value(CellValue::InlineString(text)),
        );
        let concat = wb.store_formula(crate::sheets::formula::parse(r#"A1&"x""#).expect("parses"));
        let mut cell = Cell::value(CellValue::Number(0.0));
        cell.formula = Some(concat);
        wb.sheets[0].cells.set(CellRef::new(1, 0), cell);

        let (again, _) = import_ods(&export_ods(&wb).expect("writes")).expect("opens");
        assert_eq!(
            again.sheets[0].name, "P&L <2024>",
            "the sheet name came back escaped"
        );
        assert_eq!(
            text_at(&again, 0, 0, 0),
            "Ada & Co <ltd>",
            "the cell text came back escaped"
        );
        let formula = again.sheets[0]
            .cells
            .get(CellRef::new(1, 0))
            .and_then(|c| c.formula)
            .and_then(|h| again.formula(h))
            .expect("a formula with an `&` in it did not survive");
        assert_eq!(format!("{formula}"), r#"A1&"x""#);
    }

    #[test]
    fn a_sheet_qualified_reference_is_translated() {
        let expr = translate_formula("of:=[$Sheet2.A1]+[$'My Sheet'.B2]")
            .expect("a cross-sheet reference is not exotic either");
        assert_eq!(format!("{expr}"), "Sheet2!A1+'My Sheet'!B2");

        let expr = translate_formula("of:=SUM([$Sheet2.A1:.B2])").expect("translates");
        assert_eq!(format!("{expr}"), "SUM(Sheet2!A1:B2)");
    }

    #[test]
    fn an_untranslatable_reference_is_refused() {
        assert!(translate_formula("of:=[#REF!.A1]").is_none());
        assert!(translate_formula("of:=[$$Rate]").is_none());
    }

    #[test]
    fn inline_arrays_map_to_and_from_openformula() {
        let expr =
            translate_formula(r#"of:=SUM({1;2|3;4})+COUNTA({"a|b";"c;d"})"#).expect("translates");
        assert_eq!(expr.to_string(), r#"SUM({1,2;3,4})+COUNTA({"a|b","c;d"})"#);
        assert_eq!(
            odf_formula(&expr, ABSOLUTE).as_deref(),
            Some(r#"of:=SUM({1;2|3;4})+COUNTA({"a|b";"c;d"})"#)
        );
        let column = crate::sheets::formula::parse(r#"{1;-2;"x";TRUE;#N/A}"#).unwrap();
        let written = odf_formula(&column, ABSOLUTE).expect("writable");
        assert_eq!(written, r#"of:={1|-2|"x"|TRUE|#N/A}"#);
        assert_eq!(translate_formula(&written), Some(column));
    }

    #[test]
    fn three_d_references_map_to_and_from_openformula() {
        for (odf, a1) in [
            ("of:=SUM([$Jan.B5:$Mar.B5])", "SUM(Jan:Mar!B5)"),
            ("of:=SUM([$Jan.B5:$Mar.B9])", "SUM(Jan:Mar!B5:B9)"),
            (
                "of:=SUM([$'Jan 2026'.$B$5:$'Bob''s'.$C$9];1)",
                "SUM('Jan 2026:Bob''s'!$B$5:$C$9,1)",
            ),
        ] {
            let expr = translate_formula(odf).unwrap_or_else(|| panic!("{odf} refused"));
            assert_eq!(expr.to_string(), a1, "read {odf}");
            assert_eq!(
                odf_formula(&expr, ABSOLUTE).as_deref(),
                Some(odf),
                "wrote {a1}"
            );
        }
        assert!(translate_formula("of:=SUM([$#REF!.A1:$Two.B2])").is_none());
    }

    #[test]
    fn spill_and_intersection_operators_are_refused_and_counted() {
        for text in ["SUM(A1#)", "@A1:A3", "1+@B2"] {
            let expr = crate::sheets::formula::parse(text).unwrap();
            assert_eq!(odf_formula(&expr, ABSOLUTE), None, "{text} was written");
        }
    }

    #[test]
    fn formulas_survive_a_round_trip() {
        let (original, _) = import_ods(REAL).expect("opens");
        let written = export_ods(&original).expect("writes");
        let (again, _) = import_ods(&written).expect("what we wrote must open");

        let before = original.sheets[0]
            .cells
            .get(CellRef::new(1, 3))
            .and_then(|c| c.formula)
            .and_then(|h| original.formula(h))
            .expect("the fixture's D2 has a formula to begin with");
        let after = again.sheets[0]
            .cells
            .get(CellRef::new(1, 3))
            .and_then(|c| c.formula)
            .and_then(|h| again.formula(h))
            .expect("D2 came back as a constant: the writer dropped the formula");
        assert_eq!(
            format!("{after}"),
            format!("{before}"),
            "D2's formula came back as something else"
        );

        let sum = again.sheets[0]
            .cells
            .get(CellRef::new(3, 3))
            .and_then(|c| c.formula)
            .and_then(|h| again.formula(h))
            .expect("D4's SUM came back as a constant");
        assert_eq!(
            crate::sheets::formula::print_at(sum, Origin::at(3, 3)),
            "SUM(D2:D3)"
        );
    }

    #[test]
    fn a_formula_is_stored_and_written_relative_to_its_cell() {
        let (wb, _) = import_ods(REAL).expect("opens");
        let d2 = wb.sheets[0]
            .cells
            .get(CellRef::new(1, 3))
            .and_then(|c| c.formula)
            .and_then(|h| wb.formula(h))
            .expect("D2 has a formula");
        assert_eq!(
            crate::sheets::formula::print_at(d2, crate::sheets::formula::stored::Origin::at(1, 3)),
            "B2*C2",
            "D2 read from its own cell"
        );

        let mut wb = Workbook::new(crate::sheets::model::Id::from_parts(1, 1));
        let mut sheet = crate::sheets::model::Sheet::new(
            crate::sheets::model::SheetId(crate::sheets::model::Id::from_parts(2, 1)),
            "S",
        );
        let handle = wb.store_formula_at(
            crate::sheets::formula::parse("A1*2+SUM(Jan:Mar!B5)").unwrap(),
            crate::sheets::formula::stored::Origin::at(4, 1),
        );
        let mut cell = Cell::value(CellValue::Number(1.0));
        cell.formula = Some(handle);
        sheet.cells.set(CellRef::new(4, 1), cell);
        wb.sheets.push(sheet);
        let written = export_ods(&wb).expect("writes");
        let mut zip = zip::ZipArchive::new(Cursor::new(&written[..])).expect("a zip");
        let mut xml = String::new();
        zip.by_name("content.xml")
            .expect("content.xml")
            .read_to_string(&mut xml)
            .expect("utf-8");
        assert!(
            xml.contains(r#"table:formula="of:=[.A1]*2+SUM([$Jan.B5:$Mar.B5])""#),
            "B5's formula was not written from B5: {xml}"
        );
    }

    #[test]
    fn a_written_formula_is_in_odf_syntax() {
        let (original, _) = import_ods(REAL).expect("opens");
        let written = export_ods(&original).expect("writes");

        let mut zip = zip::ZipArchive::new(Cursor::new(&written[..])).expect("a zip");
        let mut xml = String::new();
        zip.by_name("content.xml")
            .expect("content.xml")
            .read_to_string(&mut xml)
            .expect("utf-8");

        assert!(
            xml.contains(r#"table:formula="of:=[.B2]*[.C2]""#),
            "D2's formula is not in ODF syntax: {xml}"
        );
        assert!(
            xml.contains(r#"table:formula="of:=SUM([.D2:.D3])""#),
            "the range form is not in ODF syntax: {xml}"
        );
    }

    #[test]
    fn values_survive_a_round_trip() {
        let (original, _) = import_ods(REAL).expect("opens");
        let written = export_ods(&original).expect("writes");
        let (again, _) = import_ods(&written).expect("what we wrote must open");

        for (row, col) in [(0u32, 0u32), (0, 3), (1, 0), (1, 1), (3, 2)] {
            assert_eq!(
                text_at(&again, 0, row, col),
                text_at(&original, 0, row, col),
                "r{row}c{col} did not survive the round trip"
            );
        }
        assert_eq!(again.sheets[0].name, original.sheets[0].name);
    }

    #[test]
    fn what_the_writer_cannot_carry_is_counted() {
        use crate::sheets::model::{CellRange, Style};

        let mut wb = Workbook::new(Id::from_parts(1, 1));
        wb.sheets
            .push(Sheet::new(SheetId(Id::from_parts(2, 1)), "S"));
        wb.sheets[0]
            .merges
            .push(CellRange::new(CellRef::new(0, 0), CellRef::new(0, 1)));
        let bold = wb.styles.intern(Style {
            bold: true,
            ..Style::default()
        });
        let text = wb.strings.intern("Item");
        let mut cell = Cell::value(CellValue::InlineString(text));
        cell.style = Some(bold);
        wb.sheets[0].cells.set(CellRef::new(0, 0), cell);
        let named = wb.store_formula(crate::sheets::formula::parse("TAX_RATE").expect("parses"));
        let mut cell = Cell::value(CellValue::Number(0.2));
        cell.formula = Some(named);
        wb.sheets[0].cells.set(CellRef::new(1, 0), cell);

        let report = export_loss(&wb);
        let named_features: Vec<(String, u64)> = report
            .entries()
            .into_iter()
            .map(|e| (e.feature.to_string(), e.count))
            .collect();
        let count = |want: &str| {
            named_features
                .iter()
                .find(|(feature, _)| feature == want)
                .map_or(0, |(_, count)| *count)
        };
        assert_eq!(count("merged cells"), 1, "{named_features:?}");
        assert_eq!(count("cell formatting"), 1, "{named_features:?}");
        assert_eq!(
            count("formulas this converter cannot write as ODF"),
            1,
            "{named_features:?}"
        );

        let written = export_ods(&wb).expect("writes");
        let mut zip = zip::ZipArchive::new(Cursor::new(&written[..])).expect("a zip");
        let mut xml = String::new();
        zip.by_name("content.xml")
            .unwrap()
            .read_to_string(&mut xml)
            .unwrap();
        assert!(!xml.contains("covered-table-cell"), "{xml}");
        assert!(!xml.contains("TAX_RATE"), "{xml}");
        let mut plain = Workbook::new(Id::from_parts(1, 1));
        plain
            .sheets
            .push(Sheet::new(SheetId(Id::from_parts(2, 1)), "S"));
        assert!(export_loss(&plain).is_empty());
    }

    #[test]
    fn an_ods_save_names_the_macros_it_leaves_behind() {
        let mut wb = Workbook::new(Id::from_parts(1, 1));
        wb.sheets
            .push(Sheet::new(SheetId(Id::from_parts(2, 1)), "S"));
        let one = |guid: &str| crate::sheets::model::Macro {
            guid: guid.to_owned(),
            name: guid.to_owned(),
            source: "Api.GetActiveSheet();".to_owned(),
            autostart: false,
        };
        wb.macros.macros = vec![one("a"), one("b")];
        let report = export_loss(&wb);
        let entry = report
            .entries()
            .into_iter()
            .find(|e| e.feature == "macros")
            .unwrap_or_else(|| panic!("macros are not named: {:?}", report.entries()));
        assert_eq!(entry.count, 2);
        assert_eq!(entry.retention, RetentionOutcome::NotRetained);
    }

    #[test]
    fn a_file_that_is_not_a_package_is_refused() {
        assert!(import_ods(b"not a zip").is_err());
        let mut empty = Vec::new();
        {
            let mut zip = zip::ZipWriter::new(Cursor::new(&mut empty));
            zip.start_file("other.txt", zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(b"hi").unwrap();
            zip.finish().unwrap();
        }
        assert!(matches!(import_ods(&empty), Err(OdsError::NoContent)));
    }

    mod document_metadata {
        use super::*;

        const REAL_GENERATOR: &str = "LibreOffice/26.2.4.2$MacOSX_AARCH64 LibreOffice_project/0229ac93fcf0d7cbc6376066c6f35021cef002dc";

        fn part_of(package: &[u8], name: &str) -> Option<String> {
            let mut zip = zip::ZipArchive::new(Cursor::new(package)).expect("a zip");
            let mut xml = String::new();
            zip.by_name(name).ok()?.read_to_string(&mut xml).ok()?;
            Some(xml)
        }

        fn features(report: &CompatibilityReport) -> Vec<String> {
            report
                .entries()
                .into_iter()
                .map(|e| e.feature.to_string())
                .collect()
        }

        #[test]
        fn a_real_documents_metadata_is_read() {
            let (wb, _) = import_ods(REAL).expect("LibreOffice's own output must open");
            assert_eq!(
                wb.properties.generator, REAL_GENERATOR,
                "meta.xml was not read: the model knows nothing about where this file came from"
            );
        }

        #[test]
        fn a_real_documents_metadata_survives_a_round_trip() {
            let (wb, _) = import_ods(REAL).expect("opens");
            let written = export_ods(&wb).expect("writes");

            let meta = part_of(&written, "meta.xml")
                .expect("the written package has no meta.xml: the metadata was dropped on save");
            assert!(
                meta.contains(REAL_GENERATOR),
                "meta.xml came back without the generator the file declared: {meta}"
            );

            let (again, _) = import_ods(&written).expect("re-opens");
            assert_eq!(again.properties, wb.properties);
        }

        #[test]
        fn the_manifest_agrees_with_the_parts_written() {
            let (wb, _) = import_ods(REAL).expect("opens");
            let with = export_ods(&wb).expect("writes");
            assert!(
                part_of(&with, "META-INF/manifest.xml")
                    .expect("a manifest")
                    .contains(r#"manifest:full-path="meta.xml""#),
                "meta.xml was written and the manifest does not name it"
            );

            let mut plain = Workbook::new(Id::from_parts(1, 1));
            plain
                .sheets
                .push(Sheet::new(SheetId(Id::from_parts(2, 1)), "S"));
            let without = export_ods(&plain).expect("writes");
            assert!(part_of(&without, "meta.xml").is_none());
            assert!(
                !part_of(&without, "META-INF/manifest.xml")
                    .expect("a manifest")
                    .contains("meta.xml"),
                "the manifest names a meta.xml the package does not hold"
            );
        }

        #[test]
        fn a_package_with_metadata_still_leads_with_an_uncompressed_mimetype() {
            let (wb, _) = import_ods(REAL).expect("opens");
            let written = export_ods(&wb).expect("writes");

            let mut zip = zip::ZipArchive::new(Cursor::new(&written[..])).expect("a zip");
            let first = zip.by_index(0).expect("at least one entry");
            assert_eq!(
                first.name().unwrap(),
                "mimetype",
                "mimetype is not the first entry"
            );
            assert_eq!(first.compression(), zip::CompressionMethod::Stored);
        }

        #[test]
        fn what_meta_xml_held_and_this_does_not_model_is_named() {
            let (_, report) = import_ods(REAL).expect("opens");
            let named = features(&report);
            assert!(
                named.contains(&"document metadata: document-statistic".to_owned()),
                "a part of meta.xml was dropped without a word: {named:?}"
            );
        }

        #[test]
        fn the_parts_this_reader_never_opens_are_named() {
            let (_, report) = import_ods(REAL).expect("opens");
            let named = features(&report);
            assert!(
                named.contains(&"document styles (styles.xml)".to_owned()),
                "{named:?}"
            );
            assert!(
                named.contains(&"view settings (settings.xml)".to_owned()),
                "{named:?}"
            );

            let (_, bare) = import_ods(&package_of(&format!(
                "{}{}",
                r#"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0"><office:body><office:spreadsheet><table:table table:name="S"/>"#,
                "</office:spreadsheet></office:body></office:document-content>"
            )))
            .expect("opens");
            assert!(features(&bare).is_empty(), "{:?}", features(&bare));
        }

        fn package_with_meta(meta: &str) -> Vec<u8> {
            let mut out = Vec::new();
            {
                let mut zip = zip::ZipWriter::new(Cursor::new(&mut out));
                let plain = zip::write::SimpleFileOptions::default();
                zip.start_file("content.xml", plain).unwrap();
                zip.write_all(
                    concat!(
                        r#"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0""#,
                        r#" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0">"#,
                        r#"<office:body><office:spreadsheet><table:table table:name="S"/>"#,
                        r#"</office:spreadsheet></office:body></office:document-content>"#,
                    )
                    .as_bytes(),
                )
                .unwrap();
                zip.start_file("meta.xml", plain).unwrap();
                zip.write_all(meta.as_bytes()).unwrap();
                zip.finish().unwrap();
            }
            out
        }

        #[test]
        fn the_author_and_the_last_saver_do_not_swap() {
            let package = package_with_meta(concat!(
                r#"<office:document-meta xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0""#,
                r#" xmlns:meta="urn:oasis:names:tc:opendocument:xmlns:meta:1.0""#,
                r#" xmlns:dc="http://purl.org/dc/elements/1.1/"><office:meta>"#,
                r#"<meta:initial-creator>Ada Lovelace</meta:initial-creator>"#,
                r#"<dc:creator>Grace Hopper</dc:creator>"#,
                r#"<dc:title>Q3 &amp; Q4</dc:title>"#,
                r#"<meta:creation-date>2026-01-02T03:04:05</meta:creation-date>"#,
                r#"<dc:date>2026-08-17T09:10:11</dc:date>"#,
                r#"<meta:keyword>budget</meta:keyword><meta:keyword>Q3, Q4</meta:keyword>"#,
                r#"</office:meta></office:document-meta>"#,
            ));

            let (wb, _) = import_ods(&package).expect("opens");
            assert_eq!(wb.properties.creator, "Ada Lovelace", "the author moved");
            assert_eq!(
                wb.properties.last_modified_by, "Grace Hopper",
                "the last saver moved"
            );
            assert_eq!(wb.properties.title, "Q3 & Q4");
            assert_eq!(wb.properties.created, "2026-01-02T03:04:05");
            assert_eq!(wb.properties.modified, "2026-08-17T09:10:11");
            assert_eq!(
                wb.properties.keywords,
                ["budget", "Q3, Q4"],
                "a keyword with a comma in it was split into two"
            );

            let written = export_ods(&wb).expect("writes");
            let meta = part_of(&written, "meta.xml").expect("a meta.xml");
            assert!(
                meta.contains("<meta:initial-creator>Ada Lovelace</meta:initial-creator>"),
                "{meta}"
            );
            assert!(
                meta.contains("<dc:creator>Grace Hopper</dc:creator>"),
                "{meta}"
            );
            assert!(meta.contains("<dc:title>Q3 &amp; Q4</dc:title>"), "{meta}");
            assert!(
                meta.contains("<meta:keyword>Q3, Q4</meta:keyword>"),
                "the keyword was rewritten on the way out: {meta}"
            );

            let (again, _) = import_ods(&written).expect("re-opens");
            assert_eq!(again.properties, wb.properties);
        }

        #[test]
        fn a_broken_meta_xml_is_reported_rather_than_fatal() {
            let (wb, report) =
                import_ods(&package_with_meta("<office:meta><unclosed>")).expect("still opens");
            assert_eq!(
                wb.sheets.len(),
                1,
                "the document was lost with its metadata"
            );
            assert!(
                features(&report).contains(&"document metadata (unreadable)".to_owned()),
                "{:?}",
                features(&report)
            );
        }

        #[test]
        fn a_part_over_the_limit_is_refused() {
            let package = package_with_meta(&format!(
                "<office:meta>{}</office:meta>",
                " ".repeat(64 * 1024)
            ));
            let mut zip = zip::ZipArchive::new(Cursor::new(&package[..])).expect("a zip");

            assert!(
                matches!(
                    read_part_bounded(&mut zip, "meta.xml", 1024),
                    Err(OdsError::TooLarge { limit: 1024, .. })
                ),
                "a part over the limit was decompressed"
            );
            assert!(
                read_part_bounded(&mut zip, "meta.xml", 1024 * 1024)
                    .unwrap()
                    .is_some()
            );
            assert!(read_part(&mut zip, "nothing.xml").unwrap().is_none());
        }
    }
}
