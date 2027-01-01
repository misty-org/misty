use std::collections::BTreeMap;

use crate::slides::export::writer::{Op, SavePlan, SlideRef};
use crate::slides::model::shape::{Hyperlink, ObjectId};
use crate::slides::ooxml::{OoxmlLimits, PresentationPackage};
use crate::slides::render::Deck;
use crate::slides::transaction::{Operation, TxnError};

use crate::slides::wasm::{BridgeError, Viewer};

pub const MAX_LINK_BYTES: usize = 2048;

const NEW_LINK: &str = "rIdOpLink";

pub fn link_allowed(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    !url.is_empty()
        && url.len() <= MAX_LINK_BYTES
        && !url.chars().any(|c| c.is_whitespace() || c.is_control())
        && (lower.starts_with("https://")
            || lower.starts_with("http://")
            || lower.starts_with("mailto:"))
}

impl Viewer {
    pub fn set_shape_link(
        &mut self,
        index: usize,
        node: u32,
        url: Option<&str>,
    ) -> Result<bool, BridgeError> {
        let part = self.slide_ordinal(index)?;
        let id = ObjectId { part, node };
        let link = match url.map(str::trim) {
            None => None,
            Some(url) if link_allowed(url) => {
                self.minted = self.minted.saturating_add(1);
                let rel = format!("{NEW_LINK}{}", self.minted);
                self.new_links.insert(rel.clone(), url.to_owned());
                Some(Box::new(Hyperlink {
                    rel_id: Some(rel),
                    ..Hyperlink::default()
                }))
            }
            Some(_) => return Err(BridgeError::BadArgument),
        };
        if self
            .deck
            .parts()
            .get(part)
            .and_then(|p| p.node(id))
            .is_none()
        {
            return Err(TxnError::NoSuchObject(id).into());
        }
        self.edit(Operation::SetLink { node: id, link }, false)
    }

    pub fn shape_link(&self, index: usize, node: u32) -> Option<String> {
        let part = self.slide_ordinal(index).ok()?;
        let link = self
            .deck
            .parts()
            .get(part)?
            .node(ObjectId { part, node })?
            .non_visual
            .as_ref()?
            .hyperlink_click
            .as_ref()?;
        Some(
            link.rel_id
                .as_ref()
                .and_then(|r| self.new_links.get(r))
                .cloned()
                .unwrap_or_default(),
        )
    }

    pub(crate) fn links_pass(
        &self,
        bytes: Vec<u8>,
    ) -> Result<(Vec<u8>, BTreeMap<String, String>), BridgeError> {
        let mut map = BTreeMap::new();
        if self.new_links.is_empty() {
            return Ok((bytes, map));
        }
        let package = PresentationPackage::open(bytes.clone(), OoxmlLimits::default())
            .map_err(|e| BridgeError::Save(e.code()))?;
        let file = Deck::open(bytes.clone())?;
        let fparts = file.parts();
        let model = self.deck.parts();
        let mut plan = SavePlan::new();
        let mut any = false;
        for (i, &o) in fparts.structure.slides.iter().enumerate() {
            let (Some(entry), Some(m)) = (fparts.structure.entry(o), model.slide(i)) else {
                continue;
            };
            let Some(tree) = m.shape_tree() else {
                continue;
            };
            let mut top = package
                .relationships_of(&entry.part)
                .iter()
                .filter_map(|r| r.id.strip_prefix("rId")?.parse::<u64>().ok())
                .max()
                .unwrap_or(0);
            for node in tree.descendants() {
                let rel = node
                    .non_visual
                    .as_ref()
                    .and_then(|nv| nv.hyperlink_click.as_ref())
                    .and_then(|l| l.rel_id.as_ref());
                let Some((id, url)) = rel.and_then(|r| self.new_links.get_key_value(r)) else {
                    continue;
                };
                top = top.saturating_add(1);
                let file_id = format!("rId{top}");
                map.insert(id.clone(), file_id.clone());
                plan = plan.op(Op::AddLink {
                    slide: SlideRef::Part(entry.part.clone()),
                    id: file_id,
                    target: url.clone(),
                });
                any = true;
            }
        }
        if !any {
            return Ok((bytes, map));
        }
        Ok((Self::run(&plan, bytes)?, map))
    }
}
