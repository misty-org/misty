// SPDX-License-Identifier: Apache-2.0

use std::collections::BTreeMap;
use std::io::{Cursor, Write};

use crate::docs::import::RetainedParts;
use crate::docs::model::strip_xml_forbidden;
use crate::docs::model::v1::{Chart, ChartText, ChartValue, DataRange, EmbeddedPart};
use quick_xml::events::{BytesEnd, BytesText, Event};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipWriter};

use crate::docs::export::ExportError;
use crate::docs::export::semantic::{finish, new_writer, pkg, start};

pub(crate) const WORKBOOK_CT: &str =
    "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";

pub(crate) const PACKAGE_REL_TYPE: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/package";

const SHEET: &str = "Sheet1";

const MAIN_NS: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const REL_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PKG_REL_NS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const CT_NS: &str = "http://schemas.openxmlformats.org/package/2006/content-types";

pub(crate) struct GeneratedWorkbook {
    pub(crate) part_name: String,
    pub(crate) bytes: Vec<u8>,
    pub(crate) replaces_retained: bool,
}

pub(crate) fn bind(
    chart: &Chart,
    chart_part: &str,
    retained_parts: &RetainedParts,
) -> Result<Option<(Chart, GeneratedWorkbook)>, ExportError> {
    let [group] = chart.plot_area.groups.as_slice() else {
        return Ok(None);
    };
    let Some(first) = group.series.first() else {
        return Ok(None);
    };
    let scatter = first.x_values.is_some();
    let labels_of = |series: &crate::docs::model::v1::Series| {
        if scatter {
            series.x_values.clone()
        } else {
            series.categories.clone()
        }
    };
    let labels = labels_of(first);
    let has_formula =
        |range: Option<&DataRange>| range.is_some_and(|range| range.formula.is_some());
    for series in &group.series {
        if has_formula(Some(&series.values))
            || has_formula(series.categories.as_ref())
            || has_formula(series.x_values.as_ref())
            || series
                .name
                .as_ref()
                .is_some_and(|name| name.formula.is_some())
            || series
                .error_bars
                .iter()
                .any(|bars| has_formula(bars.plus.as_ref()) || has_formula(bars.minus.as_ref()))
            || labels_of(series).map(|range| range.points)
                != labels.as_ref().map(|range| range.points.clone())
        {
            return Ok(None);
        }
    }
    let rows = group
        .series
        .iter()
        .map(|series| series.values.point_count)
        .chain(labels.iter().map(|range| range.point_count))
        .max()
        .unwrap_or(0);
    if rows == 0 {
        return Ok(None);
    }

    let (part_name, relationship_id, replaces_retained) = match &chart.external_data {
        Some(existing) => (
            existing.part_name.clone(),
            existing.relationship_id.clone(),
            retained_parts
                .parts
                .iter()
                .any(|part| part.part_name == existing.part_name),
        ),
        None => {
            let stem = chart_part
                .rsplit('/')
                .next()
                .unwrap_or(chart_part)
                .trim_end_matches(".xml");
            let name = format!("word/embeddings/Microsoft_Excel_Worksheet_{stem}.xlsx");
            if retained_parts
                .parts
                .iter()
                .any(|part| part.part_name == name)
            {
                return Ok(None);
            }
            (name, "rId1".to_owned(), false)
        }
    };

    let last = rows + 1;
    let mut bound = chart.clone();
    for (column, series) in bound.plot_area.groups[0].series.iter_mut().enumerate() {
        let letter = column_letter(column + 1);
        series.values.formula = Some(format!("{SHEET}!${letter}$2:${letter}${last}"));
        let label_formula = format!("{SHEET}!$A$2:$A${last}");
        if let Some(range) = series.categories.as_mut() {
            range.formula = Some(label_formula.clone());
        }
        if let Some(range) = series.x_values.as_mut() {
            range.formula = Some(label_formula);
        }
        if let Some(name) = series.name.as_mut() {
            name.formula = Some(format!("{SHEET}!${letter}$1"));
        }
    }
    let bytes = write_workbook(&bound, rows)?;
    bound.external_data = Some(EmbeddedPart {
        relationship_id,
        relationship_type: PACKAGE_REL_TYPE.to_owned(),
        part_name: part_name.clone(),
    });
    Ok(Some((
        bound,
        GeneratedWorkbook {
            part_name,
            bytes,
            replaces_retained,
        },
    )))
}

pub(crate) fn column_letter(index: usize) -> String {
    let mut n = index + 1;
    let mut out = Vec::new();
    while n > 0 {
        let rem = (n - 1) % 26;
        out.push(b'A' + u8::try_from(rem).unwrap_or(0));
        n = (n - 1) / 26;
    }
    out.reverse();
    String::from_utf8(out).unwrap_or_default()
}

enum Cell<'a> {
    Number(&'a str),
    Text(&'a str),
}

fn cell_of(value: &ChartValue) -> Option<Cell<'_>> {
    match value {
        ChartValue::Number(text) => Some(Cell::Number(text)),
        ChartValue::Text(text) => Some(Cell::Text(text)),
        ChartValue::Blank => None,
    }
}

fn write_workbook(chart: &Chart, rows: u32) -> Result<Vec<u8>, ExportError> {
    let parts: [(&str, Vec<u8>); 6] = [
        ("[Content_Types].xml", content_types()?),
        ("_rels/.rels", package_rels()?),
        ("xl/workbook.xml", workbook()?),
        ("xl/_rels/workbook.xml.rels", workbook_rels()?),
        ("xl/styles.xml", styles()?),
        ("xl/worksheets/sheet1.xml", sheet(chart, rows)?),
    ];
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Stored)
        .last_modified_time(DateTime::default());
    for (name, bytes) in parts {
        writer
            .start_file(name, options)
            .map_err(|_| ExportError::Package)?;
        writer.write_all(&bytes).map_err(|_| ExportError::Package)?;
    }
    Ok(writer
        .finish()
        .map_err(|_| ExportError::Package)?
        .into_inner())
}

fn by_index(range: Option<&DataRange>) -> BTreeMap<u32, &ChartValue> {
    range
        .map(|range| {
            range
                .points
                .iter()
                .map(|(at, value)| (*at, value))
                .collect()
        })
        .unwrap_or_default()
}

fn sheet(chart: &Chart, rows: u32) -> Result<Vec<u8>, ExportError> {
    let group = &chart.plot_area.groups[0];
    let first = &group.series[0];
    let labels = first.x_values.as_ref().or(first.categories.as_ref());
    let label_cells = by_index(labels);
    let columns: Vec<BTreeMap<u32, &ChartValue>> = group
        .series
        .iter()
        .map(|series| by_index(Some(&series.values)))
        .collect();

    let mut w = new_writer();
    let mut root = start("worksheet");
    root.push_attribute(("xmlns", MAIN_NS));
    w.write_event(Event::Start(root)).map_err(pkg)?;
    w.write_event(Event::Start(start("sheetData")))
        .map_err(pkg)?;

    w.write_event(Event::Start(row_start(1))).map_err(pkg)?;
    for (column, series) in group.series.iter().enumerate() {
        if let Some(ChartText { text, .. }) = &series.name {
            write_cell(
                &mut w,
                &format!("{}1", column_letter(column + 1)),
                &Cell::Text(text),
            )?;
        }
    }
    w.write_event(Event::End(BytesEnd::new("row")))
        .map_err(pkg)?;

    for at in 0..rows {
        let row = at + 2;
        w.write_event(Event::Start(row_start(row))).map_err(pkg)?;
        if let Some(cell) = label_cells.get(&at).and_then(|value| cell_of(value)) {
            write_cell(&mut w, &format!("A{row}"), &cell)?;
        }
        for (column, values) in columns.iter().enumerate() {
            if let Some(cell) = values.get(&at).and_then(|value| cell_of(value)) {
                write_cell(
                    &mut w,
                    &format!("{}{row}", column_letter(column + 1)),
                    &cell,
                )?;
            }
        }
        w.write_event(Event::End(BytesEnd::new("row")))
            .map_err(pkg)?;
    }
    w.write_event(Event::End(BytesEnd::new("sheetData")))
        .map_err(pkg)?;
    w.write_event(Event::End(BytesEnd::new("worksheet")))
        .map_err(pkg)?;
    Ok(finish(w))
}

fn row_start(row: u32) -> quick_xml::events::BytesStart<'static> {
    let mut element = quick_xml::events::BytesStart::new("row");
    element.push_attribute(("r", row.to_string().as_str()));
    element
}

fn write_cell(
    w: &mut quick_xml::Writer<Cursor<Vec<u8>>>,
    reference: &str,
    cell: &Cell<'_>,
) -> Result<(), ExportError> {
    let mut element = start("c");
    element.push_attribute(("r", reference));
    match cell {
        Cell::Number(text) => {
            w.write_event(Event::Start(element)).map_err(pkg)?;
            w.write_event(Event::Start(start("v"))).map_err(pkg)?;
            w.write_event(Event::Text(BytesText::new(text.trim())))
                .map_err(pkg)?;
            w.write_event(Event::End(BytesEnd::new("v"))).map_err(pkg)?;
        }
        Cell::Text(text) => {
            element.push_attribute(("t", "inlineStr"));
            w.write_event(Event::Start(element)).map_err(pkg)?;
            w.write_event(Event::Start(start("is"))).map_err(pkg)?;
            let mut t = start("t");
            t.push_attribute(("xml:space", "preserve"));
            w.write_event(Event::Start(t)).map_err(pkg)?;
            w.write_event(Event::Text(BytesText::new(&strip_xml_forbidden(text))))
                .map_err(pkg)?;
            w.write_event(Event::End(BytesEnd::new("t"))).map_err(pkg)?;
            w.write_event(Event::End(BytesEnd::new("is")))
                .map_err(pkg)?;
        }
    }
    w.write_event(Event::End(BytesEnd::new("c"))).map_err(pkg)
}

fn content_types() -> Result<Vec<u8>, ExportError> {
    let mut w = new_writer();
    let mut types = start("Types");
    types.push_attribute(("xmlns", CT_NS));
    w.write_event(Event::Start(types)).map_err(pkg)?;
    for (ext, ct) in [
        (
            "rels",
            "application/vnd.openxmlformats-package.relationships+xml",
        ),
        ("xml", "application/xml"),
    ] {
        let mut d = start("Default");
        d.push_attribute(("Extension", ext));
        d.push_attribute(("ContentType", ct));
        w.write_event(Event::Empty(d)).map_err(pkg)?;
    }
    for (part, ct) in [
        (
            "/xl/workbook.xml",
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml",
        ),
        (
            "/xl/worksheets/sheet1.xml",
            "application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml",
        ),
        (
            "/xl/styles.xml",
            "application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml",
        ),
    ] {
        let mut o = start("Override");
        o.push_attribute(("PartName", part));
        o.push_attribute(("ContentType", ct));
        w.write_event(Event::Empty(o)).map_err(pkg)?;
    }
    w.write_event(Event::End(BytesEnd::new("Types")))
        .map_err(pkg)?;
    Ok(finish(w))
}

fn relationships(entries: &[(&str, &str, &str)]) -> Result<Vec<u8>, ExportError> {
    let mut w = new_writer();
    let mut root = start("Relationships");
    root.push_attribute(("xmlns", PKG_REL_NS));
    w.write_event(Event::Start(root)).map_err(pkg)?;
    for (id, kind, target) in entries {
        let mut rel = start("Relationship");
        rel.push_attribute(("Id", *id));
        rel.push_attribute(("Type", *kind));
        rel.push_attribute(("Target", *target));
        w.write_event(Event::Empty(rel)).map_err(pkg)?;
    }
    w.write_event(Event::End(BytesEnd::new("Relationships")))
        .map_err(pkg)?;
    Ok(finish(w))
}

fn package_rels() -> Result<Vec<u8>, ExportError> {
    relationships(&[(
        "rId1",
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument",
        "xl/workbook.xml",
    )])
}

fn workbook_rels() -> Result<Vec<u8>, ExportError> {
    relationships(&[
        (
            "rId1",
            "http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet",
            "worksheets/sheet1.xml",
        ),
        (
            "rId2",
            "http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles",
            "styles.xml",
        ),
    ])
}

fn workbook() -> Result<Vec<u8>, ExportError> {
    let mut w = new_writer();
    let mut root = start("workbook");
    root.push_attribute(("xmlns", MAIN_NS));
    root.push_attribute(("xmlns:r", REL_NS));
    w.write_event(Event::Start(root)).map_err(pkg)?;
    w.write_event(Event::Start(start("sheets"))).map_err(pkg)?;
    let mut sheet = start("sheet");
    sheet.push_attribute(("name", SHEET));
    sheet.push_attribute(("sheetId", "1"));
    sheet.push_attribute(("r:id", "rId1"));
    w.write_event(Event::Empty(sheet)).map_err(pkg)?;
    w.write_event(Event::End(BytesEnd::new("sheets")))
        .map_err(pkg)?;
    w.write_event(Event::End(BytesEnd::new("workbook")))
        .map_err(pkg)?;
    Ok(finish(w))
}

fn styles() -> Result<Vec<u8>, ExportError> {
    let xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<styleSheet xmlns=\"{MAIN_NS}\">\
<fonts count=\"1\"><font><sz val=\"11\"/><name val=\"Calibri\"/></font></fonts>\
<fills count=\"2\"><fill><patternFill patternType=\"none\"/></fill><fill><patternFill patternType=\"gray125\"/></fill></fills>\
<borders count=\"1\"><border><left/><right/><top/><bottom/><diagonal/></border></borders>\
<cellStyleXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/></cellStyleXfs>\
<cellXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\"/></cellXfs>\
<cellStyles count=\"1\"><cellStyle name=\"Normal\" xfId=\"0\" builtinId=\"0\"/></cellStyles>\
</styleSheet>"
    );
    Ok(xml.into_bytes())
}

#[cfg(test)]
mod tests {
    use super::column_letter;

    #[test]
    fn column_letters_carry_past_z() {
        assert_eq!(column_letter(0), "A");
        assert_eq!(column_letter(1), "B");
        assert_eq!(column_letter(25), "Z");
        assert_eq!(column_letter(26), "AA");
        assert_eq!(column_letter(51), "AZ");
        assert_eq!(column_letter(52), "BA");
        assert_eq!(column_letter(255), "IV");
    }
}
