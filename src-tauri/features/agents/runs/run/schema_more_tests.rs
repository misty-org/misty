use super::super::schema_formats::format_matches;
use super::*;

fn check(schema: &str, value: &str) -> Option<String> {
    schema_errors(
        &JsValue::parse(schema).unwrap(),
        &JsValue::parse(value).unwrap(),
    )
}

#[test]
fn dates_know_month_lengths_and_leap_years() {
    assert!(format_matches("date", "2024-02-29"));
    assert!(format_matches("date", "2000-02-29"));
    assert!(!format_matches("date", "1900-02-29"));
    assert!(!format_matches("date", "2023-02-29"));
    assert!(format_matches("date", "2023-04-30"));
    assert!(!format_matches("date", "2023-04-31"));
    assert!(!format_matches("date", "2023-13-01"));
    assert!(!format_matches("date", "2023-00-10"));
    assert!(!format_matches("date", "2023-01-00"));
    assert!(!format_matches("date", "2023-1-01"));
}

#[test]
fn times_need_a_zone_and_allow_a_leap_second_only_at_the_end_of_a_utc_day() {
    assert!(format_matches("time", "12:30:00Z"));
    assert!(format_matches("time", "12:30:00.250z"));
    assert!(format_matches("time", "12:30:00+05:30"));
    assert!(format_matches("time", "12:30:00-0800"));
    assert!(format_matches("time", "12:30:00+05"));
    assert!(!format_matches("time", "12:30:00"));
    assert!(!format_matches("time", "24:00:00Z"));
    assert!(!format_matches("time", "12:60:00Z"));
    assert!(!format_matches("time", "12:30:00+24:00"));
    assert!(!format_matches("time", "12:30:00+05:60"));
    assert!(format_matches("time", "23:59:60Z"));
    assert!(format_matches("time", "15:59:60-08:00"));
    assert!(!format_matches("time", "12:59:60Z"));
    assert!(!format_matches("time", "23:58:60Z"));
}

#[test]
fn a_date_time_is_a_date_and_a_time_apart_by_t_or_a_space() {
    assert!(format_matches("date-time", "2026-09-08T10:00:00Z"));
    assert!(format_matches("date-time", "2026-09-08t10:00:00z"));
    assert!(format_matches("date-time", "2026-09-08 10:00:00+01:00"));
    assert!(!format_matches("date-time", "2026-09-08"));
    assert!(!format_matches("date-time", "2026-02-30T10:00:00Z"));
    assert!(!format_matches("date-time", "2026-09-08T10:00:00"));
}

#[test]
fn identifiers_and_addresses_read_as_their_kind() {
    assert!(format_matches(
        "uuid",
        "10000000-0000-4000-8000-000000000001"
    ));
    assert!(format_matches(
        "uuid",
        "URN:UUID:10000000-0000-4000-8000-00000000000A"
    ));
    assert!(!format_matches(
        "uuid",
        "10000000-0000-4000-8000-00000000001"
    ));
    assert!(format_matches("email", "ana.b+tag@example.co.uk"));
    assert!(!format_matches("email", "ana@"));
    assert!(!format_matches("email", "ana example.com"));
    assert!(format_matches("hostname", "Example.com"));
    assert!(format_matches("hostname", "localhost"));
    assert!(!format_matches("hostname", "-bad.example"));
    assert!(!format_matches("hostname", "a..b"));
    assert!(format_matches("ipv4", "192.168.0.255"));
    assert!(!format_matches("ipv4", "256.1.1.1"));
    assert!(!format_matches("ipv4", "1.2.3"));
    assert!(format_matches("ipv6", "::1"));
    assert!(format_matches("ipv6", "2001:db8::8a2e:370:7334"));
    assert!(!format_matches("ipv6", "12345"));
    assert!(!format_matches("ipv6", "1:2:3:4:5:6:7:8:9"));
}

#[test]
fn links_parse_whole_with_no_spaces() {
    assert!(format_matches("uri", "https://example.com/a?b=c"));
    assert!(format_matches("url", "mailto:ana@example.com"));
    assert!(!format_matches("uri", "https://example.com/a b"));
    assert!(!format_matches("uri", "/relative/path"));
}

#[test]
fn bytes_are_padded_base64() {
    assert!(format_matches("byte", ""));
    assert!(format_matches("byte", "aGk="));
    assert!(format_matches("byte", "aA=="));
    assert!(format_matches("byte", "ab+/"));
    assert!(!format_matches("byte", "aGk"));
    assert!(!format_matches("byte", "a==="));
    assert!(!format_matches("byte", "ab-_"));
}

#[test]
fn an_unknown_format_lets_anything_through() {
    assert!(format_matches("color", "not a color"));
    assert_eq!(
        check(r#"{"type":"string","format":"phone"}"#, r#""x""#),
        None
    );
}

#[test]
fn arrays_check_their_size_uniqueness_and_items() {
    assert_eq!(
        check(r#"{"type":"array","minItems":2}"#, "[1]").unwrap(),
        "data must NOT have fewer than 2 items"
    );
    assert_eq!(
        check(
            r#"{"type":"array","uniqueItems":true}"#,
            r#"[1,{"a":[2]},3,{"a":[2]}]"#
        )
        .unwrap(),
        "data must NOT have duplicate items (items ## 1 and 3 are identical)"
    );
    assert_eq!(
        check(
            r#"{"uniqueItems":true}"#,
            r#"[{"a":1,"b":2},{"b":2,"a":1,"c":3}]"#
        ),
        None
    );
    assert_eq!(
        check(
            r#"{"prefixItems":[{"type":"string"},{"type":"number"}],"items":{"type":"boolean"}}"#,
            r#"["a",1,true,"x"]"#
        )
        .unwrap(),
        "data/3 must be boolean"
    );
    assert_eq!(
        check(r#"{"prefixItems":[{"type":"string"}]}"#, r#"[1]"#).unwrap(),
        "data/0 must be string"
    );
    assert_eq!(
        check(
            r#"{"items":[{"type":"string"},{"type":"number"}]}"#,
            r#"["a","b",null]"#
        )
        .unwrap(),
        "data/1 must be number"
    );
    assert_eq!(
        check(r#"{"items":[{"type":"string"}]}"#, r#"["a",2]"#),
        None
    );
    assert_eq!(
        check(r#"{"contains":{"type":"number"}}"#, r#"["a","b"]"#).unwrap(),
        "data must contain at least 1 valid item(s)"
    );
    assert_eq!(
        check(r#"{"contains":{"type":"number"}}"#, r#"["a",2]"#),
        None
    );
}

#[test]
fn objects_check_their_size_and_named_and_patterned_fields() {
    assert_eq!(
        check(r#"{"maxProperties":1}"#, r#"{"a":1,"b":2}"#).unwrap(),
        "data must NOT have more than 1 properties"
    );
    assert_eq!(
        check(r#"{"minProperties":2}"#, r#"{"a":1}"#).unwrap(),
        "data must NOT have fewer than 2 properties"
    );
    let patterned = r#"{"properties":{"id":{"type":"string"}},"patternProperties":{"^x-":{"type":"number"}},"additionalProperties":{"type":"boolean"}}"#;
    assert_eq!(check(patterned, r#"{"id":"a","x-n":1,"flag":true}"#), None);
    assert_eq!(
        check(patterned, r#"{"id":"a","x-n":"one"}"#).unwrap(),
        "data/x-n must be number"
    );
    assert_eq!(
        check(patterned, r#"{"id":"a","a/b~c":1}"#).unwrap(),
        "data/a~1b~0c must be boolean"
    );
    assert_eq!(
        check(
            r#"{"patternProperties":{"^x-":{"type":"number"}},"additionalProperties":false}"#,
            r#"{"x-a":1,"y":2}"#
        )
        .unwrap(),
        "data must NOT have additional properties"
    );
    assert_eq!(check(r#"{"required":["a",1]}"#, r#"{"a":1}"#), None);
}

#[test]
fn a_pattern_that_cannot_be_read_matches_everything() {
    assert_eq!(
        check(r#"{"type":"string","pattern":"("}"#, r#""anything""#),
        None
    );
    assert_eq!(
        check(
            r#"{"patternProperties":{"(":{"type":"number"}}}"#,
            r#"{"a":"text"}"#
        )
        .unwrap(),
        "data/a must be number"
    );
}

#[test]
fn numbers_check_every_bound() {
    assert_eq!(check(r#"{"minimum":2}"#, "1").unwrap(), "data must be >= 2");
    assert_eq!(
        check(r#"{"exclusiveMaximum":2}"#, "2").unwrap(),
        "data must be < 2"
    );
    assert_eq!(
        check(r#"{"exclusiveMinimum":2}"#, "2").unwrap(),
        "data must be > 2"
    );
    assert_eq!(
        check(r#"{"multipleOf":0.5}"#, "1.25").unwrap(),
        "data must be multiple of 0.5"
    );
    assert_eq!(check(r#"{"multipleOf":0.5}"#, "1.5"), None);
    assert_eq!(check(r#"{"type":"string","minimum":5}"#, r#""a""#), None);
}

#[test]
fn a_single_type_with_its_own_rules_reports_the_type_last() {
    assert_eq!(
        check(r#"{"type":"string","minLength":2}"#, "5").unwrap(),
        "data must be string"
    );
    assert_eq!(
        check(r#"{"type":"number","maximum":3}"#, "5").unwrap(),
        "data must be <= 3"
    );
    assert_eq!(
        check(r#"{"type":"array","maxItems":0}"#, r#""x""#).unwrap(),
        "data must be array"
    );
    assert_eq!(
        check(r#"{"type":"object","required":["a"]}"#, "{}").unwrap(),
        "data must have required property 'a'"
    );
    assert_eq!(check(r#"{"type":"boolean"}"#, "false"), None);
    assert_eq!(check(r#"{"type":"null"}"#, "null"), None);
    assert_eq!(
        check(r#"{"type":"mystery"}"#, "null").unwrap(),
        "data must be mystery"
    );
}

#[test]
fn constants_negation_and_combinations_read_as_ajv_does() {
    assert_eq!(
        check(r#"{"const":{"a":[1,2]}}"#, r#"{"a":[1,3]}"#).unwrap(),
        "data must be equal to constant"
    );
    assert_eq!(check(r#"{"const":{"a":[1,2]}}"#, r#"{"a":[1,2]}"#), None);
    assert_eq!(
        check(r#"{"not":{"type":"string"}}"#, r#""a""#).unwrap(),
        "data must NOT be valid"
    );
    assert_eq!(
        check(r#"{"oneOf":[{"type":"number"},{"minimum":0}]}"#, "3").unwrap(),
        "data must match exactly one schema in oneOf"
    );
    assert_eq!(
        check(r#"{"oneOf":[{"type":"number"},{"type":"string"}]}"#, "3"),
        None
    );
    assert_eq!(
        check(r#"{"allOf":[{"type":"number"},{"minimum":5}]}"#, "3").unwrap(),
        "data must be >= 5"
    );
    let conditional = r#"{"if":{"type":"number"},"then":{"minimum":10},"else":{"type":"string"}}"#;
    assert_eq!(
        check(conditional, "3").unwrap(),
        "data must be >= 10, data must match \"then\" schema"
    );
    assert_eq!(
        check(conditional, "true").unwrap(),
        "data must be string, data must match \"else\" schema"
    );
    assert_eq!(check(conditional, "12"), None);
    assert_eq!(check(r#"{"if":{"type":"number"}}"#, "1"), None);
}

#[test]
fn false_schemas_and_references_resolve_through_the_root() {
    assert_eq!(
        check(r#"{"properties":{"a":false}}"#, r#"{"a":1}"#).unwrap(),
        "data/a boolean schema is false"
    );
    assert_eq!(check(r#"{"properties":{"a":true}}"#, r#"{"a":1}"#), None);
    assert_eq!(
        check(
            r##"{"$defs":{"a/b":{"type":"string"},"t~x":{"type":"number"}},"properties":{"a":{"$ref":"#/$defs/a~1b"},"b":{"$ref":"#/$defs/t~0x"}}}"##,
            r#"{"a":"x","b":"y"}"#
        )
        .unwrap(),
        "data/b must be number"
    );
    assert_eq!(
        check(
            r##"{"list":[{"type":"string"}],"properties":{"a":{"$ref":"#/list/0"}}}"##,
            r#"{"a":1}"#
        )
        .unwrap(),
        "data/a must be string"
    );
    assert_eq!(
        check(
            r##"{"properties":{"a":{"$ref":"#/missing"}}}"##,
            r#"{"a":1}"#
        ),
        None
    );
    assert_eq!(
        check(
            r##"{"properties":{"a":{"$ref":"other.json"}}}"##,
            r#"{"a":1}"#
        ),
        None
    );
}

#[test]
fn a_reference_loop_stops_instead_of_running_forever() {
    assert_eq!(check(r##"{"$ref":"#"}"##, "1"), None);
}
