use std::collections::{BTreeMap, BTreeSet};

use crate::docs::model::IdGenerator;
use crate::docs::model::v1::{
    AbstractNumbering, AbstractNumberingId, DefinitionMap, LevelJustification, LevelSuffix,
    MultiLevelType, NumberFormat, NumberingInstance, NumberingInstanceId, NumberingLevel,
    NumberingOverride, NumberingRef, ParagraphProperties, RunProperties, StyleKind,
};
use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};

use crate::docs::import::config::ImportConfig;
use crate::docs::import::error::ImportError;
use crate::docs::import::properties::is_true;
use crate::docs::import::properties::{MAX_TAB_STOPS, tab_stop_from};
use crate::docs::import::properties::{
    apply_paragraph_property, apply_run_property, attribute_value,
};
use crate::docs::import::report::Reporter;
use crate::docs::import::styles::Styles;
use crate::docs::model::v1::NumberingResolver;

#[derive(Debug, Default)]
pub(crate) struct Numbering {
    by_num_id: BTreeMap<String, NumberingInstanceId>,
    abstract_numbering: DefinitionMap<AbstractNumberingId, AbstractNumbering>,
    instances: DefinitionMap<NumberingInstanceId, NumberingInstance>,
}

impl Numbering {
    pub(crate) fn resolve(&self, styles: &Styles, num_id: &str, level: u8) -> Option<NumberingRef> {
        let instance = *self.by_num_id.get(num_id)?;
        let reference = NumberingRef { instance, level };
        self.resolver(styles)
            .level(reference)
            .is_some()
            .then_some(reference)
    }

    fn resolver<'a>(&'a self, styles: &'a Styles) -> NumberingResolver<'a> {
        NumberingResolver::new(
            styles.definitions(),
            &self.instances,
            &self.abstract_numbering,
        )
    }

    pub(crate) fn has_unfollowable_style_link(&self, styles: &Styles, num_id: &str) -> bool {
        let Some(instance_id) = self.by_num_id.get(num_id) else {
            return false;
        };
        let resolver = self.resolver(styles);
        let Some(instance) = resolver.instance(*instance_id) else {
            return false;
        };
        let Some(declared) = self.abstract_numbering.get(&instance.abstract_ref) else {
            return false;
        };
        declared.num_style_link.is_some() && resolver.effective_abstract(declared).levels.is_empty()
    }

    pub(crate) fn into_definitions(
        self,
    ) -> (
        DefinitionMap<AbstractNumberingId, AbstractNumbering>,
        DefinitionMap<NumberingInstanceId, NumberingInstance>,
    ) {
        (self.abstract_numbering, self.instances)
    }
}

#[derive(Default)]
struct RawLevel {
    level: u8,
    start: u16,
    num_fmt: Option<NumberFormat>,
    lvl_text: Option<String>,
    lvl_jc: Option<LevelJustification>,
    suff: Option<LevelSuffix>,
    is_lgl: bool,
    lvl_restart: Option<u8>,
    pstyle: Option<String>,
    template_code: Option<String>,
    tentative: bool,
    picture_id: Option<String>,
    paragraph: ParagraphProperties,
    has_paragraph: bool,
    run: RunProperties,
    has_run: bool,
}

#[derive(Default)]
struct RawAbstract {
    id: String,
    levels: Vec<RawLevel>,
    multi_level_type: Option<MultiLevelType>,
    num_style_link: Option<String>,
    style_link: Option<String>,
}

struct RawNum {
    num_id: String,
    abstract_id: Option<String>,
    overrides: Vec<RawOverride>,
}

#[derive(Default)]
struct RawOverride {
    ilvl: u8,
    start: Option<u16>,
    level: Option<RawLevel>,
}

pub(crate) fn parse(
    xml: &[u8],
    ids: &mut IdGenerator,
    reporter: &mut Reporter,
    config: ImportConfig,
    styles: &Styles,
    pictures: &BTreeMap<String, crate::docs::model::v1::PictureBullet>,
) -> Result<Numbering, ImportError> {
    let (abstracts, nums) = parse_raw(xml, reporter, config)?;

    let mut abstract_by_key: BTreeMap<String, AbstractNumberingId> = BTreeMap::new();
    let mut abstract_numbering = DefinitionMap::default();
    for raw in abstracts {
        if abstract_by_key.contains_key(&raw.id) {
            reporter.report(b"abstractNum");
            continue;
        }
        let id = AbstractNumberingId::new(next_id(ids)?);
        let mut levels = Vec::with_capacity(raw.levels.len());
        let mut seen = BTreeSet::new();
        for level in raw.levels {
            if seen.insert(level.level) {
                levels.push(build_level(level, styles, reporter, pictures));
            }
        }
        abstract_by_key.insert(raw.id.clone(), id);
        abstract_numbering.insert(
            id,
            AbstractNumbering {
                levels,
                multi_level_type: raw.multi_level_type,
                num_style_link: resolve_style_link(
                    styles,
                    raw.num_style_link.as_deref(),
                    reporter,
                    b"numStyleLink",
                ),
                style_link: resolve_style_link(
                    styles,
                    raw.style_link.as_deref(),
                    reporter,
                    b"styleLink",
                ),
            },
        );
    }

    let mut by_num_id = BTreeMap::new();
    let mut instances = DefinitionMap::default();
    for raw in nums {
        if by_num_id.contains_key(&raw.num_id) {
            reporter.report(b"num");
            continue;
        }
        let Some(abstract_ref) = raw
            .abstract_id
            .as_deref()
            .and_then(|key| abstract_by_key.get(key))
        else {
            reporter.report(b"num");
            continue;
        };
        let id = NumberingInstanceId::new(next_id(ids)?);
        by_num_id.insert(raw.num_id, id);
        let mut overrides: Vec<NumberingOverride> = Vec::new();
        for raw_override in raw.overrides {
            let definition = raw_override
                .level
                .map(|level| build_level(level, styles, reporter, pictures));
            match overrides.iter_mut().find(|o| o.level == raw_override.ilvl) {
                Some(existing) => {
                    if let Some(start) = raw_override.start {
                        existing.start = Some(start);
                    }
                    if definition.is_some() {
                        existing.definition = definition;
                    }
                }
                None => overrides.push(NumberingOverride {
                    level: raw_override.ilvl,
                    start: raw_override.start,
                    definition,
                }),
            }
        }
        overrides.sort_by_key(|o| o.level);
        overrides.retain(|o| o.start.is_some() || o.definition.is_some());
        instances.insert(
            id,
            NumberingInstance {
                abstract_ref: *abstract_ref,
                overrides,
            },
        );
    }

    Ok(Numbering {
        by_num_id,
        abstract_numbering,
        instances,
    })
}

fn next_id(ids: &mut IdGenerator) -> Result<crate::docs::model::NodeId, ImportError> {
    ids.next_id()
        .map_err(|_| ImportError::LimitExceeded { limit: "node_ids" })
}

fn resolve_style_link(
    styles: &Styles,
    name: Option<&str>,
    reporter: &mut Reporter,
    label: &[u8],
) -> Option<crate::docs::model::v1::StyleId> {
    let name = name?;
    match styles.resolve(name, StyleKind::Paragraph) {
        Some(id) => Some(id),
        None => {
            reporter.report(label);
            None
        }
    }
}

fn build_level(
    level: RawLevel,
    styles: &Styles,
    reporter: &mut Reporter,
    pictures: &BTreeMap<String, crate::docs::model::v1::PictureBullet>,
) -> NumberingLevel {
    let picture_bullet = level
        .picture_id
        .as_ref()
        .and_then(|id| pictures.get(id))
        .copied();
    if level.picture_id.is_some() && picture_bullet.is_none() {
        reporter.report(b"lvlPicBulletId");
    }
    NumberingLevel {
        picture_bullet,
        level: level.level,
        start: level.start.min(32_767),
        num_fmt: level.num_fmt,
        lvl_text: level.lvl_text,
        lvl_jc: level.lvl_jc,
        suff: level.suff,
        is_lgl: level.is_lgl,
        paragraph_properties: level.has_paragraph.then_some(level.paragraph),
        run_properties: level.has_run.then_some(level.run),
        style_ref: None,
        lvl_restart: level.lvl_restart,
        pstyle: resolve_style_link(styles, level.pstyle.as_deref(), reporter, b"pStyle"),
        template_code: level.template_code,
        tentative: level.tentative,
    }
}

#[derive(Default)]
struct NumberingState {
    current_abstract: Option<RawAbstract>,
    current_level: Option<RawLevel>,
    current_num: Option<RawNum>,
    current_override_ilvl: Option<u8>,
    ppr_depth: u32,
    rpr_depth: u32,
    tabs_depth: u32,
    pic_bullet_depth: u32,
}

fn parse_raw(
    xml: &[u8],
    reporter: &mut Reporter,
    config: ImportConfig,
) -> Result<(Vec<RawAbstract>, Vec<RawNum>), ImportError> {
    let mut reader = Reader::from_reader(xml);
    let mut buffer = Vec::new();
    let mut abstracts = Vec::new();
    let mut nums = Vec::new();
    let mut state = NumberingState::default();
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
                on_start(
                    &mut state,
                    reporter,
                    element.local_name().as_ref(),
                    &element,
                );
            }
            Event::Empty(element) => {
                bump(&mut elements, config.max_elements)?;
                let local = element.local_name();
                on_start(&mut state, reporter, local.as_ref(), &element);
                on_end(&mut state, local.as_ref(), &mut abstracts, &mut nums);
            }
            Event::End(element) => {
                on_end(
                    &mut state,
                    element.local_name().as_ref(),
                    &mut abstracts,
                    &mut nums,
                );
                depth = depth.saturating_sub(1);
            }
            _ => {}
        }
        buffer.clear();
    }
    Ok((abstracts, nums))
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

fn on_start(
    state: &mut NumberingState,
    reporter: &mut Reporter,
    local: &[u8],
    element: &BytesStart<'_>,
) {
    if state.pic_bullet_depth > 0 {
        state.pic_bullet_depth += 1;
        return;
    }
    if state.rpr_depth > 0 {
        if let Some(level) = state.current_level.as_mut()
            && !apply_run_property(&mut level.run, local, element)
        {
            reporter.report(local);
        }
        return;
    }
    if state.ppr_depth > 0 {
        if local == b"tabs" {
            state.tabs_depth += 1;
            return;
        }
        if state.tabs_depth > 0 {
            if local != b"tab" {
                reporter.report(local);
                return;
            }
            match (state.current_level.as_mut(), tab_stop_from(element)) {
                (Some(level), Some(stop)) if level.paragraph.tabs.len() < MAX_TAB_STOPS => {
                    level.paragraph.tabs.push(stop);
                }
                _ => reporter.report(b"tab"),
            }
            return;
        }
        if let Some(level) = state.current_level.as_mut()
            && !apply_paragraph_property(&mut level.paragraph, local, element)
        {
            reporter.report(local);
        }
        return;
    }
    match local {
        b"numbering" => {}
        b"numPicBullet" => {
            state.pic_bullet_depth = 1;
        }
        b"lvlPicBulletId" => {
            set_level(state, |level| {
                level.picture_id = attribute_value(element, b"val")
            });
        }
        b"abstractNum" => {
            state.current_abstract = Some(RawAbstract {
                id: attribute_value(element, b"abstractNumId").unwrap_or_default(),
                ..RawAbstract::default()
            });
        }
        b"lvl" if state.current_abstract.is_some() || state.current_override_ilvl.is_some() => {
            report_unmodeled_attributes(reporter, local, element);
            state.current_level = Some(RawLevel {
                level: attribute_value(element, b"ilvl")
                    .and_then(|value| value.parse().ok())
                    .unwrap_or(state.current_override_ilvl.unwrap_or(0)),
                start: 1,
                template_code: attribute_value(element, b"tplc")
                    .filter(|code| NumberingLevel::is_valid_template_code(code)),
                tentative: attribute_value(element, b"tentative")
                    .is_some_and(|value| is_true(Some(&value))),
                ..RawLevel::default()
            });
        }
        b"start" if state.current_level.is_some() => {
            if let Some(level) = state.current_level.as_mut() {
                level.start = attribute_value(element, b"val")
                    .and_then(|value| value.parse().ok())
                    .unwrap_or(1);
            }
        }
        b"numFmt" if state.current_level.is_some() => {
            report_unmodeled_attributes(reporter, local, element);
            match number_format(element) {
                Some(format) => set_level(state, |level| level.num_fmt = Some(format)),
                None => reporter.report(local),
            }
        }
        b"lvlText" if state.current_level.is_some() => {
            match attribute_value(element, b"val").filter(|value| value.len() <= 255) {
                Some(text) => set_level(state, |level| level.lvl_text = Some(text)),
                None => reporter.report(local),
            }
        }
        b"lvlJc" if state.current_level.is_some() => match level_justification(element) {
            Some(justification) => set_level(state, |level| level.lvl_jc = Some(justification)),
            None => reporter.report(local),
        },
        b"suff" if state.current_level.is_some() => match level_suffix(element) {
            Some(suffix) => set_level(state, |level| level.suff = Some(suffix)),
            None => reporter.report(local),
        },
        b"isLgl" if state.current_level.is_some() => {
            let on = on_off(element);
            set_level(state, |level| level.is_lgl = on);
        }
        b"lvlRestart" if state.current_level.is_some() => {
            match attribute_value(element, b"val").and_then(|v| v.parse::<u8>().ok()) {
                Some(restart) => set_level(state, |level| level.lvl_restart = Some(restart)),
                None => reporter.report(local),
            }
        }
        b"pStyle" if state.current_level.is_some() => {
            match attribute_value(element, b"val").filter(|value| !value.is_empty()) {
                Some(name) => set_level(state, |level| level.pstyle = Some(name)),
                None => reporter.report(local),
            }
        }
        b"numStyleLink" if state.current_abstract.is_some() && state.current_level.is_none() => {
            match attribute_value(element, b"val").filter(|value| !value.is_empty()) {
                Some(name) => {
                    if let Some(abstract_num) = state.current_abstract.as_mut() {
                        abstract_num.num_style_link = Some(name);
                    }
                }
                None => reporter.report(local),
            }
        }
        b"styleLink" if state.current_abstract.is_some() && state.current_level.is_none() => {
            match attribute_value(element, b"val").filter(|value| !value.is_empty()) {
                Some(name) => {
                    if let Some(abstract_num) = state.current_abstract.as_mut() {
                        abstract_num.style_link = Some(name);
                    }
                }
                None => reporter.report(local),
            }
        }
        b"multiLevelType" if state.current_abstract.is_some() => {
            match attribute_value(element, b"val")
                .as_deref()
                .and_then(multi_level_type_from)
            {
                Some(kind) => {
                    if let Some(abstract_num) = state.current_abstract.as_mut() {
                        abstract_num.multi_level_type = Some(kind);
                    }
                }
                None => reporter.report(local),
            }
        }
        b"pPr" if state.current_level.is_some() => {
            state.ppr_depth += 1;
            set_level(state, |level| level.has_paragraph = true);
        }
        b"rPr" if state.current_level.is_some() => {
            state.rpr_depth += 1;
            set_level(state, |level| level.has_run = true);
        }
        b"num" => {
            state.current_num = Some(RawNum {
                num_id: attribute_value(element, b"numId").unwrap_or_default(),
                abstract_id: None,
                overrides: Vec::new(),
            });
        }
        b"abstractNumId" if state.current_num.is_some() => {
            if let Some(num) = state.current_num.as_mut() {
                num.abstract_id = attribute_value(element, b"val");
            }
        }
        b"lvlOverride" if state.current_num.is_some() => {
            let ilvl = attribute_value(element, b"ilvl")
                .and_then(|value| value.parse().ok())
                .unwrap_or(0);
            state.current_override_ilvl = Some(ilvl);
            if let Some(num) = state.current_num.as_mut() {
                num.overrides.push(RawOverride {
                    ilvl,
                    ..RawOverride::default()
                });
            }
        }
        b"startOverride" if state.current_num.is_some() => {
            if let (Some(num), Some(start)) = (
                state.current_num.as_mut(),
                attribute_value(element, b"val").and_then(|value| value.parse::<u16>().ok()),
            ) {
                let start = start.min(32_767);
                match num.overrides.last_mut() {
                    Some(over) if state.current_override_ilvl.is_some() => over.start = Some(start),
                    _ => num.overrides.push(RawOverride {
                        ilvl: state.current_override_ilvl.unwrap_or(0),
                        start: Some(start),
                        level: None,
                    }),
                }
            }
        }
        _ if state.current_abstract.is_some() || state.current_num.is_some() => {
            reporter.report(local);
        }
        _ => {}
    }
}

fn report_unmodeled_attributes(reporter: &mut Reporter, local: &[u8], element: &BytesStart<'_>) {
    const UNMODELED: &[(&[u8], &[u8])] = &[(b"numFmt", b"format")];
    for (element_name, attribute) in UNMODELED {
        if *element_name == local && attribute_value(element, attribute).is_some() {
            reporter.report_attribute(local, attribute);
        }
    }
    if local == b"lvl"
        && attribute_value(element, b"tplc")
            .is_some_and(|code| !NumberingLevel::is_valid_template_code(&code))
    {
        reporter.report_attribute(local, b"tplc");
    }
}

fn set_level(state: &mut NumberingState, apply: impl FnOnce(&mut RawLevel)) {
    if let Some(level) = state.current_level.as_mut() {
        apply(level);
    }
}

fn on_end(
    state: &mut NumberingState,
    local: &[u8],
    abstracts: &mut Vec<RawAbstract>,
    nums: &mut Vec<RawNum>,
) {
    if state.pic_bullet_depth > 0 {
        state.pic_bullet_depth -= 1;
        return;
    }
    match local {
        b"tabs" if state.tabs_depth > 0 => state.tabs_depth -= 1,
        b"pPr" => state.ppr_depth = state.ppr_depth.saturating_sub(1),
        b"rPr" => state.rpr_depth = state.rpr_depth.saturating_sub(1),
        b"lvl" => {
            if let Some(level) = state.current_level.take() {
                if let Some(abstract_num) = state.current_abstract.as_mut() {
                    abstract_num.levels.push(level);
                } else if let Some(num) = state.current_num.as_mut() {
                    if let Some(over) = num.overrides.last_mut() {
                        over.level = Some(level);
                    }
                }
            }
        }
        b"abstractNum" => {
            if let Some(abstract_num) = state.current_abstract.take() {
                abstracts.push(abstract_num);
            }
        }
        b"lvlOverride" => state.current_override_ilvl = None,
        b"num" => {
            if let Some(num) = state.current_num.take() {
                nums.push(num);
            }
        }
        _ => {}
    }
}

fn on_off(element: &BytesStart<'_>) -> bool {
    match attribute_value(element, b"val") {
        Some(value) => !matches!(value.as_str(), "false" | "0" | "off"),
        None => true,
    }
}

fn multi_level_type_from(value: &str) -> Option<MultiLevelType> {
    Some(match value {
        "singleLevel" => MultiLevelType::SingleLevel,
        "multilevel" => MultiLevelType::Multilevel,
        "hybridMultilevel" => MultiLevelType::HybridMultilevel,
        _ => return None,
    })
}

pub(crate) fn number_format(element: &BytesStart<'_>) -> Option<NumberFormat> {
    number_format_from_str(attribute_value(element, b"val")?)
}

pub(crate) fn number_format_from_str(value: String) -> Option<NumberFormat> {
    if value.is_empty() {
        return None;
    }
    Some(match value.as_str() {
        "decimal" => NumberFormat::Decimal,
        "bullet" => NumberFormat::Bullet,
        "lowerRoman" => NumberFormat::LowerRoman,
        "upperRoman" => NumberFormat::UpperRoman,
        "lowerLetter" => NumberFormat::LowerLetter,
        "upperLetter" => NumberFormat::UpperLetter,
        "ordinal" => NumberFormat::Ordinal,
        "cardinalText" => NumberFormat::CardinalText,
        "ordinalText" => NumberFormat::OrdinalText,
        "decimalZero" => NumberFormat::DecimalZero,
        "none" => NumberFormat::None,
        _ if value.len() <= 64 => NumberFormat::Other(value),
        _ => return None,
    })
}

fn level_justification(element: &BytesStart<'_>) -> Option<LevelJustification> {
    match attribute_value(element, b"val").as_deref() {
        Some("left" | "start") => Some(LevelJustification::Start),
        Some("center") => Some(LevelJustification::Center),
        Some("right" | "end") => Some(LevelJustification::End),
        _ => None,
    }
}

fn level_suffix(element: &BytesStart<'_>) -> Option<LevelSuffix> {
    match attribute_value(element, b"val").as_deref() {
        Some("tab") => Some(LevelSuffix::Tab),
        Some("space") => Some(LevelSuffix::Space),
        Some("nothing") => Some(LevelSuffix::Nothing),
        _ => None,
    }
}
