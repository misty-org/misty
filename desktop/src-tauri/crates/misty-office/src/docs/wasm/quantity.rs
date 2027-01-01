// SPDX-License-Identifier: Apache-2.0

use crate::docs::layout::quantity::{DecimalSeparator, MeasurementUnit, format_twips, parse_twips};
use crate::docs::layout::units::Twip;
use wasm_bindgen::prelude::*;

use crate::docs::wasm::to_js;

#[wasm_bindgen(js_name = measurementUnits)]
#[must_use]
pub fn measurement_units() -> String {
    let rows: Vec<String> = MeasurementUnit::ALL
        .into_iter()
        .map(|unit| {
            format!(
                "{{\"id\":\"{}\",\"suffix\":\"{}\",\"decimalPlaces\":{},\"stepTwip\":{}}}",
                unit.id(),
                unit.suffix(),
                unit.decimal_places(),
                unit.step().raw(),
            )
        })
        .collect();
    format!("[{}]", rows.join(","))
}

#[wasm_bindgen(js_name = defaultMeasurementUnit)]
#[must_use]
pub fn default_measurement_unit(region: &str) -> String {
    MeasurementUnit::for_region(region).id().to_owned()
}

#[wasm_bindgen(js_name = decimalSeparatorForLanguage)]
#[must_use]
pub fn decimal_separator_for_language(language_tag: &str) -> String {
    DecimalSeparator::for_language_tag(language_tag)
        .character()
        .to_string()
}

#[wasm_bindgen(js_name = parseMeasurement)]
pub fn parse_measurement(text: &str, unit_id: &str) -> Result<i32, JsValue> {
    parse_measurement_inner(text, unit_id).map_err(to_js)
}

#[wasm_bindgen(js_name = formatMeasurement)]
pub fn format_measurement(twips: i32, unit_id: &str, separator: &str) -> Result<String, JsValue> {
    format_measurement_inner(twips, unit_id, separator).map_err(to_js)
}

pub(crate) fn parse_measurement_inner(text: &str, unit_id: &str) -> Result<i32, String> {
    let unit = unit_of(unit_id)?;
    parse_twips(text, unit)
        .map(Twip::raw)
        .map_err(|error| format!("measurement: {error}"))
}

pub(crate) fn format_measurement_inner(
    twips: i32,
    unit_id: &str,
    separator: &str,
) -> Result<String, String> {
    let unit = unit_of(unit_id)?;
    let separator = separator_of(separator)?;
    Ok(format_twips(Twip(twips), unit, separator))
}

fn unit_of(unit_id: &str) -> Result<MeasurementUnit, String> {
    MeasurementUnit::from_id(unit_id).ok_or_else(|| {
        let known: Vec<&str> = MeasurementUnit::ALL.into_iter().map(|u| u.id()).collect();
        format!(
            "measurement: unknown unit {unit_id:?}; the units are {}",
            known.join(", ")
        )
    })
}

fn separator_of(separator: &str) -> Result<DecimalSeparator, String> {
    match separator {
        "." | "dot" => Ok(DecimalSeparator::Dot),
        "," | "comma" => Ok(DecimalSeparator::Comma),
        other => Err(format!(
            "measurement: unknown decimal separator {other:?}; pass \".\" or \",\""
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_centimetre_is_exact_across_the_boundary() {
        assert_eq!(parse_measurement_inner("2.54", "cm"), Ok(1440));
        assert_eq!(parse_measurement_inner("1", "inch"), Ok(1440));
        assert_eq!(parse_measurement_inner("72", "point"), Ok(1440));
        assert_eq!(parse_measurement_inner("6", "pica"), Ok(1440));
        assert_eq!(parse_measurement_inner("25.4", "mm"), Ok(1440));
        assert_eq!(format_measurement_inner(1440, "cm", "."), Ok("2.54".into()));
        assert_eq!(
            format_measurement_inner(1440, "inch", "."),
            Ok("1.00".into())
        );
        assert_eq!(format_measurement_inner(1440, "mm", ","), Ok("25,4".into()));
    }

    #[test]
    fn a_typed_suffix_wins_and_both_separators_are_read() {
        assert_eq!(parse_measurement_inner("1 in", "cm"), Ok(1440));
        assert_eq!(parse_measurement_inner("2,54", "cm"), Ok(1440));
        assert_eq!(parse_measurement_inner("2.54", "cm"), Ok(1440));
    }

    #[test]
    fn an_unreadable_measurement_is_refused_rather_than_read_as_zero() {
        for bad in ["", "   ", "abc", "1,234.5", "5 furlongs", "1e9999"] {
            let refused = parse_measurement_inner(bad, "cm");
            assert!(
                refused.is_err(),
                "{bad:?} must be refused, not read as {refused:?}"
            );
            let message = refused.unwrap_err();
            assert!(
                message.starts_with("measurement: "),
                "the refusal must carry a message a dialog can show, got {message:?}"
            );
        }
        assert_eq!(parse_measurement_inner("0", "cm"), Ok(0));
    }

    #[test]
    fn an_unknown_unit_or_separator_is_refused() {
        let unit = parse_measurement_inner("1", "furlong").unwrap_err();
        assert!(unit.contains("unknown unit"), "{unit}");
        assert!(unit.contains("inch"), "the refusal lists the units: {unit}");
        let separator = format_measurement_inner(1440, "cm", ";").unwrap_err();
        assert!(
            separator.contains("unknown decimal separator"),
            "{separator}"
        );
        for ordinal in ["0", "1", "2", "3", "4"] {
            assert!(
                parse_measurement_inner("1", ordinal).is_err(),
                "ordinal {ordinal:?} must not resolve to a unit"
            );
        }
    }

    #[test]
    fn the_unit_chooser_publishes_ids_and_no_ordinal() {
        let json = measurement_units();
        let rows: serde_json::Value = serde_json::from_str(&json).expect("units are JSON");
        let rows = rows.as_array().expect("an array").clone();
        assert_eq!(rows.len(), MeasurementUnit::ALL.len());
        for row in &rows {
            let object = row.as_object().expect("an object");
            let mut keys: Vec<&str> = object.keys().map(String::as_str).collect();
            keys.sort_unstable();
            assert_eq!(keys, ["decimalPlaces", "id", "stepTwip", "suffix"]);
            let id = object["id"].as_str().expect("an id");
            assert!(
                MeasurementUnit::from_id(id).is_some(),
                "the published id {id:?} must resolve"
            );
            assert!(object["stepTwip"].as_i64().unwrap_or_default() >= 1);
        }
        assert_eq!(
            rows[0]["id"], "cm",
            "the order is the engine's, metric first"
        );
    }

    #[test]
    fn what_the_boundary_shows_it_reads_back() {
        for unit in MeasurementUnit::ALL {
            let id = unit.id();
            let step = unit.step().raw();
            for twips in 0..2_000 {
                let shown = format_measurement_inner(twips, id, ".").expect("formats");
                let read = parse_measurement_inner(&shown, id).expect("parses");
                let again = format_measurement_inner(read, id, ".").expect("formats");
                assert_eq!(
                    again, shown,
                    "{id}: {twips} twips shown as {shown:?}, read back as {read}, \
                     shown again as {again:?}"
                );
                assert!(
                    (read - twips).abs() <= step,
                    "{id}: {twips} twips read back as {read}, further than one \
                     display step ({step}) away"
                );
                let comma = format_measurement_inner(twips, id, "comma").expect("formats");
                assert_eq!(
                    parse_measurement_inner(&comma, id),
                    Ok(read),
                    "{id}: the separator is a display choice, not a value change"
                );
            }
        }
    }

    #[test]
    fn the_first_run_default_follows_the_region() {
        assert_eq!(default_measurement_unit("en-US"), "inch");
        assert_eq!(default_measurement_unit("us"), "inch");
        assert_eq!(default_measurement_unit("en_ca"), "inch");
        assert_eq!(default_measurement_unit("en-GB"), "cm");
        assert_eq!(default_measurement_unit("de-DE"), "cm");
        assert_eq!(decimal_separator_for_language("en-US"), ".");
        assert_eq!(decimal_separator_for_language("de-DE"), ",");
    }
}
