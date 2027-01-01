use std::collections::BTreeMap;

use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};

use crate::docs::model::v1::FieldKind;
use crate::docs::odf::content::{ModelOutcome, OdfImportLimits};
use crate::docs::odf::{OdfError, RetentionOutcome};

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum HeaderFooterInline {
    Text(String),
    Tab,
    LineBreak,
    Field(FieldKind),
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct HeaderFooterParagraph {
    pub inlines: Vec<HeaderFooterInline>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct HeaderFooterRegion {
    pub paragraphs: Vec<HeaderFooterParagraph>,
    pub source: Option<(usize, usize)>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct MasterPageContent {
    pub default_header: Option<HeaderFooterRegion>,
    pub even_header: Option<HeaderFooterRegion>,
    pub default_footer: Option<HeaderFooterRegion>,
    pub even_footer: Option<HeaderFooterRegion>,
    pub findings: Vec<(String, ModelOutcome, RetentionOutcome)>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum RegionSlot {
    DefaultHeader,
    EvenHeader,
    DefaultFooter,
    EvenFooter,
}

#[derive(Default)]
struct Findings {
    entries: BTreeMap<(String, ModelOutcome, RetentionOutcome), u32>,
}

impl Findings {
    fn record(&mut self, feature: &str, model: ModelOutcome, retention: RetentionOutcome) {
        let counter = self
            .entries
            .entry((feature.to_owned(), model, retention))
            .or_insert(0);
        *counter = counter.saturating_add(1);
    }

    fn into_vec(self) -> Vec<(String, ModelOutcome, RetentionOutcome)> {
        self.entries.into_keys().collect()
    }
}

struct State {
    content: MasterPageContent,
    findings: Findings,
    depth: usize,
    elements: usize,
    attributes: usize,
    attribute_bytes: usize,
    paragraphs: usize,
    inlines: usize,
    text_bytes: usize,
    master_page_open: bool,
    master_page_depth: usize,
    master_page_done: bool,
    skip_depth: Option<usize>,
    region_slot: Option<RegionSlot>,
    region_depth: usize,
    region_start: usize,
    region: HeaderFooterRegion,
    para_open: bool,
    para_depth: usize,
    para: HeaderFooterParagraph,
    text: String,
}

pub(crate) fn parse_master_page(
    bytes: &[u8],
    limits: OdfImportLimits,
) -> Result<MasterPageContent, OdfError> {
    let mut reader = Reader::from_reader(bytes);
    let mut buffer = Vec::new();
    let mut state = State {
        content: MasterPageContent::default(),
        findings: Findings::default(),
        depth: 0,
        elements: 0,
        attributes: 0,
        attribute_bytes: 0,
        paragraphs: 0,
        inlines: 0,
        text_bytes: 0,
        master_page_open: false,
        master_page_depth: 0,
        master_page_done: false,
        skip_depth: None,
        region_slot: None,
        region_depth: 0,
        region_start: 0,
        region: HeaderFooterRegion::default(),
        para_open: false,
        para_depth: 0,
        para: HeaderFooterParagraph::default(),
        text: String::new(),
    };

    loop {
        let event = reader
            .read_event_into(&mut buffer)
            .map_err(|_| OdfError::MalformedContent)?;
        match event {
            Event::Eof => break,
            Event::DocType(_) => return Err(OdfError::MalformedContent),
            Event::Start(start) => {
                let element_depth = state
                    .depth
                    .checked_add(1)
                    .ok_or(OdfError::MalformedContent)?;
                count_element(&mut state, &start, element_depth, limits)?;
                let region_was_open = state.region_slot.is_some();
                open_element(&mut state, &start, element_depth, false, limits)?;
                state.depth = element_depth;
                if !region_was_open && state.region_slot.is_some() {
                    state.region_start = usize::try_from(reader.buffer_position())
                        .map_err(|_| OdfError::MalformedContent)?;
                }
            }
            Event::Empty(start) => {
                let element_depth = state
                    .depth
                    .checked_add(1)
                    .ok_or(OdfError::MalformedContent)?;
                count_element(&mut state, &start, element_depth, limits)?;
                open_element(&mut state, &start, element_depth, true, limits)?;
            }
            Event::Text(text) => {
                if state.skip_depth.is_none() && state.para_open {
                    let decoded = text.decode().map_err(|_| OdfError::MalformedContent)?;
                    let value = quick_xml::escape::unescape(&decoded)
                        .map_err(|_| OdfError::MalformedContent)?;
                    append_text(&mut state, &value, limits)?;
                }
            }
            Event::CData(text) => {
                if state.skip_depth.is_none() && state.para_open {
                    let value = text.decode().map_err(|_| OdfError::MalformedContent)?;
                    append_text(&mut state, &value, limits)?;
                }
            }
            Event::GeneralRef(reference) => {
                if state.skip_depth.is_none() && state.para_open {
                    let value = crate::docs::odf::content::decode_reference(&reference)?;
                    append_text(&mut state, &value, limits)?;
                }
            }
            Event::End(_) => {
                if state.skip_depth.is_none()
                    && state.region_slot.is_some()
                    && !state.para_open
                    && state.depth == state.region_depth
                {
                    let end = usize::try_from(reader.buffer_position())
                        .map_err(|_| OdfError::MalformedContent)?;
                    let tag = bytes
                        .get(..end)
                        .and_then(|before| before.iter().rposition(|byte| *byte == b'<'))
                        .ok_or(OdfError::MalformedContent)?;
                    if tag >= state.region_start {
                        state.region.source = Some((state.region_start, tag));
                    }
                }
                close_element(&mut state, limits)?;
            }
            Event::Comment(_) | Event::Decl(_) | Event::PI(_) => {}
        }
        buffer.clear();
    }

    if state.depth != 0
        || state.master_page_open
        || state.region_slot.is_some()
        || state.para_open
        || state.skip_depth.is_some()
    {
        return Err(OdfError::MalformedContent);
    }

    let mut content = state.content;
    content.findings = state.findings.into_vec();
    Ok(content)
}

fn count_element(
    state: &mut State,
    start: &BytesStart<'_>,
    element_depth: usize,
    limits: OdfImportLimits,
) -> Result<(), OdfError> {
    enforce("odf_content_xml_depth", element_depth, limits.max_xml_depth)?;
    state.elements = increment(state.elements)?;
    enforce(
        "odf_content_xml_elements",
        state.elements,
        limits.max_xml_elements,
    )?;
    for attribute in start.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        state.attributes = increment(state.attributes)?;
        enforce(
            "odf_content_xml_attributes",
            state.attributes,
            limits.max_xml_attributes,
        )?;
        state.attribute_bytes = state
            .attribute_bytes
            .checked_add(attribute.value.len())
            .ok_or(OdfError::MalformedContent)?;
        enforce(
            "odf_content_xml_attribute_bytes",
            state.attribute_bytes,
            limits.max_xml_attribute_bytes,
        )?;
    }
    Ok(())
}

fn open_element(
    state: &mut State,
    start: &BytesStart<'_>,
    element_depth: usize,
    empty: bool,
    limits: OdfImportLimits,
) -> Result<(), OdfError> {
    if state.skip_depth.is_some() {
        return Ok(());
    }
    let name = start.name();
    let local = local_name(name.as_ref());

    if state.para_open && element_depth > state.para_depth {
        return open_paragraph_child(state, start, element_depth, empty, local, limits);
    }

    if state.region_slot.is_some() && !state.para_open {
        if local == b"p" && element_depth == state.region_depth + 1 {
            state.paragraphs = increment(state.paragraphs)?;
            enforce(
                "odf_content_paragraphs",
                state.paragraphs,
                limits.max_paragraphs,
            )?;
            if empty {
                state
                    .region
                    .paragraphs
                    .push(HeaderFooterParagraph::default());
            } else {
                state.para_open = true;
                state.para_depth = element_depth;
                state.para = HeaderFooterParagraph::default();
                state.text.clear();
            }
            return Ok(());
        }
        if local == b"h" && element_depth == state.region_depth + 1 {
            state.findings.record(
                "odf.master-page.heading",
                ModelOutcome::Omitted,
                RetentionOutcome::NotRetained,
            );
            skip_if_start(state, element_depth, empty);
            return Ok(());
        }
        state.findings.record(
            "odf.master-page.unsupported-content",
            ModelOutcome::Omitted,
            RetentionOutcome::NotRetained,
        );
        skip_if_start(state, element_depth, empty);
        return Ok(());
    }

    if state.master_page_open
        && state.region_slot.is_none()
        && element_depth == state.master_page_depth + 1
    {
        if let Some(slot) = region_slot(local) {
            if slot_filled(&state.content, slot) {
                state.findings.record(
                    "odf.master-page.duplicate-region",
                    ModelOutcome::Omitted,
                    RetentionOutcome::NotRetained,
                );
                skip_if_start(state, element_depth, empty);
                return Ok(());
            }
            if empty {
                store_region(&mut state.content, slot, HeaderFooterRegion::default());
            } else {
                state.region_slot = Some(slot);
                state.region_depth = element_depth;
                state.region = HeaderFooterRegion::default();
            }
            return Ok(());
        }
        if matches!(local, b"header-first" | b"footer-first") {
            state.findings.record(
                "odf.master-page.first-page-region",
                ModelOutcome::Omitted,
                RetentionOutcome::NotRetained,
            );
            skip_if_start(state, element_depth, empty);
            return Ok(());
        }
        skip_if_start(state, element_depth, empty);
        return Ok(());
    }

    if local == b"master-page" {
        if state.master_page_done || state.master_page_open {
            state.findings.record(
                "odf.master-page.multiple",
                ModelOutcome::Omitted,
                RetentionOutcome::NotRetained,
            );
            skip_if_start(state, element_depth, empty);
            return Ok(());
        }
        if empty {
            state.master_page_done = true;
        } else {
            state.master_page_open = true;
            state.master_page_depth = element_depth;
        }
        return Ok(());
    }

    Ok(())
}

fn open_paragraph_child(
    state: &mut State,
    start: &BytesStart<'_>,
    element_depth: usize,
    empty: bool,
    local: &[u8],
    limits: OdfImportLimits,
) -> Result<(), OdfError> {
    match local {
        b"span" => {
            if span_is_styled(start) {
                state.findings.record(
                    "odf.master-page.run-formatting",
                    ModelOutcome::Degraded,
                    RetentionOutcome::NotRetained,
                );
            }
            Ok(())
        }
        b"s" => {
            let count = space_count(start)?;
            enforce("odf_content_space_repeat", count, limits.max_space_repeat)?;
            for _ in 0..count {
                state.text.push(' ');
            }
            state.text_bytes = state
                .text_bytes
                .checked_add(count)
                .ok_or(OdfError::MalformedContent)?;
            enforce(
                "odf_content_text_bytes",
                state.text_bytes,
                limits.max_text_bytes,
            )?;
            Ok(())
        }
        b"tab" => {
            flush_text(state, limits)?;
            push_inline(state, HeaderFooterInline::Tab, limits)
        }
        b"line-break" => {
            flush_text(state, limits)?;
            push_inline(state, HeaderFooterInline::LineBreak, limits)
        }
        b"page-number" | b"page-count" | b"date" | b"time" => {
            flush_text(state, limits)?;
            let kind = match local {
                b"page-number" => FieldKind::Page,
                b"page-count" => FieldKind::NumPages,
                b"date" => FieldKind::Date { format: None },
                _ => FieldKind::Time { format: None },
            };
            push_inline(state, HeaderFooterInline::Field(kind), limits)?;
            skip_if_start(state, element_depth, empty);
            Ok(())
        }
        b"a" => {
            state.findings.record(
                "odf.master-page.hyperlink",
                ModelOutcome::Degraded,
                RetentionOutcome::NotRetained,
            );
            Ok(())
        }
        _ => {
            state.findings.record(
                "odf.master-page.unsupported-content",
                ModelOutcome::Degraded,
                RetentionOutcome::NotRetained,
            );
            skip_if_start(state, element_depth, empty);
            Ok(())
        }
    }
}

fn close_element(state: &mut State, limits: OdfImportLimits) -> Result<(), OdfError> {
    let closing_depth = state.depth;
    state.depth = state.depth.saturating_sub(1);

    if let Some(skip_depth) = state.skip_depth {
        if closing_depth <= skip_depth {
            state.skip_depth = None;
        }
        return Ok(());
    }

    if state.para_open && closing_depth == state.para_depth {
        flush_text(state, limits)?;
        let para = std::mem::take(&mut state.para);
        state.region.paragraphs.push(para);
        state.para_open = false;
        return Ok(());
    }

    if let Some(slot) = state.region_slot
        && !state.para_open
        && closing_depth == state.region_depth
    {
        let region = std::mem::take(&mut state.region);
        store_region(&mut state.content, slot, region);
        state.region_slot = None;
        return Ok(());
    }

    if state.master_page_open && closing_depth == state.master_page_depth {
        state.master_page_open = false;
        state.master_page_done = true;
    }
    Ok(())
}

fn flush_text(state: &mut State, limits: OdfImportLimits) -> Result<(), OdfError> {
    if state.text.is_empty() {
        return Ok(());
    }
    let text = std::mem::take(&mut state.text);
    push_inline(state, HeaderFooterInline::Text(text), limits)
}

fn append_text(state: &mut State, text: &str, limits: OdfImportLimits) -> Result<(), OdfError> {
    if text.is_empty() {
        return Ok(());
    }
    state.text.push_str(text);
    state.text_bytes = state
        .text_bytes
        .checked_add(text.len())
        .ok_or(OdfError::MalformedContent)?;
    enforce(
        "odf_content_text_bytes",
        state.text_bytes,
        limits.max_text_bytes,
    )
}

fn push_inline(
    state: &mut State,
    inline: HeaderFooterInline,
    limits: OdfImportLimits,
) -> Result<(), OdfError> {
    state.inlines = increment(state.inlines)?;
    enforce(
        "odf_content_inline_nodes",
        state.inlines,
        limits.max_inline_nodes,
    )?;
    state.para.inlines.push(inline);
    Ok(())
}

fn skip_if_start(state: &mut State, element_depth: usize, empty: bool) {
    if !empty {
        state.skip_depth = Some(element_depth);
    }
}

fn region_slot(local: &[u8]) -> Option<RegionSlot> {
    match local {
        b"header" => Some(RegionSlot::DefaultHeader),
        b"header-left" => Some(RegionSlot::EvenHeader),
        b"footer" => Some(RegionSlot::DefaultFooter),
        b"footer-left" => Some(RegionSlot::EvenFooter),
        _ => None,
    }
}

fn slot_filled(content: &MasterPageContent, slot: RegionSlot) -> bool {
    match slot {
        RegionSlot::DefaultHeader => content.default_header.is_some(),
        RegionSlot::EvenHeader => content.even_header.is_some(),
        RegionSlot::DefaultFooter => content.default_footer.is_some(),
        RegionSlot::EvenFooter => content.even_footer.is_some(),
    }
}

fn store_region(content: &mut MasterPageContent, slot: RegionSlot, region: HeaderFooterRegion) {
    match slot {
        RegionSlot::DefaultHeader => content.default_header = Some(region),
        RegionSlot::EvenHeader => content.even_header = Some(region),
        RegionSlot::DefaultFooter => content.default_footer = Some(region),
        RegionSlot::EvenFooter => content.even_footer = Some(region),
    }
}

fn span_is_styled(start: &BytesStart<'_>) -> bool {
    start.attributes().flatten().any(|attribute| {
        matches!(
            local_name(attribute.key.as_ref()),
            b"style-name" | b"class-names"
        )
    })
}

fn space_count(start: &BytesStart<'_>) -> Result<usize, OdfError> {
    for attribute in start.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        if local_name(attribute.key.as_ref()) == b"c" {
            let value = String::from_utf8_lossy(attribute.value.as_ref());
            return value
                .trim()
                .parse::<usize>()
                .map_err(|_| OdfError::MalformedContent);
        }
    }
    Ok(1)
}

fn local_name(name: &[u8]) -> &[u8] {
    match name.iter().rposition(|byte| *byte == b':') {
        Some(index) => &name[index + 1..],
        None => name,
    }
}

fn increment(value: usize) -> Result<usize, OdfError> {
    value.checked_add(1).ok_or(OdfError::MalformedContent)
}

fn enforce(limit: &'static str, observed: usize, allowed: usize) -> Result<(), OdfError> {
    if observed > allowed {
        return Err(OdfError::LimitExceeded {
            limit,
            observed,
            allowed,
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truncated_input_fails_closed() {
        let xml = b"<office:document-styles><office:master-styles><style:master-page><style:header><text:p>hi";
        assert!(parse_master_page(xml, OdfImportLimits::default()).is_err());
    }

    #[test]
    fn entity_and_character_references_in_a_header_survive() {
        let xml = br#"<office:document-styles><office:master-styles><style:master-page><style:header><text:p>a&lt;b&gt;c&amp;d&#x45;</text:p></style:header></style:master-page></office:master-styles></office:document-styles>"#;
        let content = parse_master_page(xml, OdfImportLimits::default()).unwrap();
        assert_eq!(
            content.default_header.unwrap().paragraphs[0].inlines,
            vec![HeaderFooterInline::Text("a<b>c&dE".to_owned())]
        );
    }

    #[test]
    fn a_footer_page_number_imports_as_a_field() {
        let xml = br#"<office:document-styles><office:master-styles><style:master-page><style:footer><text:p>Page <text:page-number text:select-page="current">7</text:page-number> of <text:page-count/></text:p></style:footer></style:master-page></office:master-styles></office:document-styles>"#;
        let content = parse_master_page(xml, OdfImportLimits::default()).unwrap();
        assert_eq!(
            content.default_footer.unwrap().paragraphs[0].inlines,
            vec![
                HeaderFooterInline::Text("Page ".to_owned()),
                HeaderFooterInline::Field(FieldKind::Page),
                HeaderFooterInline::Text(" of ".to_owned()),
                HeaderFooterInline::Field(FieldKind::NumPages),
            ]
        );
        assert!(content.findings.is_empty(), "{:?}", content.findings);
    }

    #[test]
    fn a_header_hyperlink_keeps_its_text_and_reports_its_target() {
        let xml = br#"<office:document-styles><office:master-styles><style:master-page><style:header><text:p>See <text:a xlink:href="https://example.org">the site</text:a></text:p></style:header></style:master-page></office:master-styles></office:document-styles>"#;
        let content = parse_master_page(xml, OdfImportLimits::default()).unwrap();
        assert_eq!(
            content.default_header.unwrap().paragraphs[0].inlines,
            vec![HeaderFooterInline::Text("See the site".to_owned())]
        );
        assert!(
            content
                .findings
                .iter()
                .any(|(feature, ..)| feature == "odf.master-page.hyperlink")
        );
    }

    #[test]
    fn plain_header_and_footer_regions_map_to_text() {
        let xml = br#"<office:document-styles><office:master-styles><style:master-page><style:header><text:p>Head</text:p></style:header><style:footer><text:p>Foot</text:p></style:footer></style:master-page></office:master-styles></office:document-styles>"#;
        let content = parse_master_page(xml, OdfImportLimits::default()).unwrap();
        let header = content.default_header.unwrap();
        assert_eq!(header.paragraphs.len(), 1);
        assert_eq!(
            header.paragraphs[0].inlines,
            vec![HeaderFooterInline::Text("Head".to_owned())]
        );
        assert!(content.default_footer.is_some());
        assert!(content.even_header.is_none());
    }
}
