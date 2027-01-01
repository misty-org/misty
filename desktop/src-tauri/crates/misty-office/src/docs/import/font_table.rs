use std::collections::BTreeMap;

use crate::docs::model::v1::{
    EmbeddedFace, EmbeddedFontSet, FontDescriptor, FontFamilyKind, FontPitch, FontSig,
};
use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};

use crate::docs::import::config::ImportConfig;
use crate::docs::import::error::ImportError;
use crate::docs::import::properties::{attribute_value, is_true};
use crate::docs::import::report::Reporter;

pub(crate) fn parse(
    xml: &[u8],
    font_rels: &BTreeMap<String, String>,
    config: ImportConfig,
    reporter: &mut Reporter,
) -> Result<Vec<FontDescriptor>, ImportError> {
    let mut reader = Reader::from_reader(xml);
    let mut buffer = Vec::new();
    let mut fonts = Vec::new();
    let mut current: Option<FontDescriptor> = None;
    let mut elements = 0_u64;
    let mut depth = 0_u64;

    loop {
        let event = reader
            .read_event_into(&mut buffer)
            .map_err(|_| ImportError::MalformedXml)?;
        match event {
            Event::Eof => break,
            Event::DocType(_) => return Err(ImportError::MalformedXml),
            Event::Start(element) => {
                depth += 1;
                if depth > config.max_depth {
                    return Err(ImportError::LimitExceeded { limit: "xml_depth" });
                }
                bump(&mut elements, config.max_elements)?;
                on_start(&element, &mut current, font_rels, reporter, false);
            }
            Event::Empty(element) => {
                bump(&mut elements, config.max_elements)?;
                on_start(&element, &mut current, font_rels, reporter, true);
                on_end(
                    element.local_name().as_ref(),
                    &mut current,
                    &mut fonts,
                    reporter,
                );
            }
            Event::End(element) => {
                on_end(
                    element.local_name().as_ref(),
                    &mut current,
                    &mut fonts,
                    reporter,
                );
                depth = depth.saturating_sub(1);
            }
            _ => {}
        }
        buffer.clear();
    }
    Ok(fonts)
}

fn on_start(
    element: &BytesStart<'_>,
    current: &mut Option<FontDescriptor>,
    font_rels: &BTreeMap<String, String>,
    reporter: &mut Reporter,
    self_closing: bool,
) {
    let name = element.local_name();
    match name.as_ref() {
        b"font" => {
            let name = attribute_value(element, b"name").unwrap_or_default();
            *current = Some(FontDescriptor {
                name,
                alt_name: None,
                panose1: None,
                charset: None,
                family: None,
                pitch: None,
                sig: FontSig::default(),
                not_true_type: false,
                embedded: EmbeddedFontSet::default(),
            });
        }
        b"embedRegular" | b"embedBold" | b"embedItalic" | b"embedBoldItalic" => {
            let face = embed_face(element, font_rels);
            if face.is_none() {
                reporter.report_invalid(name.as_ref());
            }
            set(current, |font| match name.as_ref() {
                b"embedRegular" => font.embedded.regular = face,
                b"embedBold" => font.embedded.bold = face,
                b"embedItalic" => font.embedded.italic = face,
                _ => font.embedded.bold_italic = face,
            });
        }
        b"altName" => set_bounded(current, element, reporter, name.as_ref(), |font, value| {
            font.alt_name = value;
        }),
        b"panose1" => set_bounded(current, element, reporter, name.as_ref(), |font, value| {
            font.panose1 = value;
        }),
        b"charset" => set_bounded(current, element, reporter, name.as_ref(), |font, value| {
            font.charset = value;
        }),
        b"family" => {
            let family = attribute_value(element, b"val")
                .as_deref()
                .and_then(font_family_from);
            report_unreadable_val(element, reporter, name.as_ref(), family.is_none());
            set(current, |font| font.family = family);
        }
        b"pitch" => {
            let pitch = attribute_value(element, b"val")
                .as_deref()
                .and_then(font_pitch_from);
            report_unreadable_val(element, reporter, name.as_ref(), pitch.is_none());
            set(current, |font| font.pitch = pitch);
        }
        b"sig" => {
            for slot in [
                b"usb0".as_slice(),
                b"usb1",
                b"usb2",
                b"usb3",
                b"csb0",
                b"csb1",
            ] {
                if attribute_value(element, slot).is_some() && sig_val(element, slot).is_none() {
                    reporter.report_attribute(name.as_ref(), slot);
                }
            }
            set(current, |font| {
                font.sig = FontSig {
                    usb0: sig_val(element, b"usb0"),
                    usb1: sig_val(element, b"usb1"),
                    usb2: sig_val(element, b"usb2"),
                    usb3: sig_val(element, b"usb3"),
                    csb0: sig_val(element, b"csb0"),
                    csb1: sig_val(element, b"csb1"),
                };
            });
        }
        b"notTrueType" => set(current, |font| {
            font.not_true_type = is_true(attribute_value(element, b"val").as_deref());
        }),
        b"fonts" => {}
        _ => reporter.report_element(name.as_ref(), element, self_closing),
    }
}

fn set_bounded(
    current: &mut Option<FontDescriptor>,
    element: &BytesStart<'_>,
    reporter: &mut Reporter,
    local: &[u8],
    apply: impl FnOnce(&mut FontDescriptor, Option<String>),
) {
    let value = bounded_val(element, 255);
    report_unreadable_val(element, reporter, local, value.is_none());
    set(current, |font| apply(font, value));
}

fn report_unreadable_val(
    element: &BytesStart<'_>,
    reporter: &mut Reporter,
    local: &[u8],
    dropped: bool,
) {
    if dropped && attribute_value(element, b"val").is_some() {
        reporter.report_attribute(local, b"val");
    }
}

fn on_end(
    local: &[u8],
    current: &mut Option<FontDescriptor>,
    fonts: &mut Vec<FontDescriptor>,
    reporter: &mut Reporter,
) {
    if local == b"font"
        && let Some(font) = current.take()
    {
        if font.name.is_empty() || font.name.len() > 255 {
            reporter.report_invalid(local);
            return;
        }
        fonts.push(font);
    }
}

fn set(current: &mut Option<FontDescriptor>, apply: impl FnOnce(&mut FontDescriptor)) {
    if let Some(font) = current.as_mut() {
        apply(font);
    }
}

fn bounded_val(element: &BytesStart<'_>, max: usize) -> Option<String> {
    attribute_value(element, b"val").filter(|value| !value.is_empty() && value.len() <= max)
}

fn embed_face(
    element: &BytesStart<'_>,
    font_rels: &BTreeMap<String, String>,
) -> Option<EmbeddedFace> {
    let relationship_id = attribute_value(element, b"id")?;
    let part_name = font_rels.get(&relationship_id)?.clone();
    let font_key =
        attribute_value(element, b"fontKey").filter(|key| !key.is_empty() && key.len() <= 64)?;
    let subsetted = is_true(attribute_value(element, b"subsetted").as_deref());
    Some(EmbeddedFace {
        font_key,
        subsetted,
        relationship_id,
        part_name,
    })
}

fn sig_val(element: &BytesStart<'_>, name: &[u8]) -> Option<String> {
    attribute_value(element, name).filter(|value| !value.is_empty() && value.len() <= 32)
}

fn font_family_from(value: &str) -> Option<FontFamilyKind> {
    Some(match value {
        "auto" => FontFamilyKind::Auto,
        "decorative" => FontFamilyKind::Decorative,
        "modern" => FontFamilyKind::Modern,
        "roman" => FontFamilyKind::Roman,
        "script" => FontFamilyKind::Script,
        "swiss" => FontFamilyKind::Swiss,
        _ => return None,
    })
}

fn font_pitch_from(value: &str) -> Option<FontPitch> {
    Some(match value {
        "default" => FontPitch::Default,
        "fixed" => FontPitch::Fixed,
        "variable" => FontPitch::Variable,
        _ => return None,
    })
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
