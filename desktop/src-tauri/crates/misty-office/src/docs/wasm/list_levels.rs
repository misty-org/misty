// SPDX-License-Identifier: Apache-2.0

use crate::docs::edit::Operation;
use crate::docs::layout::cascade::StyleCascade;
use crate::docs::model::NodeId;
use crate::docs::model::v1::{Indentation, NumberingRef, ParagraphProperties, StyleId, StyleKind};
use std::collections::BTreeSet;
use wasm_bindgen::JsValue;

use crate::docs::wasm::{EditResult, HistoryKind, ParagraphIndex, WasmDocument, to_js};

pub(crate) const INDENT_STEP_TWIPS: i32 = 360;

const MAX_LEVEL: i32 = 8;

fn merged(base: Option<Indentation>, over: Option<Indentation>) -> Indentation {
    let base = base.unwrap_or_default();
    let Some(over) = over else {
        return base;
    };
    Indentation {
        start_twips: over.start_twips.or(base.start_twips),
        end_twips: over.end_twips.or(base.end_twips),
        first_line_twips: over.first_line_twips.or(base.first_line_twips),
        hanging_twips: over.hanging_twips.or(base.hanging_twips),
    }
}

pub(crate) struct ListItem {
    pub direct: ParagraphProperties,
    pub effective: ParagraphProperties,
    pub inherited: Option<Indentation>,
}

pub(crate) fn level_change(
    item: &ListItem,
    level_indent: &dyn Fn(u8) -> Option<Option<Indentation>>,
    delta: i32,
) -> Option<ParagraphProperties> {
    let numbering = item.effective.numbering?;
    let current = numbering.level;
    let current_def = level_indent(current).flatten();
    let drawn = merged(current_def, item.effective.indentation);
    let drawn_start = drawn.start_twips.unwrap_or(0);
    let hanging = drawn.hanging_twips.unwrap_or(0);
    let natural_at = |level: u8| {
        merged(level_indent(level).flatten(), item.inherited)
            .start_twips
            .unwrap_or(0)
    };
    let wanted = u8::try_from((i32::from(current) + delta).clamp(0, MAX_LEVEL)).unwrap_or(0);

    let (level, desired) = if wanted != current && level_indent(wanted).is_some() {
        let wanted_def = level_indent(wanted).flatten();
        let step = match (
            current_def.and_then(|i| i.start_twips),
            wanted_def.and_then(|i| i.start_twips),
        ) {
            (Some(from), Some(to)) if from != to => to - from,
            _ => INDENT_STEP_TWIPS * (i32::from(wanted) - i32::from(current)),
        };
        (wanted, drawn_start + step)
    } else if delta > 0 && wanted != current {
        (current, drawn_start + INDENT_STEP_TWIPS * delta)
    } else if delta < 0 {
        let natural = natural_at(current);
        if drawn_start <= natural {
            return None;
        }
        (
            current,
            (drawn_start + INDENT_STEP_TWIPS * delta).max(natural),
        )
    } else {
        return None;
    };
    let desired = desired.max(hanging).max(0);

    let mut next = item.direct.clone();
    if level != current || next.numbering.is_some() {
        next.numbering = Some(NumberingRef { level, ..numbering });
        next.numbering_none = false;
    }
    let mut indent = next.indentation.unwrap_or_default();
    indent.start_twips = (desired != natural_at(level)).then_some(desired);
    next.indentation = (indent != Indentation::default()).then_some(indent);
    (next != item.direct).then_some(next)
}

pub(crate) fn indent_change(
    direct: &ParagraphProperties,
    effective: &ParagraphProperties,
    inherited: Option<Indentation>,
    delta: i32,
) -> Option<ParagraphProperties> {
    let drawn = effective.indentation.unwrap_or_default();
    let drawn_start = drawn.start_twips.unwrap_or(0);
    let floor = drawn.hanging_twips.unwrap_or(0);
    let desired = (drawn_start + delta).max(floor).max(0);
    let natural = inherited.and_then(|i| i.start_twips).unwrap_or(0);
    let mut next = direct.clone();
    let mut indent = next.indentation.unwrap_or_default();
    indent.start_twips = (desired != natural).then_some(desired);
    next.indentation = (indent != Indentation::default()).then_some(indent);
    (next != *direct).then_some(next)
}

pub(crate) fn set_list_numbering(
    p: &mut ParagraphProperties,
    target: Option<NumberingRef>,
    styled: &BTreeSet<Option<StyleId>>,
) {
    p.numbering = target;
    p.numbering_none = target.is_none() && styled.contains(&p.style_ref);
}

impl WasmDocument {
    pub(crate) fn effective_numbering(&self, node: NodeId) -> Option<NumberingRef> {
        let direct = crate::docs::edit::paragraph_properties(&self.document, node)?;
        StyleCascade::new(self.document.definitions())
            .resolve_paragraph(&direct)
            .numbering
    }

    pub(crate) fn styles_supplying_numbering(&self) -> BTreeSet<Option<StyleId>> {
        let definitions = self.document.definitions();
        let cascade = StyleCascade::new(definitions);
        let supplies = |style_ref: Option<StyleId>| {
            let probe = ParagraphProperties {
                style_ref,
                ..ParagraphProperties::default()
            };
            cascade.resolve_paragraph(&probe).numbering.is_some()
        };
        let mut out = BTreeSet::new();
        if supplies(None) {
            out.insert(None);
        }
        for (id, style) in definitions.styles.iter() {
            if style.kind == StyleKind::Paragraph && supplies(Some(*id)) {
                out.insert(Some(*id));
            }
        }
        out
    }

    fn selected_list_items(
        &self,
        start_node: &str,
        start_offset: u32,
        end_node: &str,
        end_offset: u32,
    ) -> Result<Vec<(NodeId, ListItem)>, String> {
        let (start, end) = self.order_endpoints(start_node, start_offset, end_node, end_offset)?;
        let by_id = ParagraphIndex::build(&self.document);
        let cascade = StyleCascade::new(self.document.definitions());
        Ok(self
            .paragraphs_in_selection(start, end)
            .into_iter()
            .filter_map(|node| {
                let direct = by_id.properties(node)?;
                let effective = cascade.resolve_paragraph(&direct);
                let bare = ParagraphProperties {
                    indentation: None,
                    ..direct.clone()
                };
                let inherited = cascade.resolve_paragraph(&bare).indentation;
                Some((
                    node,
                    ListItem {
                        direct,
                        effective,
                        inherited,
                    },
                ))
            })
            .collect())
    }

    fn apply_paragraph_rewrites(
        &mut self,
        rewrites: Vec<(NodeId, ParagraphProperties, ParagraphProperties)>,
        kind: HistoryKind,
        nothing: &str,
    ) -> Result<EditResult, JsValue> {
        if rewrites.is_empty() {
            return Err(to_js(nothing.to_owned()));
        }
        let mut ops: Vec<Operation> = Vec::with_capacity(rewrites.len());
        for (node, current, next) in rewrites {
            let properties = self.track_paragraph_change(&current, next).map_err(to_js)?;
            ops.push(Operation::SetParagraphProperties {
                node,
                properties: Box::new(properties),
            });
        }
        self.apply_action_as(ops, kind).map_err(to_js)
    }

    pub(crate) fn adjust_list_level_inner(
        &mut self,
        start_node: &str,
        start_offset: u32,
        end_node: &str,
        end_offset: u32,
        delta: i32,
    ) -> Result<EditResult, JsValue> {
        let items = self
            .selected_list_items(start_node, start_offset, end_node, end_offset)
            .map_err(to_js)?;
        if items
            .first()
            .is_none_or(|(_, item)| item.effective.numbering.is_none())
        {
            return Err(to_js(
                "list level adjustment requires a list paragraph".into(),
            ));
        }
        let resolver = self.document.definitions().numbering_resolver();
        let rewrites: Vec<_> = items
            .into_iter()
            .filter_map(|(node, item)| {
                let numbering = item.effective.numbering?;
                let level_indent = |level: u8| {
                    resolver
                        .level(NumberingRef { level, ..numbering })
                        .map(|l| l.paragraph_properties.as_ref().and_then(|p| p.indentation))
                };
                level_change(&item, &level_indent, delta).map(|next| (node, item.direct, next))
            })
            .collect();
        self.apply_paragraph_rewrites(
            rewrites,
            HistoryKind::ListFormatting,
            "refused: The list item is already at its outermost level",
        )
    }

    pub(crate) fn adjust_indent_inner(
        &mut self,
        start_node: &str,
        start_offset: u32,
        end_node: &str,
        end_offset: u32,
        delta: i32,
    ) -> Result<EditResult, JsValue> {
        let items = self
            .selected_list_items(start_node, start_offset, end_node, end_offset)
            .map_err(to_js)?;
        let rewrites: Vec<_> = items
            .into_iter()
            .filter_map(|(node, item)| {
                indent_change(&item.direct, &item.effective, item.inherited, delta)
                    .map(|next| (node, item.direct, next))
            })
            .collect();
        self.apply_paragraph_rewrites(
            rewrites,
            HistoryKind::ParagraphFormatting,
            "refused: The paragraph is already at the margin",
        )
    }
}
