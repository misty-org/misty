// SPDX-License-Identifier: Apache-2.0

use crate::docs::edit::Pos;
use crate::docs::model::NodeId;
use crate::docs::model::v1::BlockNode;
use std::str::FromStr;
use wasm_bindgen::prelude::*;

use crate::docs::wasm::{Caret, WasmDocument, empty_paragraph_block, node_plain_text};

pub(crate) const BODY_STORY: usize = 0;

impl WasmDocument {
    pub(crate) fn paste_landing(
        &mut self,
        blocks: &mut Vec<BlockNode>,
        start: Pos,
        block_index: usize,
        split: Option<NodeId>,
    ) -> Result<Pos, String> {
        if let Some(BlockNode::Paragraph(last)) = blocks.last() {
            return Ok(Pos::new(
                last.id,
                node_plain_text(&last.inlines).len() as u32,
            ));
        }
        if start.offset == 0 {
            return Ok(Pos::new(start.node, 0));
        }
        if let Some(tail) = split {
            return Ok(Pos::new(tail, 0));
        }
        if let Some(BlockNode::Paragraph(next)) = self.document.body().get(block_index + 1) {
            return Ok(Pos::new(next.id, 0));
        }
        let filler = empty_paragraph_block(&mut self.edit_ids)?;
        let BlockNode::Paragraph(paragraph) = &filler else {
            return Err("an empty paragraph is a paragraph".to_owned());
        };
        let landing = Pos::new(paragraph.id, 0);
        blocks.push(filler);
        Ok(landing)
    }

    pub(crate) fn story_of(&self, node: NodeId) -> (Option<usize>, Vec<(NodeId, u32, usize)>) {
        let paragraphs = self.ordered_paragraphs_by_surface();
        let story = paragraphs
            .iter()
            .find(|(id, _, _)| *id == node)
            .map(|(_, _, story)| *story);
        (story, paragraphs)
    }

    pub(crate) fn story_edge_of(
        paragraphs: &[(NodeId, u32, usize)],
        story: usize,
        toward_end: bool,
    ) -> Option<Caret> {
        let mut inside = paragraphs.iter().filter(|(_, _, s)| *s == story);
        let found = if toward_end {
            inside.next_back()
        } else {
            inside.next()
        };
        found.map(|(id, len, _)| Caret {
            node: id.to_string(),
            offset: if toward_end { *len } else { 0 },
        })
    }

    pub(crate) fn body_edge(&self, toward_end: bool) -> Caret {
        Self::story_edge_of(
            &self.ordered_paragraphs_by_surface(),
            BODY_STORY,
            toward_end,
        )
        .unwrap_or_else(|| Caret {
            node: self.document.id().to_string(),
            offset: 0,
        })
    }

    fn story_kind_of(&self, story: usize) -> &'static str {
        let definitions = self.document.definitions();
        let bands = [
            ("header", definitions.headers.iter().count()),
            ("footer", definitions.footers.iter().count()),
            ("footnote", definitions.footnotes.iter().count()),
            ("endnote", definitions.endnotes.iter().count()),
        ];
        if story == BODY_STORY {
            return "body";
        }
        let mut first = 1;
        for (kind, count) in bands {
            if story < first + count {
                return kind;
            }
            first += count;
        }
        "textBox"
    }
}

#[wasm_bindgen]
impl WasmDocument {
    #[wasm_bindgen(js_name = storyEdge)]
    #[must_use]
    pub fn story_edge(&self, node: &str, toward_end: bool) -> Caret {
        let Ok(id) = NodeId::from_str(node) else {
            return self.body_edge(toward_end);
        };
        let (story, paragraphs) = self.story_of(id);
        story
            .and_then(|story| Self::story_edge_of(&paragraphs, story, toward_end))
            .unwrap_or_else(|| self.body_edge(toward_end))
    }

    #[wasm_bindgen(js_name = storyKind)]
    #[must_use]
    pub fn story_kind(&self, node: &str) -> String {
        let Ok(id) = NodeId::from_str(node) else {
            return String::new();
        };
        match self.story_of(id).0 {
            Some(story) => self.story_kind_of(story).to_owned(),
            None => String::new(),
        }
    }
}
