use std::io::Cursor;

use crate::docs::model::v1::{
    ColorScheme, DashStyle, FillStyle, FontCollection, FontScheme, FormatScheme, LineStyle, Rgba,
    SchemeColor, ScriptFont, StyleColor, SystemColor, ThemeFontEntry,
};
use quick_xml::events::{BytesStart, Event};
use quick_xml::{Reader, Writer};

use crate::docs::import::config::ImportConfig;
use crate::docs::import::error::ImportError;
use crate::docs::import::properties::{attribute_value, parse_rgb};
use crate::docs::import::report::Reporter;

#[derive(Default)]
pub(crate) struct ParsedTheme {
    pub font_scheme: Option<FontScheme>,
    pub color_scheme: Option<ColorScheme>,
    pub format_scheme_xml: Option<String>,
    pub format_scheme: Option<FormatScheme>,
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum Descend {
    Yes,
    No,
}

#[derive(Clone, Copy)]
enum FontSlot {
    Major,
    Minor,
}

#[derive(Clone, Copy)]
enum ClrSlot {
    Dark1,
    Light1,
    Dark2,
    Light2,
    Accent1,
    Accent2,
    Accent3,
    Accent4,
    Accent5,
    Accent6,
    Hyperlink,
    FollowedHyperlink,
}

#[derive(Default)]
struct Parser {
    in_font_scheme: bool,
    font_slot: Option<FontSlot>,
    font_scheme: FontScheme,
    found_font: bool,
    in_clr_scheme: bool,
    clr_slot: Option<ClrSlot>,
    color_scheme: ColorScheme,
    found_clr: bool,
    capture: Option<Writer<Cursor<Vec<u8>>>>,
    capture_depth: u32,
    format_scheme_xml: Option<String>,
    skip_depth: u32,
}

pub(crate) fn parse(
    xml: &[u8],
    reporter: &mut Reporter,
    config: ImportConfig,
) -> Result<ParsedTheme, ImportError> {
    let mut reader = Reader::from_reader(xml);
    let mut buffer = Vec::new();
    let mut parser = Parser::default();
    let mut elements = 0_u64;
    let mut depth = 0_u64;

    loop {
        let event = reader
            .read_event_into(&mut buffer)
            .map_err(|_| ImportError::MalformedXml)?;
        match &event {
            Event::Eof => break,
            Event::DocType(_) => return Err(ImportError::MalformedXml),
            Event::Start(element) => {
                depth += 1;
                if depth > config.max_depth {
                    return Err(ImportError::LimitExceeded { limit: "xml_depth" });
                }
                bump(&mut elements, config.max_elements)?;
                if parser.capture.is_some() {
                    parser.write_capture(&event)?;
                    parser.capture_depth += 1;
                } else if parser.skip_depth > 0 {
                    parser.skip_depth += 1;
                } else if element.local_name().as_ref() == b"fmtScheme" {
                    parser.begin_capture(&event)?;
                } else if parser.on_start(element, false, reporter) == Descend::No {
                    parser.skip_depth = 1;
                }
            }
            Event::Empty(element) => {
                bump(&mut elements, config.max_elements)?;
                if parser.capture.is_some() {
                    parser.write_capture(&event)?;
                } else if parser.skip_depth > 0 {
                } else if element.local_name().as_ref() == b"fmtScheme" {
                    parser.begin_capture(&event)?;
                    parser.finish_capture();
                } else {
                    parser.on_start(element, true, reporter);
                }
            }
            Event::End(element) => {
                if parser.capture.is_some() {
                    parser.write_capture(&event)?;
                    parser.capture_depth = parser.capture_depth.saturating_sub(1);
                    if parser.capture_depth == 0 {
                        parser.finish_capture();
                    }
                } else if parser.skip_depth > 0 {
                    parser.skip_depth -= 1;
                } else {
                    parser.on_end(element.local_name().as_ref());
                }
                depth = depth.saturating_sub(1);
            }
            _ => {
                if parser.capture.is_some() {
                    parser.write_capture(&event)?;
                }
            }
        }
        buffer.clear();
    }
    Ok(parser.into_parsed(&config))
}

impl Parser {
    fn on_start(
        &mut self,
        element: &BytesStart<'_>,
        self_closing: bool,
        reporter: &mut Reporter,
    ) -> Descend {
        let local = element.local_name();
        let local = local.as_ref();
        match local {
            b"theme" => {
                report_dropped_name(element, b"theme", reporter);
                Descend::Yes
            }
            b"themeElements" => Descend::Yes,
            b"fontScheme" => {
                self.in_font_scheme = true;
                self.found_font = true;
                report_dropped_name(element, b"fontScheme", reporter);
                Descend::Yes
            }
            b"clrScheme" => {
                self.in_clr_scheme = true;
                self.found_clr = true;
                self.color_scheme.name = attribute_value(element, b"name")
                    .filter(|value| value.len() <= 255)
                    .unwrap_or_default();
                Descend::Yes
            }
            b"majorFont" if self.in_font_scheme => {
                self.font_slot = Some(FontSlot::Major);
                Descend::Yes
            }
            b"minorFont" if self.in_font_scheme => {
                self.font_slot = Some(FontSlot::Minor);
                Descend::Yes
            }
            b"latin" | b"ea" | b"cs" if self.in_font_scheme => {
                match self.font_slot {
                    Some(slot) => {
                        let entry = theme_entry(element);
                        let collection = collection_mut(&mut self.font_scheme, slot);
                        match local {
                            b"latin" => collection.latin = entry,
                            b"ea" => collection.ea = entry,
                            _ => collection.cs = entry,
                        }
                    }
                    None => reporter.report(local),
                }
                Descend::Yes
            }
            b"font" if self.in_font_scheme => {
                match (self.font_slot, script_font(element)) {
                    (Some(slot), Some(font)) => collection_mut(&mut self.font_scheme, slot)
                        .script_overrides
                        .push(font),
                    _ => reporter.report(local),
                }
                Descend::Yes
            }
            b"srgbClr" | b"sysClr" if self.in_clr_scheme && self.clr_slot.is_some() => {
                if let Some(slot) = self.clr_slot {
                    *clr_slot_mut(&mut self.color_scheme, slot) = scheme_color(local, element);
                }
                Descend::Yes
            }
            _ if self.in_clr_scheme => match clr_slot_from(local) {
                Some(slot) => {
                    self.clr_slot = Some(slot);
                    Descend::Yes
                }
                None => {
                    reporter.report(local);
                    Descend::No
                }
            },
            _ if self.in_font_scheme => {
                reporter.report(local);
                Descend::No
            }
            _ => {
                reporter.report_element(local, element, self_closing);
                Descend::No
            }
        }
    }

    fn on_end(&mut self, local: &[u8]) {
        match local {
            b"majorFont" | b"minorFont" => self.font_slot = None,
            b"fontScheme" => self.in_font_scheme = false,
            b"clrScheme" => {
                self.in_clr_scheme = false;
                self.clr_slot = None;
            }
            _ if self.in_clr_scheme && clr_slot_from(local).is_some() => self.clr_slot = None,
            _ => {}
        }
    }

    fn begin_capture(&mut self, event: &Event<'_>) -> Result<(), ImportError> {
        let mut writer = Writer::new(Cursor::new(Vec::new()));
        writer
            .write_event(event.borrow())
            .map_err(|_| ImportError::MalformedXml)?;
        self.capture = Some(writer);
        self.capture_depth = 1;
        Ok(())
    }

    fn write_capture(&mut self, event: &Event<'_>) -> Result<(), ImportError> {
        if let Some(writer) = self.capture.as_mut() {
            writer
                .write_event(event.borrow())
                .map_err(|_| ImportError::MalformedXml)?;
        }
        Ok(())
    }

    fn finish_capture(&mut self) {
        if let Some(writer) = self.capture.take()
            && let Ok(text) = String::from_utf8(writer.into_inner().into_inner())
        {
            self.format_scheme_xml = Some(text);
        }
        self.capture_depth = 0;
    }

    fn into_parsed(self, config: &ImportConfig) -> ParsedTheme {
        ParsedTheme {
            font_scheme: self.found_font.then_some(self.font_scheme),
            color_scheme: self.found_clr.then_some(self.color_scheme),
            format_scheme: self
                .format_scheme_xml
                .as_deref()
                .and_then(|xml| parse_format_scheme(xml, config)),
            format_scheme_xml: self.format_scheme_xml,
        }
    }
}

fn report_dropped_name(element: &BytesStart<'_>, local: &[u8], reporter: &mut Reporter) {
    if attribute_value(element, b"name").is_some_and(|value| !value.is_empty()) {
        reporter.report_attribute(local, b"name");
    }
}

fn script_font(element: &BytesStart<'_>) -> Option<ScriptFont> {
    let script = attribute_value(element, b"script")?;
    let typeface = attribute_value(element, b"typeface")?;
    (!script.is_empty() && script.len() <= 32 && typeface.len() <= 255)
        .then_some(ScriptFont { script, typeface })
}

fn scheme_color(local: &[u8], element: &BytesStart<'_>) -> SchemeColor {
    if local == b"srgbClr" {
        let rgb = attribute_value(element, b"val")
            .as_deref()
            .and_then(parse_rgb)
            .unwrap_or_default();
        SchemeColor::Srgb(rgb)
    } else {
        SchemeColor::System(SystemColor {
            value: attribute_value(element, b"val")
                .filter(|value| !value.is_empty() && value.len() <= 32)
                .unwrap_or_default(),
            last_color: attribute_value(element, b"lastClr")
                .as_deref()
                .and_then(parse_rgb),
        })
    }
}

fn clr_slot_from(local: &[u8]) -> Option<ClrSlot> {
    Some(match local {
        b"dk1" => ClrSlot::Dark1,
        b"lt1" => ClrSlot::Light1,
        b"dk2" => ClrSlot::Dark2,
        b"lt2" => ClrSlot::Light2,
        b"accent1" => ClrSlot::Accent1,
        b"accent2" => ClrSlot::Accent2,
        b"accent3" => ClrSlot::Accent3,
        b"accent4" => ClrSlot::Accent4,
        b"accent5" => ClrSlot::Accent5,
        b"accent6" => ClrSlot::Accent6,
        b"hlink" => ClrSlot::Hyperlink,
        b"folHlink" => ClrSlot::FollowedHyperlink,
        _ => return None,
    })
}

fn clr_slot_mut(scheme: &mut ColorScheme, slot: ClrSlot) -> &mut SchemeColor {
    match slot {
        ClrSlot::Dark1 => &mut scheme.dark1,
        ClrSlot::Light1 => &mut scheme.light1,
        ClrSlot::Dark2 => &mut scheme.dark2,
        ClrSlot::Light2 => &mut scheme.light2,
        ClrSlot::Accent1 => &mut scheme.accent1,
        ClrSlot::Accent2 => &mut scheme.accent2,
        ClrSlot::Accent3 => &mut scheme.accent3,
        ClrSlot::Accent4 => &mut scheme.accent4,
        ClrSlot::Accent5 => &mut scheme.accent5,
        ClrSlot::Accent6 => &mut scheme.accent6,
        ClrSlot::Hyperlink => &mut scheme.hyperlink,
        ClrSlot::FollowedHyperlink => &mut scheme.followed_hyperlink,
    }
}

fn collection_mut(scheme: &mut FontScheme, slot: FontSlot) -> &mut FontCollection {
    match slot {
        FontSlot::Major => &mut scheme.major,
        FontSlot::Minor => &mut scheme.minor,
    }
}

fn theme_entry(element: &BytesStart<'_>) -> ThemeFontEntry {
    ThemeFontEntry {
        typeface: attribute_value(element, b"typeface")
            .filter(|value| value.len() <= 255)
            .unwrap_or_default(),
        panose: bounded(element, b"panose"),
        pitch_family: bounded(element, b"pitchFamily"),
        charset: bounded(element, b"charset"),
    }
}

fn bounded(element: &BytesStart<'_>, name: &[u8]) -> Option<String> {
    attribute_value(element, name).filter(|value| !value.is_empty() && value.len() <= 255)
}

fn bump(elements: &mut u64, max: u64) -> Result<(), ImportError> {
    *elements += 1;
    if *elements > max {
        return Err(ImportError::LimitExceeded {
            limit: "xml_elements",
        });
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum StyleList {
    Fill,
    Line,
}

#[derive(Default)]
struct StyleEntry {
    color: Option<StyleColor>,
    solid_fill: bool,
    width_emu: i64,
    dash: Option<DashStyle>,
}

fn is_fill_kind(local: &[u8]) -> bool {
    matches!(
        local,
        b"solidFill" | b"gradFill" | b"blipFill" | b"pattFill" | b"noFill" | b"grpFill"
    )
}

pub(crate) fn parse_format_scheme(xml: &str, config: &ImportConfig) -> Option<FormatScheme> {
    let mut reader = Reader::from_str(xml);
    let mut list: Option<StyleList> = None;
    let mut entry: Option<StyleEntry> = None;
    let mut fill_styles: Vec<Option<FillStyle>> = Vec::new();
    let mut line_styles: Vec<Option<LineStyle>> = Vec::new();
    let mut elements = 0_u64;

    loop {
        let event = reader.read_event().ok()?;
        let (element, empty) = match &event {
            Event::Eof => break,
            Event::Start(element) => (Some(element), false),
            Event::Empty(element) => (Some(element), true),
            Event::End(element) => {
                let local = element.local_name();
                match local.as_ref() {
                    b"fillStyleLst" | b"lnStyleLst" | b"effectStyleLst" | b"bgFillStyleLst" => {
                        list = None;
                        entry = None;
                    }
                    other => {
                        if let (Some(kind), Some(open)) = (list, entry.take()) {
                            let closes = match kind {
                                StyleList::Fill => is_fill_kind(other),
                                StyleList::Line => other == b"ln",
                            };
                            if closes {
                                push_entry(kind, open, &mut fill_styles, &mut line_styles);
                            } else {
                                entry = Some(open);
                            }
                        }
                    }
                }
                continue;
            }
            _ => continue,
        };
        let Some(element) = element else { continue };
        elements += 1;
        if elements > config.max_elements {
            return None;
        }
        let local = element.local_name();
        match local.as_ref() {
            b"fillStyleLst" => {
                list = Some(StyleList::Fill);
                entry = None;
            }
            b"lnStyleLst" => {
                list = Some(StyleList::Line);
                entry = None;
            }
            b"effectStyleLst" | b"bgFillStyleLst" => {
                list = None;
                entry = None;
            }
            b"schemeClr" | b"srgbClr" => {
                if let Some(open) = entry.as_mut()
                    && open.color.is_none()
                {
                    open.color = style_color(element, local.as_ref());
                }
            }
            b"prstDash" => {
                if let Some(open) = entry.as_mut() {
                    open.dash = attribute_value(element, b"val")
                        .as_deref()
                        .and_then(crate::docs::import::body::parse_dash_style);
                }
            }
            other => {
                let Some(kind) = list else { continue };
                let begins = match kind {
                    StyleList::Fill => is_fill_kind(other),
                    StyleList::Line => other == b"ln",
                };
                if !begins {
                    continue;
                }
                if let Some(previous) = entry.take() {
                    push_entry(kind, previous, &mut fill_styles, &mut line_styles);
                }
                let mut open = StyleEntry {
                    solid_fill: other == b"solidFill",
                    ..StyleEntry::default()
                };
                if kind == StyleList::Line {
                    open.width_emu = attribute_value(element, b"w")
                        .as_deref()
                        .and_then(|value| value.parse::<i64>().ok())
                        .unwrap_or(0);
                }
                if empty {
                    push_entry(kind, open, &mut fill_styles, &mut line_styles);
                } else {
                    entry = Some(open);
                }
            }
        }
    }

    (!fill_styles.is_empty() || !line_styles.is_empty()).then_some(FormatScheme {
        fill_styles,
        line_styles,
    })
}

fn style_color(element: &BytesStart<'_>, local: &[u8]) -> Option<StyleColor> {
    let value = attribute_value(element, b"val")?;
    if local == b"schemeClr" {
        return (value == "phClr").then_some(StyleColor::Placeholder);
    }
    let rgb = parse_rgb(&value)?;
    Some(StyleColor::Fixed(Rgba {
        r: rgb.r,
        g: rgb.g,
        b: rgb.b,
        a: 255,
    }))
}

fn push_entry(
    kind: StyleList,
    entry: StyleEntry,
    fill_styles: &mut Vec<Option<FillStyle>>,
    line_styles: &mut Vec<Option<LineStyle>>,
) {
    match kind {
        StyleList::Fill => {
            let modeled = entry
                .solid_fill
                .then_some(entry.color)
                .flatten()
                .map(|color| FillStyle { color });
            fill_styles.push(modeled);
        }
        StyleList::Line => {
            let modeled = entry.color.map(|color| LineStyle {
                width_emu: entry.width_emu,
                color,
                dash: entry.dash,
            });
            line_styles.push(modeled);
        }
    }
}
