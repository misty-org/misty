use crate::docs::model::v1::{
    CompatSetting, DocumentProtection, DocumentProtectionEdit, DocumentSettings, NoteNumberRestart,
    NotePosition, NoteProperties, ProofState, WriteProtection, Zoom, ZoomMode,
};
use crate::docs::model::v1::{
    DocumentView, PasswordAttribute, PasswordVerifier, ThemeFontLanguages,
};
use crate::docs::model::v1::{LEGACY_COMPAT_OPTIONS, MAX_ATTACHED_TEMPLATE_BYTES};
use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};
use std::collections::BTreeMap;

use crate::docs::import::config::ImportConfig;
use crate::docs::import::error::ImportError;
use crate::docs::import::properties::attribute_value;
use crate::docs::import::report::Reporter;

pub(crate) fn parse(
    xml: &[u8],
    templates: &BTreeMap<String, String>,
    reporter: &mut Reporter,
    config: ImportConfig,
) -> Result<DocumentSettings, ImportError> {
    let mut reader = Reader::from_reader(xml);
    let mut buffer = Vec::new();
    let mut settings = DocumentSettings::default();
    let mut elements = 0_u64;
    let mut depth = 0_u64;
    let mut in_compat = false;
    let mut note_scope: Option<NoteScope> = None;
    let mut bindings = Bindings::default();
    let mut capture: Option<Capture> = None;

    loop {
        let event = reader
            .read_event_into(&mut buffer)
            .map_err(|_| ImportError::MalformedXml)?;
        if let Some(open) = capture.as_mut() {
            match &event {
                Event::Eof => return Err(ImportError::MalformedXml),
                Event::DocType(_) => return Err(ImportError::MalformedXml),
                Event::Start(element) => {
                    depth += 1;
                    if depth > config.max_depth {
                        return Err(ImportError::LimitExceeded { limit: "xml_depth" });
                    }
                    bump(&mut elements, config.max_elements)?;
                    open.nesting += 1;
                    open.check(element, &bindings);
                }
                Event::Empty(element) => {
                    bump(&mut elements, config.max_elements)?;
                    open.check(element, &bindings);
                }
                Event::End(_) => {
                    depth = depth.saturating_sub(1);
                    open.nesting = open.nesting.saturating_sub(1);
                }
                _ => {}
            }
            open.write(&event);
            if open.nesting == 0 {
                let finished = capture.take().expect("a capture is open");
                finished.finish(&mut settings, reporter);
            }
            buffer.clear();
            continue;
        }
        match event {
            Event::Eof => break,
            Event::DocType(_) => return Err(ImportError::MalformedXml),
            Event::Start(element) => {
                let level = depth;
                depth += 1;
                if depth > config.max_depth {
                    return Err(ImportError::LimitExceeded { limit: "xml_depth" });
                }
                bump(&mut elements, config.max_elements)?;
                let local = element.local_name();
                let fragment = if level == 1 {
                    Fragment::of(&element, &bindings)
                } else {
                    None
                };
                match (level, local.as_ref(), fragment) {
                    (0, _, _) => bindings = Bindings::of(&element),
                    (1, b"compat", _) => in_compat = true,
                    (1, b"footnotePr", _) => note_scope = Some(NoteScope::Footnote),
                    (1, b"endnotePr", _) => note_scope = Some(NoteScope::Endnote),
                    (_, _, Some(kind)) => {
                        let mut open = Capture::new(kind);
                        open.check(&element, &bindings);
                        open.write(&Event::Start(element.borrow()));
                        capture = Some(open);
                    }
                    _ => on_setting(
                        Position {
                            level,
                            in_compat,
                            note_scope,
                        },
                        &element,
                        false,
                        &bindings,
                        templates,
                        &mut settings,
                        reporter,
                    ),
                }
            }
            Event::Empty(element) => {
                bump(&mut elements, config.max_elements)?;
                match Fragment::of(&element, &bindings) {
                    Some(kind) if depth == 1 => {
                        let mut open = Capture::new(kind);
                        open.check(&element, &bindings);
                        open.write(&Event::Empty(element.borrow()));
                        open.finish(&mut settings, reporter);
                    }
                    _ => on_setting(
                        Position {
                            level: depth,
                            in_compat,
                            note_scope,
                        },
                        &element,
                        true,
                        &bindings,
                        templates,
                        &mut settings,
                        reporter,
                    ),
                }
            }
            Event::End(element) => {
                match element.local_name().as_ref() {
                    b"compat" => in_compat = false,
                    b"footnotePr" | b"endnotePr" => note_scope = None,
                    _ => {}
                }
                depth = depth.saturating_sub(1);
            }
            _ => {}
        }
        buffer.clear();
    }
    Ok(settings)
}

const FRAGMENT_NAMESPACES: [(&[u8], &[u8]); 4] = [
    (
        b"w",
        b"http://schemas.openxmlformats.org/wordprocessingml/2006/main",
    ),
    (
        b"m",
        b"http://schemas.openxmlformats.org/officeDocument/2006/math",
    ),
    (b"o", b"urn:schemas-microsoft-com:office:office"),
    (b"v", b"urn:schemas-microsoft-com:vml"),
];

const W14_NAMESPACE: &[u8] = b"http://schemas.microsoft.com/office/word/2010/wordml";
const W15_NAMESPACE: &[u8] = b"http://schemas.microsoft.com/office/word/2012/wordml";

#[derive(Default)]
struct Bindings {
    declared: Vec<(Vec<u8>, Vec<u8>)>,
}

impl Bindings {
    fn of(root: &BytesStart<'_>) -> Self {
        let declared = root
            .attributes()
            .flatten()
            .filter_map(|attribute| {
                let key = attribute.key.as_ref();
                let prefix = key.strip_prefix(b"xmlns:")?;
                Some((prefix.to_vec(), attribute.value.into_owned()))
            })
            .collect();
        Self { declared }
    }

    fn uri(&self, prefix: &[u8]) -> Option<&[u8]> {
        self.declared
            .iter()
            .find(|(declared, _)| declared == prefix)
            .map(|(_, uri)| uri.as_slice())
    }

    fn uri_of(&self, element: &BytesStart<'_>) -> Option<&[u8]> {
        element
            .name()
            .prefix()
            .and_then(|prefix| self.uri(prefix.as_ref()))
    }
}

#[derive(Clone, Copy)]
enum Fragment {
    MathProperties,
    ShapeDefaults,
    HeaderShapeDefaults,
}

impl Fragment {
    fn of(element: &BytesStart<'_>, bindings: &Bindings) -> Option<Self> {
        let uri = bindings.uri_of(element);
        match element.local_name().as_ref() {
            b"mathPr" if uri == Some(FRAGMENT_NAMESPACES[1].1) => Some(Self::MathProperties),
            b"shapeDefaults" if uri == Some(FRAGMENT_NAMESPACES[0].1) => Some(Self::ShapeDefaults),
            b"hdrShapeDefaults" if uri == Some(FRAGMENT_NAMESPACES[0].1) => {
                Some(Self::HeaderShapeDefaults)
            }
            _ => None,
        }
    }

    const fn local(self) -> &'static [u8] {
        match self {
            Self::MathProperties => b"mathPr",
            Self::ShapeDefaults => b"shapeDefaults",
            Self::HeaderShapeDefaults => b"hdrShapeDefaults",
        }
    }
}

struct Capture {
    kind: Fragment,
    writer: quick_xml::Writer<std::io::Cursor<Vec<u8>>>,
    nesting: u32,
    retainable: bool,
}

impl Capture {
    fn new(kind: Fragment) -> Self {
        Self {
            kind,
            writer: quick_xml::Writer::new(std::io::Cursor::new(Vec::new())),
            nesting: 1,
            retainable: true,
        }
    }

    fn check(&mut self, element: &BytesStart<'_>, bindings: &Bindings) {
        let declared_here: Vec<(Vec<u8>, Vec<u8>)> = element
            .attributes()
            .flatten()
            .filter_map(|attribute| {
                let key = attribute.key.as_ref();
                if key == b"xmlns" {
                    return Some((Vec::new(), Vec::new()));
                }
                let prefix = key.strip_prefix(b"xmlns:")?;
                Some((prefix.to_vec(), attribute.value.into_owned()))
            })
            .collect();
        let resolves = |prefix: &[u8]| {
            let Some((_, expected)) = FRAGMENT_NAMESPACES
                .iter()
                .find(|(allowed, _)| *allowed == prefix)
            else {
                return false;
            };
            let bound = declared_here
                .iter()
                .find(|(declared, _)| declared == prefix)
                .map(|(_, uri)| uri.as_slice())
                .or_else(|| bindings.uri(prefix));
            bound == Some(*expected)
        };
        let declarations_are_canonical = declared_here
            .iter()
            .all(|(prefix, uri)| !prefix.is_empty() && resolves(prefix) && !uri.is_empty());
        let element_resolves = element
            .name()
            .prefix()
            .is_some_and(|prefix| resolves(prefix.as_ref()));
        let attributes_resolve = element.attributes().flatten().all(|attribute| {
            let key = attribute.key;
            if key.as_ref() == b"xmlns" || key.as_ref().starts_with(b"xmlns:") {
                return true;
            }
            key.prefix().is_none_or(|prefix| resolves(prefix.as_ref()))
        });
        if !(declarations_are_canonical && element_resolves && attributes_resolve) {
            self.retainable = false;
        }
    }

    fn write(&mut self, event: &Event<'_>) {
        if !self.retainable {
            return;
        }
        if self.writer.write_event(event.borrow()).is_err()
            || self.writer.get_ref().get_ref().len()
                > crate::docs::model::v1::MAX_SETTINGS_FRAGMENT_BYTES
        {
            self.retainable = false;
        }
    }

    fn finish(self, settings: &mut DocumentSettings, reporter: &mut Reporter) {
        let kind = self.kind;
        let fragment = self
            .retainable
            .then(|| String::from_utf8(self.writer.into_inner().into_inner()).ok())
            .flatten();
        let Some(fragment) = fragment else {
            reporter.report(kind.local());
            return;
        };
        match kind {
            Fragment::MathProperties => settings.math_properties_xml = Some(fragment),
            Fragment::ShapeDefaults => settings.shape_defaults_xml = Some(fragment),
            Fragment::HeaderShapeDefaults => settings.header_shape_defaults_xml = Some(fragment),
        }
    }
}

#[derive(Clone, Copy)]
struct Position {
    level: u64,
    in_compat: bool,
    note_scope: Option<NoteScope>,
}

#[derive(Clone, Copy)]
enum NoteScope {
    Footnote,
    Endnote,
}

fn on_setting(
    position: Position,
    element: &BytesStart<'_>,
    self_closing: bool,
    bindings: &Bindings,
    templates: &BTreeMap<String, String>,
    settings: &mut DocumentSettings,
    reporter: &mut Reporter,
) {
    let Position {
        level,
        in_compat,
        note_scope,
    } = position;
    let local = element.local_name();
    let local = local.as_ref();
    if in_compat && level == 2 {
        match local {
            b"adjustLineHeightInTable" => {
                settings.adjust_line_height_in_table = on_off(element);
            }
            b"useFELayout" => settings.use_fe_layout = on_off(element),
            b"compatSetting" => {
                if !push_compat_setting(element, settings) {
                    reporter.report(local);
                }
            }
            _ => match core::str::from_utf8(local) {
                Ok(name) if DocumentSettings::is_compat_option(name) => {
                    if on_off(element) {
                        push_compat_option(name, settings);
                    }
                }
                _ => reporter.report_element(local, element, self_closing),
            },
        }
        return;
    }
    if let Some(scope) = note_scope
        && level == 2
    {
        if !apply_note_child(scope, local, element, settings) {
            reporter.report_element(local, element, self_closing);
        }
        return;
    }
    if level != 1 {
        return;
    }
    if matches!(local, b"footnotePr" | b"endnotePr") {
        return;
    }
    if apply_setting(local, element, bindings, templates, settings) {
        report_unmodeled_attributes(reporter, local, element);
    } else {
        reporter.report_element(local, element, self_closing);
    }
}

fn password_verifier(element: &BytesStart<'_>) -> Option<PasswordVerifier> {
    let mut verifier = PasswordVerifier::default();
    for attribute in PasswordAttribute::ALL {
        if let Some(value) = attribute_value(element, attribute.local_name().as_bytes()) {
            verifier.set(attribute, value);
        }
    }
    (!verifier.is_empty()).then_some(verifier)
}

fn report_unmodeled_attributes(reporter: &mut Reporter, local: &[u8], element: &BytesStart<'_>) {
    if local == b"themeFontLang" {
        for attribute in THEME_FONT_LANGUAGE_ATTRIBUTES {
            if attribute_value(element, attribute).is_some_and(|value| value.len() > 255) {
                reporter.report_attribute(local, attribute);
            }
        }
        return;
    }
    if !matches!(local, b"documentProtection" | b"writeProtection") {
        return;
    }
    for attribute in PasswordAttribute::ALL {
        let name = attribute.local_name().as_bytes();
        if attribute_value(element, name)
            .is_some_and(|value| !value.is_empty() && !PasswordVerifier::is_storable(&value))
        {
            reporter.report_attribute(local, name);
        }
    }
}

fn apply_note_child(
    scope: NoteScope,
    local: &[u8],
    element: &BytesStart<'_>,
    settings: &mut DocumentSettings,
) -> bool {
    let props: &mut NoteProperties = match scope {
        NoteScope::Footnote => &mut settings.footnote_props,
        NoteScope::Endnote => &mut settings.endnote_props,
    };
    match local {
        b"pos" => match note_position(element) {
            Some(value) => props.position = Some(value),
            None => return false,
        },
        b"numFmt" => match crate::docs::import::numbering::number_format(element) {
            Some(value) => props.number_format = Some(value),
            None => return false,
        },
        b"numStart" => match attribute_value(element, b"val").and_then(|v| v.parse::<i32>().ok()) {
            Some(value) => props.number_start = Some(value),
            None => return false,
        },
        b"numRestart" => match note_number_restart(element) {
            Some(value) => props.number_restart = Some(value),
            None => return false,
        },
        b"footnote" | b"endnote" => {}
        _ => return false,
    }
    true
}

fn note_position(element: &BytesStart<'_>) -> Option<NotePosition> {
    match attribute_value(element, b"val").as_deref() {
        Some("pageBottom") => Some(NotePosition::PageBottom),
        Some("beneathText") => Some(NotePosition::BeneathText),
        Some("sectEnd") => Some(NotePosition::SectionEnd),
        Some("docEnd") => Some(NotePosition::DocumentEnd),
        _ => None,
    }
}

fn note_number_restart(element: &BytesStart<'_>) -> Option<NoteNumberRestart> {
    match attribute_value(element, b"val").as_deref() {
        Some("continuous") => Some(NoteNumberRestart::Continuous),
        Some("eachSect") => Some(NoteNumberRestart::EachSection),
        Some("eachPage") => Some(NoteNumberRestart::EachPage),
        _ => None,
    }
}

fn apply_setting(
    local: &[u8],
    element: &BytesStart<'_>,
    bindings: &Bindings,
    templates: &BTreeMap<String, String>,
    settings: &mut DocumentSettings,
) -> bool {
    match local {
        b"embedTrueTypeFonts" => settings.embed_true_type_fonts = on_off(element),
        b"embedSystemFonts" => settings.embed_system_fonts = on_off(element),
        b"saveSubsetFonts" => settings.save_subset_fonts = on_off(element),
        b"evenAndOddHeaders" => settings.even_and_odd_headers = on_off(element),
        b"mirrorMargins" => settings.mirror_margins = on_off(element),
        b"trackRevisions" | b"trackChanges" => settings.track_changes = on_off(element),
        b"updateFields" => settings.update_fields = on_off(element),
        b"defaultTabStop" => match tab_stop(element) {
            Some(value) => settings.default_tab_stop = Some(value),
            None => return false,
        },
        b"autoHyphenation" => settings.auto_hyphenation = on_off(element),
        b"doNotHyphenateCaps" => settings.do_not_hyphenate_caps = on_off(element),
        b"displayBackgroundShape" => settings.display_background_shape = on_off(element),
        b"hyphenationZone" => match bounded_int(element, 0..=31_680) {
            Some(value) => settings.hyphenation_zone = Some(value),
            None => return false,
        },
        b"consecutiveHyphenLimit" => match bounded_int(element, 0..=32_767) {
            Some(value) => settings.consecutive_hyphen_limit = Some(value),
            None => return false,
        },
        b"defaultTableStyle" => match table_style(element) {
            Some(value) => settings.default_table_style = Some(value),
            None => return false,
        },
        b"proofState" => {
            let spelling = proof_state(element, b"spelling");
            let grammar = proof_state(element, b"grammar");
            if spelling.is_none() && grammar.is_none() {
                return false;
            }
            settings.proof_state.spelling = spelling;
            settings.proof_state.grammar = grammar;
        }
        b"documentProtection" => {
            settings.document_protection = Some(DocumentProtection {
                edit: protection_edit(element),
                enforcement: enforcement(element),
                formatting: attr_flag(element, b"formatting"),
                password: password_verifier(element),
            });
        }
        b"writeProtection" => {
            settings.write_protection = Some(WriteProtection {
                recommended: attr_flag(element, b"recommended"),
                password: password_verifier(element),
            });
        }
        b"zoom" => {
            let zoom = Zoom {
                mode: zoom_mode(element),
                percent: zoom_percent(element),
            };
            if zoom.is_empty() {
                return false;
            }
            settings.zoom = zoom;
        }
        b"view" => match document_view(element) {
            Some(view) => settings.view = Some(view),
            None => return false,
        },
        b"themeFontLang" => settings.theme_font_languages = theme_font_languages(element),
        b"savePreviewPicture" => settings.save_preview_picture = on_off(element),
        b"doNotAutoCompressPictures" => settings.do_not_auto_compress_pictures = on_off(element),
        b"decimalSymbol" | b"listSeparator" => {
            let Some(token) = attribute_value(element, b"val")
                .filter(|value| DocumentSettings::is_valid_token(value))
            else {
                return false;
            };
            if local == b"decimalSymbol" {
                settings.decimal_symbol = Some(token);
            } else {
                settings.list_separator = Some(token);
            }
        }
        b"docId" => {
            let Some(id) = attribute_value(element, b"val") else {
                return false;
            };
            match bindings.uri_of(element) {
                Some(W14_NAMESPACE) if DocumentSettings::is_valid_document_id_w14(&id) => {
                    settings.document_id_w14 = Some(id);
                }
                Some(W15_NAMESPACE) if DocumentSettings::is_valid_document_id_w15(&id) => {
                    settings.document_id_w15 = Some(id);
                }
                _ => return false,
            }
        }
        b"drawingGridHorizontalSpacing"
        | b"drawingGridVerticalSpacing"
        | b"drawingGridHorizontalOrigin"
        | b"drawingGridVerticalOrigin" => {
            let Some(value) = bounded_int(element, 0..=31_680).and_then(|v| u32::try_from(v).ok())
            else {
                return false;
            };
            let grid = &mut settings.drawing_grid;
            *match local {
                b"drawingGridHorizontalSpacing" => &mut grid.horizontal_spacing,
                b"drawingGridVerticalSpacing" => &mut grid.vertical_spacing,
                b"drawingGridHorizontalOrigin" => &mut grid.horizontal_origin,
                _ => &mut grid.vertical_origin,
            } = Some(value);
        }
        b"displayHorizontalDrawingGridEvery" | b"displayVerticalDrawingGridEvery" => {
            let Some(value) = bounded_int(element, 0..=32_767).and_then(|v| u32::try_from(v).ok())
            else {
                return false;
            };
            if local == b"displayHorizontalDrawingGridEvery" {
                settings.drawing_grid.display_horizontal_every = Some(value);
            } else {
                settings.drawing_grid.display_vertical_every = Some(value);
            }
        }
        b"doNotUseMarginsForDrawingGridOrigin" => {
            settings.drawing_grid.do_not_use_margins_for_origin = on_off(element);
        }
        b"attachedTemplate" => match attribute_value(element, b"id")
            .and_then(|id| templates.get(&id))
            .filter(|target| !target.is_empty() && target.len() <= MAX_ATTACHED_TEMPLATE_BYTES)
        {
            Some(target) => settings.attached_template = Some(target.clone()),
            None => return false,
        },
        b"defaultImageDpi" => match attribute_value(element, b"val")
            .and_then(|value| value.trim().parse::<u32>().ok())
            .filter(|dpi| DocumentSettings::is_valid_image_dpi(*dpi))
        {
            Some(dpi) => settings.default_image_dpi = Some(dpi),
            None => return false,
        },
        _ => return false,
    }
    true
}

const THEME_FONT_LANGUAGE_ATTRIBUTES: [&[u8]; 3] = [b"val", b"eastAsia", b"bidi"];

fn theme_font_languages(element: &BytesStart<'_>) -> ThemeFontLanguages {
    let [latin, east_asia, bidi] = THEME_FONT_LANGUAGE_ATTRIBUTES.map(|attribute| {
        attribute_value(element, attribute).filter(|value| !value.is_empty() && value.len() <= 255)
    });
    ThemeFontLanguages {
        latin,
        east_asia,
        bidi,
    }
}

fn document_view(element: &BytesStart<'_>) -> Option<DocumentView> {
    match attribute_value(element, b"val").as_deref() {
        Some("none") => Some(DocumentView::None),
        Some("print") => Some(DocumentView::Print),
        Some("outline") => Some(DocumentView::Outline),
        Some("masterPages") => Some(DocumentView::MasterPages),
        Some("normal") => Some(DocumentView::Normal),
        Some("web") => Some(DocumentView::Web),
        _ => None,
    }
}

fn push_compat_setting(element: &BytesStart<'_>, settings: &mut DocumentSettings) -> bool {
    let bounded = |name: &[u8]| attribute_value(element, name).filter(|v| v.len() <= 255);
    let (Some(name), Some(uri)) = (bounded(b"name"), bounded(b"uri")) else {
        return false;
    };
    if name.is_empty() || uri.is_empty() {
        return false;
    }
    let val = bounded(b"val").unwrap_or_default();
    settings.compat.push(CompatSetting { name, uri, val });
    true
}

fn push_compat_option(name: &str, settings: &mut DocumentSettings) {
    let rank = |option: &str| {
        LEGACY_COMPAT_OPTIONS
            .iter()
            .position(|known| *known == option)
    };
    if settings.compat_options.iter().any(|held| held == name) {
        return;
    }
    let at = settings
        .compat_options
        .iter()
        .position(|held| rank(held) > rank(name))
        .unwrap_or(settings.compat_options.len());
    settings.compat_options.insert(at, name.to_owned());
}

fn on_off(element: &BytesStart<'_>) -> bool {
    match attribute_value(element, b"val") {
        Some(value) => !matches!(value.as_str(), "false" | "0" | "off"),
        None => true,
    }
}

fn attr_flag(element: &BytesStart<'_>, name: &[u8]) -> bool {
    matches!(
        attribute_value(element, name).as_deref(),
        Some("1" | "true" | "on")
    )
}

fn enforcement(element: &BytesStart<'_>) -> bool {
    crate::docs::import::properties::is_true(attribute_value(element, b"enforcement").as_deref())
}

fn tab_stop(element: &BytesStart<'_>) -> Option<i32> {
    attribute_value(element, b"val")
        .and_then(|value| value.parse::<i32>().ok())
        .filter(|value| (0..=31_680).contains(value))
}

fn bounded_int(element: &BytesStart<'_>, range: std::ops::RangeInclusive<i32>) -> Option<i32> {
    attribute_value(element, b"val")
        .and_then(|value| value.parse::<i32>().ok())
        .filter(|value| range.contains(value))
}

fn table_style(element: &BytesStart<'_>) -> Option<String> {
    attribute_value(element, b"val").filter(|value| !value.is_empty() && value.len() <= 255)
}

fn proof_state(element: &BytesStart<'_>, name: &[u8]) -> Option<ProofState> {
    match attribute_value(element, name).as_deref() {
        Some("clean") => Some(ProofState::Clean),
        Some("dirty") => Some(ProofState::Dirty),
        _ => None,
    }
}

fn protection_edit(element: &BytesStart<'_>) -> DocumentProtectionEdit {
    match attribute_value(element, b"edit").as_deref() {
        Some("readOnly") => DocumentProtectionEdit::ReadOnly,
        Some("comments") => DocumentProtectionEdit::Comments,
        Some("trackedChanges") => DocumentProtectionEdit::TrackedChanges,
        Some("forms") => DocumentProtectionEdit::Forms,
        _ => DocumentProtectionEdit::None,
    }
}

fn zoom_mode(element: &BytesStart<'_>) -> Option<ZoomMode> {
    match attribute_value(element, b"val").as_deref() {
        Some("none") => Some(ZoomMode::None),
        Some("fullPage") => Some(ZoomMode::FullPage),
        Some("bestFit") => Some(ZoomMode::BestFit),
        Some("textFit") => Some(ZoomMode::TextFit),
        _ => None,
    }
}

fn zoom_percent(element: &BytesStart<'_>) -> Option<u16> {
    attribute_value(element, b"percent")
        .and_then(|value| value.trim_end_matches('%').parse::<u16>().ok())
        .filter(|value| (1..=1_000).contains(value))
}

fn bump(count: &mut u64, max: u64) -> Result<(), ImportError> {
    *count += 1;
    if *count > max {
        return Err(ImportError::LimitExceeded {
            limit: "xml_elements",
        });
    }
    Ok(())
}
