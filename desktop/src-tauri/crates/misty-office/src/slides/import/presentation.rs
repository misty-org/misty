use std::collections::{HashMap, HashSet};

use crate::slides::model::presentation::{
    COORDINATE_MIN, CommonSlideViewProperties, CommonViewProperties, Coordinate, CustomShow,
    CustomerDataList, Deck, EmbeddedFont, Guide, HtmlPublishProperties, Kinsoku, ModifyVerifier,
    NormalViewPortion, NormalViewProperties, OutlineSlide, OutlineViewProperties,
    POSITIVE_COORDINATE_MAX, Percentage, PhotoAlbum, Point, PositiveSize, Presentation,
    PresentationProperties, PrintProperties, Ratio, SLIDE_ID_MAX, SLIDE_ID_MIN,
    SLIDE_MASTER_ID_MIN, SLIDE_SIZE_MAX, SLIDE_SIZE_MIN, Scale, ShowProperties, ShowType, SlideId,
    SlideListChoice, SlideMasterId, SlideSize, SorterViewProperties, TextFont, ViewProperties,
    WebProperties,
};
use crate::slides::model::properties::DocumentProperties;
use crate::slides::ooxml::{
    OoxmlError, PresentationPackage, Relationship, TargetMode, XmlTree, part_names_equivalent,
    resolve_internal,
};

use crate::slides::import::color::Findings as ColorFindings;
use crate::slides::import::properties::{
    Elem, Findings, ImportError, ImportFindingKind, ImportLimits, Reader, import_app_properties,
    import_core_properties, import_custom_properties, ns,
};
use crate::slides::import::text::{TextCounts, TextReader};

const TRANSITIONAL_RELS: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/";
const STRICT_RELS: &str = "http://purl.oclc.org/ooxml/officeDocument/relationships/";

pub mod rel_types {
    pub const CORE: &[&str] =
        &["http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties"];
    pub const APP: &[&str] = &[
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships/extended-properties",
        "http://purl.oclc.org/ooxml/officeDocument/relationships/extendedProperties",
    ];
    pub const CUSTOM: &[&str] = &[
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships/custom-properties",
        "http://purl.oclc.org/ooxml/officeDocument/relationships/customProperties",
    ];
    pub const PRES_PROPS: &[&str] = &[
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships/presProps",
        "http://purl.oclc.org/ooxml/officeDocument/relationships/presProps",
    ];
    pub const VIEW_PROPS: &[&str] = &[
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships/viewProps",
        "http://purl.oclc.org/ooxml/officeDocument/relationships/viewProps",
    ];
}

#[derive(Debug)]
pub struct Rels<'a>(HashMap<&'a str, &'a Relationship>);

impl<'a> Rels<'a> {
    pub fn new(rels: &'a [Relationship]) -> Self {
        Self(rels.iter().map(|r| (r.id.as_str(), r)).collect())
    }

    pub fn contains(&self, id: &str) -> bool {
        self.0.contains_key(id)
    }

    fn check(&self, r: &mut Reader<'_>, el: &Elem, id: &str, expected: Option<&str>) {
        let Some(rel) = self.0.get(id) else {
            r.note(ImportFindingKind::DanglingRelationship, el, Some("r:id"));
            return;
        };
        if let Some(expected) = expected {
            let suffix = rel
                .rel_type
                .strip_prefix(TRANSITIONAL_RELS)
                .or_else(|| rel.rel_type.strip_prefix(STRICT_RELS));
            if suffix != Some(expected) || rel.mode != TargetMode::Internal {
                r.note(ImportFindingKind::WrongRelationship, el, Some("r:id"));
            }
        }
    }
}

fn rel_id(
    r: &mut Reader<'_>,
    el: &mut Elem,
    rels: &Rels<'_>,
    expected: Option<&str>,
) -> Result<Option<String>, ImportError> {
    let value = el.take_ns(ns::REL, "id");
    let Some(value) = value else {
        r.note(ImportFindingKind::MissingRequired, el, Some("r:id"));
        return Ok(None);
    };
    rels.check(r, el, &value, expected);
    Ok(Some(value))
}

pub fn read_slide_id(
    r: &mut Reader<'_>,
    el: &Elem,
    rels: &Rels<'_>,
) -> Result<Option<SlideId>, ImportError> {
    let mut el = el.clone();
    let id = r.required::<u32>(&mut el, "id", |_| true)?;
    if id.is_some_and(|v| !(SLIDE_ID_MIN..=SLIDE_ID_MAX).contains(&v)) {
        r.note(ImportFindingKind::OutOfRange, &el, Some("id"));
    }
    let rel_id = rel_id(r, &mut el, rels, Some("slide"))?;
    r.finish(&el);
    retained_children(r, &el)?;
    Ok(id.zip(rel_id).map(|(id, rel_id)| SlideId { id, rel_id }))
}

pub fn read_master_id(
    r: &mut Reader<'_>,
    el: &Elem,
    rels: &Rels<'_>,
) -> Result<Option<SlideMasterId>, ImportError> {
    let mut el = el.clone();
    let raw = el.take("id");
    let id = match raw {
        None => None,
        Some(raw) => {
            let parsed = <u32 as crate::slides::model::properties::Lexical>::parse_lexical(&raw);
            match parsed {
                None => {
                    r.note(ImportFindingKind::MalformedValue, &el, Some("id"));
                    return Ok(None);
                }
                Some(v) => {
                    if v < SLIDE_MASTER_ID_MIN {
                        r.note(ImportFindingKind::OutOfRange, &el, Some("id"));
                    }
                    Some(v)
                }
            }
        }
    };
    let rel_id = rel_id(r, &mut el, rels, Some("slideMaster"))?;
    r.finish(&el);
    retained_children(r, &el)?;
    Ok(rel_id.map(|rel_id| SlideMasterId { id, rel_id }))
}

pub fn read_rel_only(
    r: &mut Reader<'_>,
    el: &Elem,
    rels: &Rels<'_>,
    expected: Option<&str>,
) -> Result<Option<String>, ImportError> {
    let mut el = el.clone();
    let id = rel_id(r, &mut el, rels, expected)?;
    r.finish(&el);
    retained_children(r, &el)?;
    Ok(id)
}

fn retained_children(r: &mut Reader<'_>, el: &Elem) -> Result<(), ImportError> {
    for child in r.children(el)? {
        r.retained(&child);
    }
    Ok(())
}

fn seen_before(r: &mut Reader<'_>, seen: &mut HashSet<String>, el: &Elem) -> bool {
    if seen.insert(el.local.clone()) {
        false
    } else {
        r.note(ImportFindingKind::DuplicateElement, el, None);
        true
    }
}

pub fn read_positive_size(
    r: &mut Reader<'_>,
    el: &Elem,
) -> Result<Option<PositiveSize>, ImportError> {
    let mut el = el.clone();
    let range = |v: &i64| (0..=POSITIVE_COORDINATE_MAX).contains(v);
    let cx = r.required::<i64>(&mut el, "cx", range)?;
    let cy = r.required::<i64>(&mut el, "cy", range)?;
    r.finish_leaf(&el)?;
    Ok(cx.zip(cy).map(|(cx, cy)| PositiveSize { cx, cy }))
}

pub fn read_slide_size(r: &mut Reader<'_>, el: &Elem) -> Result<Option<SlideSize>, ImportError> {
    let mut el = el.clone();
    let range = |v: &i32| (SLIDE_SIZE_MIN..=SLIDE_SIZE_MAX).contains(v);
    let cx = r.required::<i32>(&mut el, "cx", range)?;
    let cy = r.required::<i32>(&mut el, "cy", range)?;
    let size_type = r.attr(&mut el, "type")?;
    r.finish_leaf(&el)?;
    Ok(cx.zip(cy).map(|(cx, cy)| SlideSize { cx, cy, size_type }))
}

pub(crate) fn read_text_font(
    r: &mut Reader<'_>,
    el: &Elem,
) -> Result<Option<TextFont>, ImportError> {
    let mut el = el.clone();
    let typeface = r.required::<String>(&mut el, "typeface", |_| true)?;
    let panose = r.attr_in::<String>(&mut el, "panose", |p| {
        p.len() == 20 && p.bytes().all(|b| b.is_ascii_hexdigit())
    })?;
    let pitch_family = r.attr(&mut el, "pitchFamily")?;
    let charset = r.attr(&mut el, "charset")?;
    r.finish_leaf(&el)?;
    Ok(typeface.map(|typeface| TextFont {
        typeface,
        panose,
        pitch_family,
        charset,
    }))
}

pub fn read_embedded_font(
    r: &mut Reader<'_>,
    el: &Elem,
    rels: &Rels<'_>,
) -> Result<Option<EmbeddedFont>, ImportError> {
    let mut font = None;
    let mut entry = EmbeddedFont::default();
    let mut seen = HashSet::new();
    r.finish(el);
    for child in r.children(el)? {
        if !child.in_namespace(ns::PML) {
            r.retained(&child);
            continue;
        }
        if seen_before(r, &mut seen, &child) {
            continue;
        }
        match child.local.as_str() {
            "font" => font = read_text_font(r, &child)?,
            "regular" => entry.regular = read_rel_only(r, &child, rels, Some("font"))?,
            "bold" => entry.bold = read_rel_only(r, &child, rels, Some("font"))?,
            "italic" => entry.italic = read_rel_only(r, &child, rels, Some("font"))?,
            "boldItalic" => entry.bold_italic = read_rel_only(r, &child, rels, Some("font"))?,
            _ => r.retained(&child),
        }
    }
    let Some(font) = font else {
        r.note(ImportFindingKind::MissingRequired, el, Some("font"));
        return Ok(None);
    };
    entry.font = font;
    Ok(Some(entry))
}

pub fn read_custom_show(
    r: &mut Reader<'_>,
    el: &Elem,
    rels: &Rels<'_>,
    budget: &mut usize,
) -> Result<Option<CustomShow>, ImportError> {
    let mut el = el.clone();
    let name = r.required::<String>(&mut el, "name", |_| true)?;
    let id = r.required::<u32>(&mut el, "id", |_| true)?;
    r.finish(&el);
    let mut slides = Vec::new();
    let mut seen = HashSet::new();
    for child in r.children(&el)? {
        if !child.is(ns::PML, "sldLst") {
            r.retained(&child);
            continue;
        }
        if seen_before(r, &mut seen, &child) {
            continue;
        }
        r.finish(&child);
        for sld in r.children(&child)? {
            if !sld.is(ns::PML, "sld") {
                r.retained(&sld);
                continue;
            }
            *budget = budget
                .checked_sub(1)
                .ok_or_else(|| r.too_many("custom show slides", r.limits.max_custom_show_slides))?;
            if let Some(rel) = read_rel_only(r, &sld, rels, Some("slide"))? {
                slides.push(rel);
            }
        }
    }
    Ok(name
        .zip(id)
        .map(|(name, id)| CustomShow { name, id, slides }))
}

fn read_photo_album(r: &mut Reader<'_>, el: &Elem) -> Result<PhotoAlbum, ImportError> {
    let mut el = el.clone();
    let album = PhotoAlbum {
        bw: r.attr(&mut el, "bw")?,
        show_captions: r.attr(&mut el, "showCaptions")?,
        layout: r.attr(&mut el, "layout")?,
        frame: r.attr(&mut el, "frame")?,
    };
    r.finish(&el);
    retained_children(r, &el)?;
    Ok(album)
}

pub fn read_kinsoku(r: &mut Reader<'_>, el: &Elem) -> Result<Option<Kinsoku>, ImportError> {
    let mut el = el.clone();
    let lang = r.attr(&mut el, "lang")?;
    let start = r.required::<String>(&mut el, "invalStChars", |_| true)?;
    let end = r.required::<String>(&mut el, "invalEndChars", |_| true)?;
    r.finish_leaf(&el)?;
    Ok(start.zip(end).map(|(start, end)| Kinsoku {
        lang,
        invalid_start_chars: start,
        invalid_end_chars: end,
    }))
}

fn read_modify_verifier(r: &mut Reader<'_>, el: &Elem) -> Result<ModifyVerifier, ImportError> {
    let mut el = el.clone();
    let v = ModifyVerifier {
        algorithm_name: r.attr(&mut el, "algorithmName")?,
        hash_value: r.attr(&mut el, "hashValue")?,
        salt_value: r.attr(&mut el, "saltValue")?,
        spin_value: r.attr(&mut el, "spinValue")?,
        crypt_provider_type: r.attr(&mut el, "cryptProviderType")?,
        crypt_algorithm_class: r.attr(&mut el, "cryptAlgorithmClass")?,
        crypt_algorithm_type: r.attr(&mut el, "cryptAlgorithmType")?,
        crypt_algorithm_sid: r.attr(&mut el, "cryptAlgorithmSid")?,
        spin_count: r.attr(&mut el, "spinCount")?,
        salt_data: r.attr(&mut el, "saltData")?,
        hash_data: r.attr(&mut el, "hashData")?,
        crypt_provider: r.attr(&mut el, "cryptProvider")?,
        alg_id_ext: r.attr(&mut el, "algIdExt")?,
        alg_id_ext_source: r.attr(&mut el, "algIdExtSource")?,
        crypt_provider_type_ext: r.attr(&mut el, "cryptProviderTypeExt")?,
        crypt_provider_type_ext_source: r.attr(&mut el, "cryptProviderTypeExtSource")?,
    };
    r.finish_leaf(&el)?;
    Ok(v)
}

fn read_customer_data(
    r: &mut Reader<'_>,
    el: &Elem,
    rels: &Rels<'_>,
) -> Result<CustomerDataList, ImportError> {
    r.finish(el);
    let mut list = CustomerDataList::default();
    for child in r.bounded_children(el, r.limits.max_customer_data, "customer data")? {
        if child.is(ns::PML, "custData") {
            if let Some(id) = read_rel_only(r, &child, rels, None)? {
                list.customer_data.push(id);
            }
        } else if child.is(ns::PML, "tags") {
            if list.tags.is_some() {
                r.note(ImportFindingKind::DuplicateElement, &child, None);
            } else {
                list.tags = read_rel_only(r, &child, rels, Some("tags"))?;
            }
        } else {
            r.retained(&child);
        }
    }
    Ok(list)
}

pub fn import_presentation(
    tree: &XmlTree,
    part: &str,
    rels: &[Relationship],
    limits: &ImportLimits,
    findings: &mut Findings,
) -> Result<Presentation, ImportError> {
    let mut color = ColorFindings::default();
    import_presentation_with_colors(tree, part, rels, limits, findings, &mut color)
}

pub fn import_presentation_with_colors(
    tree: &XmlTree,
    part: &str,
    rels: &[Relationship],
    limits: &ImportLimits,
    findings: &mut Findings,
    color: &mut ColorFindings,
) -> Result<Presentation, ImportError> {
    let mut r = Reader::new(tree, part, limits, findings);
    let r = &mut r;
    let rel_list = rels;
    let rels = Rels::new(rels);
    let mut root = r.root(ns::PML, "presentation")?;
    let mut p = Presentation {
        server_zoom: r.attr(&mut root, "serverZoom")?,
        first_slide_num: r.attr(&mut root, "firstSlideNum")?,
        show_special_pls_on_title_sld: r.attr(&mut root, "showSpecialPlsOnTitleSld")?,
        rtl: r.attr(&mut root, "rtl")?,
        remove_personal_info_on_save: r.attr(&mut root, "removePersonalInfoOnSave")?,
        compat_mode: r.attr(&mut root, "compatMode")?,
        strict_first_and_last_chars: r.attr(&mut root, "strictFirstAndLastChars")?,
        embed_true_type_fonts: r.attr(&mut root, "embedTrueTypeFonts")?,
        save_subset_fonts: r.attr(&mut root, "saveSubsetFonts")?,
        auto_compress_pictures: r.attr(&mut root, "autoCompressPictures")?,
        bookmark_id_seed: r.attr_in(&mut root, "bookmarkIdSeed", |v: &u32| {
            (1..=SLIDE_ID_MAX).contains(v)
        })?,
        conformance: r.attr(&mut root, "conformance")?,
        ..Presentation::default()
    };
    r.finish(&root);
    let mut seen = HashSet::new();
    for el in r.children(&root)? {
        if !el.in_namespace(ns::PML) {
            r.retained(&el);
            continue;
        }
        if seen_before(r, &mut seen, &el) {
            continue;
        }
        match el.local.as_str() {
            "sldMasterIdLst" => {
                r.finish(&el);
                let mut list = Vec::new();
                for c in r.bounded_children(&el, limits.max_masters, "slide masters")? {
                    if !c.is(ns::PML, "sldMasterId") {
                        r.retained(&c);
                    } else if let Some(m) = read_master_id(r, &c, &rels)? {
                        list.push(m);
                    }
                }
                check_unique(r, &el, list.iter().filter_map(|m| m.id));
                p.slide_masters = Some(list);
            }
            "notesMasterIdLst" => {
                p.notes_masters = Some(read_master_refs(
                    r,
                    &el,
                    &rels,
                    "notesMasterId",
                    "notesMaster",
                )?);
            }
            "handoutMasterIdLst" => {
                p.handout_masters = Some(read_master_refs(
                    r,
                    &el,
                    &rels,
                    "handoutMasterId",
                    "handoutMaster",
                )?);
            }
            "sldIdLst" => {
                r.finish(&el);
                let mut list = Vec::new();
                for c in r.bounded_children(&el, limits.max_slides, "slides")? {
                    if !c.is(ns::PML, "sldId") {
                        r.retained(&c);
                    } else if let Some(s) = read_slide_id(r, &c, &rels)? {
                        list.push(s);
                    }
                }
                check_unique(r, &el, list.iter().map(|s| s.id));
                p.slides = Some(list);
            }
            "sldSz" => p.slide_size = read_slide_size(r, &el)?,
            "notesSz" => p.notes_size = read_positive_size(r, &el)?,
            "smartTags" => p.smart_tags = read_rel_only(r, &el, &rels, None)?,
            "embeddedFontLst" => {
                r.finish(&el);
                let mut list = Vec::new();
                for c in r.bounded_children(&el, limits.max_embedded_fonts, "embedded fonts")? {
                    if !c.is(ns::PML, "embeddedFont") {
                        r.retained(&c);
                    } else if let Some(f) = read_embedded_font(r, &c, &rels)? {
                        list.push(f);
                    }
                }
                p.embedded_fonts = Some(list);
            }
            "custShowLst" => {
                r.finish(&el);
                let mut list = Vec::new();
                let mut budget = limits.max_custom_show_slides;
                for c in r.bounded_children(&el, limits.max_custom_shows, "custom shows")? {
                    if !c.is(ns::PML, "custShow") {
                        r.retained(&c);
                    } else if let Some(s) = read_custom_show(r, &c, &rels, &mut budget)? {
                        list.push(s);
                    }
                }
                check_unique(r, &el, list.iter().map(|s| s.id));
                p.custom_shows = Some(list);
            }
            "photoAlbum" => p.photo_album = Some(read_photo_album(r, &el)?),
            "custDataLst" => p.customer_data = Some(read_customer_data(r, &el, &rels)?),
            "kinsoku" => p.kinsoku = read_kinsoku(r, &el)?,
            "modifyVerifier" => p.modify_verifier = Some(read_modify_verifier(r, &el)?),
            "defaultTextStyle" => {
                let mut text = TextReader {
                    r: &mut *r,
                    rels: rel_list,
                    color: &mut *color,
                    counts: &mut TextCounts::default(),
                    drawing: crate::slides::import::drawing::DrawingLimits::default(),
                };
                p.default_text_style = Some(text.list_style(&el)?);
            }
            "extLst" => {
                p.sections = crate::slides::import::section::read_presentation_extensions(
                    r,
                    &el,
                    &crate::slides::import::comment::ReviewLimits::default(),
                )?;
            }
            _ => r.retained(&el),
        }
    }
    Ok(p)
}

fn read_master_refs(
    r: &mut Reader<'_>,
    el: &Elem,
    rels: &Rels<'_>,
    child_name: &str,
    rel_type: &str,
) -> Result<Vec<String>, ImportError> {
    r.finish(el);
    let mut list = Vec::new();
    for c in r.bounded_children(el, r.limits.max_masters, "masters")? {
        if !c.is(ns::PML, child_name) {
            r.retained(&c);
        } else if let Some(id) = read_rel_only(r, &c, rels, Some(rel_type))? {
            if !list.is_empty() {
                r.note(ImportFindingKind::DuplicateElement, &c, None);
            }
            list.push(id);
        }
    }
    Ok(list)
}

fn check_unique(r: &mut Reader<'_>, el: &Elem, ids: impl Iterator<Item = u32>) {
    let mut seen = HashSet::new();
    for id in ids {
        if !seen.insert(id) {
            r.note(ImportFindingKind::DuplicateId, el, Some("id"));
            return;
        }
    }
}

fn read_slide_list_choice(
    r: &mut Reader<'_>,
    el: &Elem,
) -> Result<Option<Option<SlideListChoice>>, ImportError> {
    let mut el = el.clone();
    let choice = match el.local.as_str() {
        "sldAll" => Some(SlideListChoice::All),
        "sldRg" => {
            let start = r.required::<u32>(&mut el, "st", |_| true)?;
            let end = r.required::<u32>(&mut el, "end", |_| true)?;
            let range = start.zip(end);
            if range.is_some_and(|(s, e)| s > e) {
                r.note(ImportFindingKind::OutOfRange, &el, Some("end"));
            }
            range.map(|(start, end)| SlideListChoice::Range { start, end })
        }
        "custShow" => r
            .required::<u32>(&mut el, "id", |_| true)?
            .map(SlideListChoice::CustomShow),
        _ => return Ok(None),
    };
    r.finish_leaf(&el)?;
    Ok(Some(choice))
}

fn read_html_publish(
    r: &mut Reader<'_>,
    el: &Elem,
    rels: &Rels<'_>,
) -> Result<HtmlPublishProperties, ImportError> {
    let mut el = el.clone();
    let mut h = HtmlPublishProperties {
        show_speaker_notes: r.attr(&mut el, "showSpeakerNotes")?,
        target: r.attr(&mut el, "target")?,
        title: r.attr(&mut el, "title")?,
        rel_id: rel_id(r, &mut el, rels, Some("htmlPubSaveAs"))?,
        slide_list: None,
    };
    r.finish(&el);
    let mut chosen = false;
    for child in r.children(&el)? {
        if !child.in_namespace(ns::PML) {
            r.retained(&child);
            continue;
        }
        match read_slide_list_choice(r, &child)? {
            Some(_) if chosen => r.note(ImportFindingKind::DuplicateElement, &child, None),
            Some(choice) => {
                chosen = true;
                h.slide_list = choice;
            }
            None => r.retained(&child),
        }
    }
    Ok(h)
}

fn read_web(r: &mut Reader<'_>, el: &Elem) -> Result<WebProperties, ImportError> {
    let mut el = el.clone();
    let w = WebProperties {
        show_animation: r.attr(&mut el, "showAnimation")?,
        resize_graphics: r.attr(&mut el, "resizeGraphics")?,
        allow_png: r.attr(&mut el, "allowPng")?,
        rely_on_vml: r.attr(&mut el, "relyOnVml")?,
        organize_in_folders: r.attr(&mut el, "organizeInFolders")?,
        use_long_filenames: r.attr(&mut el, "useLongFilenames")?,
        image_size: r.attr(&mut el, "imgSz")?,
        encoding: r.attr(&mut el, "encoding")?,
        color: r.attr(&mut el, "clr")?,
    };
    r.finish(&el);
    retained_children(r, &el)?;
    Ok(w)
}

fn read_print(r: &mut Reader<'_>, el: &Elem) -> Result<PrintProperties, ImportError> {
    let mut el = el.clone();
    let p = PrintProperties {
        print_what: r.attr(&mut el, "prnWhat")?,
        color_mode: r.attr(&mut el, "clrMode")?,
        hidden_slides: r.attr(&mut el, "hiddenSlides")?,
        scale_to_fit_paper: r.attr(&mut el, "scaleToFitPaper")?,
        frame_slides: r.attr(&mut el, "frameSlides")?,
    };
    r.finish(&el);
    retained_children(r, &el)?;
    Ok(p)
}

fn read_show(r: &mut Reader<'_>, el: &Elem) -> Result<ShowProperties, ImportError> {
    let mut el = el.clone();
    let mut s = ShowProperties {
        loop_show: r.attr(&mut el, "loop")?,
        show_narration: r.attr(&mut el, "showNarration")?,
        show_animation: r.attr(&mut el, "showAnimation")?,
        use_timings: r.attr(&mut el, "useTimings")?,
        show_type: None,
        slide_list: None,
    };
    r.finish(&el);
    let (mut typed, mut listed) = (false, false);
    for mut child in r.children(&el)? {
        if !child.in_namespace(ns::PML) {
            r.retained(&child);
            continue;
        }
        let show_type = match child.local.as_str() {
            "present" => Some(ShowType::Present),
            "browse" => Some(ShowType::Browse {
                show_scrollbar: r.attr(&mut child, "showScrollbar")?,
            }),
            "kiosk" => Some(ShowType::Kiosk {
                restart: r.attr(&mut child, "restart")?,
            }),
            _ => None,
        };
        if let Some(show_type) = show_type {
            if typed {
                r.note(ImportFindingKind::DuplicateElement, &child, None);
            } else {
                typed = true;
                s.show_type = Some(show_type);
            }
            r.finish_leaf(&child)?;
            continue;
        }
        match read_slide_list_choice(r, &child)? {
            Some(_) if listed => r.note(ImportFindingKind::DuplicateElement, &child, None),
            Some(choice) => {
                listed = true;
                s.slide_list = choice;
            }
            None => r.retained(&child),
        }
    }
    Ok(s)
}

pub fn import_presentation_properties(
    tree: &XmlTree,
    part: &str,
    rels: &[Relationship],
    limits: &ImportLimits,
    findings: &mut Findings,
) -> Result<PresentationProperties, ImportError> {
    let mut r = Reader::new(tree, part, limits, findings);
    let r = &mut r;
    let rels = Rels::new(rels);
    let root = r.root(ns::PML, "presentationPr")?;
    r.finish(&root);
    let mut p = PresentationProperties::default();
    let mut seen = HashSet::new();
    for el in r.children(&root)? {
        if !el.in_namespace(ns::PML) {
            r.retained(&el);
            continue;
        }
        if seen_before(r, &mut seen, &el) {
            continue;
        }
        match el.local.as_str() {
            "htmlPubPr" => p.html_publish = Some(read_html_publish(r, &el, &rels)?),
            "webPr" => p.web = Some(read_web(r, &el)?),
            "prnPr" => p.print = Some(read_print(r, &el)?),
            "showPr" => p.show = Some(read_show(r, &el)?),
            _ => r.retained(&el),
        }
    }
    Ok(p)
}

fn read_ratio(r: &mut Reader<'_>, el: &Elem) -> Result<Option<Ratio>, ImportError> {
    let mut el = el.clone();
    let n = r.required::<i64>(&mut el, "n", |_| true)?;
    let d = r.required::<i64>(&mut el, "d", |_| true)?;
    r.finish_leaf(&el)?;
    Ok(n.zip(d).map(|(n, d)| Ratio { n, d }))
}

fn read_scale(r: &mut Reader<'_>, el: &Elem) -> Result<Option<Scale>, ImportError> {
    r.finish(el);
    let (mut x, mut y) = (None, None);
    let mut seen = HashSet::new();
    for child in r.children(el)? {
        if !child.in_namespace(ns::DML) {
            r.retained(&child);
            continue;
        }
        if seen_before(r, &mut seen, &child) {
            continue;
        }
        match child.local.as_str() {
            "sx" => x = read_ratio(r, &child)?,
            "sy" => y = read_ratio(r, &child)?,
            _ => r.retained(&child),
        }
    }
    let scale = x.zip(y).map(|(x, y)| Scale { x, y });
    if scale.is_none() {
        r.note(ImportFindingKind::MissingRequired, el, None);
    }
    Ok(scale)
}

fn read_point(r: &mut Reader<'_>, el: &Elem) -> Result<Option<Point>, ImportError> {
    let mut el = el.clone();
    let range = |c: &Coordinate| (COORDINATE_MIN..=POSITIVE_COORDINATE_MAX).contains(&c.0);
    let x = r.required::<Coordinate>(&mut el, "x", range)?;
    let y = r.required::<Coordinate>(&mut el, "y", range)?;
    r.finish_leaf(&el)?;
    Ok(x.zip(y).map(|(x, y)| Point { x, y }))
}

pub fn read_common_view(
    r: &mut Reader<'_>,
    el: &Elem,
) -> Result<CommonViewProperties, ImportError> {
    let mut el = el.clone();
    let mut v = CommonViewProperties {
        var_scale: r.attr(&mut el, "varScale")?,
        scale: None,
        origin: None,
    };
    r.finish(&el);
    let mut seen = HashSet::new();
    for child in r.children(&el)? {
        if !child.in_namespace(ns::PML) {
            r.retained(&child);
            continue;
        }
        if seen_before(r, &mut seen, &child) {
            continue;
        }
        match child.local.as_str() {
            "scale" => v.scale = read_scale(r, &child)?,
            "origin" => v.origin = read_point(r, &child)?,
            _ => r.retained(&child),
        }
    }
    Ok(v)
}

pub fn read_guide(r: &mut Reader<'_>, el: &Elem) -> Result<Guide, ImportError> {
    let mut el = el.clone();
    let range = |c: &Coordinate| i32::try_from(c.0).is_ok();
    let g = Guide {
        orient: r.attr(&mut el, "orient")?,
        pos: r.attr_in(&mut el, "pos", range)?,
    };
    r.finish_leaf(&el)?;
    Ok(g)
}

fn read_common_slide_view(
    r: &mut Reader<'_>,
    el: &Elem,
) -> Result<CommonSlideViewProperties, ImportError> {
    let mut el = el.clone();
    let mut v = CommonSlideViewProperties {
        snap_to_grid: r.attr(&mut el, "snapToGrid")?,
        snap_to_objects: r.attr(&mut el, "snapToObjects")?,
        show_guides: r.attr(&mut el, "showGuides")?,
        ..CommonSlideViewProperties::default()
    };
    r.finish(&el);
    let mut seen = HashSet::new();
    for child in r.children(&el)? {
        if !child.in_namespace(ns::PML) {
            r.retained(&child);
            continue;
        }
        if seen_before(r, &mut seen, &child) {
            continue;
        }
        match child.local.as_str() {
            "cViewPr" => v.common = Some(read_common_view(r, &child)?),
            "guideLst" => {
                r.finish(&child);
                let mut guides = Vec::new();
                for g in r.bounded_children(&child, r.limits.max_guides, "guides")? {
                    if g.is(ns::PML, "guide") {
                        guides.push(read_guide(r, &g)?);
                    } else {
                        r.retained(&g);
                    }
                }
                v.guides = Some(guides);
            }
            _ => r.retained(&child),
        }
    }
    Ok(v)
}

fn holder_child(r: &mut Reader<'_>, el: &Elem, name: &str) -> Result<Option<Elem>, ImportError> {
    r.finish(el);
    let mut found = None;
    for child in r.children(el)? {
        if !child.is(ns::PML, name) {
            r.retained(&child);
        } else if found.is_some() {
            r.note(ImportFindingKind::DuplicateElement, &child, None);
        } else {
            found = Some(child);
        }
    }
    Ok(found)
}

fn read_normal_portion(
    r: &mut Reader<'_>,
    el: &Elem,
) -> Result<Option<NormalViewPortion>, ImportError> {
    let mut el = el.clone();
    let size = r.required::<Percentage>(&mut el, "sz", |p| (0..=100_000).contains(&p.0))?;
    let auto_adjust = r.attr(&mut el, "autoAdjust")?;
    r.finish_leaf(&el)?;
    Ok(size.map(|size| NormalViewPortion { size, auto_adjust }))
}

fn read_normal_view(r: &mut Reader<'_>, el: &Elem) -> Result<NormalViewProperties, ImportError> {
    let mut el = el.clone();
    let mut v = NormalViewProperties {
        show_outline_icons: r.attr(&mut el, "showOutlineIcons")?,
        snap_vert_splitter: r.attr(&mut el, "snapVertSplitter")?,
        vert_bar_state: r.attr(&mut el, "vertBarState")?,
        horz_bar_state: r.attr(&mut el, "horzBarState")?,
        prefer_single_view: r.attr(&mut el, "preferSingleView")?,
        restored_left: None,
        restored_top: None,
    };
    r.finish(&el);
    let mut seen = HashSet::new();
    for child in r.children(&el)? {
        if !child.in_namespace(ns::PML) {
            r.retained(&child);
            continue;
        }
        if seen_before(r, &mut seen, &child) {
            continue;
        }
        match child.local.as_str() {
            "restoredLeft" => v.restored_left = read_normal_portion(r, &child)?,
            "restoredTop" => v.restored_top = read_normal_portion(r, &child)?,
            _ => r.retained(&child),
        }
    }
    Ok(v)
}

pub fn read_outline_slide(
    r: &mut Reader<'_>,
    el: &Elem,
    rels: &Rels<'_>,
) -> Result<Option<OutlineSlide>, ImportError> {
    let mut el = el.clone();
    let rel = rel_id(r, &mut el, rels, Some("slide"))?;
    let collapse = r.attr(&mut el, "collapse")?;
    r.finish_leaf(&el)?;
    Ok(rel.map(|rel_id| OutlineSlide { rel_id, collapse }))
}

fn read_outline_view(
    r: &mut Reader<'_>,
    el: &Elem,
    rels: &Rels<'_>,
) -> Result<OutlineViewProperties, ImportError> {
    r.finish(el);
    let mut v = OutlineViewProperties::default();
    let mut seen = HashSet::new();
    for child in r.children(el)? {
        if !child.in_namespace(ns::PML) {
            r.retained(&child);
            continue;
        }
        if seen_before(r, &mut seen, &child) {
            continue;
        }
        match child.local.as_str() {
            "cViewPr" => v.common = Some(read_common_view(r, &child)?),
            "sldLst" => {
                r.finish(&child);
                let mut slides = Vec::new();
                for s in r.bounded_children(&child, r.limits.max_slides, "outline slides")? {
                    if !s.is(ns::PML, "sld") {
                        r.retained(&s);
                    } else if let Some(entry) = read_outline_slide(r, &s, rels)? {
                        slides.push(entry);
                    }
                }
                v.slides = Some(slides);
            }
            _ => r.retained(&child),
        }
    }
    Ok(v)
}

fn read_sorter_view(r: &mut Reader<'_>, el: &Elem) -> Result<SorterViewProperties, ImportError> {
    let mut el = el.clone();
    let show_formatting = r.attr(&mut el, "showFormatting")?;
    let common = holder_child(r, &el, "cViewPr")?;
    let common = common.map(|c| read_common_view(r, &c)).transpose()?;
    Ok(SorterViewProperties {
        show_formatting,
        common,
    })
}

pub fn import_view_properties(
    tree: &XmlTree,
    part: &str,
    rels: &[Relationship],
    limits: &ImportLimits,
    findings: &mut Findings,
) -> Result<ViewProperties, ImportError> {
    let mut r = Reader::new(tree, part, limits, findings);
    let r = &mut r;
    let rels = Rels::new(rels);
    let mut root = r.root(ns::PML, "viewPr")?;
    let mut v = ViewProperties {
        last_view: r.attr(&mut root, "lastView")?,
        show_comments: r.attr(&mut root, "showComments")?,
        ..ViewProperties::default()
    };
    r.finish(&root);
    let mut seen = HashSet::new();
    for el in r.children(&root)? {
        if !el.in_namespace(ns::PML) {
            r.retained(&el);
            continue;
        }
        if seen_before(r, &mut seen, &el) {
            continue;
        }
        match el.local.as_str() {
            "normalViewPr" => v.normal = Some(read_normal_view(r, &el)?),
            "slideViewPr" => {
                let inner = holder_child(r, &el, "cSldViewPr")?;
                v.slide = inner.map(|c| read_common_slide_view(r, &c)).transpose()?;
            }
            "outlineViewPr" => v.outline = Some(read_outline_view(r, &el, &rels)?),
            "notesTextViewPr" => {
                let inner = holder_child(r, &el, "cViewPr")?;
                v.notes_text = inner.map(|c| read_common_view(r, &c)).transpose()?;
            }
            "sorterViewPr" => v.sorter = Some(read_sorter_view(r, &el)?),
            "notesViewPr" => {
                let inner = holder_child(r, &el, "cSldViewPr")?;
                v.notes = inner.map(|c| read_common_slide_view(r, &c)).transpose()?;
            }
            "gridSpacing" => v.grid_spacing = read_positive_size(r, &el)?,
            _ => r.retained(&el),
        }
    }
    Ok(v)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportedDeck {
    pub deck: Deck,
    pub findings: Findings,
    pub color_findings: ColorFindings,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PartLocation {
    Absent,
    At(String),
    Unusable,
}

pub fn locate_part(
    package: &PresentationPackage,
    source: &str,
    rel_types: &[&str],
    findings: &mut Findings,
) -> PartLocation {
    let mut found = package
        .relationships_of(source)
        .iter()
        .filter(|r| rel_types.contains(&r.rel_type.as_str()));
    let Some(rel) = found.next() else {
        return PartLocation::Absent;
    };
    let name = rel_types[0].rsplit('/').next().unwrap_or_default();
    if found.next().is_some() {
        findings.note_role(ImportFindingKind::DuplicateRelationship, source, name);
    }
    let unusable = |findings: &mut Findings| {
        findings.note_role(ImportFindingKind::UnusableRelationship, source, name);
        PartLocation::Unusable
    };
    if rel.mode != TargetMode::Internal {
        return unusable(findings);
    }
    let Some(target) = resolve_internal(source, &rel.target) else {
        return unusable(findings);
    };
    match package
        .part_names()
        .into_iter()
        .find(|n| part_names_equivalent(n, &target))
    {
        Some(actual) => PartLocation::At(actual),
        None => unusable(findings),
    }
}

pub fn is_optional_part_fault(err: &ImportError) -> bool {
    matches!(
        err,
        ImportError::WrongRoot { .. } | ImportError::Ooxml(OoxmlError::MalformedXml { .. })
    )
}

fn read_optional<T>(
    package: &mut PresentationPackage,
    source: &str,
    rel_types: &[&str],
    findings: &mut Findings,
    read: impl Fn(&XmlTree, &str, &[Relationship], &mut Findings) -> Result<T, ImportError>,
) -> Result<Option<T>, ImportError> {
    let PartLocation::At(part) = locate_part(package, source, rel_types, findings) else {
        return Ok(None);
    };
    let bytes = package.read_xml_part(&part)?;
    let limits = *package.limits();
    let rels = package.relationships_of(&part).to_vec();
    let result = XmlTree::parse(&bytes, &part, &limits)
        .map_err(ImportError::from)
        .and_then(|tree| read(&tree, &part, &rels, findings));
    match result {
        Ok(value) => Ok(Some(value)),
        Err(err) if package.is_strict() => {
            if is_optional_part_fault(&err) {
                findings.note(ImportFindingKind::UnreadablePart, &part, "", None);
                Ok(None)
            } else {
                Err(err)
            }
        }
        Err(_) => {
            findings.note(ImportFindingKind::UnreadablePart, &part, "", None);
            package.set_part_aside(&part)?;
            let bytes = package.read_xml_part(&part)?;
            let rels = package.relationships_of(&part).to_vec();
            let tree = XmlTree::parse(&bytes, &part, &limits)?;
            Ok(Some(read(&tree, &part, &rels, findings)?))
        }
    }
}

fn cross_check(deck: &Deck, part: &str, findings: &mut Findings) {
    let p = &deck.presentation;
    let deck_slides: HashSet<&str> = p
        .slides
        .iter()
        .flatten()
        .map(|s| s.rel_id.as_str())
        .collect();
    let in_deck = p
        .custom_shows
        .iter()
        .flatten()
        .all(|show| show.slides.iter().all(|s| deck_slides.contains(s.as_str())));
    if !in_deck {
        findings.note(ImportFindingKind::UnresolvedReference, part, "sld", None);
    }
    let shows: HashSet<u32> = p.custom_shows.iter().flatten().map(|s| s.id).collect();
    let props = deck.presentation_properties.as_ref();
    let choices = [
        props.and_then(|x| x.show.and_then(|s| s.slide_list)),
        props.and_then(|x| x.html_publish.as_ref().and_then(|h| h.slide_list)),
    ];
    let count = deck_slides.len();
    for choice in choices.into_iter().flatten() {
        match choice {
            SlideListChoice::CustomShow(id) if !shows.contains(&id) => {
                findings.note(
                    ImportFindingKind::UnresolvedReference,
                    part,
                    "custShow",
                    None,
                );
            }
            SlideListChoice::Range { end, .. }
                if usize::try_from(end).map_or(true, |e| e > count) =>
            {
                findings.note(ImportFindingKind::OutOfRange, part, "sldRg", Some("end"));
            }
            _ => {}
        }
    }
}

pub fn import_deck(
    package: &mut PresentationPackage,
    limits: &ImportLimits,
) -> Result<ImportedDeck, ImportError> {
    let mut findings = Findings::new(limits.max_findings);
    let main = package.main_part().to_owned();
    let bytes = package.read_xml_part(&main)?;
    let tree = XmlTree::parse(&bytes, &main, package.limits())?;
    let mut color_findings = ColorFindings::default();
    let read = import_presentation_with_colors(
        &tree,
        &main,
        package.relationships_of(&main),
        limits,
        &mut findings,
        &mut color_findings,
    );
    let presentation = match read {
        Ok(presentation) => presentation,
        Err(err) if package.is_strict() => return Err(err),
        Err(_) => {
            package.set_parts_aside(std::slice::from_ref(&main), limits.max_slides)?;
            findings.note(ImportFindingKind::UnreadablePart, &main, "", None);
            let bytes = package.read_xml_part(&main)?;
            let tree = XmlTree::parse(&bytes, &main, package.limits())?;
            import_presentation_with_colors(
                &tree,
                &main,
                package.relationships_of(&main),
                limits,
                &mut findings,
                &mut color_findings,
            )?
        }
    };
    let presentation_properties = read_optional(
        package,
        &main,
        rel_types::PRES_PROPS,
        &mut findings,
        |tree, part, rels, f| import_presentation_properties(tree, part, rels, limits, f),
    )?;
    let view_properties = read_optional(
        package,
        &main,
        rel_types::VIEW_PROPS,
        &mut findings,
        |tree, part, rels, f| import_view_properties(tree, part, rels, limits, f),
    )?;
    let core = read_optional(
        package,
        "",
        rel_types::CORE,
        &mut findings,
        |t, part, _, f| import_core_properties(t, part, limits, f),
    )?;
    let app = read_optional(
        package,
        "",
        rel_types::APP,
        &mut findings,
        |t, part, _, f| import_app_properties(t, part, limits, f),
    )?;
    let custom = read_optional(
        package,
        "",
        rel_types::CUSTOM,
        &mut findings,
        |t, part, _, f| import_custom_properties(t, part, limits, f),
    )?;
    let deck = Deck {
        presentation,
        presentation_properties,
        view_properties,
        properties: DocumentProperties { core, app, custom },
    };
    cross_check(&deck, &main, &mut findings);
    crate::slides::import::section::check_sections(&deck.presentation, &main, &mut findings);
    Ok(ImportedDeck {
        deck,
        findings,
        color_findings,
    })
}
