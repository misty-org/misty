// Generated once from the schema by a tool that is not in this repository. Edit by hand, with care.
//! Patch `diagram` in a tree, node by node.

use crate::slides::export::diagram::prelude::*;
use crate::slides::model::diagram::schema as m;

pub(crate) fn patch_rel_ids(
    w: &mut Writer<'_>,
    el: &Elem,
    b: Option<&m::RelIds>,
    a: &m::RelIds,
) -> R {
    rel_attr_named(w, el, "dm", b.and_then(|b| b.dm.as_ref()), a.dm.as_ref())?;
    rel_attr_named(w, el, "lo", b.and_then(|b| b.lo.as_ref()), a.lo.as_ref())?;
    rel_attr_named(w, el, "qs", b.and_then(|b| b.qs.as_ref()), a.qs.as_ref())?;
    rel_attr_named(w, el, "cs", b.and_then(|b| b.cs.as_ref()), a.cs.as_ref())?;
    let _ = (&b, &a);
    Ok(())
}
