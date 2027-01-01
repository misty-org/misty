use crate::slides::model::retained::{RetainedKind, RetainedObject};
use crate::slides::ooxml::{MARKUP_COMPATIBILITY, Relationship, TargetMode};

use crate::slides::import::properties::{Elem, ImportError, ImportFindingKind as K, Reader, ns};
use crate::slides::import::slide::rel_suffix;

const MC: &[&str] = &[MARKUP_COMPATIBILITY];
const MODEL3D: &[&str] = &["http://schemas.microsoft.com/office/drawing/2017/model3d"];

fn accepts(kind: RetainedKind, rel: &Relationship) -> bool {
    let suffix = rel_suffix(rel);
    match kind {
        RetainedKind::OleEmbedded | RetainedKind::OleLinked => {
            matches!(suffix, Some("oleObject" | "package"))
        }
        RetainedKind::Control => suffix == Some("control"),
        RetainedKind::Model3d => rel.rel_type.ends_with("/model3d"),
    }
}

fn check_object_rel(r: &mut Reader<'_>, rels: &[Relationship], el: &Elem, o: &RetainedObject) {
    let attribute = if o.kind == RetainedKind::Model3d {
        "r:embed"
    } else {
        "r:id"
    };
    let Some(id) = o.rel_id.as_deref() else {
        r.note(K::MissingRequired, el, Some(attribute));
        return;
    };
    match rels.iter().find(|rel| rel.id == id) {
        None => r.note(K::DanglingRelationship, el, Some(attribute)),
        Some(rel) if !accepts(o.kind, rel) => r.note(K::WrongRelationship, el, Some(attribute)),
        Some(rel) if rel.mode == TargetMode::External && o.kind != RetainedKind::OleLinked => {
            r.note(K::WrongRelationship, el, Some(attribute));
        }
        Some(_) => {}
    }
}

fn check_links(r: &mut Reader<'_>, rels: &[Relationship], el: &Elem, o: &RetainedObject) {
    check_object_rel(r, rels, el, o);
    if let Some(id) = o.fallback_rel_id.as_deref() {
        match rels.iter().find(|rel| rel.id == id) {
            None => r.note(K::DanglingRelationship, el, Some("r:embed")),
            Some(rel) if rel_suffix(rel) != Some("image") || rel.mode == TargetMode::External => {
                r.note(K::WrongRelationship, el, Some("r:embed"));
            }
            Some(_) => {}
        }
    }
}

fn picture_fallback(r: &mut Reader<'_>, pic: &Elem) -> Result<Option<String>, ImportError> {
    for fill in r.children(pic)? {
        if fill.local == "blipFill" {
            for mut blip in r.children(&fill)? {
                if blip.is(ns::DML, "blip") {
                    return Ok(blip.take_ns(ns::REL, "embed"));
                }
            }
        }
    }
    Ok(None)
}

fn merge(into: &mut RetainedObject, other: RetainedObject) {
    into.spid = into.spid.take().or(other.spid);
    into.display_name = into.display_name.take().or(other.display_name);
    into.prog_id = into.prog_id.take().or(other.prog_id);
    into.show_as_icon = into.show_as_icon.or(other.show_as_icon);
    into.img_w = into.img_w.or(other.img_w);
    into.img_h = into.img_h.or(other.img_h);
    into.rel_id = into.rel_id.take().or(other.rel_id);
    into.fallback_rel_id = into.fallback_rel_id.take().or(other.fallback_rel_id);
}

fn image_size(
    r: &mut Reader<'_>,
    attrs: &mut Elem,
    name: &str,
) -> Result<Option<i64>, ImportError> {
    let value: Option<i64> = r.attr(attrs, name)?;
    Ok(value.filter(|v| {
        let fits = (0..=i64::from(i32::MAX)).contains(v);
        if !fits {
            r.note(K::OutOfRange, attrs, Some(name));
        }
        fits
    }))
}

fn read_ole_attributes(
    r: &mut Reader<'_>,
    el: &Elem,
    kind: RetainedKind,
) -> Result<RetainedObject, ImportError> {
    let mut attrs = el.clone();
    let mut o = RetainedObject::new(kind);
    o.spid = attrs.take("spid");
    o.display_name = attrs.take("name");
    o.show_as_icon = r.attr(&mut attrs, "showAsIcon")?;
    o.img_w = image_size(r, &mut attrs, "imgW")?;
    o.img_h = image_size(r, &mut attrs, "imgH")?;
    if kind != RetainedKind::Control {
        o.prog_id = attrs.take("progId");
    }
    o.rel_id = attrs.take_ns(ns::REL, "id");
    r.finish(&attrs);
    Ok(o)
}

fn read_object(
    r: &mut Reader<'_>,
    el: &Elem,
    kind: RetainedKind,
) -> Result<RetainedObject, ImportError> {
    let mut o = read_ole_attributes(r, el, kind)?;
    for child in r.children(el)? {
        if child.is(ns::PML, "link") && kind != RetainedKind::Control {
            o.kind = RetainedKind::OleLinked;
        } else if child.is(ns::PML, "pic") {
            let found = picture_fallback(r, &child)?;
            o.fallback_rel_id = o.fallback_rel_id.take().or(found);
        }
        r.retained(&child);
    }
    r.retained(el);
    Ok(o)
}

fn read_model(r: &mut Reader<'_>, el: &Elem) -> Result<RetainedObject, ImportError> {
    let mut attrs = el.clone();
    let mut o = RetainedObject::new(RetainedKind::Model3d);
    o.rel_id = attrs.take_ns(ns::REL, "embed");
    for child in r.children(el)? {
        if child.is(MODEL3D, "raster") {
            for mut blip in r.children(&child)? {
                if blip.is(MODEL3D, "blip") {
                    o.fallback_rel_id = blip.take_ns(ns::REL, "embed");
                }
            }
        }
    }
    Ok(o)
}

fn branches(r: &mut Reader<'_>, el: &Elem) -> Result<Vec<Elem>, ImportError> {
    let mut out = Vec::new();
    if el.is(MC, "AlternateContent") {
        for branch in r.children(el)? {
            out.extend(r.children(&branch)?);
        }
    } else {
        out.push(el.clone());
    }
    Ok(out)
}

pub(crate) fn read_frame_content(
    r: &mut Reader<'_>,
    rels: &[Relationship],
    el: &Elem,
) -> Result<Option<RetainedObject>, ImportError> {
    let mut found: Option<RetainedObject> = None;
    for item in branches(r, el)? {
        let read = if item.is(ns::PML, "oleObj") {
            read_object(r, &item, RetainedKind::OleEmbedded)?
        } else if item.is(MODEL3D, "model3d") {
            r.retained(&item);
            read_model(r, &item)?
        } else {
            continue;
        };
        match &mut found {
            Some(first) => merge(first, read),
            None => found = Some(read),
        }
    }
    if let Some(o) = &found {
        check_links(r, rels, el, o);
    }
    Ok(found)
}

pub(crate) fn read_controls(
    r: &mut Reader<'_>,
    rels: &[Relationship],
    el: &Elem,
) -> Result<Vec<RetainedObject>, ImportError> {
    let mut out = Vec::new();
    r.retained(el);
    for child in r.children(el)? {
        let mut one: Option<RetainedObject> = None;
        for item in branches(r, &child)? {
            if !item.is(ns::PML, "control") {
                r.retained(&item);
                continue;
            }
            let read = read_object(r, &item, RetainedKind::Control)?;
            match &mut one {
                Some(first) => merge(first, read),
                None => one = Some(read),
            }
        }
        if let Some(o) = one {
            check_links(r, rels, &child, &o);
            out.push(o);
        }
    }
    Ok(out)
}

pub(crate) fn model_beside_picture(
    r: &mut Reader<'_>,
    rels: &[Relationship],
    alternate: &Elem,
    pic: &Elem,
) -> Result<Option<RetainedObject>, ImportError> {
    for branch in r.children(alternate)? {
        for frame in r.children(&branch)? {
            if !frame.is(ns::PML, "graphicFrame") {
                continue;
            }
            for graphic in r.children(&frame)? {
                if !graphic.is(ns::DML, "graphic") {
                    continue;
                }
                for data in r.children(&graphic)? {
                    for model in r.children(&data)? {
                        if model.is(MODEL3D, "model3d") {
                            let mut o = read_model(r, &model)?;
                            o.fallback_rel_id = picture_fallback(r, pic)?.or(o.fallback_rel_id);
                            check_links(r, rels, alternate, &o);
                            return Ok(Some(o));
                        }
                    }
                }
            }
        }
    }
    Ok(None)
}
