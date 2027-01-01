use crate::docs::layout::units::Twip;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum MeasurementUnit {
    Centimetre,
    Millimetre,
    #[default]
    Inch,
    Point,
    Pica,
}

impl MeasurementUnit {
    pub const ALL: [Self; 5] = [
        Self::Centimetre,
        Self::Millimetre,
        Self::Inch,
        Self::Point,
        Self::Pica,
    ];

    #[must_use]
    pub fn for_region(region: &str) -> Self {
        let last = region.split(['-', '_']).next_back().unwrap_or(region);
        if last.eq_ignore_ascii_case("us") || last.eq_ignore_ascii_case("ca") {
            Self::Inch
        } else {
            Self::Centimetre
        }
    }

    #[must_use]
    pub const fn suffix(self) -> &'static str {
        match self {
            Self::Centimetre => "cm",
            Self::Millimetre => "mm",
            Self::Inch => "in",
            Self::Point => "pt",
            Self::Pica => "pi",
        }
    }

    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::Centimetre => "cm",
            Self::Millimetre => "mm",
            Self::Inch => "inch",
            Self::Point => "point",
            Self::Pica => "pica",
        }
    }

    #[must_use]
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|unit| id.eq_ignore_ascii_case(unit.id()) || unit_token(id) == Some(*unit))
    }

    #[must_use]
    const fn per_unit(self) -> (i128, i128) {
        match self {
            Self::Centimetre => (72_000, 127),
            Self::Millimetre => (7_200, 127),
            Self::Inch => (1_440, 1),
            Self::Point => (20, 1),
            Self::Pica => (240, 1),
        }
    }

    #[must_use]
    pub const fn decimal_places(self) -> u8 {
        match self {
            Self::Centimetre | Self::Inch | Self::Pica => 2,
            Self::Millimetre | Self::Point => 1,
        }
    }

    #[must_use]
    pub fn step(self) -> Twip {
        let (num, den) = self.per_unit();
        let scale = 10_i128.pow(u32::from(self.decimal_places()));
        let twips = div_round_half_away(num, den * scale);
        Twip(i32::try_from(twips.max(1)).unwrap_or(1))
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum DecimalSeparator {
    #[default]
    Dot,
    Comma,
}

impl DecimalSeparator {
    #[must_use]
    pub const fn character(self) -> char {
        match self {
            Self::Dot => '.',
            Self::Comma => ',',
        }
    }

    #[must_use]
    pub fn for_language_tag(tag: &str) -> Self {
        let language = tag
            .split(['-', '_'])
            .next()
            .unwrap_or(tag)
            .to_ascii_lowercase();
        const DOT: [&str; 12] = [
            "en", "ja", "zh", "ko", "th", "he", "hi", "bn", "ta", "ms", "ga", "mt",
        ];
        if DOT.contains(&language.as_str()) {
            Self::Dot
        } else {
            Self::Comma
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum QuantityError {
    Empty,
    NotANumber,
    UnknownUnit,
    TooPrecise,
    OutOfRange,
}

impl core::fmt::Display for QuantityError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let message = match self {
            Self::Empty => "no number",
            Self::NotANumber => "not a number",
            Self::UnknownUnit => "unknown unit",
            Self::TooPrecise => "too many digits",
            Self::OutOfRange => "out of range",
        };
        f.write_str(message)
    }
}

impl core::error::Error for QuantityError {}

pub const MAX_DIGITS: usize = 15;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Quantity {
    mantissa: i128,
    places: u32,
    unit: MeasurementUnit,
}

impl Quantity {
    #[must_use]
    pub fn from_twips(twips: Twip, unit: MeasurementUnit) -> Self {
        let places = u32::from(unit.decimal_places());
        let (num, den) = unit.per_unit();
        let scale = 10_i128.pow(places);
        let mantissa = div_round_half_away(i128::from(twips.raw()) * den * scale, num);
        Self {
            mantissa,
            places,
            unit,
        }
    }

    pub fn parse(input: &str, default_unit: MeasurementUnit) -> Result<Self, QuantityError> {
        let text = input.trim();
        let mut unit = default_unit;
        let mut number = text;
        let digits_end = text
            .char_indices()
            .rev()
            .find(|(_, c)| c.is_ascii_digit() || *c == '.' || *c == ',')
            .map_or(0, |(i, c)| i + c.len_utf8());
        if digits_end < text.len() {
            let tail = text[digits_end..].trim();
            if !tail.is_empty() {
                unit = unit_token(tail).ok_or(QuantityError::UnknownUnit)?;
            }
            number = text[..digits_end].trim_end();
        }

        let (negative, body) = match number.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, number.strip_prefix('+').unwrap_or(number)),
        };
        let body = body.trim_start();
        let mut mantissa: i128 = 0;
        let mut places: u32 = 0;
        let mut digits = 0usize;
        let mut seen_separator = false;
        let mut seen_digit = false;
        for character in body.chars() {
            match character {
                '0'..='9' => {
                    digits += 1;
                    if digits > MAX_DIGITS {
                        return Err(QuantityError::TooPrecise);
                    }
                    seen_digit = true;
                    mantissa = mantissa * 10 + i128::from(character as u8 - b'0');
                    if seen_separator {
                        places += 1;
                    }
                }
                '.' | ',' if !seen_separator => seen_separator = true,
                _ => return Err(QuantityError::NotANumber),
            }
        }
        if !seen_digit {
            return Err(QuantityError::Empty);
        }
        Ok(Self {
            mantissa: if negative { -mantissa } else { mantissa },
            places,
            unit,
        })
    }

    pub fn to_twips(self) -> Result<Twip, QuantityError> {
        let (num, den) = self.unit.per_unit();
        let scale = 10_i128.pow(self.places);
        let twips = div_round_half_away(self.mantissa * num, den * scale);
        i32::try_from(twips)
            .map(Twip)
            .map_err(|_| QuantityError::OutOfRange)
    }

    #[must_use]
    pub fn format(self, separator: DecimalSeparator) -> String {
        let places = u32::from(self.unit.decimal_places());
        let scale = 10_i128.pow(places);
        let scaled = if self.places == places {
            self.mantissa
        } else if self.places < places {
            self.mantissa * 10_i128.pow(places - self.places)
        } else {
            div_round_half_away(self.mantissa, 10_i128.pow(self.places - places))
        };
        let negative = scaled < 0;
        let magnitude = scaled.unsigned_abs();
        let whole = magnitude / scale.unsigned_abs();
        let mut out = String::new();
        if negative {
            out.push('-');
        }
        out.push_str(&whole.to_string());
        if places > 0 {
            let fraction = magnitude % scale.unsigned_abs();
            out.push(separator.character());
            let digits = fraction.to_string();
            for _ in 0..(places as usize).saturating_sub(digits.len()) {
                out.push('0');
            }
            out.push_str(&digits);
        }
        out
    }
}

pub fn parse_twips(input: &str, unit: MeasurementUnit) -> Result<Twip, QuantityError> {
    Quantity::parse(input, unit)?.to_twips()
}

#[must_use]
pub fn format_twips(twips: Twip, unit: MeasurementUnit, separator: DecimalSeparator) -> String {
    Quantity::from_twips(twips, unit).format(separator)
}

fn unit_token(token: &str) -> Option<MeasurementUnit> {
    let lower = token.trim().trim_end_matches('.').to_ascii_lowercase();
    let singular = lower
        .strip_suffix("es")
        .or_else(|| lower.strip_suffix('s'))
        .unwrap_or(lower.as_str());
    match singular {
        "cm" | "centimeter" | "centimetre" => Some(MeasurementUnit::Centimetre),
        "mm" | "millimeter" | "millimetre" => Some(MeasurementUnit::Millimetre),
        "in" | "\"" | "inch" => Some(MeasurementUnit::Inch),
        "pt" | "point" => Some(MeasurementUnit::Point),
        "pi" | "pc" | "pica" => Some(MeasurementUnit::Pica),
        _ => None,
    }
}

const fn div_round_half_away(numerator: i128, denominator: i128) -> i128 {
    let negative = numerator < 0;
    let magnitude = numerator.unsigned_abs();
    let denominator = denominator.unsigned_abs();
    let rounded = (magnitude * 2 + denominator) / (denominator * 2);
    if negative {
        -(rounded as i128)
    } else {
        rounded as i128
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_canonical_conversions_are_exact() {
        assert_eq!(
            parse_twips("2.54", MeasurementUnit::Centimetre),
            Ok(Twip(1_440))
        );
        assert_eq!(
            parse_twips("25.4", MeasurementUnit::Millimetre),
            Ok(Twip(1_440))
        );
        assert_eq!(parse_twips("1", MeasurementUnit::Inch), Ok(Twip(1_440)));
        assert_eq!(parse_twips("72", MeasurementUnit::Point), Ok(Twip(1_440)));
        assert_eq!(parse_twips("6", MeasurementUnit::Pica), Ok(Twip(1_440)));
        assert_eq!(
            format_twips(
                Twip(12_240),
                MeasurementUnit::Centimetre,
                DecimalSeparator::Dot
            ),
            "21.59"
        );
        assert_eq!(
            format_twips(
                Twip(15_840),
                MeasurementUnit::Centimetre,
                DecimalSeparator::Dot
            ),
            "27.94"
        );
        assert_eq!(
            parse_twips("21", MeasurementUnit::Centimetre),
            Ok(Twip(11_906))
        );
        assert_eq!(
            parse_twips("29.7", MeasurementUnit::Centimetre),
            Ok(Twip(16_838))
        );
    }

    #[test]
    fn the_round_trip_is_a_fixed_point_over_every_displayable_value() {
        for unit in MeasurementUnit::ALL {
            let places = u32::from(unit.decimal_places());
            let scale = 10_i128.pow(places);
            for step in 0..=(100 * scale) {
                let shown = Quantity {
                    mantissa: step,
                    places,
                    unit,
                }
                .format(DecimalSeparator::Dot);
                let twips = parse_twips(&shown, unit).expect("a displayed value parses");
                let again = format_twips(twips, unit, DecimalSeparator::Dot);
                assert_eq!(
                    again,
                    shown,
                    "{unit:?}: {shown} -> {} twips -> {again}",
                    twips.raw()
                );
            }
        }
    }

    #[test]
    fn a_finer_precision_than_the_twip_grid_would_break_that_fixed_point() {
        let mut collisions = 0;
        for step in 0..1_000 {
            let a = Quantity {
                mantissa: step,
                places: 2,
                unit: MeasurementUnit::Millimetre,
            };
            let b = Quantity {
                mantissa: step + 1,
                places: 2,
                unit: MeasurementUnit::Millimetre,
            };
            if a.to_twips() == b.to_twips() {
                collisions += 1;
            }
        }
        assert!(
            collisions > 0,
            "two-decimal millimetres must collide on the twip grid; \
             if they no longer do, the grid changed and decimal_places should be revisited"
        );
        for unit in MeasurementUnit::ALL {
            let places = u32::from(unit.decimal_places());
            for step in 0..1_000 {
                let a = Quantity {
                    mantissa: step,
                    places,
                    unit,
                };
                let b = Quantity {
                    mantissa: step + 1,
                    places,
                    unit,
                };
                assert_ne!(
                    a.to_twips(),
                    b.to_twips(),
                    "{unit:?} step {step} collides at the shipped precision"
                );
            }
        }
    }

    #[test]
    fn the_reverse_trip_is_lossy_and_says_so() {
        let authored = Twip(1_441);
        let shown = format_twips(authored, MeasurementUnit::Centimetre, DecimalSeparator::Dot);
        assert_eq!(shown, "2.54");
        assert_eq!(
            parse_twips(&shown, MeasurementUnit::Centimetre),
            Ok(Twip(1_440))
        );
        assert_ne!(
            parse_twips(&shown, MeasurementUnit::Centimetre),
            Ok(authored)
        );
    }

    #[test]
    fn both_decimal_separators_parse_and_grouping_is_refused() {
        assert_eq!(
            parse_twips("2,54", MeasurementUnit::Centimetre),
            Ok(Twip(1_440))
        );
        assert_eq!(
            parse_twips("2.54", MeasurementUnit::Centimetre),
            Ok(Twip(1_440))
        );
        assert_eq!(
            Quantity::parse("1,234.5", MeasurementUnit::Centimetre),
            Err(QuantityError::NotANumber)
        );
    }

    #[test]
    fn formatting_uses_the_separator_it_is_given() {
        assert_eq!(
            format_twips(
                Twip(1_440),
                MeasurementUnit::Centimetre,
                DecimalSeparator::Comma
            ),
            "2,54"
        );
        assert_eq!(
            format_twips(Twip(1_440), MeasurementUnit::Inch, DecimalSeparator::Dot),
            "1.00"
        );
        assert_eq!(
            format_twips(Twip(1_440), MeasurementUnit::Point, DecimalSeparator::Dot),
            "72.0"
        );
        assert_eq!(
            format_twips(Twip(-1_440), MeasurementUnit::Inch, DecimalSeparator::Dot),
            "-1.00"
        );
        assert_eq!(
            format_twips(Twip(0), MeasurementUnit::Inch, DecimalSeparator::Dot),
            "0.00"
        );
    }

    #[test]
    fn a_language_tag_picks_a_separator_coarsely_and_admits_it() {
        assert_eq!(
            DecimalSeparator::for_language_tag("en-US"),
            DecimalSeparator::Dot
        );
        assert_eq!(
            DecimalSeparator::for_language_tag("de-DE"),
            DecimalSeparator::Comma
        );
        assert_eq!(
            DecimalSeparator::for_language_tag("fr"),
            DecimalSeparator::Comma
        );
        assert_eq!(
            DecimalSeparator::for_language_tag("ja-JP"),
            DecimalSeparator::Dot
        );
        assert_eq!(
            DecimalSeparator::for_language_tag("es-MX"),
            DecimalSeparator::Comma
        );
    }

    #[test]
    fn a_suffix_overrides_the_current_unit_the_way_word_does() {
        assert_eq!(
            parse_twips("0.5\"", MeasurementUnit::Centimetre),
            Ok(Twip(720))
        );
        assert_eq!(
            parse_twips("0.5 in", MeasurementUnit::Centimetre),
            Ok(Twip(720))
        );
        assert_eq!(
            parse_twips("12 pt", MeasurementUnit::Centimetre),
            Ok(Twip(240))
        );
        assert_eq!(parse_twips("1 pica", MeasurementUnit::Inch), Ok(Twip(240)));
        assert_eq!(parse_twips("10 MM", MeasurementUnit::Inch), Ok(Twip(567)));
        assert_eq!(
            parse_twips("2 inches", MeasurementUnit::Centimetre),
            Ok(Twip(2_880))
        );
        assert_eq!(
            Quantity::parse("3 furlongs", MeasurementUnit::Inch),
            Err(QuantityError::UnknownUnit)
        );
    }

    #[test]
    fn bad_input_is_an_error_not_a_zero() {
        for bad in ["", "   ", "-", "+", "abc", "1e3", "١٢", "1..2", "--1"] {
            assert!(
                Quantity::parse(bad, MeasurementUnit::Inch).is_err(),
                "{bad:?} must not parse"
            );
        }
        assert_eq!(
            Quantity::parse("1234567890123456", MeasurementUnit::Inch),
            Err(QuantityError::TooPrecise)
        );
        assert_eq!(
            parse_twips("99999999 in", MeasurementUnit::Inch),
            Err(QuantityError::OutOfRange)
        );
    }

    #[test]
    fn rounding_is_half_away_from_zero_and_symmetric() {
        assert_eq!(parse_twips("0.5", MeasurementUnit::Point), Ok(Twip(10)));
        assert_eq!(parse_twips("-0.5", MeasurementUnit::Point), Ok(Twip(-10)));
        assert_eq!(parse_twips("1", MeasurementUnit::Millimetre), Ok(Twip(57)));
        assert_eq!(
            parse_twips("-1", MeasurementUnit::Millimetre),
            Ok(Twip(-57))
        );
        assert_eq!(parse_twips("0.05", MeasurementUnit::Point), Ok(Twip(1)));
        assert_eq!(parse_twips("0.024", MeasurementUnit::Point), Ok(Twip(0)));
    }

    #[test]
    fn a_unit_identifier_round_trips_for_a_host_that_persists_it() {
        for unit in MeasurementUnit::ALL {
            assert_eq!(MeasurementUnit::from_id(unit.id()), Some(unit));
            assert_eq!(MeasurementUnit::from_id(unit.suffix()), Some(unit));
        }
        assert_eq!(
            MeasurementUnit::from_id("INCH"),
            Some(MeasurementUnit::Inch)
        );
        assert_eq!(MeasurementUnit::from_id("cubit"), None);
    }

    #[test]
    fn a_region_picks_the_first_run_default() {
        assert_eq!(MeasurementUnit::for_region("us"), MeasurementUnit::Inch);
        assert_eq!(MeasurementUnit::for_region("en-US"), MeasurementUnit::Inch);
        assert_eq!(MeasurementUnit::for_region("en_ca"), MeasurementUnit::Inch);
        assert_eq!(
            MeasurementUnit::for_region("de-DE"),
            MeasurementUnit::Centimetre
        );
        assert_eq!(MeasurementUnit::for_region(""), MeasurementUnit::Centimetre);
        assert_eq!(MeasurementUnit::default(), MeasurementUnit::Inch);
    }

    #[test]
    fn a_spinner_step_is_at_least_one_twip_in_every_unit() {
        for unit in MeasurementUnit::ALL {
            assert!(
                unit.step().raw() >= 1,
                "{unit:?} step must be a whole twip or more"
            );
        }
        assert_eq!(MeasurementUnit::Inch.step(), Twip(14));
        assert_eq!(MeasurementUnit::Centimetre.step(), Twip(6));
        assert_eq!(MeasurementUnit::Millimetre.step(), Twip(6));
        assert_eq!(MeasurementUnit::Point.step(), Twip(2));
        assert_eq!(MeasurementUnit::Pica.step(), Twip(2));
    }
}
