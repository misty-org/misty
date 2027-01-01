// SPDX-License-Identifier: Apache-2.0

use super::*;

fn document() -> WasmDocument {
    open_document(b"Shared text for review.").expect("a document opens from plain text")
}

fn first_paragraph(d: &WasmDocument) -> String {
    d.document
        .body()
        .iter()
        .find_map(|block| match block {
            BlockNode::Paragraph(paragraph) => Some(paragraph.id.to_string()),
            _ => None,
        })
        .expect("a paragraph")
}

fn part(bytes: &[u8], name: &str) -> Option<String> {
    let mut package = DocxPackage::open(bytes, viewer_limits()).expect("open package");
    package
        .read_part(name)
        .ok()
        .map(|bytes| String::from_utf8(bytes).expect("utf-8"))
}

fn authored() -> WasmDocument {
    let mut d = document();
    d.set_active_author(
        "Ada Lovelace",
        Some("AL".to_owned()),
        Some("u_ada".to_owned()),
    )
    .expect("an active author");
    let node = first_paragraph(&d);
    d.add_comment(&node, 0, &node, 6, "Check this.", None, None, None)
        .expect("a comment");
    d.suggest_insert(&node, 0, "Draft: ", None, None, None)
        .expect("a suggestion");
    d
}

#[test]
fn docx_authorship_round_trips_as_word_writes_it() {
    let d = authored();
    let saved = d.export_docx().expect("saves");
    let comments = part(&saved, "word/comments.xml").expect("comments.xml");
    assert!(
        comments.contains(r#"w:author="Ada Lovelace""#) && comments.contains(r#"w:initials="AL""#),
        "{comments}"
    );
    let body = part(&saved, "word/document.xml").expect("document.xml");
    assert!(
        body.contains(r#"w:author="Ada Lovelace""#),
        "the tracked change names Ada"
    );
    assert!(
        part(&saved, "word/people.xml").is_none(),
        "without the host's opt-in no people.xml is written"
    );
    assert!(
        !body.contains("u_ada") && !comments.contains("u_ada"),
        "the wire id never enters the file"
    );

    let reopened = open_document(&saved).expect("reopens");
    let comment = reopened
        .document
        .definitions()
        .comments
        .iter()
        .map(|(_, comment)| comment)
        .next()
        .expect("the comment");
    assert_eq!(comment.author.as_deref(), Some("Ada Lovelace"));
    assert_eq!(comment.initials.as_deref(), Some("AL"));
    assert!(
        build_review_revision_summaries(&reopened.document)
            .iter()
            .any(|revision| revision.author.as_deref() == Some("Ada Lovelace")),
        "the suggestion comes back under Ada's name"
    );
    assert!(reopened.document.definitions().people.is_empty());
}
