//! Read sections, zoom objects, classification marks and Designer's marks (Tier 1M).
//!
//! `p14:sectionLst` comes from the main part's `extLst`. The rest come from a slide-like
//! part by a walk of its tree that is apart from the shape reader, so that what a slide says
//! about its shapes is unchanged whether or not anyone asks about zooms. A node in a branch of
//! `mc:AlternateContent` is read here for what it says: that is where a zoom is.
//!
//! A section list out of step with `sldIdLst` opens and is kept, and is reported, because
//! what PowerPoint does with one is Unverified (`INV-SL-05`). An over-long list is reported
//! and left out, and stays in the tree.
//!
//! Evidence: `MS-PPTX` schemas in `schemas/ms-extensions`; `INV-SL-*`, `INV-FB-05` in `docs/36`.
//! Where each mark may stand in a part is Inferred: a mark is read wherever an `extLst` holds it.

use std::collections::HashSet;

use misty_slides_model::presentation::Presentation;
use misty_slides_model::section::{Section, SectionList};

use crate::comment::{P14, ReviewFinding, ReviewLimits, extension_items, first, guid_attr};
use crate::properties::{Elem, Findings, ImportError, ImportFindingKind as K, Reader};

/// `p166:`.
pub const P166: &[&str] = &["http://schemas.microsoft.com/office/powerpoint/2016/6/main"];
/// `pslz:`.
pub const PSLZ: &[&str] = &["http://schemas.microsoft.com/office/powerpoint/2016/slidezoom"];
/// `psez:`.
pub const PSEZ: &[&str] = &["http://schemas.microsoft.com/office/powerpoint/2016/sectionzoom"];
/// `psuz:`.
pub const PSUZ: &[&str] = &["http://schemas.microsoft.com/office/powerpoint/2016/summaryzoom"];
/// `p16:`.
pub const P16: &[&str] = &["http://schemas.microsoft.com/office/powerpoint/2015/main"];
/// `p184:`.
pub const P184: &[&str] = &["http://schemas.microsoft.com/office/powerpoint/2018/4/main"];
/// `acs:`.
pub const ACS: &[&str] = &["http://schemas.microsoft.com/office/drawing/2020/classificationShape"];
/// `p202:`.
pub const P202: &[&str] = &["http://schemas.microsoft.com/office/powerpoint/2020/02/main"];
/// `p188:`, for `commentRel`.
pub use crate::comment::P188;

/// The main part's `extLst`, with the section list out of it. Anything else stays in the tree,
/// and is reported as retained. Called from the presentation reader.
pub(crate) fn read_presentation_extensions(
    r: &mut Reader<'_>,
    el: &Elem,
    limits: &ReviewLimits,
) -> Result<Option<SectionList>, ImportError> {
    let mut sections = None;
    let mut any_other = false;
    for item in extension_items(r, el)? {
        if item.is(P14, "sectionLst") && sections.is_none() {
            sections = read_section_list(r, &item, limits)?;
        } else if !item.is(P14, "sectionLst") {
            any_other = true;
            r.retained(&item);
        } else {
            r.note(K::DuplicateElement, &item, None);
        }
    }
    if sections.is_none() || any_other {
        // Something is kept that the model does not say: `extLst` is what a report names.
        r.retained(el);
    }
    Ok(sections)
}

// spec-audit: owner=sectionLst
// spec-audit: x:powerpoint/2010/main:<sectionLst>
fn read_section_list(
    r: &mut Reader<'_>,
    el: &Elem,
    limits: &ReviewLimits,
) -> Result<Option<SectionList>, ImportError> {
    r.finish(el);
    let kids = r.tree.child_elements(el.id).len();
    if kids > limits.max_sections {
        r.note(K::Review(ReviewFinding::OverBound), el, None);
        return Ok(None);
    }
    let mut list = SectionList::default();
    let mut ids = HashSet::new();
    let mut budget = limits.max_section_slides;
    for child in r.children(el)? {
        if !child.is(P14, "section") {
            r.retained(&child);
            continue;
        }
        let Some(section) = read_section(r, &child, &mut budget)? else {
            r.note(K::Review(ReviewFinding::OverBound), el, None);
            return Ok(None);
        };
        if let Some(id) = &section.id
            && !ids.insert(id.to_ascii_uppercase())
        {
            r.note(K::Review(ReviewFinding::RepeatedId), &child, Some("id"));
        }
        list.sections.push(section);
    }
    Ok(Some(list))
}

// spec-audit: owner=section
fn read_section(
    r: &mut Reader<'_>,
    el: &Elem,
    budget: &mut usize,
) -> Result<Option<Section>, ImportError> {
    let mut e = el.clone();
    let mut out = Section {
        name: r.required(&mut e, "name", |_: &String| true)?,
        id: r.required(&mut e, "id", guid_attr)?,
        sld_id_lst: None,
    };
    r.finish(&e);
    let mut seen = HashSet::new();
    for child in r.children(el)? {
        if child.is(P14, "sldIdLst") {
            if !first(r, &mut seen, "sldIdLst", &child) {
                continue;
            }
            let Some(ids) = read_section_slides(r, &child, budget)? else {
                return Ok(None);
            };
            out.sld_id_lst = Some(ids);
        } else {
            // `extLst` included.
            r.retained(&child);
        }
    }
    if !seen.contains("sldIdLst") {
        r.note(K::MissingRequired, el, None);
    }
    Ok(Some(out))
}

// spec-audit: owner=sldIdLst
fn read_section_slides(
    r: &mut Reader<'_>,
    el: &Elem,
    budget: &mut usize,
) -> Result<Option<Vec<u32>>, ImportError> {
    r.finish(el);
    if r.tree.child_elements(el.id).len() > *budget {
        return Ok(None);
    }
    let mut out = Vec::new();
    for child in r.children(el)? {
        if !child.is(P14, "sldId") {
            r.retained(&child);
            continue;
        }
        *budget = budget.saturating_sub(1);
        if let Some(id) = read_section_slide(r, &child)? {
            out.push(id);
        }
    }
    Ok(Some(out))
}

// spec-audit: owner=sldId
fn read_section_slide(r: &mut Reader<'_>, el: &Elem) -> Result<Option<u32>, ImportError> {
    let mut e = el.clone();
    let id = r.required(&mut e, "id", |_: &u32| true)?;
    r.finish(&e);
    Ok(id)
}

/// Report how a section list disagrees with `sldIdLst`. Each kind once: an id is not repeated
/// in a report, and a hostile list can hold every kind many times.
pub(crate) fn check_sections(p: &Presentation, part: &str, findings: &mut Findings) {
    let Some(list) = &p.sections else { return };
    let slides: Vec<u32> = p.slides.iter().flatten().map(|s| s.id).collect();
    let sync = list.check_against(&slides);
    let mut say = |bad: bool, kind: ReviewFinding| {
        if bad {
            findings.note(K::Review(kind), part, "sectionLst", None);
        }
    };
    say(!sync.unknown.is_empty(), ReviewFinding::SectionUnknownSlide);
    say(
        !sync.unlisted.is_empty(),
        ReviewFinding::SectionUnlistedSlide,
    );
    say(
        !sync.repeated.is_empty(),
        ReviewFinding::SectionRepeatedSlide,
    );
    say(sync.out_of_order, ReviewFinding::SectionOutOfOrder);
}
