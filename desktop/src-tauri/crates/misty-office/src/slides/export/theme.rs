use crate::slides::model::color::Color;
use crate::slides::model::theme::{ColorMapOverride, ColorMapSlot, ColorSchemeIndex};
use crate::slides::ooxml::{ElementId, XmlTree};

use crate::slides::export::color::{ExportError, dml_child, dml_name, set_color};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FontRole {
    Major,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FontSlot {
    Latin,
    Ea,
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

pub fn set_color_scheme_name(tree: &mut XmlTree, name: &str) -> Result<bool, ExportError> {
    let el = step(tree, theme_elements(tree)?, "clrScheme")?;
    patch_text_attribute(tree, el, "name", name)
}

pub fn set_font_scheme_name(tree: &mut XmlTree, name: &str) -> Result<bool, ExportError> {
    let el = step(tree, theme_elements(tree)?, "fontScheme")?;
    patch_text_attribute(tree, el, "name", name)
}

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

pub fn set_color_map_slot(
    tree: &mut XmlTree,
    map: ElementId,
    slot: ColorMapSlot,
    to: ColorSchemeIndex,
) -> Result<bool, ExportError> {
    patch_text_attribute(tree, map, slot.as_xml(), to.as_xml())
}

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
