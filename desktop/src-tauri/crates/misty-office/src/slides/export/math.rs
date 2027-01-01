pub mod schema;

use crate::slides::import::math::A14;
use crate::slides::import::properties::Elem;
use crate::slides::model::math::{InlineMath, MathAlternate, MathItem, TextMath};
use crate::slides::model::text::TextItem;
use crate::slides::ooxml::MARKUP_COMPATIBILITY;

use crate::slides::export::diagram::{R, sync_items};
use crate::slides::export::properties::{ExportError, Writer};
use crate::slides::export::text::patch_items;

const MC: &[&str] = &[MARKUP_COMPATIBILITY];
const NS_M: &[&str] = crate::slides::import::math::schema::NS_M;

pub(crate) fn patch_text_math(
    w: &mut Writer<'_>,
    el: &Elem,
    b: Option<&TextMath>,
    a: &TextMath,
) -> R {
    sync_items(
        w,
        el,
        &[],
        &[(NS_M, "m", "oMath"), (NS_M, "m", "oMathPara")],
        b.map_or(&[][..], |b| b.items.as_slice()),
        &a.items,
        |i| match i {
            MathItem::OMath(_) => (NS_M, "m", "oMath"),
            MathItem::OMathPara(_) => (NS_M, "m", "oMathPara"),
        },
        |w, el, b, a| match a {
            MathItem::OMath(a) => {
                let before = match b {
                    Some(MathItem::OMath(b)) => Some(&**b),
                    _ => None,
                };
                schema::patch_o_math(w, el, before, a)
            }
            MathItem::OMathPara(a) => {
                let before = match b {
                    Some(MathItem::OMathPara(b)) => Some(&**b),
                    _ => None,
                };
                schema::patch_o_math_para(w, el, before, a)
            }
        },
    )
}

fn refused(w: &Writer<'_>, what: &'static str) -> ExportError {
    ExportError::UnsupportedEdit {
        what,
        part: w.part.to_owned(),
    }
}

pub(crate) fn inline_name(m: &InlineMath) -> (&'static [&'static str], &'static str, &'static str) {
    if m.alternate.is_some() {
        (MC, "mc", "AlternateContent")
    } else {
        (A14, "a14", "m")
    }
}

pub(crate) fn patch_inline_math(
    w: &mut Writer<'_>,
    el: &Elem,
    b: Option<&InlineMath>,
    a: &InlineMath,
) -> R {
    let Some(alternate) = &a.alternate else {
        let Some(math) = &a.math else {
            return Err(refused(w, "an inline equation with no a14:m"));
        };
        return patch_text_math(w, el, b.and_then(|b| b.math.as_ref()), math);
    };
    if let Some(b) = b
        && b.math != a.math
        && b.alternate.as_ref().and_then(|x| x.fallback.as_ref()) == alternate.fallback.as_ref()
        && alternate.fallback.as_ref().is_some_and(|f| !f.is_empty())
    {
        return Err(refused(
            w,
            "an equation edit that leaves its fallback showing something else",
        ));
    }
    patch_alternate(w, el, b, a.math.as_ref(), alternate)
}

fn patch_alternate(
    w: &mut Writer<'_>,
    el: &Elem,
    b: Option<&InlineMath>,
    math: Option<&TextMath>,
    alternate: &MathAlternate,
) -> R {
    let before = b.and_then(|b| b.alternate.as_ref());
    let choice = match el.first_child(w.tree, w.part, MC, "Choice")? {
        Some(found) => found,
        None => {
            let fresh = w.new_child(el, MC, "mc", "Choice")?;
            w.tree.insert_child(el.id, None, fresh.id);
            fresh
        }
    };
    if before.and_then(|x| x.requires.as_ref()) != alternate.requires.as_ref() {
        match &alternate.requires {
            Some(requires) => {
                for prefix in requires.split_ascii_whitespace() {
                    if choice.scope.uri(prefix).is_none() {
                        if prefix != "a14" {
                            return Err(refused(w, "Requires naming a prefix not in scope"));
                        }
                        w.attr(
                            &choice,
                            "xmlns:a14",
                            None::<&String>,
                            Some(&A14.first().copied().unwrap_or_default().to_owned()),
                        )?;
                    }
                }
                w.attr(&choice, "Requires", None::<&String>, Some(requires))?;
            }
            None => {
                w.attr(
                    &choice,
                    "Requires",
                    before.and_then(|x| x.requires.as_ref()),
                    None,
                )?;
            }
        }
    }
    let choice = el
        .first_child(w.tree, w.part, MC, "Choice")?
        .unwrap_or(choice);
    if let Some(math) = math {
        let holder = match choice.first_child(w.tree, w.part, A14, "m")? {
            Some(found) => found,
            None => {
                let fresh = w.new_child(&choice, A14, "a14", "m")?;
                w.tree.insert_child(choice.id, None, fresh.id);
                fresh
            }
        };
        patch_text_math(w, &holder, b.and_then(|b| b.math.as_ref()), math)?;
    } else {
        w.remove_all(&choice, A14, "m")?;
    }
    let old_fallback = before.and_then(|x| x.fallback.as_ref());
    match &alternate.fallback {
        None => w.remove_all(el, MC, "Fallback")?,
        Some(items) => {
            let fallback = match el.first_child(w.tree, w.part, MC, "Fallback")? {
                Some(found) => found,
                None => {
                    let fresh = w.new_child(el, MC, "mc", "Fallback")?;
                    w.tree.insert_child(el.id, None, fresh.id);
                    fresh
                }
            };
            let empty: Vec<TextItem> = Vec::new();
            patch_items(w, &fallback, old_fallback.unwrap_or(&empty), items)?;
        }
    }
    Ok(())
}
