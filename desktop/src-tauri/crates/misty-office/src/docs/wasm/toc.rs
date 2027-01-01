use crate::docs::command::references::{self, LayoutFacts, TocUpdate};
use crate::docs::command::references::{TocOptions, TocSource, TocStyle};
use crate::docs::layout::cascade::StyleCascade;
use crate::docs::layout::paginate::first_page_labels;
use crate::docs::model::NodeId;
use crate::docs::model::v1::TabLeader;
use crate::docs::model::v1::{Definitions, Document, FieldRangeId, Paragraph};
use std::collections::HashMap;
use std::str::FromStr;
use wasm_bindgen::prelude::*;

use crate::docs::wasm::window::BodyLayout;
use crate::docs::wasm::{EditResult, HistoryKind, WasmDocument, to_js};

pub(crate) struct EditorFacts<'a> {
    definitions: &'a Definitions,
    cascade: StyleCascade<'a>,
    pages: Result<HashMap<NodeId, String>, String>,
}

impl<'a> EditorFacts<'a> {
    pub(crate) fn with_pages(definitions: &'a Definitions, pages: HashMap<NodeId, String>) -> Self {
        Self {
            definitions,
            cascade: StyleCascade::new(definitions),
            pages: Ok(pages),
        }
    }
}

impl LayoutFacts for EditorFacts<'_> {
    fn heading_level(&self, paragraph: &Paragraph) -> Option<u8> {
        crate::docs::layout::fold::heading_level(
            paragraph.properties.get(),
            self.definitions,
            &self.cascade,
        )
    }

    fn page_label(&self, node: NodeId) -> Option<String> {
        self.pages
            .as_ref()
            .ok()
            .and_then(|pages| pages.get(&node).cloned())
    }

    fn whole_pagination(&self) -> Result<(), String> {
        self.pages.as_ref().map(|_| ()).map_err(Clone::clone)
    }
}

impl WasmDocument {
    fn toc_facts<'a>(document: &'a Document, layout: &BodyLayout) -> EditorFacts<'a> {
        let definitions = document.definitions();
        if layout.is_windowed() {
            return EditorFacts {
                definitions,
                cascade: StyleCascade::new(definitions),
                pages: Err(
                    "a table of contents needs the whole document paginated, and this one is \
                     laid out a window at a time"
                        .to_owned(),
                ),
            };
        }
        let pages = first_page_labels(layout.resident(), &definitions.sections);
        EditorFacts::with_pages(definitions, pages)
    }

    fn toc_tab_position(&self) -> i32 {
        let config = &self.default_config;
        config.page_size.width.raw() - config.margin_start.raw() - config.margin_end.raw()
    }
}

#[wasm_bindgen]
impl WasmDocument {
    #[wasm_bindgen(js_name = updateTableOfContents)]
    pub fn update_table_of_contents(
        &mut self,
        id: &str,
        mode: &str,
    ) -> Result<EditResult, JsValue> {
        self.update_table_of_contents_inner(id, mode).map_err(to_js)
    }
}

impl WasmDocument {
    pub(crate) fn update_table_of_contents_inner(
        &mut self,
        id: &str,
        mode: &str,
    ) -> Result<EditResult, String> {
        let mode = match mode {
            "pageNumbers" => TocUpdate::PageNumbers,
            "entire" => TocUpdate::Entire,
            _ => return Err("update mode must be pageNumbers or entire".to_owned()),
        };
        let field = if id.is_empty() {
            None
        } else {
            let node = NodeId::from_str(id).map_err(|_| "invalid field range id".to_owned())?;
            Some(FieldRangeId::new(node))
        };
        let tab = self.toc_tab_position();
        let facts = Self::toc_facts(&self.document, &self.layout);
        let ids = &mut self.edit_ids;
        let operations = references::update_table_of_contents(
            &self.document,
            &facts,
            field,
            mode,
            tab,
            &mut || ids.next_id().ok(),
        )?;
        drop(facts);
        self.apply_action_as(operations, HistoryKind::FieldChange)
    }
}

#[derive(Debug, Default, serde::Deserialize, serde::Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct TocSettings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) levels: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) page_numbers: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) right_align: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) leader: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) hyperlinks: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) styles: Option<Vec<(String, u8)>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) caption: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) include_label: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) format: Option<String>,
}

fn leader_token(leader: Option<TabLeader>) -> &'static str {
    match leader {
        None => "none",
        Some(TabLeader::Hyphen) => "hyphen",
        Some(TabLeader::Underscore) => "underscore",
        Some(TabLeader::Dot | TabLeader::MiddleDot | TabLeader::Heavy) => "dot",
    }
}

impl TocSettings {
    pub(crate) fn options(&self) -> Result<TocOptions, String> {
        let mut options = TocOptions {
            max_level: references::toc_level(self.levels.unwrap_or(0)),
            ..TocOptions::default()
        };
        options.page_numbers = self.page_numbers.unwrap_or(true);
        options.right_align = self.right_align.unwrap_or(true);
        options.hyperlinks = self.hyperlinks.unwrap_or(false);
        options.leader = match self.leader.as_deref().unwrap_or("dot") {
            "none" => None,
            "dot" => Some(TabLeader::Dot),
            "hyphen" => Some(TabLeader::Hyphen),
            "underscore" => Some(TabLeader::Underscore),
            other => return Err(format!("unknown tab leader {other:?}")),
        };
        if let Some(format) = &self.format {
            options.style = TocStyle::parse(format)
                .ok_or_else(|| format!("unknown contents format {format:?}"))?;
        }
        if let Some(label) = &self.caption {
            let label = label.trim();
            if label.is_empty() || label.contains('"') {
                return Err("a table of figures needs a caption label".to_owned());
            }
            options.source = TocSource::Captions {
                label: label.to_owned(),
                include_label: self.include_label.unwrap_or(true),
            };
        } else if let Some(styles) = &self.styles {
            if styles.is_empty() {
                return Err("choose at least one style to build the table from".to_owned());
            }
            for (name, level) in styles {
                if name.trim().is_empty() || name.contains(['"', ',']) {
                    return Err(format!("{name:?} cannot be named in a contents field"));
                }
                if !(1..=references::MAX_TOC_LEVEL).contains(level) {
                    return Err("a contents level is 1 to 9".to_owned());
                }
            }
            options.source = TocSource::Styles(styles.clone());
        }
        Ok(options)
    }

    pub(crate) fn of(options: &TocOptions) -> Self {
        let mut settings = Self {
            levels: Some(u32::from(options.max_level)),
            page_numbers: Some(options.page_numbers),
            right_align: Some(options.right_align),
            leader: Some(leader_token(options.leader).to_owned()),
            hyperlinks: Some(options.hyperlinks),
            format: Some(options.style.token().to_owned()),
            ..Self::default()
        };
        match &options.source {
            TocSource::OutlineLevels => {}
            TocSource::Styles(styles) => settings.styles = Some(styles.clone()),
            TocSource::Captions {
                label,
                include_label,
            } => {
                settings.caption = Some(label.clone());
                settings.include_label = Some(*include_label);
            }
        }
        settings
    }
}

#[wasm_bindgen]
impl WasmDocument {
    #[wasm_bindgen(js_name = insertTableOfContentsWith)]
    pub fn insert_table_of_contents_with(
        &mut self,
        node: &str,
        settings: &str,
    ) -> Result<EditResult, JsValue> {
        self.insert_table_of_contents_with_inner(node, settings)
            .map_err(to_js)
    }

    #[wasm_bindgen(js_name = tableOfContentsSettings)]
    pub fn table_of_contents_settings(&self, id: &str) -> Result<String, JsValue> {
        self.table_of_contents_settings_inner(id).map_err(to_js)
    }

    #[wasm_bindgen(js_name = removeTableOfContents)]
    pub fn remove_table_of_contents(&mut self, id: &str) -> Result<EditResult, JsValue> {
        self.remove_table_of_contents_inner(id).map_err(to_js)
    }

    #[wasm_bindgen(js_name = addParagraphsToContents)]
    pub fn add_paragraphs_to_contents(
        &mut self,
        start_node: &str,
        start_offset: u32,
        end_node: &str,
        end_offset: u32,
        level: i32,
    ) -> Result<EditResult, JsValue> {
        self.add_paragraphs_to_contents_inner(start_node, start_offset, end_node, end_offset, level)
            .map_err(to_js)
    }

    #[wasm_bindgen(js_name = contentsLevelAt)]
    #[must_use]
    pub fn contents_level_at(&self, node: &str) -> i32 {
        let Ok(id) = NodeId::from_str(node) else {
            return -1;
        };
        let Some(direct) = crate::docs::edit::paragraph_properties(&self.document, id) else {
            return -1;
        };
        let definitions = self.document.definitions();
        let cascade = StyleCascade::new(definitions);
        crate::docs::layout::fold::heading_level(&direct, definitions, &cascade)
            .map_or(-1, i32::from)
    }
}

impl WasmDocument {
    pub(crate) fn insert_table_of_contents_with_inner(
        &mut self,
        node: &str,
        settings: &str,
    ) -> Result<EditResult, String> {
        let settings = if settings.trim().is_empty() {
            "{}"
        } else {
            settings
        };
        let settings: TocSettings = serde_json::from_str(settings)
            .map_err(|error| format!("unreadable contents settings: {error}"))?;
        let options = settings.options()?;
        let Ok(before) = NodeId::from_str(node) else {
            return Err(crate::refused!(
                "toc.body-only",
                "A table of contents goes in the document body, not in a header, footer or note."
            )
            .to_owned());
        };
        let tab = self.toc_tab_position();
        let facts = Self::toc_facts(&self.document, &self.layout);
        let ids = &mut self.edit_ids;
        let placed = references::insert_table_of_contents_with(
            &self.document,
            &facts,
            before,
            &options,
            tab,
            &mut || ids.next_id().ok(),
        )?;
        drop(facts);
        self.apply_action_caret_as(placed.operations, placed.caret, HistoryKind::FieldChange)
    }

    fn toc_field_id(id: &str) -> Result<Option<FieldRangeId>, String> {
        if id.is_empty() {
            return Ok(None);
        }
        let node = NodeId::from_str(id).map_err(|_| "invalid field range id".to_owned())?;
        Ok(Some(FieldRangeId::new(node)))
    }

    pub(crate) fn table_of_contents_settings_inner(&self, id: &str) -> Result<String, String> {
        let options = references::toc_options(&self.document, Self::toc_field_id(id)?)?;
        serde_json::to_string(&TocSettings::of(&options)).map_err(|error| error.to_string())
    }

    pub(crate) fn remove_table_of_contents_inner(
        &mut self,
        id: &str,
    ) -> Result<EditResult, String> {
        let operations =
            references::remove_table_of_contents(&self.document, Self::toc_field_id(id)?)?;
        self.apply_action_as(operations, HistoryKind::FieldChange)
    }

    pub(crate) fn add_paragraphs_to_contents_inner(
        &mut self,
        start_node: &str,
        start_offset: u32,
        end_node: &str,
        end_offset: u32,
        level: i32,
    ) -> Result<EditResult, String> {
        let level = match level {
            -1 => None,
            1..=9 => Some(level as u8),
            _ => return Err("a contents level is 1 to 9, or -1 for do not show".to_owned()),
        };
        let (start, end) = self.order_endpoints(start_node, start_offset, end_node, end_offset)?;
        let paragraphs = self.paragraphs_in_selection(start, end);
        let facts = EditorFacts::with_pages(self.document.definitions(), HashMap::new());
        let operations =
            references::add_paragraphs_to_contents(&self.document, &facts, &paragraphs, level)?;
        drop(facts);
        if operations.is_empty() {
            return Err(crate::refused!(
                "toc.add-text-unchanged",
                "This paragraph is already listed that way."
            )
            .to_owned());
        }
        self.apply_action_as(operations, HistoryKind::ParagraphFormatting)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::docs::model::v1::{BlockNode, InlineNode};
    use crate::docs::wasm::node_plain_text;
    use crate::docs::wasm::tests::wasm_document;

    fn body_lines(document: &WasmDocument) -> Vec<String> {
        document
            .document
            .body()
            .iter()
            .filter_map(|block| match block {
                BlockNode::Paragraph(paragraph) => Some(node_plain_text(&paragraph.inlines)),
                _ => None,
            })
            .collect()
    }

    fn fixture_id(n: u64) -> NodeId {
        NodeId::from_parts(91, n).expect("non-zero")
    }

    fn fixture_run(id: u64, text: &str) -> InlineNode {
        InlineNode::Run(crate::docs::model::v1::Run {
            id: fixture_id(id),
            properties: crate::docs::model::v1::RunProperties::default().into(),
            text: text.to_owned(),
        })
    }

    fn fixture_paragraph(
        id: u64,
        style: Option<crate::docs::model::v1::StyleId>,
        inlines: Vec<InlineNode>,
    ) -> BlockNode {
        BlockNode::Paragraph(Paragraph {
            id: fixture_id(id),
            properties: crate::docs::model::v1::ParagraphProperties {
                style_ref: style,
                ..crate::docs::model::v1::ParagraphProperties::default()
            }
            .into(),
            inlines,
        })
    }

    fn fixture_caption(id: u64, label: &str, number: &str, text: &str) -> BlockNode {
        fixture_paragraph(
            id,
            None,
            vec![
                fixture_run(id + 1, &format!("{label} ")),
                InlineNode::Field(Box::new(crate::docs::model::v1::Field {
                    id: fixture_id(id + 2),
                    instruction: format!("SEQ {label} \\* ARABIC"),
                    kind: crate::docs::model::v1::FieldKind::Seq {
                        name: label.to_owned(),
                    },
                    inlines: vec![fixture_run(id + 3, number)],
                    form: None,
                    update: crate::docs::model::v1::FieldUpdateState::default(),
                })),
                fixture_run(id + 4, &format!(": {text}")),
            ],
        )
    }

    fn fixture_style(name: &str) -> crate::docs::model::v1::Style {
        crate::docs::model::v1::Style {
            kind: crate::docs::model::v1::StyleKind::Paragraph,
            is_default: false,
            name: Some(name.to_owned()),
            aliases: None,
            based_on: None,
            next: None,
            link: None,
            hidden: false,
            ui_priority: None,
            semi_hidden: false,
            unhide_when_used: false,
            q_format: false,
            locked: false,
            paragraph: None,
            run: None,
            table: None,
            table_row: None,
            table_cell: None,
            conditional: Vec::new(),
            custom_style: false,
        }
    }

    fn first_paragraph(d: &WasmDocument) -> &Paragraph {
        match d.document.body().first() {
            Some(BlockNode::Paragraph(paragraph)) => paragraph,
            _ => panic!("the body starts with a paragraph"),
        }
    }

    fn instruction(d: &WasmDocument) -> String {
        d.field_range_spans()[0]
            .split('\t')
            .nth(1)
            .expect("an instruction")
            .to_owned()
    }

    #[test]
    fn a_table_of_figures_lists_the_captions_of_its_label_and_updates_from_them() {
        let document = Document::new(
            fixture_id(1),
            vec![
                fixture_paragraph(2, None, vec![fixture_run(3, "Intro")]),
                fixture_caption(10, "Figure", "1", "Revenue"),
                fixture_caption(20, "Table", "1", "Rates"),
                fixture_caption(30, "Figure", "2", "Costs"),
            ],
            crate::docs::model::v1::Definitions::default(),
        )
        .expect("a valid document");
        let mut d = wasm_document(document);
        let intro = fixture_id(2).to_string();
        d.insert_table_of_contents_with_inner(&intro, r#"{"caption":"Figure"}"#)
            .expect("insert a table of figures");
        let lines = body_lines(&d);
        assert!(lines[0].starts_with("Figure 1: Revenue\t"), "{lines:?}");
        assert!(lines[1].starts_with("Figure 2: Costs\t"), "{lines:?}");
        assert_eq!(lines[2], "Intro", "the Table caption is not listed");
        assert!(
            instruction(&d).contains("\\c \"Figure\""),
            "{}",
            instruction(&d)
        );
        assert!(
            first_paragraph(&d)
                .properties
                .get()
                .style_ref
                .is_some_and(|id| d
                    .document
                    .definitions()
                    .styles
                    .get(&id)
                    .and_then(|s| s.name.as_deref())
                    == Some("table of figures")),
            "entries carry Word's table-of-figures style"
        );
        d.update_table_of_contents_inner("", "entire")
            .expect("an update rebuilds from the captions");
        assert!(body_lines(&d)[1].starts_with("Figure 2: Costs\t"));

        d.remove_table_of_contents_inner("").expect("remove");
        d.insert_table_of_contents_with_inner(
            &intro,
            r#"{"caption":"Figure","includeLabel":false}"#,
        )
        .expect("caption text only");
        let lines = body_lines(&d);
        assert!(lines[0].starts_with("Revenue\t"), "{lines:?}");
        assert!(lines[1].starts_with("Costs\t"), "{lines:?}");
    }

    #[test]
    fn a_table_built_from_chosen_styles_lists_them_at_their_levels_and_keeps_them() {
        let callout = crate::docs::model::v1::StyleId::new(fixture_id(60));
        let mut definitions = crate::docs::model::v1::Definitions::default();
        definitions.styles.insert(callout, fixture_style("Callout"));
        let document = Document::new(
            fixture_id(1),
            vec![
                fixture_paragraph(2, None, vec![fixture_run(3, "Intro")]),
                fixture_paragraph(4, Some(callout), vec![fixture_run(5, "Key point")]),
            ],
            definitions,
        )
        .expect("a valid document");
        let mut d = wasm_document(document);
        let intro = fixture_id(2).to_string();
        d.insert_table_of_contents_with_inner(&intro, r#"{"styles":[["Callout",2]]}"#)
            .expect("insert from styles");
        assert!(body_lines(&d)[0].starts_with("Key point\t"));
        assert!(
            first_paragraph(&d)
                .properties
                .get()
                .style_ref
                .is_some_and(|id| d
                    .document
                    .definitions()
                    .styles
                    .get(&id)
                    .and_then(|s| s.name.as_deref())
                    == Some("TOC 2")),
            "listed at the level its style is paired with"
        );
        assert!(
            instruction(&d).contains("\\t \"Callout,2\""),
            "{}",
            instruction(&d)
        );
        d.update_table_of_contents_inner("", "entire")
            .expect("the update keeps building from the styles");
        assert!(body_lines(&d)[0].starts_with("Key point\t"));
        assert!(
            d.insert_table_of_contents_with_inner(&intro, r#"{"styles":[]}"#)
                .is_err(),
            "an empty style list is refused rather than read as outline levels"
        );
    }
}
