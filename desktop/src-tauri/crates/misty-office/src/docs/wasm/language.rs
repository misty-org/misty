// SPDX-License-Identifier: Apache-2.0

use super::*;

pub(crate) fn is_language_tag(tag: &str) -> bool {
    !tag.is_empty()
        && tag.len() <= 85
        && tag.split('-').all(|part| {
            !part.is_empty() && part.len() <= 8 && part.bytes().all(|b| b.is_ascii_alphanumeric())
        })
}

#[derive(Debug, Eq, PartialEq, serde::Serialize)]
pub(crate) struct LanguageSpan {
    pub(crate) start: u32,
    pub(crate) end: u32,
    pub(crate) language: String,
}

pub(crate) fn language_spans_inner(
    document: &Document,
    node: &str,
) -> Result<Vec<LanguageSpan>, String> {
    let id = NodeId::from_str(node).map_err(|_| format!("`{node}` is not a node id"))?;
    let paragraph =
        find_paragraph_any(document, id).ok_or_else(|| format!("`{node}` is not a paragraph"))?;
    let cascade = StyleCascade::new(document.definitions());
    let style = cascade.paragraph_style(&paragraph.properties);
    let mut spans: Vec<LanguageSpan> = Vec::new();
    for (start, end, direct) in crate::docs::edit::run_property_spans(paragraph) {
        let resolved = cascade.resolve_run(style, direct);
        let language = resolved
            .language
            .as_ref()
            .and_then(|language| language.value.clone())
            .unwrap_or_default();
        let last = spans.len().checked_sub(1);
        if let Some(last) = last.filter(|&i| spans[i].language == language) {
            spans[last].end = end;
        } else {
            spans.push(LanguageSpan {
                start,
                end,
                language,
            });
        }
    }
    Ok(spans)
}

#[wasm_bindgen]
impl WasmDocument {
    #[wasm_bindgen(js_name = languageSpans)]
    #[must_use]
    pub fn language_spans(&self, node: &str) -> String {
        language_spans_inner(&self.document, node)
            .ok()
            .and_then(|spans| serde_json::to_string(&spans).ok())
            .unwrap_or_else(|| "[]".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set_language(
        d: &mut WasmDocument,
        node: NodeId,
        start: u32,
        end: u32,
        tag: Option<&str>,
    ) -> Result<(), String> {
        let json = serde_json::json!({ "language": tag }).to_string();
        let character: crate::docs::edit::CharacterFormatDelta =
            serde_json::from_str(&json).map_err(|e| e.to_string())?;
        let ops = crate::docs::command::format::format_ranges(
            &[(node, start, end)],
            &FormatDelta {
                character: Some(Box::new(character)),
                ..Default::default()
            },
        );
        d.apply_action(ops).map(|_| ())
    }

    fn first_paragraph(d: &WasmDocument) -> NodeId {
        let mut nodes = Vec::new();
        collect_block_text(d.document.body(), &mut nodes);
        nodes[0].0
    }

    #[test]
    fn a_language_set_on_part_of_a_paragraph_is_its_own_span_and_survives_save() {
        let mut d = open_document(b"colour and couleur").unwrap();
        let node = first_paragraph(&d);
        let id = node.to_string();
        assert_eq!(
            language_spans_inner(&d.document, &id).unwrap(),
            vec![LanguageSpan {
                start: 0,
                end: 18,
                language: String::new()
            }]
        );
        set_language(&mut d, node, 11, 18, Some("fr-FR")).unwrap();
        let spans = language_spans_inner(&d.document, &id).unwrap();
        assert_eq!(
            spans,
            vec![
                LanguageSpan {
                    start: 0,
                    end: 11,
                    language: String::new()
                },
                LanguageSpan {
                    start: 11,
                    end: 18,
                    language: "fr-FR".into()
                },
            ]
        );
        assert_eq!(shared_language_in_range(&d.document, node, 11, 18), "fr-FR");
        assert_eq!(shared_language_in_range(&d.document, node, 0, 18), "");

        let bytes = write_document(&d.document, d.resources.as_map()).unwrap();
        let reopened = open_document(&bytes).unwrap();
        let reopened_node = first_paragraph(&reopened).to_string();
        assert_eq!(
            language_spans_inner(&reopened.document, &reopened_node)
                .unwrap()
                .last()
                .map(|span| span.language.as_str()),
            Some("fr-FR")
        );

        d.undo_inner().unwrap();
        assert_eq!(language_spans_inner(&d.document, &id).unwrap().len(), 1);
    }

    #[test]
    fn clearing_a_language_merges_the_spans_back() {
        let mut d = open_document(b"alpha beta").unwrap();
        let node = first_paragraph(&d);
        set_language(&mut d, node, 0, 10, Some("de-DE")).unwrap();
        set_language(&mut d, node, 6, 10, None).unwrap();
        let spans = language_spans_inner(&d.document, &node.to_string()).unwrap();
        assert_eq!(spans.len(), 2);
        assert_eq!(spans[0].language, "de-DE");
        assert_eq!(spans[1].language, "");
        set_language(&mut d, node, 0, 6, None).unwrap();
        assert_eq!(
            language_spans_inner(&d.document, &node.to_string())
                .unwrap()
                .len(),
            1
        );
    }

    #[test]
    fn an_unknown_node_is_an_error_not_a_panic() {
        let d = open_document(b"alpha").unwrap();
        assert!(language_spans_inner(&d.document, "not-a-node").is_err());
        assert!(language_spans_inner(&d.document, "9:9999").is_err());
    }

    #[test]
    fn language_tags_are_checked_for_shape_only() {
        for tag in ["en", "en-US", "zh-Hant-TW", "sr-Latn-RS", "x-klingon"] {
            assert!(is_language_tag(tag), "{tag}");
        }
        let long = "a".repeat(86);
        for tag in [
            "",
            "-",
            "en-",
            "en US",
            "en_US",
            "toolongsubtag",
            long.as_str(),
        ] {
            assert!(!is_language_tag(tag), "{tag:?}");
        }
    }
}
