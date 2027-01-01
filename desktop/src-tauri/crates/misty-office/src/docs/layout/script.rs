use crate::docs::model::v1::RunFontHint;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ScriptSlot {
    Default,
    EastAsia,
    ComplexScript,
}

#[must_use]
pub fn is_east_asian(ch: char) -> bool {
    matches!(u32::from(ch),
        0x1100..=0x11FF
        | 0x2E80..=0x2EFF
        | 0x3000..=0x303F
        | 0x3040..=0x30FF
        | 0x3100..=0x312F
        | 0x3130..=0x318F
        | 0x3190..=0x319F
        | 0x31A0..=0x31BF
        | 0x31F0..=0x31FF
        | 0x3200..=0x33FF
        | 0x3400..=0x4DBF
        | 0x4E00..=0x9FFF
        | 0xA960..=0xA97F
        | 0xAC00..=0xD7FF
        | 0xF900..=0xFAFF
        | 0xFE30..=0xFE4F
        | 0xFF00..=0xFFEF
        | 0x20000..=0x3FFFF
    )
}

#[must_use]
pub fn is_complex_script(ch: char) -> bool {
    matches!(u32::from(ch),
        0x0590..=0x05FF
        | 0x0600..=0x06FF
        | 0x0700..=0x074F
        | 0x0750..=0x077F
        | 0x0780..=0x07BF
        | 0x07C0..=0x07FF
        | 0x0800..=0x083F
        | 0x0840..=0x085F
        | 0x08A0..=0x08FF
        | 0x0900..=0x0DFF
        | 0x0E00..=0x0E7F
        | 0x0E80..=0x0EFF
        | 0x0F00..=0x0FFF
        | 0x1000..=0x109F
        | 0x1780..=0x17FF
        | 0xFB1D..=0xFB4F
        | 0xFB50..=0xFDFF
        | 0xFE70..=0xFEFF
    )
}

#[must_use]
pub fn slot_for(ch: char, hint: Option<RunFontHint>) -> ScriptSlot {
    if is_east_asian(ch) {
        ScriptSlot::EastAsia
    } else if is_complex_script(ch) {
        ScriptSlot::ComplexScript
    } else if ch.is_alphabetic() {
        ScriptSlot::Default
    } else {
        hint_slot(hint)
    }
}

fn hint_slot(hint: Option<RunFontHint>) -> ScriptSlot {
    match hint {
        Some(RunFontHint::EastAsia) => ScriptSlot::EastAsia,
        Some(RunFontHint::Cs) => ScriptSlot::ComplexScript,
        Some(RunFontHint::Default) | None => ScriptSlot::Default,
    }
}

#[must_use]
pub fn partition_by_slot(text: &str, hint: Option<RunFontHint>) -> Vec<(&str, ScriptSlot)> {
    let mut spans = Vec::new();
    let mut start = 0;
    let mut current: Option<ScriptSlot> = None;
    for (i, ch) in text.char_indices() {
        let slot = slot_for(ch, hint);
        match current {
            Some(c) if c == slot => {}
            Some(c) => {
                spans.push((&text[start..i], c));
                start = i;
                current = Some(slot);
            }
            None => current = Some(slot),
        }
    }
    if let Some(c) = current {
        spans.push((&text[start..], c));
    }
    spans
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn east_asian_and_complex_ranges_are_disjoint_and_classified() {
        assert!(is_east_asian('中'));
        assert!(is_east_asian('あ'));
        assert!(is_east_asian('한'));
        assert!(!is_east_asian('A'));
        assert!(!is_east_asian('א'));

        assert!(is_complex_script('א'));
        assert!(is_complex_script('ا'));
        assert!(is_complex_script('ก'));
        assert!(is_complex_script('अ'));
        assert!(!is_complex_script('A'));
        assert!(!is_complex_script('中'));

        for cp in 0x0000u32..=0x2FFFF {
            if let Some(ch) = char::from_u32(cp) {
                assert!(
                    !(is_east_asian(ch) && is_complex_script(ch)),
                    "{cp:#x} classified as both East-Asian and complex"
                );
            }
        }
    }

    #[test]
    fn strong_letters_ignore_the_hint() {
        assert_eq!(slot_for('中', None), ScriptSlot::EastAsia);
        assert_eq!(
            slot_for('中', Some(RunFontHint::Cs)),
            ScriptSlot::EastAsia,
            "an ideograph is East-Asian regardless of the hint"
        );
        assert_eq!(slot_for('א', None), ScriptSlot::ComplexScript);
        assert_eq!(
            slot_for('A', Some(RunFontHint::EastAsia)),
            ScriptSlot::Default
        );
    }

    #[test]
    fn neutrals_follow_the_hint() {
        assert_eq!(slot_for(' ', None), ScriptSlot::Default);
        assert_eq!(
            slot_for(' ', Some(RunFontHint::EastAsia)),
            ScriptSlot::EastAsia
        );
        assert_eq!(
            slot_for('1', Some(RunFontHint::Cs)),
            ScriptSlot::ComplexScript
        );
    }

    #[test]
    fn latin_only_text_is_a_single_default_span() {
        let spans = partition_by_slot("Hello, world 123!", None);
        assert_eq!(spans, vec![("Hello, world 123!", ScriptSlot::Default)]);
    }

    #[test]
    fn mixed_latin_and_cjk_splits_at_the_script_boundary() {
        let spans = partition_by_slot("A中B", None);
        assert_eq!(
            spans,
            vec![
                ("A", ScriptSlot::Default),
                ("中", ScriptSlot::EastAsia),
                ("B", ScriptSlot::Default),
            ]
        );
    }

    #[test]
    fn concatenating_spans_reproduces_the_text() {
        let text = "Latin العربية 中文 ไทย end";
        let joined: String = partition_by_slot(text, None)
            .into_iter()
            .map(|(s, _)| s)
            .collect();
        assert_eq!(joined, text);
    }
}
