//! Edits a theme part's tree, and colour maps wherever they live. Each function
//! names the node it changes and leaves all else as read. Each returns whether
//! anything changed, so a no-op edit can leave the part out of the save.

use misty_slides_model::color::Color;
use misty_slides_model::theme::{ColorMapOverride, ColorMapSlot, ColorSchemeIndex};
use misty_slides_ooxml::{ElementId, XmlTree};

use crate::color::{ExportError, dml_child, dml_name, set_color};

/// Which font collection of a font scheme.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FontRole {
    /// `majorFont`.
    Major,
    /// `minorFont`.
    Minor,
}

impl FontRole {
    fn element(self) -> &'static str {
        match self {
            Self::Major => "majorFont",
            Self::Minor => "minorFont",
        }
    }
}

/// Which script slot of a font collection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FontSlot {
    /// `latin`.
    Latin,
    /// `ea`.
    Ea,
    /// `cs`.
    Cs,
}

impl FontSlot {
    fn element(self) -> &'static str {
        match self {
            Self::Latin => "latin",
            Self::Ea => "ea",
            Self::Cs => "cs",
        }
    }
}

fn require(found: Option<ElementId>, what: &'static str) -> Result<ElementId, ExportError> {
    found.ok_or(ExportError::NodeMissing(what))
}

fn step(tree: &XmlTree, parent: ElementId, local: &'static str) -> Result<ElementId, ExportError> {
    require(dml_child(tree, parent, local), local)
}

fn theme_elements(tree: &XmlTree) -> Result<ElementId, ExportError> {
    step(tree, tree.root(), "themeElements")
}

/// Whether text can be written into XML at all.
fn check_text(value: &str, what: &'static str) -> Result<(), ExportError> {
    let legal = |c: char| {
        matches!(c, '\t' | '\n' | '\r')
            || ('\u{20}'..='\u{D7FF}').contains(&c)
            || ('\u{E000}'..='\u{FFFD}').contains(&c)
            || c >= '\u{10000}'
    };
    if value.chars().all(legal) {
        Ok(())
    } else {
        Err(ExportError::InvalidValue(what))
    }
}

fn patch_text_attribute(
    tree: &mut XmlTree,
    el: ElementId,
    name: &'static str,
    value: &str,
) -> Result<bool, ExportError> {
    check_text(value, name)?;
    if !tree.attributes_valid(el) {
        return Err(ExportError::MalformedNode(name));
    }
    if tree.plain_attribute(el, name).as_deref() == Some(value) {
        return Ok(false);
    }
    if !tree.set_attribute(el, name, value) {
        return Err(ExportError::MalformedNode(name));
    }
    Ok(true)
}

/// Set one slot of the theme's colour scheme. This is the "edit a theme colour"
/// the fidelity contract is written against.
// spec-audit: owner=themeElements,clrScheme
pub fn set_scheme_color(
    tree: &mut XmlTree,
    slot: ColorSchemeIndex,
    color: &Color,
) -> Result<bool, ExportError> {
    let scheme = step(tree, theme_elements(tree)?, "clrScheme")?;
    set_slot(tree, scheme, slot, color)
}

fn set_slot(
    tree: &mut XmlTree,
    scheme: ElementId,
    slot: ColorSchemeIndex,
    color: &Color,
) -> Result<bool, ExportError> {
    let holder = require(dml_child(tree, scheme, slot.as_xml()), "colour scheme slot")?;
    set_color(tree, holder, color)
}

/// Set the colour scheme's name.
// spec-audit: owner=clrScheme
pub fn set_color_scheme_name(tree: &mut XmlTree, name: &str) -> Result<bool, ExportError> {
    let el = step(tree, theme_elements(tree)?, "clrScheme")?;
    patch_text_attribute(tree, el, "name", name)
}

/// Set the font scheme's name.
// spec-audit: owner=fontScheme
pub fn set_font_scheme_name(tree: &mut XmlTree, name: &str) -> Result<bool, ExportError> {
    let el = step(tree, theme_elements(tree)?, "fontScheme")?;
    patch_text_attribute(tree, el, "name", name)
}

/// Set the typeface of a font scheme's `latin`, `ea` or `cs`.
// spec-audit: owner=majorFont,minorFont,latin,ea,cs
pub fn set_typeface(
    tree: &mut XmlTree,
    role: FontRole,
    slot: FontSlot,
    typeface: &str,
) -> Result<bool, ExportError> {
    let scheme = step(tree, theme_elements(tree)?, "fontScheme")?;
    let collection = step(tree, scheme, role.element())?;
    let font = step(tree, collection, slot.element())?;
    patch_text_attribute(tree, font, "typeface", typeface)
}

/// Set one attribute of a `CT_ColorMapping` element: `p:clrMap` on a master,
/// `a:overrideClrMapping`.
// spec-audit: owner=clrMap
pub fn set_color_map_slot(
    tree: &mut XmlTree,
    map: ElementId,
    slot: ColorMapSlot,
    to: ColorSchemeIndex,
) -> Result<bool, ExportError> {
    patch_text_attribute(tree, map, slot.as_xml(), to.as_xml())
}

/// Make a `clrMapOvr` hold this choice, replacing the other. An override with the
/// same values as the one there changes nothing; a colour map's `extLst` is kept
/// when the choice stays an override. A map with slots absent keeps those absent.
// spec-audit: owner=clrMapOvr,overrideClrMapping
pub fn set_color_map_override(
    tree: &mut XmlTree,
    holder: ElementId,
    value: &ColorMapOverride,
) -> Result<bool, ExportError> {
    let existing = tree.child_elements(holder).into_iter().find(|&c| {
        matches!(
            tree.local_name(c),
            "masterClrMapping" | "overrideClrMapping"
        )
    });
    match value {
        ColorMapOverride::Master => {
            let name = dml_name(tree, holder, "masterClrMapping")?;
            match existing {
                Some(el) if tree.local_name(el) == "masterClrMapping" => Ok(false),
                Some(el) => {
                    tree.replace_element(el, &name, &[]);
                    Ok(true)
                }
                None => {
                    tree.insert_element(holder, None, &name, &[]);
                    Ok(true)
                }
            }
        }
        ColorMapOverride::Override(map) => {
            let name = dml_name(tree, holder, "overrideClrMapping")?;
            let (el, mut changed) = match existing {
                Some(el) if tree.local_name(el) == "overrideClrMapping" => (el, false),
                Some(el) => {
                    tree.replace_element(el, &name, &[]);
                    (el, true)
                }
                None => (tree.insert_element(holder, None, &name, &[]), true),
            };
            for slot in ColorMapSlot::ALL {
                if let Some(to) = map.get(*slot) {
                    changed |= set_color_map_slot(tree, el, *slot, to)?;
                }
            }
            Ok(changed)
        }
    }
}
