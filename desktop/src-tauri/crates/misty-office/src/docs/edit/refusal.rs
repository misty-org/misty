pub const MARKER: &str = "refused: ";

pub const CODE_SEPARATOR: char = '\u{1f}';

#[macro_export]
macro_rules! refused {
    ($code:literal, $sentence:literal) => {
        concat!("refused: ", $sentence, "\u{1f}", $code)
    };
}

#[must_use]
pub fn marked(code: &str, sentence: &str) -> String {
    let mut out = String::with_capacity(MARKER.len() + sentence.len() + 1 + code.len());
    out.push_str(MARKER);
    out.push_str(sentence);
    out.push(CODE_SEPARATOR);
    out.push_str(code);
    out
}

#[must_use]
pub fn split(message: &str) -> (&str, Option<&str>) {
    match message.split_once(CODE_SEPARATOR) {
        Some((text, code)) if message.starts_with(MARKER) && !code.is_empty() => (text, Some(code)),
        _ => (message, None),
    }
}

#[cfg(test)]
mod tests {
    use super::{CODE_SEPARATOR, MARKER, marked, split};

    #[test]
    fn a_marked_refusal_splits_into_the_sentence_and_the_code() {
        let message = marked(
            "table.sort-merged",
            "Sorting needs a table with no merged cells.",
        );
        let (text, code) = split(&message);
        assert_eq!(text, "refused: Sorting needs a table with no merged cells.");
        assert_eq!(code, Some("table.sort-merged"));
        assert!(
            !text.contains(CODE_SEPARATOR),
            "the reader's half must carry no machine field: {text:?}"
        );
        assert!(
            text.starts_with(MARKER),
            "and must keep the marker the host recognises: {text:?}"
        );
    }

    #[test]
    fn an_unmarked_or_uncoded_message_is_returned_whole() {
        for message in [
            "OffsetOutOfRange",
            "refused: an older refusal that carries no code yet",
            "not a refusal at all\u{1f}but it has a separator",
        ] {
            assert_eq!(
                split(message),
                (message, None),
                "only a MARKED message may be split, or the boundary would invent \
                 a code out of an internal error: {message:?}"
            );
        }
    }

    fn production_half(raw: &str) -> &str {
        raw.find("#[cfg(test)]").map_or(raw, |at| &raw[..at])
    }

    #[test]
    fn no_module_of_this_crate_writes_the_marker_by_hand() {
        for (name, source) in [
            ("lib.rs", include_str!("mod.rs")),
            ("breaks.rs", include_str!("breaks.rs")),
            ("clone.rs", include_str!("clone.rs")),
            ("containers.rs", include_str!("containers.rs")),
            ("references.rs", include_str!("references.rs")),
        ] {
            let production = production_half(source);
            assert!(
                !production.contains("\"refused: "),
                "{name} writes the refusal marker as a literal; use \
                 `refused!(\"code\", \"Sentence.\")` so a host can translate it"
            );
            assert!(
                production.len() < source.len() || !source.contains("#[cfg(test)]"),
                "{name}'s test module was not found, so this scan read the file whole"
            );
        }

        let planted = "fn a() {\n    let _ = \"refused: by hand\";\n}\n\
                       #[cfg(test)]\nmod tests {\n    let _ = \"refused: in a fixture\";\n}\n";
        for (what, text) in [
            ("LF", planted.to_owned()),
            ("CRLF", planted.replace('\n', "\r\n")),
        ] {
            let production = production_half(text.as_str());
            assert!(
                production.contains("\"refused: by hand\""),
                "with {what} line endings the scan cannot see the literal it forbids"
            );
            assert!(
                !production.contains("\"refused: in a fixture\""),
                "with {what} line endings the cut did not take effect, so the scan is charging \
                 a module for its own test fixtures"
            );
        }
    }

    #[test]
    fn the_macro_and_the_function_agree() {
        assert_eq!(
            crate::refused!(
                "list.continue-already",
                "This item already continues a list."
            ),
            marked(
                "list.continue-already",
                "This item already continues a list."
            )
        );
    }
}
