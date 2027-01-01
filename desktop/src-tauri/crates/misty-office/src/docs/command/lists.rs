// SPDX-License-Identifier: Apache-2.0

use crate::docs::edit::table_structure::MintId;
use crate::docs::edit::{Operation, ParagraphIndex, refused};
use crate::docs::model::NodeId;
use crate::docs::model::v1::{
    AbstractNumbering, AbstractNumberingId, Document, Indentation, LevelJustification, LevelSuffix,
    NumberFormat, NumberingInstance, NumberingInstanceId, NumberingLevel, NumberingOverride,
    NumberingRef, ParagraphProperties,
};

#[must_use]
pub fn level(numbered: bool, level: u8) -> NumberingLevel {
    let (num_fmt, lvl_text) = if numbered {
        let format = match level % 3 {
            0 => NumberFormat::Decimal,
            1 => NumberFormat::LowerLetter,
            _ => NumberFormat::LowerRoman,
        };
        (format, format!("%{}.", u16::from(level) + 1))
    } else {
        let glyph = ["\u{2022}", "\u{25e6}", "\u{25aa}", "\u{2013}"][usize::from(level) % 4];
        (NumberFormat::Bullet, glyph.to_string())
    };
    with_marker(level, num_fmt, lvl_text, 720 + i32::from(level) * 720, 360)
}

#[must_use]
pub fn legal_level(level: u8) -> NumberingLevel {
    const START: [i32; 9] = [360, 792, 1224, 1728, 2232, 2736, 3240, 3744, 4320];
    const HANGING: [i32; 9] = [360, 432, 504, 648, 792, 936, 1080, 1224, 1440];
    let index = usize::from(level).min(8);
    let placeholders = (1..=u16::from(level) + 1)
        .map(|part| format!("%{part}"))
        .collect::<Vec<_>>()
        .join(".");
    with_marker(
        level,
        NumberFormat::Decimal,
        format!("{placeholders}."),
        START[index],
        HANGING[index],
    )
}

fn with_marker(
    level: u8,
    num_fmt: NumberFormat,
    lvl_text: String,
    start_twips: i32,
    hanging_twips: i32,
) -> NumberingLevel {
    NumberingLevel {
        picture_bullet: None,
        level,
        start: 1,
        num_fmt: Some(num_fmt),
        lvl_text: Some(lvl_text),
        lvl_jc: Some(LevelJustification::Start),
        suff: Some(LevelSuffix::Tab),
        is_lgl: false,
        paragraph_properties: Some(ParagraphProperties {
            indentation: Some(Indentation {
                start_twips: Some(start_twips),
                end_twips: None,
                first_line_twips: None,
                hanging_twips: Some(hanging_twips),
            }),
            ..ParagraphProperties::default()
        }),
        run_properties: None,
        style_ref: None,
        lvl_restart: None,
        pstyle: None,
        template_code: None,
        tentative: false,
    }
}

pub fn install(
    levels: Vec<NumberingLevel>,
    ids: MintId<'_>,
) -> Result<(NumberingInstanceId, Vec<Operation>), String> {
    let exhausted = || "id space exhausted".to_owned();
    let abstract_id = AbstractNumberingId::new(ids().ok_or_else(exhausted)?);
    let instance = NumberingInstanceId::new(ids().ok_or_else(exhausted)?);
    Ok((
        instance,
        vec![
            Operation::SetAbstractNumbering {
                id: abstract_id,
                definition: Some(Box::new(AbstractNumbering {
                    levels,
                    multi_level_type: None,
                    num_style_link: None,
                    style_link: None,
                })),
            },
            Operation::SetNumberingInstance {
                id: instance,
                instance: Some(Box::new(NumberingInstance {
                    abstract_ref: abstract_id,
                    overrides: Vec::new(),
                })),
            },
        ],
    ))
}

pub fn new_definition(
    numbered: bool,
    ids: MintId<'_>,
) -> Result<(NumberingInstanceId, Vec<Operation>), String> {
    install((0..=8).map(|n| level(numbered, n)).collect(), ids)
}

#[must_use]
pub fn number_format(document: &Document, instance: NumberingInstanceId) -> Option<NumberFormat> {
    let definitions = document.definitions();
    let resolved = definitions.numbering.get(&instance)?;
    let abstract_numbering = definitions.abstract_numbering.get(&resolved.abstract_ref)?;
    abstract_numbering
        .levels
        .first()
        .and_then(|first| first.num_fmt.clone())
}

fn numbered_item(document: &Document, start: NodeId) -> Result<NumberingRef, String> {
    let not_numbered = || {
        refused!(
            "list.continue-not-numbered",
            "Continue numbering works on a numbered list item."
        )
        .to_owned()
    };
    let current = crate::docs::edit::paragraph_properties(document, start)
        .and_then(|p| p.numbering)
        .ok_or_else(not_numbered)?;
    if number_format(document, current.instance) == Some(NumberFormat::Bullet) {
        return Err(not_numbered());
    }
    Ok(current)
}

pub fn restart(
    document: &Document,
    ordered: &[NodeId],
    start: NodeId,
    value: u16,
    ids: MintId<'_>,
) -> Result<Vec<Operation>, String> {
    if !(1..=32767).contains(&value) {
        return Err("list.start-out-of-range: Choose a value from 1 to 32767.".to_owned());
    }
    let refused = || "restart numbering requires a numbered list item".to_owned();
    let current = crate::docs::edit::paragraph_properties(document, start)
        .and_then(|p| p.numbering)
        .ok_or_else(refused)?;
    if number_format(document, current.instance) == Some(NumberFormat::Bullet) {
        return Err(refused());
    }
    let original = document
        .definitions()
        .numbering
        .get(&current.instance)
        .ok_or_else(|| "numbering definition not found".to_owned())?;
    let abstract_ref = original.abstract_ref;
    let mut overrides = original.overrides.clone();
    if let Some(existing) = overrides.iter_mut().find(|o| o.level == current.level) {
        existing.start = Some(value);
    } else {
        overrides.push(NumberingOverride {
            level: current.level,
            start: Some(value),
            definition: None,
        });
    }
    let new_instance =
        NumberingInstanceId::new(ids().ok_or_else(|| "id space exhausted".to_owned())?);
    let by_id = ParagraphIndex::build(document);
    let index = ordered
        .iter()
        .position(|id| *id == start)
        .ok_or_else(|| "paragraph not found".to_owned())?;
    let mut operations = vec![Operation::SetNumberingInstance {
        id: new_instance,
        instance: Some(Box::new(NumberingInstance {
            abstract_ref,
            overrides,
        })),
    }];
    for id in &ordered[index..] {
        let Some(properties) = by_id.properties(*id) else {
            continue;
        };
        let Some(numbering) = properties.numbering else {
            break;
        };
        if numbering.instance != current.instance || numbering.level < current.level {
            break;
        }
        let mut next = properties.clone();
        next.numbering = Some(NumberingRef {
            instance: new_instance,
            level: numbering.level,
        });
        operations.push(Operation::SetParagraphProperties {
            node: *id,
            properties: Box::new(next),
        });
    }
    if operations.len() == 1 {
        return Err(refused!(
            "list.restart-none",
            "There are no numbered items here to restart."
        )
        .to_owned());
    }
    Ok(operations)
}

pub fn continue_numbering(
    document: &Document,
    ordered: &[NodeId],
    start: NodeId,
) -> Result<Vec<Operation>, String> {
    let current = numbered_item(document, start)?;
    let by_id = ParagraphIndex::build(document);
    let index = ordered
        .iter()
        .position(|id| *id == start)
        .ok_or_else(|| "paragraph not found".to_owned())?;
    let mut target = None;
    for id in ordered[..index].iter().rev() {
        let Some(numbering) = by_id.properties(*id).and_then(|p| p.numbering) else {
            continue;
        };
        if number_format(document, numbering.instance) == Some(NumberFormat::Bullet)
            || numbering.level != current.level
        {
            continue;
        }
        if numbering.instance == current.instance {
            return Err(refused!(
                "list.continue-already",
                "This item already continues the numbering above it."
            )
            .to_owned());
        }
        target = Some(numbering.instance);
        break;
    }
    let target = target.ok_or_else(|| {
        refused!(
            "list.continue-no-preceding",
            "There is no earlier numbered list at this level to continue from."
        )
        .to_owned()
    })?;
    let mut operations = Vec::new();
    for id in &ordered[index..] {
        let Some(properties) = by_id.properties(*id) else {
            continue;
        };
        let Some(numbering) = properties.numbering else {
            break;
        };
        if numbering.instance != current.instance || numbering.level != current.level {
            break;
        }
        let mut next = properties.clone();
        next.numbering = Some(NumberingRef {
            instance: target,
            level: current.level,
        });
        operations.push(Operation::SetParagraphProperties {
            node: *id,
            properties: Box::new(next),
        });
    }
    if operations.is_empty() {
        return Err(refused!(
            "list.continue-none",
            "There are no numbered items here to continue."
        )
        .to_owned());
    }
    Ok(operations)
}

#[cfg(test)]
mod tests {
    use super::{legal_level, level};
    use crate::docs::model::v1::NumberFormat;

    fn shape(numbered: bool, at: u8) -> (NumberFormat, String, i32, i32) {
        let built = level(numbered, at);
        let indentation = built
            .paragraph_properties
            .and_then(|properties| properties.indentation)
            .expect("an editor list level carries its indentation");
        (
            built.num_fmt.expect("a format"),
            built.lvl_text.expect("a marker"),
            indentation.start_twips.expect("a start indent"),
            indentation.hanging_twips.expect("a hanging indent"),
        )
    }

    #[test]
    fn numbered_levels_cycle_decimal_letter_roman_one_placeholder_each() {
        let expected = [
            (NumberFormat::Decimal, "%1.", 720),
            (NumberFormat::LowerLetter, "%2.", 1440),
            (NumberFormat::LowerRoman, "%3.", 2160),
            (NumberFormat::Decimal, "%4.", 2880),
            (NumberFormat::LowerLetter, "%5.", 3600),
            (NumberFormat::LowerRoman, "%6.", 4320),
            (NumberFormat::Decimal, "%7.", 5040),
            (NumberFormat::LowerLetter, "%8.", 5760),
            (NumberFormat::LowerRoman, "%9.", 6480),
        ];
        for (at, (format, marker, start)) in (0u8..).zip(expected) {
            assert_eq!(
                shape(true, at),
                (format, marker.to_owned(), start, 360),
                "level {at}"
            );
        }
    }

    #[test]
    fn bullet_levels_keep_their_glyphs_and_step_720() {
        for at in 0u8..9 {
            let (format, marker, start, hanging) = shape(false, at);
            assert_eq!(format, NumberFormat::Bullet);
            assert_eq!(
                marker,
                ["\u{2022}", "\u{25e6}", "\u{25aa}", "\u{2013}"][usize::from(at) % 4]
            );
            assert_eq!((start, hanging), (720 + i32::from(at) * 720, 360));
        }
    }

    #[test]
    fn the_legal_outline_joins_every_level_and_widens_its_hanging_indent() {
        let third = legal_level(2);
        assert_eq!(third.num_fmt, Some(NumberFormat::Decimal));
        assert_eq!(third.lvl_text.as_deref(), Some("%1.%2.%3."));
        let hanging: Vec<i32> = (0u8..9)
            .map(|at| {
                legal_level(at)
                    .paragraph_properties
                    .and_then(|p| p.indentation)
                    .and_then(|i| i.hanging_twips)
                    .expect("hanging")
            })
            .collect();
        assert!(
            hanging.windows(2).all(|pair| pair[0] < pair[1]),
            "{hanging:?}"
        );
    }
}
