// SPDX-License-Identifier: Apache-2.0

use super::{FormFieldKind, InlineNode, ReviewProjection};

#[must_use]
pub fn node_plain_text(inlines: &[InlineNode]) -> String {
    node_plain_text_with_projection(inlines, ReviewProjection::FinalWithMarkup)
}

#[must_use]
pub fn node_plain_text_with_projection(
    inlines: &[InlineNode],
    projection: ReviewProjection,
) -> String {
    let mut out = String::new();
    append_node_plain_text(inlines, projection, &mut out);
    out
}

pub fn append_node_plain_text(
    inlines: &[InlineNode],
    projection: ReviewProjection,
    out: &mut String,
) {
    for inline in inlines {
        match inline {
            InlineNode::Run(run) => out.push_str(&run.text),
            InlineNode::Tab(_) => out.push('\t'),
            InlineNode::Break(_) => out.push('\n'),
            InlineNode::Symbol(symbol) => {
                if let Some(ch) = char::from_u32(symbol.char) {
                    out.push(ch);
                }
            }
            InlineNode::Hyperlink(hyperlink) => {
                append_node_plain_text(&hyperlink.inlines, projection, out);
            }
            InlineNode::Revision(revision) if revision.kind.contributes_to(projection) => {
                append_node_plain_text(&revision.inlines, projection, out);
            }
            InlineNode::Revision(_) => {}
            InlineNode::Sdt(sdt) => append_node_plain_text(&sdt.inlines, projection, out),
            InlineNode::Field(field) => match field.form.as_ref().map(|form| &form.kind) {
                Some(FormFieldKind::CheckBox(checkbox)) => {
                    out.push(checkbox.glyph());
                }
                _ => append_node_plain_text(&field.inlines, projection, out),
            },
            _ => {}
        }
    }
}
