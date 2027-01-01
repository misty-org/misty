use std::collections::HashMap;

use crate::docs::model::v1::NumberingInstance;
use crate::docs::model::v1::NumberingResolver;
use crate::docs::model::v1::{
    AbstractNumbering, Definitions, Indentation, LevelSuffix, NumberFormat, NumberingInstanceId,
    NumberingLevel, NumberingRef, RunProperties, TabStop,
};

use crate::docs::layout::text::{GlyphRun, InlineImage, Line, LineLayout};
use crate::docs::layout::units::{Point, Twip};

#[derive(Clone, Debug, Default)]
pub struct NumberingState {
    counters: HashMap<(NumberingInstanceId, u8), u32>,
}

#[derive(Clone, Debug)]
pub struct ResolvedMarker {
    pub text: String,
    pub picture_bullet: Option<crate::docs::model::v1::PictureBullet>,
    pub run_properties: Option<RunProperties>,
    pub suffix: LevelSuffix,
    pub level_indent: Option<Indentation>,
    pub level_tabs: Vec<TabStop>,
}

impl NumberingState {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn resolve(
        &mut self,
        definitions: &Definitions,
        reference: &NumberingRef,
    ) -> Option<ResolvedMarker> {
        let resolver = definitions.numbering_resolver();
        let instance = resolver.instance(reference.instance)?;
        let declared = definitions.abstract_numbering.get(&instance.abstract_ref)?;
        let level = resolver.level_of(instance, declared, reference.level)?;

        let start = instance
            .overrides
            .iter()
            .find(|o| o.level == reference.level)
            .and_then(|o| o.start)
            .unwrap_or(level.start) as u32;

        let key = (reference.instance, reference.level);
        let value = self
            .counters
            .get(&key)
            .map_or(start, |v| v.saturating_add(1));
        self.counters.insert(key, value);
        let advanced = reference.level;
        self.counters.retain(|(inst, lvl), _| {
            if *inst != reference.instance || *lvl <= advanced {
                return true;
            }
            let restart = resolver
                .level_of(instance, declared, *lvl)
                .and_then(|l| l.lvl_restart);
            !level_resets_on(restart, advanced, *lvl)
        });

        let text = self.format_marker(resolver, reference.instance, instance, declared, level);

        Some(ResolvedMarker {
            text,
            picture_bullet: level.picture_bullet,
            run_properties: level.run_properties.clone(),
            suffix: level.suff.unwrap_or(LevelSuffix::Tab),
            level_indent: level
                .paragraph_properties
                .as_ref()
                .and_then(|p| p.indentation),
            level_tabs: level
                .paragraph_properties
                .as_ref()
                .map(|p| p.tabs.clone())
                .unwrap_or_default(),
        })
    }

    fn format_marker(
        &self,
        resolver: NumberingResolver<'_>,
        instance_id: NumberingInstanceId,
        instance: &NumberingInstance,
        declared: &AbstractNumbering,
        level: &NumberingLevel,
    ) -> String {
        let template = level.lvl_text.as_deref().unwrap_or("");

        if matches!(level.num_fmt, Some(NumberFormat::Bullet)) || !has_placeholder(template) {
            return template.to_string();
        }

        let mut out = String::with_capacity(template.len() + 2);
        let mut chars = template.chars().peekable();
        while let Some(c) = chars.next() {
            if c != '%' {
                out.push(c);
                continue;
            }
            match chars.peek().and_then(|d| d.to_digit(10)) {
                Some(digit) if (1..=9).contains(&digit) => {
                    chars.next();
                    let target = (digit - 1) as u8;
                    out.push_str(&self.format_level_value(
                        resolver,
                        instance_id,
                        instance,
                        declared,
                        level,
                        target,
                    ));
                }
                _ => out.push('%'),
            }
        }
        out
    }

    fn format_level_value(
        &self,
        resolver: NumberingResolver<'_>,
        instance_id: NumberingInstanceId,
        instance: &NumberingInstance,
        declared: &AbstractNumbering,
        current: &NumberingLevel,
        target: u8,
    ) -> String {
        let target_level = resolver.level_of(instance, declared, target);
        let start = target_level.map_or(1, |l| l.start as u32);
        let value = self
            .counters
            .get(&(instance_id, target))
            .copied()
            .unwrap_or(start);
        let fmt = if current.is_lgl {
            &NumberFormat::Decimal
        } else {
            target_level
                .and_then(|l| l.num_fmt.as_ref())
                .unwrap_or(&NumberFormat::Decimal)
        };
        format_number(value, fmt)
    }
}

fn level_resets_on(restart: Option<u8>, advanced: u8, self_level: u8) -> bool {
    match restart {
        None => true,
        Some(0) => false,
        Some(anchor) if u16::from(anchor) > u16::from(self_level) + 1 => true,
        Some(anchor) => advanced < anchor,
    }
}

fn has_placeholder(template: &str) -> bool {
    let bytes = template.as_bytes();
    bytes
        .windows(2)
        .any(|w| w[0] == b'%' && w[1].is_ascii_digit() && w[1] != b'0')
}

pub(crate) fn format_number(value: u32, format: &NumberFormat) -> String {
    match format {
        NumberFormat::Other(token) if token == "chicago" => chicago(value),
        NumberFormat::None | NumberFormat::Bullet => String::new(),
        NumberFormat::Decimal => value.to_string(),
        NumberFormat::DecimalZero => {
            if value < 10 {
                format!("0{value}")
            } else {
                value.to_string()
            }
        }
        NumberFormat::LowerLetter => letters(value, false),
        NumberFormat::UpperLetter => letters(value, true),
        NumberFormat::LowerRoman => roman(value, false),
        NumberFormat::UpperRoman => roman(value, true),
        NumberFormat::Ordinal => ordinal(value),
        NumberFormat::CardinalText => cardinal_text(value),
        NumberFormat::OrdinalText => ordinal_text(value),
        NumberFormat::Other(_) => value.to_string(),
    }
}

fn chicago(value: u32) -> String {
    const MARKS: [char; 4] = ['*', '†', '‡', '§'];
    if value == 0 {
        return String::new();
    }
    let index = (value - 1) as usize;
    let mark = MARKS[index % MARKS.len()];
    let repeats = index / MARKS.len() + 1;
    std::iter::repeat_n(mark, repeats).collect()
}

fn cardinal_text(value: u32) -> String {
    if value == 0 || value > 999_999 {
        return value.to_string();
    }
    spell_cardinal(value)
}

fn ordinal_text(value: u32) -> String {
    if value == 0 || value > 999_999 {
        return value.to_string();
    }
    let cardinal = spell_cardinal(value);
    let (head, last) = match cardinal.rsplit_once(' ') {
        Some((head, last)) => (Some(head), last),
        None => (None, cardinal.as_str()),
    };
    let ordinal_last = match last.rsplit_once('-') {
        Some((prefix, unit)) => format!("{prefix}-{}", ordinalize_word(unit)),
        None => ordinalize_word(last),
    };
    match head {
        Some(head) => format!("{head} {ordinal_last}"),
        None => ordinal_last,
    }
}

const CARDINAL_ONES: [&str; 20] = [
    "",
    "One",
    "Two",
    "Three",
    "Four",
    "Five",
    "Six",
    "Seven",
    "Eight",
    "Nine",
    "Ten",
    "Eleven",
    "Twelve",
    "Thirteen",
    "Fourteen",
    "Fifteen",
    "Sixteen",
    "Seventeen",
    "Eighteen",
    "Nineteen",
];
const CARDINAL_TENS: [&str; 10] = [
    "", "", "Twenty", "Thirty", "Forty", "Fifty", "Sixty", "Seventy", "Eighty", "Ninety",
];

fn spell_cardinal(value: u32) -> String {
    if value >= 1000 {
        let thousands = value / 1000;
        let rest = value % 1000;
        let mut out = format!("{} Thousand", spell_below_thousand(thousands));
        if rest > 0 {
            out.push(' ');
            out.push_str(&spell_below_thousand(rest));
        }
        out
    } else {
        spell_below_thousand(value)
    }
}

fn spell_below_thousand(value: u32) -> String {
    let hundreds = (value / 100) as usize;
    let rest = value % 100;
    let mut parts = Vec::new();
    if hundreds > 0 {
        parts.push(format!("{} Hundred", CARDINAL_ONES[hundreds]));
    }
    if rest > 0 {
        parts.push(spell_below_hundred(rest));
    }
    parts.join(" ")
}

fn spell_below_hundred(value: u32) -> String {
    if value < 20 {
        CARDINAL_ONES[value as usize].to_string()
    } else {
        let tens = CARDINAL_TENS[(value / 10) as usize];
        let ones = (value % 10) as usize;
        if ones == 0 {
            tens.to_string()
        } else {
            format!("{tens}-{}", CARDINAL_ONES[ones])
        }
    }
}

fn ordinalize_word(word: &str) -> String {
    let mapped = match word {
        "One" => "First",
        "Two" => "Second",
        "Three" => "Third",
        "Four" => "Fourth",
        "Five" => "Fifth",
        "Six" => "Sixth",
        "Seven" => "Seventh",
        "Eight" => "Eighth",
        "Nine" => "Ninth",
        "Ten" => "Tenth",
        "Eleven" => "Eleventh",
        "Twelve" => "Twelfth",
        "Thirteen" => "Thirteenth",
        "Fourteen" => "Fourteenth",
        "Fifteen" => "Fifteenth",
        "Sixteen" => "Sixteenth",
        "Seventeen" => "Seventeenth",
        "Eighteen" => "Eighteenth",
        "Nineteen" => "Nineteenth",
        "Twenty" => "Twentieth",
        "Thirty" => "Thirtieth",
        "Forty" => "Fortieth",
        "Fifty" => "Fiftieth",
        "Sixty" => "Sixtieth",
        "Seventy" => "Seventieth",
        "Eighty" => "Eightieth",
        "Ninety" => "Ninetieth",
        "Hundred" => "Hundredth",
        "Thousand" => "Thousandth",
        other => return format!("{other}th"),
    };
    mapped.to_string()
}

fn letters(value: u32, upper: bool) -> String {
    if value == 0 {
        return "0".to_string();
    }
    let mut n = value;
    let mut buf: Vec<u8> = Vec::new();
    while n > 0 {
        let rem = ((n - 1) % 26) as u8;
        buf.push(if upper { b'A' + rem } else { b'a' + rem });
        n = (n - 1) / 26;
    }
    buf.reverse();
    String::from_utf8(buf).expect("ascii letters are valid utf-8")
}

fn roman(value: u32, upper: bool) -> String {
    if value == 0 || value > 3999 {
        return value.to_string();
    }
    const TABLE: [(u32, &str); 13] = [
        (1000, "m"),
        (900, "cm"),
        (500, "d"),
        (400, "cd"),
        (100, "c"),
        (90, "xc"),
        (50, "l"),
        (40, "xl"),
        (10, "x"),
        (9, "ix"),
        (5, "v"),
        (4, "iv"),
        (1, "i"),
    ];
    let mut n = value;
    let mut out = String::new();
    for (amount, glyph) in TABLE {
        while n >= amount {
            out.push_str(glyph);
            n -= amount;
        }
    }
    if upper { out.to_uppercase() } else { out }
}

fn ordinal(value: u32) -> String {
    let suffix = match (value % 10, value % 100) {
        (_, 11..=13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    format!("{value}{suffix}")
}

#[must_use]
pub fn body_indent(
    suffix: LevelSuffix,
    marker_x: Twip,
    marker_width: Twip,
    indent_start: Twip,
    tab_stops: &[TabStop],
    default_tab: Twip,
) -> Twip {
    match suffix {
        LevelSuffix::Space | LevelSuffix::Nothing => Twip(marker_x.raw() + marker_width.raw()),
        LevelSuffix::Tab => {
            let after = marker_x.raw() + marker_width.raw();
            if after <= 0 {
                Twip(0)
            } else {
                let after_margin = after + indent_start.raw();
                let stop = crate::docs::layout::tabs::resolve_next_stop(
                    after_margin,
                    tab_stops,
                    default_tab,
                );
                Twip(stop.position - indent_start.raw())
            }
        }
    }
}

#[derive(Clone, Debug)]
pub struct PreparedMarker {
    runs: Vec<GlyphRun>,
    picture: Option<InlineImage>,
    ascent: Twip,
    descent: Twip,
}

impl PreparedMarker {
    #[must_use]
    pub fn new(mut runs: Vec<GlyphRun>, marker_x: Twip, ascent: Twip, descent: Twip) -> Self {
        for run in &mut runs {
            run.origin = Point::new(Twip(run.origin.x.raw() + marker_x.raw()), run.origin.y);
            run.is_marker = true;
        }
        Self {
            runs,
            picture: None,
            ascent,
            descent,
        }
    }

    #[must_use]
    pub fn picture(image: InlineImage) -> Self {
        let ascent = image.size.height;
        Self {
            runs: Vec::new(),
            picture: Some(image),
            ascent,
            descent: Twip::ZERO,
        }
    }

    pub fn inject(self, layout: &mut LineLayout, range: crate::docs::layout::model::ModelRange) {
        if self.runs.is_empty() && self.picture.is_none() {
            return;
        }
        if layout.lines.is_empty() {
            layout.lines.push(Line {
                runs: Vec::new(),
                ascent: self.ascent,
                descent: self.descent,
                height: Twip(self.ascent.raw() + self.descent.raw()),
                clip: false,
                range,
                line_break: crate::docs::layout::text::LineBreak::ParagraphEnd,
                page_break_after: false,
                bars: Vec::new(),
                images: Vec::new(),
                fields: Vec::new(),
                notes: Vec::new(),
                text_boxes: Vec::new(),
                rules: Vec::new(),
                tab_extents: Vec::new(),
                charts: Vec::new(),
            });
        }
        let first = layout.lines.first_mut().expect("a line exists");
        if let Some(mut image) = self.picture {
            let growth = if first.clip {
                Twip::ZERO
            } else {
                (image.size.height - first.ascent).max(Twip::ZERO)
            };
            first.translate_contents_y(growth);
            first.ascent = first.ascent + growth;
            first.height = first.height + growth;
            image.origin.y = first.ascent - image.size.height;
            first.images.insert(0, image);
            for line in layout.lines.iter_mut().skip(1) {
                line.translate_contents_y(growth);
            }
            return;
        }
        let baseline = first.ascent;
        let mut runs = self.runs;
        for run in &mut runs {
            run.origin = Point::new(run.origin.x, baseline);
            run.is_marker = true;
        }
        runs.append(&mut first.runs);
        first.runs = runs;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decimal_and_decimal_zero() {
        assert_eq!(format_number(1, &NumberFormat::Decimal), "1");
        assert_eq!(format_number(42, &NumberFormat::Decimal), "42");
        assert_eq!(format_number(3, &NumberFormat::DecimalZero), "03");
        assert_eq!(format_number(10, &NumberFormat::DecimalZero), "10");
        assert_eq!(format_number(0, &NumberFormat::None), "");
    }

    #[test]
    fn lower_and_upper_letter_wrap_past_z() {
        assert_eq!(format_number(1, &NumberFormat::LowerLetter), "a");
        assert_eq!(format_number(26, &NumberFormat::LowerLetter), "z");
        assert_eq!(format_number(27, &NumberFormat::LowerLetter), "aa");
        assert_eq!(format_number(28, &NumberFormat::LowerLetter), "ab");
        assert_eq!(format_number(52, &NumberFormat::LowerLetter), "az");
        assert_eq!(format_number(3, &NumberFormat::UpperLetter), "C");
        assert_eq!(format_number(27, &NumberFormat::UpperLetter), "AA");
    }

    #[test]
    fn roman_numerals() {
        assert_eq!(format_number(1, &NumberFormat::LowerRoman), "i");
        assert_eq!(format_number(4, &NumberFormat::LowerRoman), "iv");
        assert_eq!(format_number(9, &NumberFormat::UpperRoman), "IX");
        assert_eq!(format_number(1994, &NumberFormat::UpperRoman), "MCMXCIV");
        assert_eq!(format_number(3, &NumberFormat::UpperRoman), "III");
    }

    #[test]
    fn ordinal_suffixes() {
        assert_eq!(format_number(1, &NumberFormat::Ordinal), "1st");
        assert_eq!(format_number(2, &NumberFormat::Ordinal), "2nd");
        assert_eq!(format_number(3, &NumberFormat::Ordinal), "3rd");
        assert_eq!(format_number(4, &NumberFormat::Ordinal), "4th");
        assert_eq!(format_number(11, &NumberFormat::Ordinal), "11th");
        assert_eq!(format_number(21, &NumberFormat::Ordinal), "21st");
    }

    #[test]
    fn cardinal_text_spells_the_number() {
        let c = |n| format_number(n, &NumberFormat::CardinalText);
        assert_eq!(c(1), "One");
        assert_eq!(c(15), "Fifteen");
        assert_eq!(c(21), "Twenty-One");
        assert_eq!(c(100), "One Hundred");
        assert_eq!(c(123), "One Hundred Twenty-Three");
        assert_eq!(c(1000), "One Thousand");
        assert_eq!(c(2025), "Two Thousand Twenty-Five");
        assert_eq!(c(0), "0");
        assert_eq!(c(1_000_000), "1000000");
    }

    #[test]
    fn ordinal_text_spells_the_ordinal() {
        let o = |n| format_number(n, &NumberFormat::OrdinalText);
        assert_eq!(o(1), "First");
        assert_eq!(o(2), "Second");
        assert_eq!(o(3), "Third");
        assert_eq!(o(5), "Fifth");
        assert_eq!(o(12), "Twelfth");
        assert_eq!(o(20), "Twentieth");
        assert_eq!(o(21), "Twenty-First");
        assert_eq!(o(23), "Twenty-Third");
        assert_eq!(o(100), "One Hundredth");
        assert_eq!(o(123), "One Hundred Twenty-Third");
        assert_eq!(o(1000), "One Thousandth");
        assert_eq!(o(0), "0");
    }

    #[test]
    fn placeholder_detection() {
        assert!(has_placeholder("%1."));
        assert!(has_placeholder("%1.%2"));
        assert!(!has_placeholder("\u{2022}"));
        assert!(!has_placeholder("Chapter"));
        assert!(!has_placeholder("%0"));
    }

    #[test]
    fn body_indent_hanging_and_overflow() {
        assert_eq!(
            body_indent(
                LevelSuffix::Tab,
                Twip(-360),
                Twip(200),
                Twip::ZERO,
                &[],
                Twip(720)
            ),
            Twip(0)
        );
        assert_eq!(
            body_indent(
                LevelSuffix::Tab,
                Twip(-100),
                Twip(500),
                Twip::ZERO,
                &[],
                Twip(720)
            ),
            Twip(720)
        );
        assert_eq!(
            body_indent(
                LevelSuffix::Space,
                Twip(-360),
                Twip(200),
                Twip::ZERO,
                &[],
                Twip(720)
            ),
            Twip(-160)
        );
    }

    #[test]
    fn body_indent_suffix_tab_honors_explicit_tab_stops() {
        use crate::docs::model::v1::TabAlignment;
        let stop = |pos| TabStop {
            position_twips: pos,
            alignment: TabAlignment::Start,
            leader: None,
        };
        assert_eq!(
            body_indent(
                LevelSuffix::Tab,
                Twip(-100),
                Twip(500),
                Twip(720),
                &[stop(1440)],
                Twip(720),
            ),
            Twip(720)
        );
        assert_eq!(
            body_indent(
                LevelSuffix::Tab,
                Twip(-100),
                Twip(500),
                Twip(720),
                &[],
                Twip(720)
            ),
            Twip(720)
        );
        assert_eq!(
            body_indent(
                LevelSuffix::Tab,
                Twip(-100),
                Twip(500),
                Twip(720),
                &[stop(200), stop(1600)],
                Twip(720),
            ),
            Twip(880)
        );
    }

    #[test]
    fn a_levels_authored_list_tab_reaches_the_resolved_marker_and_moves_the_body() {
        use crate::docs::model::v1::TabAlignment;
        let mut level = lvl(0, NumberFormat::Bullet, "-");
        level.paragraph_properties = Some(ParagraphProperties {
            tabs: vec![TabStop {
                position_twips: 2160,
                alignment: TabAlignment::Start,
                leader: None,
            }],
            ..ParagraphProperties::default()
        });
        let (defs, ids) = defs_with(vec![level], 1);
        let mut state = NumberingState::new();
        let resolved = state
            .resolve(&defs, &num_ref(ids[0], 0))
            .expect("the level resolves");
        assert_eq!(
            resolved
                .level_tabs
                .iter()
                .map(|t| t.position_twips)
                .collect::<Vec<_>>(),
            vec![2160],
            "the level's authored list tab reaches the resolved marker"
        );

        let with_level_tab = body_indent(
            LevelSuffix::Tab,
            Twip(-100),
            Twip(500),
            Twip::ZERO,
            &resolved.level_tabs,
            Twip(720),
        );
        let without = body_indent(
            LevelSuffix::Tab,
            Twip(-100),
            Twip(500),
            Twip::ZERO,
            &[],
            Twip(720),
        );
        assert_eq!(without, Twip(720), "the default grid, for contrast");
        assert_eq!(
            with_level_tab,
            Twip(2160),
            "the body text starts at the level's authored list tab"
        );
    }

    use crate::docs::model::NodeId;
    use crate::docs::model::v1::NumberingOverride;
    use crate::docs::model::v1::{
        AbstractNumbering, AbstractNumberingId, NumberingInstance, NumberingLevel,
        ParagraphProperties,
    };
    use crate::docs::model::v1::{Style, StyleId, StyleKind};

    fn lvl(level: u8, fmt: NumberFormat, text: &str) -> NumberingLevel {
        NumberingLevel {
            level,
            start: 1,
            num_fmt: Some(fmt),
            lvl_text: Some(text.to_string()),
            lvl_jc: None,
            suff: None,
            is_lgl: false,
            paragraph_properties: None,
            run_properties: None,
            style_ref: None,
            lvl_restart: None,
            pstyle: None,
            template_code: None,
            tentative: false,
            picture_bullet: None,
        }
    }

    fn defs_with(
        levels: Vec<NumberingLevel>,
        instances: u8,
    ) -> (Definitions, Vec<NumberingInstanceId>) {
        let mut definitions = Definitions::default();
        let abs_id = AbstractNumberingId::new(NodeId::from_parts(1000, 1).unwrap());
        definitions.abstract_numbering.insert(
            abs_id,
            AbstractNumbering {
                levels,
                multi_level_type: None,
                num_style_link: None,
                style_link: None,
            },
        );
        let mut ids = Vec::new();
        for i in 0..instances {
            let inst = NumberingInstanceId::new(NodeId::from_parts(2000 + i as u64, 1).unwrap());
            definitions.numbering.insert(
                inst,
                NumberingInstance {
                    abstract_ref: abs_id,
                    overrides: Vec::new(),
                },
            );
            ids.push(inst);
        }
        (definitions, ids)
    }

    fn defs_with_overrides(
        levels: Vec<NumberingLevel>,
        overrides: Vec<NumberingOverride>,
    ) -> (Definitions, NumberingInstanceId) {
        let mut definitions = Definitions::default();
        let abs_id = AbstractNumberingId::new(NodeId::from_parts(1000, 1).unwrap());
        definitions.abstract_numbering.insert(
            abs_id,
            AbstractNumbering {
                levels,
                multi_level_type: None,
                num_style_link: None,
                style_link: None,
            },
        );
        let inst = NumberingInstanceId::new(NodeId::from_parts(2000, 1).unwrap());
        definitions.numbering.insert(
            inst,
            NumberingInstance {
                abstract_ref: abs_id,
                overrides,
            },
        );
        (definitions, inst)
    }

    fn num_ref(instance: NumberingInstanceId, level: u8) -> NumberingRef {
        NumberingRef { instance, level }
    }

    fn marker_text(state: &mut NumberingState, defs: &Definitions, r: &NumberingRef) -> String {
        state.resolve(defs, r).expect("resolves").text
    }

    fn list_style(numbering: NumberingRef) -> Style {
        Style {
            kind: StyleKind::Paragraph,
            is_default: false,
            name: None,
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
            paragraph: Some(ParagraphProperties {
                numbering: Some(numbering),
                ..ParagraphProperties::default()
            }),
            run: None,
            table: None,
            table_row: None,
            table_cell: None,
            conditional: Vec::new(),
            custom_style: false,
        }
    }

    #[test]
    fn multi_level_counters_reset_deeper_levels() {
        let (defs, ids) = defs_with(
            vec![
                lvl(0, NumberFormat::Decimal, "%1."),
                lvl(1, NumberFormat::LowerLetter, "%2)"),
                lvl(2, NumberFormat::LowerRoman, "%3."),
            ],
            1,
        );
        let n = ids[0];
        let mut s = NumberingState::new();
        assert_eq!(marker_text(&mut s, &defs, &num_ref(n, 0)), "1.");
        assert_eq!(marker_text(&mut s, &defs, &num_ref(n, 0)), "2.");
        assert_eq!(marker_text(&mut s, &defs, &num_ref(n, 1)), "a)");
        assert_eq!(marker_text(&mut s, &defs, &num_ref(n, 1)), "b)");
        assert_eq!(marker_text(&mut s, &defs, &num_ref(n, 2)), "i.");
        assert_eq!(marker_text(&mut s, &defs, &num_ref(n, 0)), "3.");
        assert_eq!(marker_text(&mut s, &defs, &num_ref(n, 1)), "a)");
    }

    #[test]
    fn separate_instances_have_independent_counters() {
        let (defs, ids) = defs_with(vec![lvl(0, NumberFormat::Decimal, "%1.")], 2);
        let mut s = NumberingState::new();
        assert_eq!(marker_text(&mut s, &defs, &num_ref(ids[0], 0)), "1.");
        assert_eq!(marker_text(&mut s, &defs, &num_ref(ids[0], 0)), "2.");
        assert_eq!(marker_text(&mut s, &defs, &num_ref(ids[1], 0)), "1.");
        assert_eq!(marker_text(&mut s, &defs, &num_ref(ids[0], 0)), "3.");
    }

    #[test]
    fn full_level_override_replaces_abstract_level() {
        let mut definition = lvl(0, NumberFormat::UpperRoman, "%1)");
        definition.start = 3;
        let (defs, inst) = defs_with_overrides(
            vec![lvl(0, NumberFormat::Decimal, "%1.")],
            vec![NumberingOverride {
                level: 0,
                start: None,
                definition: Some(definition),
            }],
        );
        let mut s = NumberingState::new();
        assert_eq!(marker_text(&mut s, &defs, &num_ref(inst, 0)), "III)");
        assert_eq!(marker_text(&mut s, &defs, &num_ref(inst, 0)), "IV)");
    }

    #[test]
    fn start_override_wins_over_override_definition_start() {
        let mut definition = lvl(0, NumberFormat::UpperRoman, "%1)");
        definition.start = 3;
        let (defs, inst) = defs_with_overrides(
            vec![lvl(0, NumberFormat::Decimal, "%1.")],
            vec![NumberingOverride {
                level: 0,
                start: Some(5),
                definition: Some(definition),
            }],
        );
        let mut s = NumberingState::new();
        assert_eq!(marker_text(&mut s, &defs, &num_ref(inst, 0)), "V)");
    }

    #[test]
    fn override_definition_applies_to_substituted_deeper_level() {
        let over0 = lvl(0, NumberFormat::UpperRoman, "%1.");
        let (defs, inst) = defs_with_overrides(
            vec![
                lvl(0, NumberFormat::Decimal, "%1."),
                lvl(1, NumberFormat::Decimal, "%1.%2"),
            ],
            vec![NumberingOverride {
                level: 0,
                start: None,
                definition: Some(over0),
            }],
        );
        let mut s = NumberingState::new();
        assert_eq!(marker_text(&mut s, &defs, &num_ref(inst, 0)), "I.");
        assert_eq!(marker_text(&mut s, &defs, &num_ref(inst, 1)), "I.1");
    }

    #[test]
    fn num_style_link_resolves_through_to_the_defining_abstract() {
        let mut definitions = Definitions::default();
        let style_id = StyleId::new(NodeId::from_parts(3000, 1).unwrap());
        let real_abs = AbstractNumberingId::new(NodeId::from_parts(1001, 1).unwrap());
        definitions.abstract_numbering.insert(
            real_abs,
            AbstractNumbering {
                levels: vec![lvl(0, NumberFormat::LowerLetter, "%1)")],
                multi_level_type: None,
                num_style_link: None,
                style_link: Some(style_id),
            },
        );
        let link_abs = AbstractNumberingId::new(NodeId::from_parts(1002, 1).unwrap());
        definitions.abstract_numbering.insert(
            link_abs,
            AbstractNumbering {
                levels: Vec::new(),
                multi_level_type: None,
                num_style_link: Some(style_id),
                style_link: None,
            },
        );
        let real_inst = NumberingInstanceId::new(NodeId::from_parts(2001, 1).unwrap());
        definitions.numbering.insert(
            real_inst,
            NumberingInstance {
                abstract_ref: real_abs,
                overrides: Vec::new(),
            },
        );
        let link_inst = NumberingInstanceId::new(NodeId::from_parts(2002, 1).unwrap());
        definitions.numbering.insert(
            link_inst,
            NumberingInstance {
                abstract_ref: link_abs,
                overrides: Vec::new(),
            },
        );
        definitions.styles.insert(
            style_id,
            list_style(NumberingRef {
                instance: real_inst,
                level: 0,
            }),
        );

        let mut s = NumberingState::new();
        assert_eq!(
            marker_text(&mut s, &definitions, &num_ref(link_inst, 0)),
            "a)"
        );
        assert_eq!(
            marker_text(&mut s, &definitions, &num_ref(link_inst, 0)),
            "b)"
        );
    }

    #[test]
    fn num_style_link_cycle_terminates() {
        let mut definitions = Definitions::default();
        let style_id = StyleId::new(NodeId::from_parts(3100, 1).unwrap());
        let abs = AbstractNumberingId::new(NodeId::from_parts(1101, 1).unwrap());
        definitions.abstract_numbering.insert(
            abs,
            AbstractNumbering {
                levels: Vec::new(),
                multi_level_type: None,
                num_style_link: Some(style_id),
                style_link: Some(style_id),
            },
        );
        let inst = NumberingInstanceId::new(NodeId::from_parts(2101, 1).unwrap());
        definitions.numbering.insert(
            inst,
            NumberingInstance {
                abstract_ref: abs,
                overrides: Vec::new(),
            },
        );
        definitions.styles.insert(
            style_id,
            list_style(NumberingRef {
                instance: inst,
                level: 0,
            }),
        );

        let mut s = NumberingState::new();
        assert!(s.resolve(&definitions, &num_ref(inst, 0)).is_none());
    }

    #[test]
    fn lvl_restart_zero_never_resets_deeper_level() {
        let mut levels = vec![
            lvl(0, NumberFormat::Decimal, "%1."),
            lvl(1, NumberFormat::Decimal, "%2)"),
        ];
        levels[1].lvl_restart = Some(0);
        let (defs, ids) = defs_with(levels, 1);
        let n = ids[0];
        let mut s = NumberingState::new();
        assert_eq!(marker_text(&mut s, &defs, &num_ref(n, 0)), "1.");
        assert_eq!(marker_text(&mut s, &defs, &num_ref(n, 1)), "1)");
        assert_eq!(marker_text(&mut s, &defs, &num_ref(n, 1)), "2)");
        assert_eq!(marker_text(&mut s, &defs, &num_ref(n, 0)), "2.");
        assert_eq!(marker_text(&mut s, &defs, &num_ref(n, 1)), "3)");
    }

    #[test]
    fn lvl_restart_anchor_limits_which_level_resets() {
        let mut levels = vec![
            lvl(0, NumberFormat::Decimal, "%1."),
            lvl(1, NumberFormat::Decimal, "%2)"),
            lvl(2, NumberFormat::LowerRoman, "%3."),
        ];
        levels[2].lvl_restart = Some(1);
        let (defs, ids) = defs_with(levels, 1);
        let n = ids[0];
        let mut s = NumberingState::new();
        assert_eq!(marker_text(&mut s, &defs, &num_ref(n, 0)), "1.");
        assert_eq!(marker_text(&mut s, &defs, &num_ref(n, 2)), "i.");
        assert_eq!(marker_text(&mut s, &defs, &num_ref(n, 2)), "ii.");
        assert_eq!(marker_text(&mut s, &defs, &num_ref(n, 1)), "1)");
        assert_eq!(marker_text(&mut s, &defs, &num_ref(n, 2)), "iii.");
        assert_eq!(marker_text(&mut s, &defs, &num_ref(n, 0)), "2.");
        assert_eq!(marker_text(&mut s, &defs, &num_ref(n, 2)), "i.");
    }

    #[test]
    fn is_lgl_forces_decimal_for_all_substituted_levels() {
        let mut levels = vec![
            lvl(0, NumberFormat::UpperRoman, "%1."),
            lvl(1, NumberFormat::LowerLetter, "%1.%2"),
        ];
        levels[1].is_lgl = true;
        let (defs, ids) = defs_with(levels, 1);
        let n = ids[0];
        let mut s = NumberingState::new();
        assert_eq!(marker_text(&mut s, &defs, &num_ref(n, 0)), "I.");
        assert_eq!(marker_text(&mut s, &defs, &num_ref(n, 1)), "1.1");
    }

    #[test]
    fn bullet_level_emits_its_glyph_verbatim() {
        let (defs, ids) = defs_with(vec![lvl(0, NumberFormat::Bullet, "\u{2022}")], 1);
        let mut s = NumberingState::new();
        assert_eq!(marker_text(&mut s, &defs, &num_ref(ids[0], 0)), "\u{2022}");
        assert_eq!(marker_text(&mut s, &defs, &num_ref(ids[0], 0)), "\u{2022}");
    }

    #[test]
    fn level_indent_is_surfaced_for_merging() {
        let mut levels = vec![lvl(0, NumberFormat::Decimal, "%1.")];
        levels[0].paragraph_properties = Some(ParagraphProperties {
            indentation: Some(Indentation {
                start_twips: Some(720),
                end_twips: None,
                first_line_twips: None,
                hanging_twips: Some(360),
            }),
            ..ParagraphProperties::default()
        });
        let (defs, ids) = defs_with(levels, 1);
        let mut s = NumberingState::new();
        let resolved = s.resolve(&defs, &num_ref(ids[0], 0)).expect("resolves");
        let indent = resolved.level_indent.expect("level indent");
        assert_eq!(indent.start_twips, Some(720));
        assert_eq!(indent.hanging_twips, Some(360));
    }
}
