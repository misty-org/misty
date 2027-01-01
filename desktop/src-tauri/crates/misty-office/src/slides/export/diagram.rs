pub mod schema;

use crate::slides::import::properties::{Elem, ns};
use crate::slides::model::properties::Lexical;
use crate::slides::model::text::CharacterProperties;

use crate::slides::export::properties::{ExportError, Writer};
use crate::slides::export::text::patch_character;

pub(crate) mod prelude {
    pub(crate) use super::{
        R, attr_name, patch_character_part, rel_attr_named, sync_items, sync_many, sync_own_text,
    };
    pub(crate) use crate::slides::export::properties::Writer;
    pub(crate) use crate::slides::import::properties::{Elem, ns};
}

pub(crate) type R = Result<(), ExportError>;

pub(crate) type ItemName = (&'static [&'static str], &'static str, &'static str);

pub(crate) fn rel_attr_named(
    w: &mut Writer<'_>,
    el: &Elem,
    local: &str,
    before: Option<&String>,
    after: Option<&String>,
) -> R {
    if before == after {
        return Ok(());
    }
    let existing = el.name_of_ns(ns::REL, local).map(str::to_owned);
    let Some(value) = after else {
        if let Some(name) = existing {
            w.tree.remove_attribute(el.id, &name);
            w.changes += 1;
        }
        return Ok(());
    };
    if !value.is_empty()
        && w.known_rels
            .as_ref()
            .is_some_and(|known| !known.contains(value))
    {
        return Err(ExportError::UnknownRelationship {
            part: w.part.to_owned(),
        });
    }
    let name = match existing {
        Some(name) => name,
        None => format!("{}:{local}", w.declared_prefix(el, ns::REL, "r")?),
    };
    w.attr(el, &name, None::<&String>, Some(value))
}

pub(crate) fn attr_name(
    w: &mut Writer<'_>,
    el: &Elem,
    uris: &[&str],
    prefix: &str,
    local: &str,
    writing: bool,
) -> Result<String, ExportError> {
    if let Some(found) = el.name_of_ns(uris, local) {
        return Ok(found.to_owned());
    }
    if !writing {
        return Ok(local.to_owned());
    }
    Ok(format!("{}:{local}", w.declared_prefix(el, uris, prefix)?))
}

pub(crate) fn sync_own_text<T: Lexical + PartialEq>(
    w: &mut Writer<'_>,
    el: &Elem,
    before: Option<&T>,
    after: Option<&T>,
) -> R {
    if before == after {
        return Ok(());
    }
    set_text(w, el, &after.map_or(String::new(), Lexical::to_lexical))
}

fn set_text(w: &mut Writer<'_>, el: &Elem, value: &str) -> R {
    w.set_text(el, value)
}

#[allow(clippy::too_many_arguments)]
fn sync_seq<T: PartialEq>(
    w: &mut Writer<'_>,
    parent: &Elem,
    order: &[&str],
    existing: Vec<Elem>,
    before: &[T],
    after: &[T],
    name_of: impl Fn(&T) -> ItemName,
    mut write: impl FnMut(&mut Writer<'_>, &Elem, Option<&T>, &T) -> R,
) -> R {
    if existing.len() != before.len() {
        return Err(ExportError::MalformedElement {
            part: w.part.to_owned(),
        });
    }
    if before == after {
        return Ok(());
    }
    let mut last = None;
    for (at, wanted) in after.iter().enumerate() {
        let (uris, prefix, local) = name_of(wanted);
        match (before.get(at), existing.get(at)) {
            (Some(old), Some(holder)) => {
                if holder.is(uris, local) {
                    if old != wanted {
                        write(w, holder, Some(old), wanted)?;
                    }
                    last = Some(holder.id);
                } else {
                    let fresh = w.new_child(parent, uris, prefix, local)?;
                    w.tree.insert_child(parent.id, Some(holder.id), fresh.id);
                    w.tree.remove_child(parent.id, holder.id);
                    w.changes += 1;
                    write(w, &fresh, None, wanted)?;
                    last = Some(fresh.id);
                }
            }
            _ => {
                let fresh = w.new_child(parent, uris, prefix, local)?;
                let anchor = match last {
                    Some(id) => {
                        let kids = parent.children(w.tree, w.part)?;
                        let at = kids.iter().position(|k| k.id == id);
                        at.and_then(|i| kids.get(i + 1)).map(|k| k.id)
                    }
                    None => None,
                };
                if last.is_some() {
                    w.tree.insert_child(parent.id, anchor, fresh.id);
                } else {
                    w.insert_in_order(parent, order, local, &fresh)?;
                }
                write(w, &fresh, None, wanted)?;
                last = Some(fresh.id);
            }
        }
    }
    for holder in existing.iter().skip(after.len()) {
        w.tree.remove_child(parent.id, holder.id);
        w.changes += 1;
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn sync_items<T: PartialEq>(
    w: &mut Writer<'_>,
    parent: &Elem,
    order: &[&str],
    names: &[ItemName],
    before: &[T],
    after: &[T],
    name_of: impl Fn(&T) -> ItemName,
    write: impl FnMut(&mut Writer<'_>, &Elem, Option<&T>, &T) -> R,
) -> R {
    let existing = parent
        .children(w.tree, w.part)?
        .into_iter()
        .filter(|c| names.iter().any(|(uris, _, local)| c.is(uris, local)))
        .collect();
    sync_seq(w, parent, order, existing, before, after, name_of, write)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn sync_many<T: PartialEq>(
    w: &mut Writer<'_>,
    parent: &Elem,
    uris: &'static [&'static str],
    prefix: &'static str,
    order: &[&str],
    local: &'static str,
    before: &[T],
    after: &[T],
    write: impl FnMut(&mut Writer<'_>, &Elem, Option<&T>, &T) -> R,
) -> R {
    let existing = parent
        .children(w.tree, w.part)?
        .into_iter()
        .filter(|c| c.is(uris, local))
        .collect();
    sync_seq(
        w,
        parent,
        order,
        existing,
        before,
        after,
        |_| (uris, prefix, local),
        write,
    )
}

pub(crate) fn patch_character_part(
    w: &mut Writer<'_>,
    el: &Elem,
    b: Option<&CharacterProperties>,
    a: &CharacterProperties,
) -> R {
    patch_character(w, el, b, a)
}
