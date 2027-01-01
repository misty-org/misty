use crate::docs::model::v1::{
    Alignment, BorderEdge, BreakKind, Color, DropCapFrame, DropCapMode, EmphasisMark, FontName,
    FontRef, FrameHorizontalAlignment, FrameHorizontalAnchor, FrameVerticalAlignment,
    FrameVerticalAnchor, FrameWrap, HighlightColor, Indentation, Language, LineRule,
    MAX_SYMBOL_FONT_LEN, ParagraphProperties, RgbColor, RunFontHint, RunProperties, Shading,
    Spacing, StyleKind, TableWidth, ThemeColor, ThemeColorRef, ThemeFont, ThemeFontRef,
    UnderlineStyle, VerticalAlignment, VerticalTextAlignment, WidthType,
};
use crate::docs::model::v1::{TabAlignment, TabLeader, TabStop};
use quick_xml::events::BytesStart;

pub(crate) const MAX_TAB_STOPS: usize = 128;

const MAX_TAB_POS_TWIPS: i32 = 31_680;

pub(crate) fn tab_alignment_from(value: Option<&str>) -> Option<TabAlignment> {
    Some(match value? {
        "start" | "left" => TabAlignment::Start,
        "center" => TabAlignment::Center,
        "end" | "right" => TabAlignment::End,
        "decimal" => TabAlignment::Decimal,
        "bar" => TabAlignment::Bar,
        "clear" => TabAlignment::Clear,
        "num" => TabAlignment::Start,
        _ => return None,
    })
}

pub(crate) fn tab_stop_from(element: &BytesStart<'_>) -> Option<TabStop> {
    let alignment = tab_alignment_from(attribute_value(element, b"val").as_deref())?;
    let position_twips = attribute_value(element, b"pos")
        .and_then(|value| value.parse::<i32>().ok())
        .filter(|pos| (-MAX_TAB_POS_TWIPS..=MAX_TAB_POS_TWIPS).contains(pos))?;
    let leader = match attribute_value(element, b"leader").as_deref() {
        Some("dot") => Some(TabLeader::Dot),
        Some("hyphen") => Some(TabLeader::Hyphen),
        Some("underscore") => Some(TabLeader::Underscore),
        Some("middleDot") => Some(TabLeader::MiddleDot),
        Some("heavy") => Some(TabLeader::Heavy),
        _ => None,
    };
    Some(TabStop {
        position_twips,
        alignment,
        leader,
    })
}

pub(crate) fn apply_run_property(
    properties: &mut RunProperties,
    local: &[u8],
    element: &BytesStart<'_>,
) -> bool {
    let value = attribute_value(element, b"val");
    match local {
        b"b" => properties.bold = Some(is_true(value.as_deref())),
        b"bCs" => properties.bold_complex = Some(is_true(value.as_deref())),
        b"i" => properties.italic = Some(is_true(value.as_deref())),
        b"iCs" => properties.italic_complex = Some(is_true(value.as_deref())),
        b"u" => {
            let val = value.as_deref();
            properties.underline = Some(val != Some("none"));
            properties.underline_style = val
                .filter(|v| *v != "none")
                .and_then(underline_style_from)
                .filter(|style| *style != UnderlineStyle::Single);
            properties.underline_color = attribute_value(element, b"color")
                .as_deref()
                .and_then(parse_rgb);
        }
        b"ligatures" => {
            let Some(mode) = value
                .as_deref()
                .and_then(crate::docs::model::v1::Ligatures::from_ooxml_token)
            else {
                return false;
            };
            properties.ligatures = Some(mode);
        }
        b"strike" => properties.strike = Some(is_true(value.as_deref())),
        b"sz" => {
            match value
                .as_deref()
                .and_then(|value| value.parse::<u32>().ok())
                .filter(|size| (1..=65_534).contains(size))
            {
                Some(size) => properties.size_half_points = Some(size),
                None => return false,
            }
        }
        b"szCs" => {
            match value
                .as_deref()
                .and_then(|value| value.parse::<u32>().ok())
                .filter(|size| (1..=65_534).contains(size))
            {
                Some(size) => properties.size_complex_half_points = Some(size),
                None => return false,
            }
        }
        b"color" => {
            if let Some(slot) = attribute_value(element, b"themeColor")
                .as_deref()
                .and_then(theme_color_ref)
            {
                properties.color = Some(Color::Theme(ThemeColor {
                    slot,
                    theme_tint: attribute_value(element, b"themeTint")
                        .as_deref()
                        .and_then(parse_hex_byte),
                    theme_shade: attribute_value(element, b"themeShade")
                        .as_deref()
                        .and_then(parse_hex_byte),
                }));
            } else {
                match value.as_deref() {
                    Some("auto") => properties.color = Some(Color::Auto),
                    other => match other.and_then(parse_rgb) {
                        Some(rgb) => properties.color = Some(Color::Rgb(rgb)),
                        None => return false,
                    },
                }
            }
        }
        b"caps" => properties.all_caps = Some(is_true(value.as_deref())),
        b"smallCaps" => properties.small_caps = Some(is_true(value.as_deref())),
        b"vanish" => properties.hidden = Some(is_true(value.as_deref())),
        b"webHidden" => properties.web_hidden = Some(is_true(value.as_deref())),
        b"noProof" => properties.no_proof = Some(is_true(value.as_deref())),
        b"dstrike" => properties.double_strike = Some(is_true(value.as_deref())),
        b"outline" => properties.outline = Some(is_true(value.as_deref())),
        b"shadow" => properties.shadow = Some(is_true(value.as_deref())),
        b"emboss" => properties.emboss = Some(is_true(value.as_deref())),
        b"imprint" => properties.imprint = Some(is_true(value.as_deref())),
        b"rtl" => properties.rtl = Some(is_true(value.as_deref())),
        b"snapToGrid" => properties.snap_to_grid = Some(is_true(value.as_deref())),
        b"specVanish" => properties.spec_vanish = Some(is_true(value.as_deref())),
        b"rFonts" => {
            let ascii = font_slot(element, b"ascii", &[b"asciiTheme"]);
            let h_ansi = font_slot(element, b"hAnsi", &[b"hAnsiTheme"]);
            let cs = font_slot(element, b"cs", &[b"cstheme", b"csTheme"]);
            let east_asia = font_slot(element, b"eastAsia", &[b"eastAsiaTheme"]);
            let hint = attribute_value(element, b"hint")
                .as_deref()
                .and_then(run_font_hint);
            if ascii.is_none()
                && h_ansi.is_none()
                && cs.is_none()
                && east_asia.is_none()
                && hint.is_none()
            {
                return false;
            }
            if ascii.is_some() {
                properties.font_ref = ascii;
            }
            if h_ansi.is_some() {
                properties.font_ref_h_ansi = h_ansi;
            }
            if cs.is_some() {
                properties.font_ref_cs = cs;
            }
            if east_asia.is_some() {
                properties.font_ref_east_asia = east_asia;
            }
            if hint.is_some() {
                properties.font_hint = hint;
            }
        }
        b"vertAlign" => match value.as_deref().and_then(vertical_alignment_from) {
            Some(alignment) => properties.vertical_alignment = Some(alignment),
            None => return false,
        },
        b"highlight" => match value.as_deref().and_then(highlight_from) {
            Some(highlight) => properties.highlight = Some(highlight),
            None => return false,
        },
        b"em" => match value.as_deref().and_then(emphasis_from) {
            Some(emphasis) => properties.emphasis = Some(emphasis),
            None => return false,
        },
        b"spacing" => match value.as_deref().and_then(|v| v.parse::<i32>().ok()) {
            Some(v) if (-31_680..=31_680).contains(&v) => {
                properties.character_spacing_twips = Some(v)
            }
            _ => return false,
        },
        b"w" => match value.as_deref().and_then(|v| v.parse::<u16>().ok()) {
            Some(v) if (1..=600).contains(&v) => properties.character_scale_percent = Some(v),
            _ => return false,
        },
        b"kern" => match value.as_deref().and_then(|v| v.parse::<u32>().ok()) {
            Some(v) if v <= 65_534 => properties.kerning_half_points = Some(v),
            _ => return false,
        },
        b"position" => match value.as_deref().and_then(|v| v.parse::<i32>().ok()) {
            Some(v) if (-31_680..=31_680).contains(&v) => properties.position_half_points = Some(v),
            _ => return false,
        },
        b"lang" => {
            let tag = |name: &[u8]| {
                attribute_value(element, name).filter(|v| !v.is_empty() && v.len() <= 85)
            };
            let language = Language {
                value: tag(b"val"),
                east_asia: tag(b"eastAsia"),
                bidi: tag(b"bidi"),
            };
            if language.is_empty() {
                return false;
            }
            properties.language = Some(language);
        }
        _ => return false,
    }
    true
}

fn font_slot(element: &BytesStart<'_>, named: &[u8], themes: &[&[u8]]) -> Option<FontRef> {
    for theme in themes {
        if let Some(value) = attribute_value(element, theme)
            && let Some(slot) = theme_font_ref(&value)
        {
            return Some(FontRef::Theme(ThemeFont { slot }));
        }
    }
    attribute_value(element, named)
        .filter(|name| !name.is_empty() && name.len() <= 255)
        .map(|name| FontRef::Named(FontName { name }))
}

fn theme_font_ref(value: &str) -> Option<ThemeFontRef> {
    Some(match value {
        "majorAscii" => ThemeFontRef::MajorAscii,
        "majorHAnsi" => ThemeFontRef::MajorHAnsi,
        "majorEastAsia" => ThemeFontRef::MajorEastAsia,
        "majorBidi" => ThemeFontRef::MajorBidi,
        "minorAscii" => ThemeFontRef::MinorAscii,
        "minorHAnsi" => ThemeFontRef::MinorHAnsi,
        "minorEastAsia" => ThemeFontRef::MinorEastAsia,
        "minorBidi" => ThemeFontRef::MinorBidi,
        _ => return None,
    })
}

fn run_font_hint(value: &str) -> Option<RunFontHint> {
    Some(match value {
        "default" => RunFontHint::Default,
        "eastAsia" => RunFontHint::EastAsia,
        "cs" => RunFontHint::Cs,
        _ => return None,
    })
}

fn vertical_alignment_from(value: &str) -> Option<VerticalAlignment> {
    match value {
        "baseline" => Some(VerticalAlignment::Baseline),
        "superscript" => Some(VerticalAlignment::Superscript),
        "subscript" => Some(VerticalAlignment::Subscript),
        _ => None,
    }
}

fn highlight_from(value: &str) -> Option<HighlightColor> {
    Some(match value {
        "none" => HighlightColor::None,
        "black" => HighlightColor::Black,
        "blue" => HighlightColor::Blue,
        "cyan" => HighlightColor::Cyan,
        "darkBlue" => HighlightColor::DarkBlue,
        "darkCyan" => HighlightColor::DarkCyan,
        "darkGray" => HighlightColor::DarkGray,
        "darkGreen" => HighlightColor::DarkGreen,
        "darkMagenta" => HighlightColor::DarkMagenta,
        "darkRed" => HighlightColor::DarkRed,
        "darkYellow" => HighlightColor::DarkYellow,
        "green" => HighlightColor::Green,
        "lightGray" => HighlightColor::LightGray,
        "magenta" => HighlightColor::Magenta,
        "red" => HighlightColor::Red,
        "white" => HighlightColor::White,
        "yellow" => HighlightColor::Yellow,
        _ => return None,
    })
}

fn emphasis_from(value: &str) -> Option<EmphasisMark> {
    match value {
        "none" => Some(EmphasisMark::None),
        "dot" => Some(EmphasisMark::Dot),
        "comma" => Some(EmphasisMark::Comma),
        "circle" => Some(EmphasisMark::Circle),
        "underDot" => Some(EmphasisMark::UnderDot),
        _ => None,
    }
}

fn underline_style_from(value: &str) -> Option<UnderlineStyle> {
    Some(match value {
        "single" => UnderlineStyle::Single,
        "double" => UnderlineStyle::Double,
        "thick" => UnderlineStyle::Thick,
        "dotted" | "dottedHeavy" => UnderlineStyle::Dotted,
        "dash" | "dashedHeavy" | "dashLong" | "dashLongHeavy" => UnderlineStyle::Dashed,
        "dotDash" | "dashDotHeavy" | "dotDotDash" | "dashDotDotHeavy" => UnderlineStyle::DotDash,
        "wave" | "wavyHeavy" | "wavyDouble" => UnderlineStyle::Wavy,
        "words" => UnderlineStyle::Words,
        _ => return None,
    })
}

pub(crate) fn apply_paragraph_property(
    properties: &mut ParagraphProperties,
    local: &[u8],
    element: &BytesStart<'_>,
) -> bool {
    match local {
        b"jc" => {
            let raw = attribute_value(element, b"val");
            match raw.as_deref().and_then(alignment_from) {
                Some(alignment) => properties.alignment = Some(alignment),
                None => return false,
            }
            if is_distributed_alignment(raw.as_deref()) {
                return false;
            }
        }
        b"ind" => {
            let indentation = Indentation {
                start_twips: indent_attr(element, &[b"start", b"left"]),
                end_twips: indent_attr(element, &[b"end", b"right"]),
                first_line_twips: indent_attr(element, &[b"firstLine"]),
                hanging_twips: indent_attr(element, &[b"hanging"]),
            };
            if indentation == Indentation::default() {
                return carries_no_attributes(element);
            }
            properties.indentation = Some(indentation);
        }
        b"spacing" => {
            let (line_percent, line_rule, line_twips) = spacing_line(element);
            let spacing = Spacing {
                before_twips: spacing_twips(element, b"before"),
                after_twips: spacing_twips(element, b"after"),
                line_percent,
                line_rule,
                line_twips,
                before_auto: spacing_auto(element, b"beforeAutospacing"),
                after_auto: spacing_auto(element, b"afterAutospacing"),
            };
            if spacing == Spacing::default() {
                return carries_no_attributes(element);
            }
            properties.spacing = Some(spacing);
        }
        b"framePr" => match drop_cap_frame(element) {
            Some(frame) => properties.drop_cap_frame = Some(frame),
            None => return false,
        },
        b"keepNext" => {
            properties.keep_next = Some(is_true(attribute_value(element, b"val").as_deref()))
        }
        b"keepLines" => {
            properties.keep_lines = Some(is_true(attribute_value(element, b"val").as_deref()))
        }
        b"pageBreakBefore" => {
            properties.page_break_before =
                Some(is_true(attribute_value(element, b"val").as_deref()))
        }
        b"widowControl" => {
            properties.widow_control = Some(is_true(attribute_value(element, b"val").as_deref()))
        }
        b"contextualSpacing" => {
            properties.contextual_spacing =
                Some(is_true(attribute_value(element, b"val").as_deref()))
        }
        b"suppressLineNumbers" => {
            properties.suppress_line_numbers =
                Some(is_true(attribute_value(element, b"val").as_deref()))
        }
        b"bidi" => properties.bidi = Some(is_true(attribute_value(element, b"val").as_deref())),
        b"wordWrap" => {
            properties.word_wrap = Some(is_true(attribute_value(element, b"val").as_deref()))
        }
        b"kinsoku" => {
            properties.kinsoku = Some(is_true(attribute_value(element, b"val").as_deref()))
        }
        b"snapToGrid" => {
            properties.snap_to_grid = Some(is_true(attribute_value(element, b"val").as_deref()))
        }
        b"mirrorIndents" => {
            properties.mirror_indents = Some(is_true(attribute_value(element, b"val").as_deref()))
        }
        b"adjustRightInd" => {
            properties.adjust_right_ind = Some(is_true(attribute_value(element, b"val").as_deref()))
        }
        b"suppressAutoHyphens" => {
            properties.suppress_auto_hyphens =
                Some(is_true(attribute_value(element, b"val").as_deref()))
        }
        b"overflowPunct" => {
            properties.overflow_punct = Some(is_true(attribute_value(element, b"val").as_deref()))
        }
        b"topLinePunct" => {
            properties.top_line_punct = Some(is_true(attribute_value(element, b"val").as_deref()))
        }
        b"autoSpaceDE" => {
            properties.auto_space_de = Some(is_true(attribute_value(element, b"val").as_deref()))
        }
        b"autoSpaceDN" => {
            properties.auto_space_dn = Some(is_true(attribute_value(element, b"val").as_deref()))
        }
        b"textAlignment" => match attribute_value(element, b"val").as_deref() {
            Some("auto") => properties.text_alignment = Some(VerticalTextAlignment::Auto),
            Some("baseline") => properties.text_alignment = Some(VerticalTextAlignment::Baseline),
            Some("bottom") => properties.text_alignment = Some(VerticalTextAlignment::Bottom),
            Some("center") => properties.text_alignment = Some(VerticalTextAlignment::Center),
            Some("top") => properties.text_alignment = Some(VerticalTextAlignment::Top),
            _ => return false,
        },
        b"outlineLvl" => {
            match attribute_value(element, b"val")
                .and_then(|value| value.parse::<u8>().ok())
                .filter(|level| *level <= 9)
            {
                Some(level) => properties.outline_level = Some(level),
                None => return false,
            }
        }
        b"collapsed" => {
            properties.collapsed = Some(is_true(attribute_value(element, b"val").as_deref()))
        }
        _ => return false,
    }
    true
}

fn drop_cap_frame(element: &BytesStart<'_>) -> Option<DropCapFrame> {
    let mode = match attribute_value(element, b"dropCap").as_deref()? {
        "drop" => DropCapMode::Drop,
        "margin" => DropCapMode::Margin,
        _ => return None,
    };
    let lines = match attribute_value(element, b"lines") {
        Some(value) => value.parse::<u8>().ok().filter(|lines| *lines > 0)?,
        None => 1,
    };
    let wrap = match attribute_value(element, b"wrap").as_deref() {
        Some("around") => Some(FrameWrap::Around),
        Some("notBeside") => Some(FrameWrap::NotBeside),
        Some("auto") => Some(FrameWrap::Auto),
        Some("none") => Some(FrameWrap::None),
        Some(_) => return None,
        None => None,
    };
    let horizontal_anchor = match attribute_value(element, b"hAnchor").as_deref() {
        Some("margin") => Some(FrameHorizontalAnchor::Margin),
        Some("page") => Some(FrameHorizontalAnchor::Page),
        Some("text") => Some(FrameHorizontalAnchor::Text),
        Some(_) => return None,
        None => None,
    };
    let vertical_anchor = match attribute_value(element, b"vAnchor").as_deref() {
        Some("margin") => Some(FrameVerticalAnchor::Margin),
        Some("page") => Some(FrameVerticalAnchor::Page),
        Some("text") => Some(FrameVerticalAnchor::Text),
        Some(_) => return None,
        None => None,
    };
    let horizontal_alignment = match attribute_value(element, b"xAlign").as_deref() {
        Some("center") => Some(FrameHorizontalAlignment::Center),
        Some("inside") => Some(FrameHorizontalAlignment::Inside),
        Some("left") => Some(FrameHorizontalAlignment::Left),
        Some("outside") => Some(FrameHorizontalAlignment::Outside),
        Some("right") => Some(FrameHorizontalAlignment::Right),
        Some(_) => return None,
        None => None,
    };
    let vertical_alignment = match attribute_value(element, b"yAlign").as_deref() {
        Some("bottom") => Some(FrameVerticalAlignment::Bottom),
        Some("center") => Some(FrameVerticalAlignment::Center),
        Some("inline") => Some(FrameVerticalAlignment::Inline),
        Some("inside") => Some(FrameVerticalAlignment::Inside),
        Some("outside") => Some(FrameVerticalAlignment::Outside),
        Some("top") => Some(FrameVerticalAlignment::Top),
        Some(_) => return None,
        None => None,
    };
    let signed_twips = |name: &[u8]| -> Option<Option<i32>> {
        match attribute_value(element, name) {
            Some(value) => value
                .parse::<i32>()
                .ok()
                .filter(|value| (-31_680..=31_680).contains(value))
                .map(Some),
            None => Some(None),
        }
    };
    let unsigned_twips = |name: &[u8]| -> Option<Option<u32>> {
        match attribute_value(element, name) {
            Some(value) => value
                .parse::<u32>()
                .ok()
                .filter(|value| *value <= 31_680)
                .map(Some),
            None => Some(None),
        }
    };
    Some(DropCapFrame {
        mode,
        lines,
        wrap,
        horizontal_anchor,
        vertical_anchor,
        horizontal_alignment,
        vertical_alignment,
        horizontal_position_twips: signed_twips(b"x")?,
        vertical_position_twips: signed_twips(b"y")?,
        horizontal_space_twips: unsigned_twips(b"hSpace")?,
        vertical_space_twips: unsigned_twips(b"vSpace")?,
    })
}

pub(crate) fn alignment_from(value: &str) -> Option<Alignment> {
    match value {
        "start" | "left" => Some(Alignment::Start),
        "end" | "right" => Some(Alignment::End),
        "center" => Some(Alignment::Center),
        "both" | "distribute" | "justify" | "thaiDistribute" => Some(Alignment::Justify),
        _ => None,
    }
}

fn is_distributed_alignment(value: Option<&str>) -> bool {
    matches!(value, Some("distribute" | "thaiDistribute"))
}

pub(crate) fn style_kind_from(value: &str) -> Option<StyleKind> {
    match value {
        "paragraph" => Some(StyleKind::Paragraph),
        "character" => Some(StyleKind::Character),
        "table" => Some(StyleKind::Table),
        "numbering" => Some(StyleKind::Numbering),
        _ => None,
    }
}

pub(crate) fn break_kind(element: &BytesStart<'_>) -> BreakKind {
    match attribute_value(element, b"type").as_deref() {
        Some("page") => BreakKind::Page,
        Some("column") => BreakKind::Column,
        _ => BreakKind::Line,
    }
}

pub(crate) fn symbol_glyph(element: &BytesStart<'_>) -> Option<(String, u32)> {
    let font = attribute_value(element, b"font")?;
    if font.is_empty() || font.len() > MAX_SYMBOL_FONT_LEN {
        return None;
    }
    let raw = attribute_value(element, b"char")?;
    let char = u32::from_str_radix(raw.trim_start_matches("0x"), 16).ok()?;
    Some((font, char))
}

pub(crate) fn parse_table_width(element: &BytesStart<'_>) -> Option<TableWidth> {
    let width_type = match attribute_value(element, b"type").as_deref() {
        Some("dxa") | None => WidthType::Dxa,
        Some("pct") => WidthType::Pct,
        Some("auto") => WidthType::Auto,
        Some("nil") => WidthType::Nil,
        Some(_) => return None,
    };
    let raw = match width_type {
        WidthType::Dxa => twips_attr(element, b"w"),
        _ => attribute_value(element, b"w").and_then(|value| value.parse::<i32>().ok()),
    };
    let value = match width_type {
        WidthType::Dxa => raw?.clamp(0, 31_680),
        WidthType::Pct => raw?.clamp(0, 5_000),
        WidthType::Auto | WidthType::Nil => 0,
    };
    Some(TableWidth { value, width_type })
}

pub(crate) fn carries_no_attributes(element: &BytesStart<'_>) -> bool {
    element.attributes().next().is_none()
}

pub(crate) fn attribute_value(element: &BytesStart<'_>, name: &[u8]) -> Option<String> {
    for attribute in element.attributes() {
        let attribute = attribute.ok()?;
        if attribute.key.local_name().as_ref() == name {
            let raw = std::str::from_utf8(attribute.value.as_ref()).ok()?;
            return quick_xml::escape::unescape(raw)
                .ok()
                .map(|value| value.into_owned());
        }
    }
    None
}

pub(crate) fn is_true(value: Option<&str>) -> bool {
    !matches!(value, Some("0") | Some("false") | Some("off"))
}

pub(crate) fn twips_measure(raw: &str) -> Option<i32> {
    let raw = raw.trim();
    if let Ok(value) = raw.parse::<i32>() {
        return Some(value);
    }
    let (number, twips_per_unit) = [
        ("mm", 1440.0 / 25.4),
        ("cm", 1440.0 / 2.54),
        ("in", 1440.0),
        ("pt", 20.0),
        ("pc", 240.0),
        ("pi", 240.0),
    ]
    .iter()
    .find_map(|(unit, factor)| raw.strip_suffix(unit).map(|number| (number, *factor)))
    .unwrap_or((raw, 1.0));
    let digits = number.strip_prefix(['-', '+']).unwrap_or(number);
    let (whole, fraction) = digits.split_once('.').unwrap_or((digits, ""));
    let well_formed = !(whole.is_empty() && fraction.is_empty())
        && whole.bytes().all(|byte| byte.is_ascii_digit())
        && fraction.bytes().all(|byte| byte.is_ascii_digit())
        && digits.len() <= 32;
    if !well_formed {
        return None;
    }
    let value = number.parse::<f64>().ok()? * twips_per_unit;
    let rounded = value.round();
    if !rounded.is_finite() || rounded < f64::from(i32::MIN) || rounded > f64::from(i32::MAX) {
        return None;
    }
    #[allow(clippy::cast_possible_truncation)]
    Some(rounded as i32)
}

pub(crate) fn twips_attr(element: &BytesStart<'_>, name: &[u8]) -> Option<i32> {
    attribute_value(element, name).and_then(|raw| twips_measure(&raw))
}

fn indent_attr(element: &BytesStart<'_>, names: &[&[u8]]) -> Option<i32> {
    for name in names {
        if let Some(value) = twips_attr(element, name) {
            return (-31_680..=31_680).contains(&value).then_some(value);
        }
    }
    None
}

fn spacing_twips(element: &BytesStart<'_>, name: &[u8]) -> Option<i32> {
    twips_attr(element, name).filter(|value| (0..=31_680).contains(value))
}

fn spacing_line(element: &BytesStart<'_>) -> (Option<u16>, Option<LineRule>, Option<i32>) {
    let Some(line) = attribute_value(element, b"line").and_then(|raw| raw.parse::<i64>().ok())
    else {
        return (None, None, None);
    };
    match attribute_value(element, b"lineRule").as_deref() {
        None | Some("auto") => {
            let percent = line
                .checked_mul(100)
                .map(|value| value / 240)
                .and_then(|value| u16::try_from(value).ok())
                .filter(|value| (1..=10_000).contains(value));
            (percent, None, None)
        }
        Some("atLeast") => {
            let twips = i32::try_from(line)
                .ok()
                .filter(|value| (0..=31_680).contains(value));
            (None, twips.map(|_| LineRule::AtLeast), twips)
        }
        Some("exact") => {
            let twips = i32::try_from(line)
                .ok()
                .filter(|value| (0..=31_680).contains(value));
            (None, twips.map(|_| LineRule::Exact), twips)
        }
        _ => (None, None, None),
    }
}

fn spacing_auto(element: &BytesStart<'_>, name: &[u8]) -> Option<bool> {
    attribute_value(element, name).map(|value| is_true(Some(value.as_str())))
}

pub(crate) fn parse_rgb(value: &str) -> Option<RgbColor> {
    if value.len() != 6 || !value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let channel = |range: std::ops::Range<usize>| u8::from_str_radix(&value[range], 16).ok();
    Some(RgbColor {
        r: channel(0..2)?,
        g: channel(2..4)?,
        b: channel(4..6)?,
    })
}

pub(crate) fn theme_color_ref(value: &str) -> Option<ThemeColorRef> {
    Some(match value {
        "dark1" | "text1" => ThemeColorRef::Dark1,
        "light1" | "background1" => ThemeColorRef::Light1,
        "dark2" | "text2" => ThemeColorRef::Dark2,
        "light2" | "background2" => ThemeColorRef::Light2,
        "accent1" => ThemeColorRef::Accent1,
        "accent2" => ThemeColorRef::Accent2,
        "accent3" => ThemeColorRef::Accent3,
        "accent4" => ThemeColorRef::Accent4,
        "accent5" => ThemeColorRef::Accent5,
        "accent6" => ThemeColorRef::Accent6,
        "hyperlink" => ThemeColorRef::Hyperlink,
        "followedHyperlink" => ThemeColorRef::FollowedHyperlink,
        _ => return None,
    })
}

pub(crate) fn parse_hex_byte(value: &str) -> Option<u8> {
    if value.is_empty() || value.len() > 2 || !value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    u8::from_str_radix(value, 16).ok()
}

pub(crate) fn parse_shading(element: &BytesStart<'_>) -> (Shading, bool) {
    let fill = attribute_value(element, b"fill")
        .filter(|value| value != "auto")
        .and_then(|value| parse_rgb(&value));
    let theme_fill_attr = attribute_value(element, b"themeFill");
    let theme_fill = theme_fill_attr
        .as_deref()
        .and_then(theme_color_ref)
        .map(|slot| ThemeColor {
            slot,
            theme_tint: attribute_value(element, b"themeFillTint")
                .as_deref()
                .and_then(parse_hex_byte),
            theme_shade: attribute_value(element, b"themeFillShade")
                .as_deref()
                .and_then(parse_hex_byte),
        });
    let pattern_modeled = matches!(
        attribute_value(element, b"val").as_deref(),
        None | Some("clear") | Some("nil")
    );
    let theme_fill_unmapped = theme_fill.is_none()
        && theme_fill_attr
            .as_deref()
            .is_some_and(|value| value != "none");
    let degraded = !pattern_modeled || theme_fill_unmapped;
    let fill_none = fill.is_none()
        && theme_fill.is_none()
        && !theme_fill_unmapped
        && (attribute_value(element, b"fill").as_deref() == Some("auto")
            || attribute_value(element, b"val").as_deref() == Some("nil"));
    (
        Shading {
            fill,
            theme_fill,
            fill_none,
        },
        degraded,
    )
}

pub(crate) fn parse_border_edge(element: &BytesStart<'_>) -> Option<BorderEdge> {
    let style =
        attribute_value(element, b"val").filter(|value| !value.is_empty() && value.len() <= 32)?;
    let size_eighth_points = attribute_value(element, b"sz")
        .and_then(|value| value.parse::<u32>().ok())
        .map(|size| size.min(1024));
    let color = attribute_value(element, b"color")
        .filter(|value| value != "auto")
        .and_then(|value| parse_rgb(&value));
    let theme_color = attribute_value(element, b"themeColor")
        .as_deref()
        .and_then(theme_color_ref)
        .map(|slot| ThemeColor {
            slot,
            theme_tint: attribute_value(element, b"themeTint")
                .as_deref()
                .and_then(parse_hex_byte),
            theme_shade: attribute_value(element, b"themeShade")
                .as_deref()
                .and_then(parse_hex_byte),
        });
    let space_points = attribute_value(element, b"space")
        .and_then(|value| value.parse::<u32>().ok())
        .map(|space| space.min(31));
    Some(BorderEdge {
        style,
        size_eighth_points,
        color,
        theme_color,
        space_points,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn twips_measures_read_decimal_tails_and_units_and_refuse_the_rest() {
        assert_eq!(twips_measure("108"), Some(108));
        assert_eq!(twips_measure("108.0"), Some(108), "Google Docs");
        assert_eq!(twips_measure("-135.0"), Some(-135));
        assert_eq!(twips_measure("49.26666666666695"), Some(49));
        assert_eq!(
            twips_measure("230.5"),
            Some(231),
            "half rounds away from zero"
        );
        assert_eq!(twips_measure("-0.5"), Some(-1));
        assert_eq!(twips_measure("1in"), Some(1440));
        assert_eq!(twips_measure("12pt"), Some(240));
        assert_eq!(twips_measure("2.54cm"), Some(1440));
        assert_eq!(twips_measure("1pc"), Some(240));
        for refused in [
            "",
            ".",
            "-",
            "1e3",
            "inf",
            "NaN",
            "0x10",
            "12px",
            "1.2.3",
            "99999999999",
        ] {
            assert_eq!(
                twips_measure(refused),
                None,
                "{refused:?} is not a twips measure"
            );
        }
    }

    fn jc(value: &str) -> BytesStart<'static> {
        BytesStart::from_content(format!(r#"w:jc w:val="{value}""#), 4).into_owned()
    }

    fn shd(attrs: &str) -> BytesStart<'static> {
        BytesStart::from_content(format!("w:shd {attrs}"), 5).into_owned()
    }

    #[test]
    fn a_pattern_colour_on_a_clear_shading_is_not_reported_as_lost() {
        for attrs in [
            r#"w:val="clear" w:color="ffffff" w:themeColor="text1" w:themeTint="0D" w:fill="f2f2f2""#,
            r#"w:color="ffffff" w:fill="f2f2f2""#,
            r#"w:val="nil" w:color="ff0000""#,
        ] {
            let (shading, degraded) = parse_shading(&shd(attrs));
            assert!(!degraded, "reported a loss that cannot be seen: {attrs}");
            if attrs.contains("f2f2f2") {
                assert!(
                    shading.fill.is_some(),
                    "the visible half was dropped: {attrs}"
                );
            }
        }
    }

    #[test]
    fn a_painted_pattern_is_still_reported_as_lost() {
        for attrs in [
            r#"w:val="pct25" w:color="ff0000" w:fill="ffffff""#,
            r#"w:val="diagStripe" w:themeColor="accent1" w:fill="ffffff""#,
            r#"w:val="pct50" w:fill="ffffff""#,
        ] {
            let (_, degraded) = parse_shading(&shd(attrs));
            assert!(degraded, "a visible pattern was dropped silently: {attrs}");
        }
    }

    #[test]
    fn distributed_justification_keeps_justify_but_is_reported_as_not_fully_mapped() {
        for token in ["distribute", "thaiDistribute"] {
            let mut properties = ParagraphProperties::default();
            let mapped = apply_paragraph_property(&mut properties, b"jc", &jc(token));
            assert_eq!(
                properties.alignment,
                Some(Alignment::Justify),
                "{token} still fills the measure — the closest representable alignment"
            );
            assert!(
                !mapped,
                "{token} is a lossy approximation and must be reported, not accepted silently"
            );
        }
    }

    #[test]
    fn ordinary_justification_and_the_other_alignments_are_fully_mapped() {
        for (token, expected) in [
            ("both", Alignment::Justify),
            ("left", Alignment::Start),
            ("start", Alignment::Start),
            ("right", Alignment::End),
            ("end", Alignment::End),
            ("center", Alignment::Center),
        ] {
            let mut properties = ParagraphProperties::default();
            let mapped = apply_paragraph_property(&mut properties, b"jc", &jc(token));
            assert_eq!(properties.alignment, Some(expected), "{token}");
            assert!(
                mapped,
                "{token} is fully represented and must not be reported"
            );
        }
    }
}
