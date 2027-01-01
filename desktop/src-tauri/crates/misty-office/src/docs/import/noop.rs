use quick_xml::events::BytesStart;

use crate::docs::import::properties::{attribute_value, is_true};

pub(crate) fn carries_no_meaning(local: &[u8]) -> bool {
    matches!(
        local,
        b"proofErr"
            | b"lastRenderedPageBreak"
            | b"nsid"
            | b"tmpl"
            | b"sizeRelH"
            | b"sizeRelV"
            | b"cNvGraphicFramePr"
    )
}

pub(crate) fn carries_no_meaning_when(
    local: &[u8],
    element: &BytesStart<'_>,
    self_closing: bool,
) -> bool {
    match local {
        b"effectLst" => self_closing,
        b"spLocks" => element.attributes().next().is_none(),
        b"useLocalDpi" => !is_true(attribute_value(element, b"val").as_deref()),
        b"prstTxWarp" => attribute_value(element, b"prst").as_deref() == Some("textNoShape"),
        b"clrSchemeMapping" => is_default_colour_scheme_mapping(element),
        b"characterSpacingControl" => {
            attribute_value(element, b"val").as_deref() == Some("doNotCompress")
        }
        b"tl2br" | b"tr2bl" => matches!(
            attribute_value(element, b"val").as_deref(),
            None | Some("nil") | Some("none")
        ),
        b"effectExtent" => [b"l".as_slice(), b"t", b"r", b"b"]
            .iter()
            .all(|edge| is_zero_or_absent(element, edge)),
        b"graphicFrameLocks" | b"picLocks" | b"grpSpLocks" => element.attributes().next().is_none(),
        b"extraClrSchemeLst" | b"objectDefaults" => self_closing,
        b"themeFontLang" => [b"val".as_slice(), b"eastAsia", b"bidi"]
            .iter()
            .all(|language| attribute_value(element, language).is_none_or(|v| v.is_empty())),
        _ => false,
    }
}

fn is_zero_or_absent(element: &BytesStart<'_>, attribute: &[u8]) -> bool {
    match attribute_value(element, attribute) {
        None => true,
        Some(value) => value.trim().parse::<i64>() == Ok(0),
    }
}

const DEFAULT_COLOUR_SCHEME_MAPPING: &[(&[u8], &str)] = &[
    (b"bg1", "light1"),
    (b"t1", "dark1"),
    (b"bg2", "light2"),
    (b"t2", "dark2"),
    (b"accent1", "accent1"),
    (b"accent2", "accent2"),
    (b"accent3", "accent3"),
    (b"accent4", "accent4"),
    (b"accent5", "accent5"),
    (b"accent6", "accent6"),
    (b"hyperlink", "hyperlink"),
    (b"followedHyperlink", "followedHyperlink"),
];

fn is_default_colour_scheme_mapping(element: &BytesStart<'_>) -> bool {
    DEFAULT_COLOUR_SCHEME_MAPPING.iter().all(|(slot, default)| {
        match attribute_value(element, slot) {
            Some(value) => value == *default,
            None => true,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn element(content: &str) -> BytesStart<'static> {
        BytesStart::from_content(
            content.to_owned(),
            content.find(' ').unwrap_or(content.len()),
        )
        .into_owned()
    }

    #[test]
    fn every_unconditional_no_op_name_is_unique_to_its_vocabulary() {
        for name in [
            b"proofErr".as_slice(),
            b"lastRenderedPageBreak",
            b"nsid",
            b"tmpl",
            b"sizeRelH",
            b"sizeRelV",
            b"cNvGraphicFramePr",
        ] {
            assert!(
                carries_no_meaning(name),
                "{} left the class",
                String::from_utf8_lossy(name)
            );
        }
        for name in [
            b"pctWidth".as_slice(),
            b"pctHeight",
            b"style",
            b"effectLst",
            b"autoRedefine",
            b"docPartUnique",
            b"miter",
            b"effectExtent",
            b"graphicFrameLocks",
            b"picLocks",
        ] {
            assert!(
                !carries_no_meaning(name),
                "{} was silenced",
                String::from_utf8_lossy(name)
            );
        }
    }

    #[test]
    fn an_empty_effect_list_is_no_effects_and_a_populated_one_is_a_loss() {
        assert!(carries_no_meaning_when(
            b"effectLst",
            &element("a:effectLst"),
            true
        ));
        assert!(!carries_no_meaning_when(
            b"effectLst",
            &element("a:effectLst"),
            false
        ));
    }

    #[test]
    fn a_lock_that_locks_something_is_still_a_loss() {
        assert!(carries_no_meaning_when(
            b"spLocks",
            &element("a:spLocks"),
            true
        ));
        assert!(!carries_no_meaning_when(
            b"spLocks",
            &element(r#"a:spLocks noChangeArrowheads="1""#),
            true
        ));
    }

    #[test]
    fn the_drawing_no_ops_moved_out_of_the_scaffolding_list_stay_conditional() {
        for (local, silent, loud) in [
            (
                b"graphicFrameLocks".as_slice(),
                "a:graphicFrameLocks",
                r#"a:graphicFrameLocks noChangeAspect="1""#,
            ),
            (
                b"picLocks",
                "a:picLocks",
                r#"a:picLocks noChangeAspect="1" noChangeArrowheads="1""#,
            ),
            (b"grpSpLocks", "a:grpSpLocks", r#"a:grpSpLocks noUngrp="1""#),
            (
                b"effectExtent",
                r#"wp:effectExtent l="0" t="0" r="0" b="0""#,
                r#"wp:effectExtent l="0" t="0" r="114300" b="76200""#,
            ),
        ] {
            assert!(
                carries_no_meaning_when(local, &element(silent), true),
                "reported a loss that cannot be seen: {silent}"
            );
            assert!(
                !carries_no_meaning_when(local, &element(loud), true),
                "dropped something visible in silence: {loud}"
            );
        }
        assert!(carries_no_meaning_when(
            b"effectExtent",
            &element("wp:effectExtent"),
            true
        ));
        assert!(!carries_no_meaning_when(
            b"effectExtent",
            &element(r#"wp:effectExtent t="12700""#),
            true
        ));
    }

    #[test]
    fn only_the_off_form_of_each_valued_no_op_is_silent() {
        for (local, silent, loud) in [
            (
                b"useLocalDpi".as_slice(),
                r#"a14:useLocalDpi val="0""#,
                r#"a14:useLocalDpi val="1""#,
            ),
            (
                b"prstTxWarp",
                r#"a:prstTxWarp prst="textNoShape""#,
                r#"a:prstTxWarp prst="textArchUp""#,
            ),
            (
                b"characterSpacingControl",
                r#"w:characterSpacingControl w:val="doNotCompress""#,
                r#"w:characterSpacingControl w:val="compressPunctuation""#,
            ),
            (
                b"tl2br",
                r#"w:tl2br w:val="nil""#,
                r#"w:tl2br w:val="single" w:sz="4""#,
            ),
            (
                b"tr2bl",
                r#"w:tr2bl w:val="none""#,
                r#"w:tr2bl w:val="double" w:sz="8""#,
            ),
        ] {
            assert!(
                carries_no_meaning_when(local, &element(silent), false),
                "reported a loss that cannot be seen: {silent}"
            );
            assert!(
                !carries_no_meaning_when(local, &element(loud), false),
                "dropped something visible in silence: {loud}"
            );
        }
    }

    #[test]
    fn only_an_empty_theme_list_is_silent() {
        for local in [b"extraClrSchemeLst".as_slice(), b"objectDefaults"] {
            let name = format!("a:{}", String::from_utf8_lossy(local));
            assert!(
                carries_no_meaning_when(local, &element(&name), true),
                "reported a loss that cannot be seen: <{name}/>"
            );
            assert!(
                !carries_no_meaning_when(local, &element(&name), false),
                "silenced a populated {name}"
            );
        }
    }

    #[test]
    fn only_an_all_empty_theme_font_language_is_silent() {
        for silent in [
            r#"w:themeFontLang w:val="" w:eastAsia="" w:bidi="""#,
            "w:themeFontLang",
        ] {
            assert!(
                carries_no_meaning_when(b"themeFontLang", &element(silent), true),
                "reported a loss that cannot be seen: {silent}"
            );
        }
        for loud in [
            r#"w:themeFontLang w:val="" w:eastAsia="ja-JP" w:bidi="""#,
            r#"w:themeFontLang w:val="en-US""#,
        ] {
            assert!(
                !carries_no_meaning_when(b"themeFontLang", &element(loud), true),
                "silenced a stated language: {loud}"
            );
        }
    }

    #[test]
    fn only_the_default_colour_scheme_mapping_is_silent() {
        let default = r#"w:clrSchemeMapping w:bg1="light1" w:t1="dark1" w:bg2="light2" w:t2="dark2" w:accent1="accent1" w:accent2="accent2" w:accent3="accent3" w:accent4="accent4" w:accent5="accent5" w:accent6="accent6" w:hyperlink="hyperlink" w:followedHyperlink="followedHyperlink""#;
        assert!(carries_no_meaning_when(
            b"clrSchemeMapping",
            &element(default),
            true
        ));
        let inverted = default.replace(r#"w:bg1="light1""#, r#"w:bg1="dark1""#);
        assert!(!carries_no_meaning_when(
            b"clrSchemeMapping",
            &element(&inverted),
            true
        ));
    }
}
