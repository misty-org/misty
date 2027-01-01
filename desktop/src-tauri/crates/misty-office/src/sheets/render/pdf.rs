use std::collections::BTreeMap;
use std::fmt::Write as _;

use crate::fonts::faces as fonts;
use crate::sheets::layout::print::{HF_LINE_FACTOR, HeaderRun};
use crate::sheets::layout::{
    Align, BorderLine, DisplayList, GridGeometry, PaintItem, Point as LayoutPoint,
    Rect as LayoutRect,
};
use skrifa::instance::{LocationRef, Size};
use skrifa::{FontRef, MetadataProvider};

use crate::sheets::render::RenderError;
use crate::sheets::render::images::{ImageReport, UndrawnReason};

const TWIPS_PER_POINT: f64 = 20.0;

const TWIPS_PER_PX: i64 = 15;

const GRID_GREY: f64 = 224.0 / 255.0;

const HAIRLINE_TWIPS: f64 = 10.0;

const TEXT_PAD_TWIPS: f64 = 30.0;

const DEFAULT_FONT_PT: f32 = 11.0;

const DATA_BAR_ALPHA: f64 = 0.55;

#[derive(Debug, Clone, Copy)]
pub struct PdfBand<'a> {
    pub display_list: &'a DisplayList,
    pub rows: (u32, u32),
    pub cols: (u32, u32),
    pub origin: (i64, i64),
    pub gridlines: bool,
}

#[derive(Debug, Clone, Default)]
pub struct PdfFurniture {
    pub sections: [Vec<Vec<HeaderRun>>; 3],
    pub left: i64,
    pub width: i64,
    pub inset: i64,
    pub scale: f64,
}

impl PdfFurniture {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.sections
            .iter()
            .all(|lines| lines.iter().all(Vec::is_empty))
    }
}

#[derive(Debug, Clone)]
pub struct PdfPage<'a> {
    pub width: i64,
    pub height: i64,
    pub margin_left: i64,
    pub margin_top: i64,
    pub scale: f64,
    pub bands: Vec<PdfBand<'a>>,
    pub header: PdfFurniture,
    pub footer: PdfFurniture,
}

#[derive(Debug, Clone, Default)]
pub struct PdfMetadata {
    pub title: String,
}

struct Face {
    bytes: &'static [u8],
    used: BTreeMap<u32, String>,
}

#[derive(Default)]
struct Faces {
    faces: Vec<Face>,
    glyphs: GlyphReport,
}

pub const MAX_REPORTED_CHARS: usize = 65_536;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GlyphReport {
    pub undrawn: std::collections::BTreeSet<char>,
    pub undrawn_total: usize,
    pub wanted: BTreeMap<crate::fonts::cjk::Variant, std::collections::BTreeSet<char>>,
    wanted_count: usize,
}

impl GlyphReport {
    #[must_use]
    pub fn is_complete(&self) -> bool {
        self.undrawn_total == 0 && self.wanted.is_empty()
    }

    fn account(&mut self, ch: char, r: &fonts::Resolved) {
        if r.face.is_none() && !ch.is_whitespace() && !ch.is_control() {
            if self.undrawn.len() < MAX_REPORTED_CHARS {
                if self.undrawn.insert(ch) {
                    self.undrawn_total += 1;
                }
            } else if !self.undrawn.contains(&ch) {
                self.undrawn_total += 1;
            }
        }
        if let Some(v) = r.wanted
            && !ch.is_whitespace()
            && self.wanted_count < MAX_REPORTED_CHARS
            && self.wanted.entry(v).or_default().insert(ch)
        {
            self.wanted_count += 1;
        }
    }
}

impl Faces {
    fn account(&mut self, ch: char, r: &fonts::Resolved) {
        self.glyphs.account(ch, r);
    }

    fn index(&mut self, bytes: &'static [u8]) -> usize {
        if let Some(i) = self.faces.iter().position(|f| {
            std::ptr::eq(f.bytes.as_ptr(), bytes.as_ptr()) && f.bytes.len() == bytes.len()
        }) {
            return i;
        }
        self.faces.push(Face {
            bytes,
            used: BTreeMap::new(),
        });
        self.faces.len() - 1
    }

    fn note(&mut self, index: usize, gid: u32, text: &str) {
        if let Some(face) = self.faces.get_mut(index) {
            let entry = face.used.entry(gid).or_default();
            if entry.is_empty() {
                entry.push_str(text);
            }
        }
    }

    fn advance(&self, index: usize, gid: u32) -> f64 {
        let Some(face) = self.faces.get(index) else {
            return 0.0;
        };
        let Ok(font) = FontRef::new(face.bytes) else {
            return 0.0;
        };
        let upem = f64::from(
            font.metrics(Size::unscaled(), LocationRef::default())
                .units_per_em
                .max(1),
        );
        let advance = font
            .glyph_metrics(Size::unscaled(), LocationRef::default())
            .advance_width(skrifa::GlyphId::new(gid))
            .unwrap_or(0.0);
        (f64::from(advance) * 1000.0 / upem).round() / 1000.0
    }
}

pub fn write_pdf(
    pages: &[PdfPage<'_>],
    geometry: &GridGeometry,
    meta: &PdfMetadata,
) -> Result<(Vec<u8>, ImageReport), RenderError> {
    for page in pages {
        if page.width <= 0 || page.height <= 0 {
            return Err(RenderError::InvalidSize {
                width: u32::try_from(page.width.max(0)).unwrap_or(u32::MAX),
                height: u32::try_from(page.height.max(0)).unwrap_or(u32::MAX),
            });
        }
    }

    let mut faces = Faces::default();
    let mut report = ImageReport::default();
    let mut streams: Vec<String> = Vec::with_capacity(pages.len());
    for page in pages {
        streams.push(page_content(page, geometry, &mut faces, &mut report));
    }

    let mut objects = Objects::default();
    let catalog = objects.reserve();
    let pages_id = objects.reserve();

    let font_ids = write_faces(&mut objects, &faces);
    let alpha = objects
        .set_now(format!("<< /Type /ExtGState /ca {} /CA 1 >>", num(DATA_BAR_ALPHA)).into_bytes());
    let mut resources = String::from("<< /ExtGState << /GSa ");
    let _ = write!(resources, "{alpha} 0 R >> /Font << ");
    for (i, id) in font_ids.iter().enumerate() {
        let _ = write!(resources, "/F{i} {id} 0 R ");
    }
    resources.push_str(">> >>");
    let resources_id = objects.set_now(resources.into_bytes());

    let mut kids = String::new();
    for (page, stream) in pages.iter().zip(&streams) {
        let content_id = objects.stream(b"", stream.as_bytes());
        let mut body = String::from("<< /Type /Page /Parent ");
        let _ = write!(body, "{pages_id} 0 R /MediaBox [0 0 ");
        let _ = write!(
            body,
            "{} {}] /Resources {resources_id} 0 R /Contents {content_id} 0 R >>",
            num(page.width as f64 / TWIPS_PER_POINT),
            num(page.height as f64 / TWIPS_PER_POINT),
        );
        let id = objects.set_now(body.into_bytes());
        let _ = write!(kids, "{id} 0 R ");
    }

    objects.set(
        pages_id,
        format!(
            "<< /Type /Pages /Kids [{}] /Count {} >>",
            kids.trim_end(),
            pages.len()
        )
        .into_bytes(),
    );

    let info = (!meta.title.is_empty())
        .then(|| objects.set_now(format!("<< /Title {} >>", pdf_string(&meta.title)).into_bytes()));

    objects.set(
        catalog,
        format!("<< /Type /Catalog /Pages {pages_id} 0 R >>").into_bytes(),
    );

    report.glyphs = std::mem::take(&mut faces.glyphs);
    Ok((objects.finish(catalog, info), report))
}

#[derive(Default)]
struct Objects {
    bodies: Vec<Option<Vec<u8>>>,
}

impl Objects {
    fn reserve(&mut self) -> usize {
        self.bodies.push(None);
        self.bodies.len()
    }

    fn set(&mut self, id: usize, body: Vec<u8>) {
        self.bodies[id - 1] = Some(body);
    }

    fn set_now(&mut self, body: Vec<u8>) -> usize {
        self.bodies.push(Some(body));
        self.bodies.len()
    }

    fn stream(&mut self, dict_extra: &[u8], data: &[u8]) -> usize {
        let mut body = Vec::with_capacity(data.len() + 64);
        body.extend_from_slice(b"<< /Length ");
        body.extend_from_slice(data.len().to_string().as_bytes());
        if !dict_extra.is_empty() {
            body.push(b' ');
            body.extend_from_slice(dict_extra);
        }
        body.extend_from_slice(b" >>\nstream\n");
        body.extend_from_slice(data);
        body.extend_from_slice(b"\nendstream");
        self.set_now(body)
    }

    fn finish(self, catalog: usize, info: Option<usize>) -> Vec<u8> {
        let mut out: Vec<u8> = Vec::new();
        out.extend_from_slice(b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n");
        let mut offsets = Vec::with_capacity(self.bodies.len());
        for (index, body) in self.bodies.iter().enumerate() {
            offsets.push(out.len());
            let id = index + 1;
            out.extend_from_slice(format!("{id} 0 obj\n").as_bytes());
            match body {
                Some(bytes) => out.extend_from_slice(bytes),
                None => out.extend_from_slice(b"null"),
            }
            out.extend_from_slice(b"\nendobj\n");
        }
        let startxref = out.len();
        out.extend_from_slice(format!("xref\n0 {}\n", self.bodies.len() + 1).as_bytes());
        out.extend_from_slice(b"0000000000 65535 f \n");
        for offset in &offsets {
            out.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
        }
        let mut trailer = format!(
            "trailer\n<< /Size {} /Root {catalog} 0 R",
            self.bodies.len() + 1
        );
        if let Some(info) = info {
            let _ = write!(trailer, " /Info {info} 0 R");
        }
        trailer.push_str(" >>\n");
        out.extend_from_slice(trailer.as_bytes());
        out.extend_from_slice(format!("startxref\n{startxref}\n%%EOF\n").as_bytes());
        out
    }
}

fn pdf_string(text: &str) -> String {
    let mut out = String::from("(");
    for ch in text.chars() {
        match ch {
            '(' | ')' | '\\' => {
                out.push('\\');
                out.push(ch);
            }
            c if (c as u32) < 0x100 => out.push(c),
            _ => out.push('?'),
        }
    }
    out.push(')');
    out
}

fn actual_text_dict(text: &str) -> String {
    let mut out = String::from("<< /ActualText <FEFF");
    for unit in text.encode_utf16() {
        let _ = write!(out, "{unit:04X}");
    }
    out.push_str("> >>");
    out
}

fn num(value: f64) -> String {
    if !value.is_finite() {
        return "0".to_owned();
    }
    let mut s = format!("{value:.3}");
    if s.contains('.') {
        while s.ends_with('0') {
            s.pop();
        }
        if s.ends_with('.') {
            s.pop();
        }
    }
    if s == "-0" { "0".to_owned() } else { s }
}

fn write_faces(objects: &mut Objects, faces: &Faces) -> Vec<usize> {
    let mut ids = Vec::with_capacity(faces.faces.len());
    for (index, face) in faces.faces.iter().enumerate() {
        let Ok(font) = FontRef::new(face.bytes) else {
            ids.push(
                objects.set_now(b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec()),
            );
            continue;
        };
        let metrics = font.metrics(Size::unscaled(), LocationRef::default());
        let upem = f64::from(metrics.units_per_em.max(1));
        let to_thousandths = |v: f32| (f64::from(v) * 1000.0 / upem).round();
        let glyph_metrics = font.glyph_metrics(Size::unscaled(), LocationRef::default());

        let subset = crate::fonts::subset::subset(face.bytes, face.used.keys().copied());
        let program: &[u8] = subset.as_deref().unwrap_or(face.bytes);
        let base = if subset.is_some() {
            let mut tag = String::new();
            let mut n = index;
            for _ in 0..6 {
                tag.push(char::from(b'A' + (n % 26) as u8));
                n /= 26;
            }
            format!("{tag}+OCF{index}")
        } else {
            format!("OCF{index}")
        };
        let file_id = objects.stream(format!("/Length1 {}", program.len()).as_bytes(), program);

        let bounds = metrics.bounds.unwrap_or(skrifa::metrics::BoundingBox {
            x_min: 0.0,
            y_min: -200.0,
            x_max: 1000.0,
            y_max: 900.0,
        });
        let mut flags = 4u32;
        if metrics.is_monospace {
            flags |= 1;
        }
        if metrics.italic_angle != 0.0 {
            flags |= 64;
        }
        let descriptor = objects.set_now(
            format!(
                "<< /Type /FontDescriptor /FontName /{base} /Flags {flags} \
                 /FontBBox [{} {} {} {}] /ItalicAngle {} /Ascent {} /Descent {} \
                 /CapHeight {} /StemV 80 /FontFile2 {file_id} 0 R >>",
                num(to_thousandths(bounds.x_min)),
                num(to_thousandths(bounds.y_min)),
                num(to_thousandths(bounds.x_max)),
                num(to_thousandths(bounds.y_max)),
                num(f64::from(metrics.italic_angle)),
                num(to_thousandths(metrics.ascent)),
                num(to_thousandths(metrics.descent)),
                num(to_thousandths(metrics.cap_height.unwrap_or(metrics.ascent))),
            )
            .into_bytes(),
        );

        let mut widths = String::new();
        for &gid in face.used.keys() {
            let advance = glyph_metrics
                .advance_width(skrifa::GlyphId::new(gid))
                .unwrap_or(0.0);
            let _ = write!(widths, "{gid} [{}] ", num(to_thousandths(advance)));
        }

        let cid_font = objects.set_now(
            format!(
                "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /{base} \
                 /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> \
                 /FontDescriptor {descriptor} 0 R /CIDToGIDMap /Identity /W [{}] >>",
                widths.trim_end()
            )
            .into_bytes(),
        );
        let to_unicode = objects.stream(b"", to_unicode_cmap(&face.used).as_bytes());
        ids.push(
            objects.set_now(
                format!(
                    "<< /Type /Font /Subtype /Type0 /BaseFont /{base} /Encoding /Identity-H \
                 /DescendantFonts [{cid_font} 0 R] /ToUnicode {to_unicode} 0 R >>"
                )
                .into_bytes(),
            ),
        );
    }
    ids
}

fn to_unicode_cmap(used: &BTreeMap<u32, String>) -> String {
    let mut out = String::from(
        "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n\
         /CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n\
         /CMapName /Adobe-Identity-UCS def\n/CMapType 2 def\n\
         1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n",
    );
    let entries: Vec<(u32, &str)> = used
        .iter()
        .filter(|(_, text)| !text.is_empty())
        .map(|(&g, t)| (g, t.as_str()))
        .collect();
    for chunk in entries.chunks(100) {
        let _ = writeln!(out, "{} beginbfchar", chunk.len());
        for (gid, text) in chunk {
            let mut utf16 = String::new();
            for unit in text.encode_utf16() {
                let _ = write!(utf16, "{unit:04X}");
            }
            let _ = writeln!(out, "<{gid:04X}> <{utf16}>");
        }
        out.push_str("endbfchar\n");
    }
    out.push_str("endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend\n");
    out
}

fn page_content(
    page: &PdfPage<'_>,
    geometry: &GridGeometry,
    faces: &mut Faces,
    report: &mut ImageReport,
) -> String {
    let mut out = String::new();
    let scale = if page.scale.is_finite() && page.scale > 0.0 {
        page.scale
    } else {
        1.0
    };
    let unit = scale / TWIPS_PER_POINT;
    let _ = writeln!(
        out,
        "q {} 0 0 {} {} {} cm",
        num(unit),
        num(-unit),
        num(page.margin_left as f64 / TWIPS_PER_POINT),
        num((page.height - page.margin_top) as f64 / TWIPS_PER_POINT),
    );

    for band in &page.bands {
        let source_x = geometry.columns.offset(band.cols.0);
        let source_y = geometry.rows.offset(band.rows.0);
        let width = geometry
            .columns
            .offset(band.cols.1.saturating_add(1))
            .saturating_sub(source_x);
        let height = geometry
            .rows
            .offset(band.rows.1.saturating_add(1))
            .saturating_sub(source_y);
        if width <= 0 || height <= 0 {
            continue;
        }
        let _ = writeln!(
            out,
            "q 1 0 0 1 {} {} cm",
            num((band.origin.0 - source_x) as f64),
            num((band.origin.1 - source_y) as f64),
        );
        let _ = writeln!(
            out,
            "{} {} {} {} re W n",
            num(source_x as f64),
            num(source_y as f64),
            num(width as f64),
            num(height as f64),
        );
        if band.gridlines {
            write_gridlines(&mut out, geometry, band);
        }
        for item in &band.display_list.items {
            write_item(&mut out, item, faces, report);
        }
        out.push_str("Q\n");
    }

    out.push_str("Q\n");

    write_furniture(&mut out, &page.header, false, page.height, faces);
    write_furniture(&mut out, &page.footer, true, page.height, faces);
    out
}

fn write_gridlines(out: &mut String, geometry: &GridGeometry, band: &PdfBand<'_>) {
    let x0 = geometry.columns.offset(band.cols.0);
    let x1 = geometry.columns.offset(band.cols.1.saturating_add(1));
    let y0 = geometry.rows.offset(band.rows.0);
    let y1 = geometry.rows.offset(band.rows.1.saturating_add(1));
    let _ = writeln!(
        out,
        "q {g} {g} {g} RG {w} w",
        g = num(GRID_GREY),
        w = num(HAIRLINE_TWIPS)
    );
    for col in band.cols.0..=band.cols.1.saturating_add(1) {
        let x = geometry.columns.offset(col);
        let _ = writeln!(
            out,
            "{} {} m {} {} l",
            num(x as f64),
            num(y0 as f64),
            num(x as f64),
            num(y1 as f64)
        );
    }
    for row in band.rows.0..=band.rows.1.saturating_add(1) {
        let y = geometry.rows.offset(row);
        let _ = writeln!(
            out,
            "{} {} m {} {} l",
            num(x0 as f64),
            num(y as f64),
            num(x1 as f64),
            num(y as f64)
        );
    }
    out.push_str("S\nQ\n");
}

fn rgb(hex: &str) -> Option<(f64, f64, f64)> {
    let hex = hex.strip_prefix('#').unwrap_or(hex);
    if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let byte = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok().map(f64::from);
    Some((byte(0)? / 255.0, byte(2)? / 255.0, byte(4)? / 255.0))
}

fn fill_rect(out: &mut String, rect: &LayoutRect, color: (f64, f64, f64)) {
    if rect.w <= 0 || rect.h <= 0 {
        return;
    }
    let _ = writeln!(
        out,
        "{} {} {} rg {} {} {} {} re f",
        num(color.0),
        num(color.1),
        num(color.2),
        num(rect.x as f64),
        num(rect.y as f64),
        num(rect.w as f64),
        num(rect.h as f64)
    );
}

fn write_item(out: &mut String, item: &PaintItem, faces: &mut Faces, report: &mut ImageReport) {
    match item {
        PaintItem::CellBackground { rect, fill } => {
            if let Some(color) = fill.as_deref().and_then(rgb) {
                fill_rect(out, rect, color);
            }
        }
        PaintItem::GridLine { rect } => {
            let _ = writeln!(
                out,
                "q {g} {g} {g} RG {w} w {} {} m {} {} l S Q",
                num(rect.x as f64),
                num(rect.y as f64),
                num((rect.x + rect.w) as f64),
                num((rect.y + rect.h) as f64),
                g = num(GRID_GREY),
                w = num(HAIRLINE_TWIPS)
            );
        }
        PaintItem::MergedRegion { rect, fill } => {
            fill_rect(
                out,
                rect,
                fill.as_deref().and_then(rgb).unwrap_or((1.0, 1.0, 1.0)),
            );
            let _ = writeln!(
                out,
                "q {g} {g} {g} RG {w} w {} {} {} {} re S Q",
                num(rect.x as f64),
                num(rect.y as f64),
                num(rect.w as f64),
                num(rect.h as f64),
                g = num(GRID_GREY),
                w = num(HAIRLINE_TWIPS)
            );
        }
        PaintItem::DataBar {
            rect,
            fraction,
            color,
        } => {
            let fraction = fraction.clamp(0.0, 1.0);
            if fraction <= 0.0 || rect.w <= 0 || rect.h <= 0 {
                return;
            }
            let inset = TEXT_PAD_TWIPS.min(rect.w as f64 / 4.0);
            let width = ((rect.w as f64 - inset * 2.0).max(0.0)) * fraction;
            let color = rgb(color).unwrap_or((0.24, 0.51, 0.78));
            let _ = writeln!(
                out,
                "q /GSa gs {} {} {} rg {} {} {} {} re f Q",
                num(color.0),
                num(color.1),
                num(color.2),
                num(rect.x as f64 + inset),
                num(rect.y as f64 + inset),
                num(width),
                num(rect.h as f64 - inset * 2.0)
            );
        }
        PaintItem::Polyline {
            points,
            width,
            color,
        } => {
            if points.len() < 2 {
                return;
            }
            let Some(color) = rgb(color) else { return };
            let _ = writeln!(
                out,
                "q {} {} {} RG {} w",
                num(color.0),
                num(color.1),
                num(color.2),
                num((*width).max(1) as f64)
            );
            write_path(out, points);
            out.push_str("S\nQ\n");
        }
        PaintItem::Polygon { points, fill } => {
            if points.len() < 3 {
                return;
            }
            let Some(color) = rgb(fill) else { return };
            let _ = writeln!(
                out,
                "q {} {} {} rg",
                num(color.0),
                num(color.1),
                num(color.2)
            );
            write_path(out, points);
            out.push_str("h f\nQ\n");
        }
        PaintItem::Wedge {
            center,
            radius,
            inner_radius,
            from,
            sweep,
            fill,
        } => {
            write_wedge(out, *center, *radius, *inner_radius, *from, *sweep, fill);
        }
        PaintItem::Text {
            rect,
            content,
            align,
            color,
            bold,
            italic,
            font_name,
            font_pt,
        } => {
            write_text(
                out,
                rect,
                content,
                *align,
                color.as_deref(),
                *bold,
                *italic,
                font_name.as_deref(),
                font_pt.unwrap_or(DEFAULT_FONT_PT),
                faces,
            );
        }
        PaintItem::Image { rect: _, part } => {
            report.missed(part, UndrawnReason::UnsupportedByBackend);
        }
        PaintItem::CellBorder {
            rect,
            left,
            right,
            top,
            bottom,
        } => {
            let edge = |out: &mut String, line: &Option<BorderLine>, x0, y0, x1, y1| {
                let Some(line) = line else { return };
                let color = line
                    .color
                    .as_deref()
                    .and_then(rgb)
                    .unwrap_or((0.0, 0.0, 0.0));
                let _ = writeln!(
                    out,
                    "q {} {} {} RG {} w {} {} m {} {} l S Q",
                    num(color.0),
                    num(color.1),
                    num(color.2),
                    num(f64::from(line.width.max(1)) * TWIPS_PER_PX as f64),
                    num(x0),
                    num(y0),
                    num(x1),
                    num(y1)
                );
            };
            let (x, y, w, h) = (rect.x as f64, rect.y as f64, rect.w as f64, rect.h as f64);
            edge(out, top, x, y, x + w, y);
            edge(out, bottom, x, y + h, x + w, y + h);
            edge(out, left, x, y, x, y + h);
            edge(out, right, x + w, y, x + w, y + h);
        }
    }
}

fn write_path(out: &mut String, points: &[LayoutPoint]) {
    for (i, point) in points.iter().enumerate() {
        let _ = writeln!(
            out,
            "{} {} {}",
            num(point.x as f64),
            num(point.y as f64),
            if i == 0 { "m" } else { "l" }
        );
    }
}

fn arc_point(cx: f64, cy: f64, r: f64, angle_deg: f64) -> (f64, f64) {
    let t = angle_deg.to_radians();
    (cx + r * t.sin(), cy - r * t.cos())
}

fn arc_tangent(angle_deg: f64) -> (f64, f64) {
    let t = angle_deg.to_radians();
    (t.cos(), t.sin())
}

fn arc_to(out: &mut String, cx: f64, cy: f64, r: f64, from: f64, sweep: f64) {
    if sweep == 0.0 || r <= 0.0 {
        return;
    }
    let segments = (sweep.abs() / 90.0).ceil().max(1.0);
    let step = sweep / segments;
    let k = (4.0 / 3.0) * (step.to_radians() / 4.0).tan() * r;
    let mut a0 = from;
    for _ in 0..(segments as u32) {
        let a1 = a0 + step;
        let (x0, y0) = arc_point(cx, cy, r, a0);
        let (x1, y1) = arc_point(cx, cy, r, a1);
        let (tx0, ty0) = arc_tangent(a0);
        let (tx1, ty1) = arc_tangent(a1);
        let _ = writeln!(
            out,
            "{} {} {} {} {} {} c",
            num(x0 + k * tx0),
            num(y0 + k * ty0),
            num(x1 - k * tx1),
            num(y1 - k * ty1),
            num(x1),
            num(y1)
        );
        a0 = a1;
    }
}

#[allow(clippy::too_many_arguments)]
fn write_wedge(
    out: &mut String,
    center: LayoutPoint,
    radius: i64,
    inner_radius: i64,
    from: f64,
    sweep: f64,
    fill: &str,
) {
    if radius <= 0 || !from.is_finite() || !sweep.is_finite() || sweep == 0.0 {
        return;
    }
    let Some(color) = rgb(fill) else { return };
    let inner = inner_radius.clamp(0, radius) as f64;
    let r = radius as f64;
    let sweep = sweep.clamp(-360.0, 360.0);
    let to = from + sweep;
    let (cx, cy) = (center.x as f64, center.y as f64);

    let _ = writeln!(
        out,
        "q {} {} {} rg",
        num(color.0),
        num(color.1),
        num(color.2)
    );
    let (sx, sy) = if inner > 0.0 {
        arc_point(cx, cy, inner, from)
    } else {
        (cx, cy)
    };
    let _ = writeln!(out, "{} {} m", num(sx), num(sy));
    let (ox, oy) = arc_point(cx, cy, r, from);
    let _ = writeln!(out, "{} {} l", num(ox), num(oy));
    arc_to(out, cx, cy, r, from, sweep);
    if inner > 0.0 {
        let (ix, iy) = arc_point(cx, cy, inner, to);
        let _ = writeln!(out, "{} {} l", num(ix), num(iy));
        arc_to(out, cx, cy, inner, to, -sweep);
    }
    out.push_str("h f\nQ\n");
}

struct Run {
    face: usize,
    glyphs: Vec<Glyph>,
    advance: f64,
    synthetic: bool,
    actual_text: Option<String>,
}

struct Glyph {
    id: u32,
    advance: f64,
    offset: (f64, f64),
    text: String,
}

#[allow(clippy::too_many_arguments)]
fn write_text(
    out: &mut String,
    rect: &LayoutRect,
    content: &str,
    align: Align,
    color: Option<&str>,
    bold: bool,
    italic: bool,
    font_name: Option<&str>,
    font_pt: f32,
    faces: &mut Faces,
) {
    if content.is_empty() || font_pt <= 0.0 {
        return;
    }
    let size = f64::from(font_pt) * TWIPS_PER_POINT;
    let Some(shaped) = shape(content, font_name, bold, italic, size, faces) else {
        return;
    };

    let (x, y, w, h) = (rect.x as f64, rect.y as f64, rect.w as f64, rect.h as f64);
    let pen = match align {
        Align::Left => x + TEXT_PAD_TWIPS,
        Align::Right => x + w - TEXT_PAD_TWIPS - shaped.total,
        Align::Center => x + (w - shaped.total) / 2.0,
    };
    let baseline = y + ((h - (shaped.ascent - shaped.descent)) / 2.0).max(0.0) + shaped.ascent;

    write_runs(
        out,
        &shaped.runs,
        size,
        pen,
        baseline,
        color.and_then(rgb).unwrap_or((0.0, 0.0, 0.0)),
        faces,
    );
}

struct Shaped {
    runs: Vec<Run>,
    total: f64,
    ascent: f64,
    descent: f64,
}

fn shape(
    content: &str,
    font_name: Option<&str>,
    bold: bool,
    italic: bool,
    size: f64,
    faces: &mut Faces,
) -> Option<Shaped> {
    let chooser = fonts::TextFaces::new(font_name, bold, italic, content);
    let primary = chooser.primary();
    let font = FontRef::new(primary).ok()?;
    let metrics = font.metrics(Size::unscaled(), LocationRef::default());
    let upem = f64::from(metrics.units_per_em.max(1));

    let resolved: Vec<(char, fonts::Resolved)> = content
        .chars()
        .map(|ch| (ch, chooser.resolve(ch)))
        .collect();
    for (ch, r) in &resolved {
        faces.account(*ch, r);
    }

    #[cfg(feature = "shaping")]
    if let Some((bytes, synthetic)) = crate::sheets::render::single_face_for(&resolved)
        && let Some(placed) = crate::sheets::render::shape::run(bytes, content, size as f32)
        && !placed.is_empty()
    {
        let index = faces.index(bytes);
        let face_upem = upem_of(bytes, upem);

        let naive: Option<Vec<char>> = FontRef::new(bytes).ok().and_then(|f| {
            let charmap = f.charmap();
            let chars: Vec<char> = content.chars().collect();
            (chars.len() == placed.len()
                && chars
                    .iter()
                    .zip(&placed)
                    .all(|(ch, g)| charmap.map(*ch).map(|id| id.to_u32()) == Some(u32::from(g.id))))
            .then_some(chars)
        });

        let glyphs: Vec<Glyph> = placed
            .iter()
            .enumerate()
            .map(|(at, g)| Glyph {
                id: u32::from(g.id),
                advance: f64::from(g.advance),
                offset: (f64::from(g.x_offset), f64::from(g.y_offset)),
                text: naive
                    .as_ref()
                    .and_then(|chars| chars.get(at))
                    .map(char::to_string)
                    .unwrap_or_default(),
            })
            .collect();
        let advance = glyphs.iter().map(|g| g.advance).sum();
        let shaped_metrics = FontRef::new(bytes)
            .ok()
            .map(|f| f.metrics(Size::unscaled(), LocationRef::default()));
        let (ascent, descent) = shaped_metrics
            .map(|m| {
                (
                    f64::from(m.ascent) / face_upem * size,
                    f64::from(m.descent) / face_upem * size,
                )
            })
            .unwrap_or((
                f64::from(metrics.ascent) / upem * size,
                f64::from(metrics.descent) / upem * size,
            ));
        return Some(Shaped {
            runs: vec![Run {
                face: index,
                glyphs,
                advance,
                actual_text: naive.is_none().then(|| content.to_owned()),
                synthetic,
            }],
            total: advance,
            ascent,
            descent,
        });
    }

    let mut runs: Vec<Run> = Vec::new();
    for (ch, r) in &resolved {
        let Some((bytes, gid, advance)) = resolve(*ch, r) else {
            let gap = crate::fonts::char_advance(r, *ch, size as f32);
            if gap > 0.0 {
                match runs.last_mut() {
                    Some(run) if run.face == usize::MAX => run.advance += f64::from(gap),
                    _ => runs.push(Run {
                        face: usize::MAX,
                        glyphs: Vec::new(),
                        advance: f64::from(gap),
                        actual_text: None,
                        synthetic: false,
                    }),
                }
            }
            continue;
        };
        let index = faces.index(bytes);
        let advance = advance / upem_of(bytes, upem) * size;
        let glyph = Glyph {
            id: gid,
            advance,
            offset: (0.0, 0.0),
            text: ch.to_string(),
        };
        match runs.last_mut() {
            Some(run) if run.face == index && run.synthetic == r.synthetic_bold => {
                run.glyphs.push(glyph);
                run.advance += advance;
            }
            _ => runs.push(Run {
                face: index,
                glyphs: vec![glyph],
                advance,
                actual_text: None,
                synthetic: r.synthetic_bold,
            }),
        }
    }
    if runs.iter().all(|r| r.glyphs.is_empty()) {
        return None;
    }
    Some(Shaped {
        total: runs.iter().map(|r| r.advance).sum(),
        ascent: f64::from(metrics.ascent) / upem * size,
        descent: f64::from(metrics.descent) / upem * size,
        runs,
    })
}

fn write_runs(
    out: &mut String,
    runs: &[Run],
    size: f64,
    mut pen: f64,
    baseline: f64,
    color: (f64, f64, f64),
    faces: &mut Faces,
) {
    let (r, g, b) = color;
    for run in runs {
        let glyphs: Vec<&Glyph> = run.glyphs.iter().filter(|g| g.id <= 0xFFFF).collect();
        if glyphs.is_empty() {
            pen += run.advance;
            continue;
        }
        for glyph in &glyphs {
            faces.note(run.face, glyph.id, &glyph.text);
        }
        let natural: Vec<f64> = glyphs
            .iter()
            .map(|g| faces.advance(run.face, g.id) * size)
            .collect();

        if let Some(text) = &run.actual_text {
            let _ = writeln!(out, "/Span {} BDC", actual_text_dict(text));
        }
        if run.synthetic {
            let _ = writeln!(
                out,
                "q 2 Tr {} w {} {} {} RG",
                num(size * f64::from(crate::sheets::render::SYNTHETIC_BOLD_EM)),
                num(r),
                num(g),
                num(b)
            );
        }
        let _ = writeln!(
            out,
            "BT /F{} {} Tf {} {} {} rg 1 0 0 -1 {} {} Tm",
            run.face,
            num(size),
            num(r),
            num(g),
            num(b),
            num(pen),
            num(baseline)
        );

        let mut array = String::new();
        let mut x = pen;
        for (index, glyph) in glyphs.iter().enumerate() {
            if glyph.offset.1 != 0.0 {
                flush_tj(out, &mut array);
                let _ = writeln!(
                    out,
                    "1 0 0 -1 {} {} Tm <{:04X}> Tj",
                    num(x + glyph.offset.0),
                    num(baseline - glyph.offset.1),
                    glyph.id
                );
                let _ = writeln!(
                    out,
                    "1 0 0 -1 {} {} Tm",
                    num(x + glyph.advance),
                    num(baseline)
                );
            } else {
                if glyph.offset.0 != 0.0 {
                    let _ = write!(array, "{} ", num(-glyph.offset.0 * 1000.0 / size));
                }
                let _ = write!(array, "<{:04X}> ", glyph.id);
                let drift = glyph.advance - natural[index] - glyph.offset.0;
                let adjust = -drift * 1000.0 / size;
                if adjust.abs() >= 0.5 {
                    let _ = write!(array, "{} ", num(adjust));
                }
            }
            x += glyph.advance;
        }
        flush_tj(out, &mut array);
        out.push_str("ET\n");
        if run.synthetic {
            out.push_str("Q\n");
        }
        if run.actual_text.is_some() {
            out.push_str("EMC\n");
        }
        pen += run.advance;
    }
}

fn flush_tj(out: &mut String, array: &mut String) {
    if !array.is_empty() {
        let _ = writeln!(out, "[{}] TJ", array.trim_end());
        array.clear();
    }
}

fn write_furniture(
    out: &mut String,
    furniture: &PdfFurniture,
    from_bottom: bool,
    page_height: i64,
    faces: &mut Faces,
) {
    if furniture.is_empty() || furniture.width <= 0 {
        return;
    }
    let scale = if furniture.scale.is_finite() && furniture.scale > 0.0 {
        furniture.scale
    } else {
        1.0
    };

    let lines = furniture.sections.iter().map(Vec::len).max().unwrap_or(0);
    let mut cells: Vec<[Vec<(Shaped, f64)>; 3]> = (0..lines)
        .map(|_| [Vec::new(), Vec::new(), Vec::new()])
        .collect();
    let mut heights = vec![0.0f64; lines];
    let mut ascents = vec![0.0f64; lines];
    for (section, section_lines) in furniture.sections.iter().enumerate() {
        for (index, runs) in section_lines.iter().enumerate() {
            for run in runs {
                let size = f64::from(run.size_pt).max(0.0) * scale * TWIPS_PER_POINT;
                if size <= 0.0 {
                    continue;
                }
                let Some(shaped) = shape(
                    &run.text,
                    run.font.as_deref(),
                    run.bold,
                    run.italic,
                    size,
                    faces,
                ) else {
                    continue;
                };
                heights[index] = heights[index].max(size * HF_LINE_FACTOR);
                ascents[index] = ascents[index].max(shaped.ascent);
                cells[index][section].push((shaped, size));
            }
        }
    }
    let block: f64 = heights.iter().sum();
    if block <= 0.0 {
        return;
    }
    let origin = if from_bottom {
        page_height as f64 - furniture.inset as f64 - block
    } else {
        furniture.inset as f64
    };

    let _ = writeln!(
        out,
        "q {} 0 0 {} 0 {} cm",
        num(1.0 / TWIPS_PER_POINT),
        num(-1.0 / TWIPS_PER_POINT),
        num(page_height as f64 / TWIPS_PER_POINT)
    );
    let mut top = origin;
    for (index, line) in cells.iter().enumerate() {
        let baseline = top + ascents[index];
        top += heights[index];
        for (section, parts) in line.iter().enumerate() {
            if parts.is_empty() {
                continue;
            }
            let total: f64 = parts.iter().map(|(s, _)| s.total).sum();
            let mut pen = match section {
                0 => furniture.left as f64,
                1 => furniture.left as f64 + (furniture.width as f64 - total) / 2.0,
                _ => furniture.left as f64 + furniture.width as f64 - total,
            };
            for (shaped, size) in parts {
                write_runs(
                    out,
                    &shaped.runs,
                    *size,
                    pen,
                    baseline,
                    (0.0, 0.0, 0.0),
                    faces,
                );
                pen += shaped.total;
            }
        }
    }
    out.push_str("Q\n");
}

fn upem_of(bytes: &[u8], fallback: f64) -> f64 {
    FontRef::new(bytes)
        .ok()
        .map(|f| {
            f64::from(
                f.metrics(Size::unscaled(), LocationRef::default())
                    .units_per_em
                    .max(1),
            )
        })
        .unwrap_or(fallback)
}

fn resolve(ch: char, resolved: &fonts::Resolved) -> Option<(&'static [u8], u32, f64)> {
    let bytes = resolved.face?;
    let font = FontRef::new(bytes).ok()?;
    let gid = font.charmap().map(ch)?;
    let advance = font
        .glyph_metrics(Size::unscaled(), LocationRef::default())
        .advance_width(gid);
    Some((bytes, gid.to_u32(), f64::from(advance.unwrap_or(0.0))))
}
