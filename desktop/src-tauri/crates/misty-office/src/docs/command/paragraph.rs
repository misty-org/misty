// SPDX-License-Identifier: Apache-2.0

use crate::docs::edit::Operation;
use crate::docs::model::NodeId;
use crate::docs::model::v1::{
    Alignment, Indentation, LineRule, NumberingRef, ParagraphProperties, StyleId,
};

pub type Track<'a> = &'a mut dyn FnMut(
    &ParagraphProperties,
    ParagraphProperties,
) -> Result<ParagraphProperties, String>;

const NO_INDENT: Indentation = Indentation {
    start_twips: None,
    end_twips: None,
    first_line_twips: None,
    hanging_twips: None,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ParagraphChange {
    Alignment(Alignment),
    LineSpacingMultiple(u16),
    LineSpacingFixed { twips: i32, at_least: bool },
    SpaceBefore(i32),
    SpaceAfter(i32),
    AdjustIndent(i32),
    StartIndent(i32),
    EndIndent(i32),
    FirstLineIndent(i32),
    Style(Option<StyleId>),
    Numbering(Option<NumberingRef>),
    ListLevel(i32),
}

impl ParagraphChange {
    pub fn apply(self, p: &mut ParagraphProperties) {
        match self {
            Self::Alignment(alignment) => p.alignment = Some(alignment),
            Self::LineSpacingMultiple(percent) => {
                let mut spacing = p.spacing.unwrap_or_default();
                spacing.line_percent = Some(percent);
                spacing.line_rule = None;
                spacing.line_twips = None;
                p.spacing = Some(spacing);
            }
            Self::LineSpacingFixed { twips, at_least } => {
                let mut spacing = p.spacing.unwrap_or_default();
                spacing.line_rule = Some(if at_least {
                    LineRule::AtLeast
                } else {
                    LineRule::Exact
                });
                spacing.line_twips = Some(twips.max(0));
                spacing.line_percent = None;
                p.spacing = Some(spacing);
            }
            Self::SpaceBefore(twips) => {
                let mut spacing = p.spacing.unwrap_or_default();
                if twips < 0 {
                    spacing.before_twips = None;
                    spacing.before_auto = None;
                } else {
                    spacing.before_twips = Some(twips);
                    spacing.before_auto = Some(false);
                }
                p.spacing = Some(spacing);
            }
            Self::SpaceAfter(twips) => {
                let mut spacing = p.spacing.unwrap_or_default();
                if twips < 0 {
                    spacing.after_twips = None;
                    spacing.after_auto = None;
                } else {
                    spacing.after_twips = Some(twips);
                    spacing.after_auto = Some(false);
                }
                p.spacing = Some(spacing);
            }
            Self::AdjustIndent(delta) => {
                let mut indent = p.indentation.unwrap_or(NO_INDENT);
                let current = indent.start_twips.unwrap_or(0);
                indent.start_twips = Some((current + delta).max(0));
                p.indentation = Some(indent);
            }
            Self::StartIndent(twips) => {
                let mut indent = p.indentation.unwrap_or(NO_INDENT);
                indent.start_twips = Some(twips.max(0));
                p.indentation = Some(indent);
            }
            Self::EndIndent(twips) => {
                let mut indent = p.indentation.unwrap_or(NO_INDENT);
                indent.end_twips = Some(twips.max(0));
                p.indentation = Some(indent);
            }
            Self::FirstLineIndent(twips) => {
                let mut indent = p.indentation.unwrap_or(NO_INDENT);
                if twips > 0 {
                    indent.first_line_twips = Some(twips);
                    indent.hanging_twips = None;
                } else if twips < 0 {
                    indent.hanging_twips = Some(-twips);
                    indent.first_line_twips = None;
                } else {
                    indent.first_line_twips = None;
                    indent.hanging_twips = None;
                }
                p.indentation = Some(indent);
            }
            Self::Style(style) => p.style_ref = style,
            Self::Numbering(numbering) => p.numbering = numbering,
            Self::ListLevel(delta) => {
                if let Some(mut numbering) = p.numbering {
                    let level = (i32::from(numbering.level) + delta).clamp(0, 8);
                    numbering.level = u8::try_from(level).unwrap_or(0);
                    p.numbering = Some(numbering);
                }
            }
        }
    }
}

#[must_use]
pub fn alignment(name: &str) -> Alignment {
    match name {
        "center" => Alignment::Center,
        "end" | "right" => Alignment::End,
        "justify" => Alignment::Justify,
        _ => Alignment::Start,
    }
}

pub fn set_properties(
    leading: Vec<Operation>,
    targets: Vec<(NodeId, ParagraphProperties)>,
    change: impl Fn(&mut ParagraphProperties),
    track: Track<'_>,
) -> Result<Vec<Operation>, String> {
    let mut operations = leading;
    for (node, mut properties) in targets {
        let current = properties.clone();
        change(&mut properties);
        let properties = track(&current, properties)?;
        operations.push(Operation::SetParagraphProperties {
            node,
            properties: Box::new(properties),
        });
    }
    if operations.is_empty() {
        return Err("no paragraph in selection".to_owned());
    }
    Ok(operations)
}
