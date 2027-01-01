use crate::slides::import::properties::{Elem, ns};
use crate::slides::model::section::{Section, SectionList};

use crate::slides::export::comment::{P14, sync_items, unsupported};
use crate::slides::export::drawing::{Node, patch};
use crate::slides::export::presentation::PRESENTATION_ORDER;
use crate::slides::export::properties::{ExportError, Writer};

type Result<T = ()> = std::result::Result<T, ExportError>;

const SECTION_URI: &str = "{521415D9-36F7-43E2-AB2F-B90AF26B5E84}";

fn section_node(s: &Section) -> Node {
    Node::new(P14, "section")
        .lex("name", s.name.as_ref())
        .lex("id", s.id.as_ref())
        .opt(s.sld_id_lst.as_ref().map(|list| {
            Node::new(P14, "sldIdLst").list(
                list.iter()
                    .map(|id| Node::new(P14, "sldId").lex("id", Some(id))),
            )
        }))
}

pub(crate) fn patch_sections(
    w: &mut Writer<'_>,
    root: &Elem,
    before: Option<&SectionList>,
    after: Option<&SectionList>,
) -> Result {
    if before == after {
        return Ok(());
    }
    if after.is_some_and(|l| l.sections.is_empty()) {
        return Err(unsupported(w, "a section list holding no section"));
    }
    let lists = root.children(w.tree, w.part)?;
    let ext_list = lists.into_iter().find(|c| c.is(ns::PML, "extLst"));
    let mut found = None;
    if let Some(list) = &ext_list {
        for ext in list.children(w.tree, w.part)? {
            for item in ext.children(w.tree, w.part)? {
                if found.is_none() && item.is(P14.uris(), "sectionLst") {
                    found = Some((ext.clone(), item));
                }
            }
        }
    }
    match (found, after) {
        (Some((ext, item)), None) => {
            w.tree.remove_child(ext.id, item.id);
            w.changes += 1;
            if let Some(list) = &ext_list
                && ext.children(w.tree, w.part)?.is_empty()
            {
                w.tree.remove_child(list.id, ext.id);
                if list.children(w.tree, w.part)?.is_empty() {
                    w.tree.remove_child(root.id, list.id);
                }
            }
            Ok(())
        }
        (None, None) => Ok(()),
        (found, Some(after)) => {
            let item = match found {
                Some((_, item)) => item,
                None => {
                    let list = match ext_list {
                        Some(list) => list,
                        None => {
                            let list = w.new_child(root, ns::PML, "p", "extLst")?;
                            w.insert_in_order(root, PRESENTATION_ORDER, "extLst", &list)?;
                            list
                        }
                    };
                    let ext = w.new_child(&list, ns::PML, "p", "ext")?;
                    w.tree.insert_child(list.id, None, ext.id);
                    w.attr(&ext, "uri", None::<&String>, Some(&SECTION_URI.to_owned()))?;
                    let item = w.new_child(&ext, P14.uris(), P14.prefix(), "sectionLst")?;
                    w.tree.insert_child(ext.id, None, item.id);
                    item
                }
            };
            sync_items(
                w,
                &item,
                P14,
                "section",
                before.map_or(&[][..], |l| l.sections.as_slice()),
                &after.sections,
                |s| s.id.as_ref().map(|i| i.to_ascii_uppercase()),
                |w, el, b, a| patch(w, el, b.map(section_node).as_ref(), &section_node(a)),
            )
        }
    }
}
