use crate::docs::edit::Operation;
use wasm_bindgen::prelude::*;

use crate::docs::review::lower as review_lower;

use crate::docs::wasm::{HistoryKind, WasmDocument, to_js};

#[wasm_bindgen]
impl WasmDocument {
    #[wasm_bindgen(js_name = showAsOriginal)]
    pub fn show_as_original(&mut self) -> Result<bool, JsValue> {
        self.show_as_original_inner().map_err(to_js)
    }
}

impl WasmDocument {
    pub(crate) fn show_as_original_inner(&mut self) -> Result<bool, String> {
        if self
            .document
            .definitions()
            .settings
            .document_protection
            .is_some()
        {
            self.apply_action_as(
                vec![Operation::SetDocumentProtection { protection: None }],
                HistoryKind::DocumentProperties,
            )?;
        }
        match review_lower::decide_all_revisions(&self.document, false) {
            Ok(lowered) => {
                self.commit_review(lowered)?;
                Ok(true)
            }
            Err(refusal) if refusal.contains("review.no-revisions") => Ok(false),
            Err(refusal) => Err(refusal),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use crate::docs::export::write_document;
    use crate::docs::model::NodeId;
    use crate::docs::model::v1::{
        BlockNode, Definitions, Document, DocumentProtection, DocumentProtectionEdit, InlineNode,
        Paragraph, ParagraphProperties, Revision, RevisionKind, Run, RunProperties,
    };

    use crate::docs::wasm::open_document;

    fn id(n: u64) -> NodeId {
        NodeId::from_parts(n, 177).unwrap()
    }

    fn run(n: u64, text: &str) -> InlineNode {
        InlineNode::Run(Run {
            id: id(n),
            properties: RunProperties::default().into(),
            text: text.to_owned(),
        })
    }

    fn revision(n: u64, kind: RevisionKind, text: &str) -> InlineNode {
        InlineNode::Revision(Box::new(Revision {
            id: id(n),
            kind,
            author: Some("Reviewer".to_owned()),
            date: None,
            revision_id: Some(n.to_string()),
            editor_group: None,
            inlines: vec![run(n + 1, text)],
        }))
    }

    fn reviewed_docx() -> Vec<u8> {
        let mut definitions = Definitions::default();
        definitions.settings.document_protection = Some(DocumentProtection {
            edit: DocumentProtectionEdit::TrackedChanges,
            enforcement: true,
            formatting: false,
            password: None,
        });
        let document = Document::new(
            id(1),
            vec![BlockNode::Paragraph(Paragraph {
                id: id(10),
                properties: ParagraphProperties::default().into(),
                inlines: vec![
                    run(11, "Keep "),
                    revision(20, RevisionKind::Insertion, "added "),
                    revision(30, RevisionKind::Deletion, "removed"),
                ],
            })],
            definitions,
        )
        .expect("valid");
        write_document(&document, &BTreeMap::new()).expect("writes")
    }

    fn body_text(document: &crate::docs::wasm::WasmDocument) -> String {
        let mut out = String::new();
        for block in document.document.body() {
            if let BlockNode::Paragraph(paragraph) = block {
                collect(&paragraph.inlines, &mut out);
            }
        }
        out
    }

    fn collect(inlines: &[InlineNode], out: &mut String) {
        for inline in inlines {
            match inline {
                InlineNode::Run(run) => out.push_str(&run.text),
                InlineNode::Revision(revision) => collect(&revision.inlines, out),
                _ => {}
            }
        }
    }

    #[test]
    fn the_original_view_rejects_every_change_on_a_protected_copy() {
        let mut copy = open_document(&reviewed_docx()).expect("opens");
        assert_eq!(
            body_text(&copy),
            "Keep added removed",
            "precondition: both changes are there"
        );
        assert!(copy.show_as_original_inner().expect("original"));
        assert_eq!(body_text(&copy), "Keep removed");
        assert!(
            !format!("{:?}", copy.document.body()).contains("Revision("),
            "no tracked change is left to paint"
        );
        assert!(
            !copy.show_as_original_inner().expect("again"),
            "nothing left to reject"
        );
    }
}
