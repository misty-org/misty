// SPDX-License-Identifier: Apache-2.0

use crate::docs::command::sections::PageNumberText;
use crate::docs::command::sections::{self, PageNumberAlign};
use crate::docs::edit::{Pos, RunningRegion};
use crate::docs::model::NodeId;
use crate::docs::model::v1::HeaderFooterKind;
use std::str::FromStr;
use wasm_bindgen::prelude::*;

use crate::docs::wasm::{EditResult, HistoryKind, WasmDocument, running_region, to_js};

const fn kind_token(kind: HeaderFooterKind) -> &'static str {
    match kind {
        HeaderFooterKind::Default => "default",
        HeaderFooterKind::First => "first",
        HeaderFooterKind::Even => "even",
    }
}

fn page_number_text(
    before: Option<String>,
    between: Option<String>,
    after: Option<String>,
) -> PageNumberText {
    if before.is_none() && between.is_none() && after.is_none() {
        return PageNumberText::Number;
    }
    PageNumberText::OfTotal {
        before: before.unwrap_or_default(),
        between: between.unwrap_or_default(),
        after: after.unwrap_or_default(),
    }
}

fn region_of(region: &str) -> Result<RunningRegion, String> {
    running_region(region).ok_or_else(|| "region must be \"header\" or \"footer\"".to_owned())
}

#[wasm_bindgen]
impl WasmDocument {
    #[wasm_bindgen(js_name = runningLinkState)]
    #[must_use]
    pub fn running_link_state(&self, region: &str, page: u32) -> String {
        let Ok(region) = region_of(region) else {
            return "null".to_owned();
        };
        let Some((index, _)) = self.running_section(page) else {
            return "null".to_owned();
        };
        let kind = self.running_kind_for_page(page, index);
        let linked = sections::is_linked_to_previous(&self.document, index, region, kind)
            .map_or_else(|| "null".to_owned(), |linked| linked.to_string());
        let shown = sections::shown_blocks(&self.document, index, region, kind)
            .is_some_and(|blocks| !sections::blocks_are_blank(blocks));
        format!(
            "{{\"section\":{},\"kind\":\"{}\",\"linked\":{linked},\"shown\":{shown}}}",
            index + 1,
            kind_token(kind)
        )
    }

    #[wasm_bindgen(js_name = setRunningLinked)]
    pub fn set_running_linked(
        &mut self,
        region: &str,
        page: u32,
        linked: bool,
        node: &str,
        offset: u32,
    ) -> Result<EditResult, JsValue> {
        self.set_running_linked_inner(region, page, linked, node, offset)
            .map_err(to_js)
    }

    #[wasm_bindgen(js_name = removeRunningContent)]
    pub fn remove_running_content(
        &mut self,
        region: &str,
        page: u32,
        node: &str,
        offset: u32,
    ) -> Result<EditResult, JsValue> {
        self.remove_running_content_inner(region, page, node, offset)
            .map_err(to_js)
    }

    #[wasm_bindgen(js_name = insertRunningPageNumber)]
    pub fn insert_running_page_number(
        &mut self,
        region: &str,
        page: u32,
        align: &str,
        before: Option<String>,
        between: Option<String>,
        after: Option<String>,
    ) -> Result<EditResult, JsValue> {
        let text = page_number_text(before, between, after);
        self.insert_running_page_number_inner(region, page, align, &text)
            .map_err(to_js)
    }
}

impl WasmDocument {
    fn caret_or_root(&self, node: &str, offset: u32) -> Pos {
        NodeId::from_str(node).map_or_else(
            |_| Pos::new(self.document.id(), 0),
            |node| Pos::new(node, offset),
        )
    }

    fn unchanged(&self, caret: Pos) -> EditResult {
        EditResult {
            node: caret.node.to_string(),
            offset: caret.offset,
            revision: self.revision,
            page_count: self.page_count(),
            dirty: Vec::new(),
            paste_loss: Vec::new(),
            placed_object: String::new(),
            anchor: None,
        }
    }

    pub(crate) fn set_running_linked_inner(
        &mut self,
        region: &str,
        page: u32,
        linked: bool,
        node: &str,
        offset: u32,
    ) -> Result<EditResult, String> {
        let region = region_of(region)?;
        let (index, _) = self
            .running_section(page)
            .ok_or_else(|| "the document has no section".to_owned())?;
        let kind = self.running_kind_for_page(page, index);
        let caret = self.caret_or_root(node, offset);
        let ids = &mut self.edit_ids;
        let lowered = sections::set_linked_to_previous(
            &self.document,
            index,
            region,
            kind,
            linked,
            &mut || ids.next_id().ok(),
        )?;
        if lowered.operations.is_empty() {
            return Ok(self.unchanged(caret));
        }
        let caret = lowered
            .paragraphs
            .iter()
            .find(|(before, _)| *before == caret.node)
            .map_or(caret, |(_, after)| {
                Pos::new(*after, if linked { 0 } else { caret.offset })
            });
        let mut result =
            self.apply_action_caret_as(lowered.operations, caret, HistoryKind::Edit)?;
        result.paste_loss = lowered
            .loss
            .kinds()
            .into_iter()
            .map(str::to_owned)
            .collect();
        Ok(result)
    }

    pub(crate) fn remove_running_content_inner(
        &mut self,
        region: &str,
        page: u32,
        node: &str,
        offset: u32,
    ) -> Result<EditResult, String> {
        let region = region_of(region)?;
        let (index, _) = self
            .running_section(page)
            .ok_or_else(|| "the document has no section".to_owned())?;
        let kind = self.running_kind_for_page(page, index);
        let caret = self.caret_or_root(node, offset);
        let ids = &mut self.edit_ids;
        let operations =
            sections::remove_running_content(&self.document, index, region, kind, &mut || {
                ids.next_id().ok()
            })?;
        self.apply_action_caret_as(operations, caret, HistoryKind::Edit)
    }

    pub(crate) fn insert_running_page_number_inner(
        &mut self,
        region: &str,
        page: u32,
        align: &str,
        text: &PageNumberText,
    ) -> Result<EditResult, String> {
        let region = region_of(region)?;
        let align = PageNumberAlign::parse(align)
            .ok_or_else(|| "align must be \"left\", \"center\" or \"right\"".to_owned())?;
        let (index, _) = self
            .running_section(page)
            .ok_or_else(|| "the document has no section".to_owned())?;
        let kind = self.running_kind_for_page(page, index);
        let ids = &mut self.edit_ids;
        let lowered = sections::insert_page_number(
            &self.document,
            index,
            region,
            kind,
            align,
            text,
            &mut || ids.next_id().ok(),
        )?;
        self.apply_action_caret_as(lowered.operations, lowered.caret, HistoryKind::FieldChange)
    }
}
