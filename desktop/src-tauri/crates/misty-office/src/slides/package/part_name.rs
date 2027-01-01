pub(crate) const MAX_ENCODING_LAYERS: usize = 8;

const UNREACHABLE: char = '\0';

const SLASH_LOOKALIKES: [char; 6] = [
    '\u{2044}', '\u{2215}', '\u{29F8}', '\u{FF0F}', '\u{FE68}', '\u{FF3C}',
];

const DOT_LOOKALIKES: [char; 5] = ['\u{2024}', '\u{2025}', '\u{2026}', '\u{FE52}', '\u{FF0E}'];

pub fn part_name_key(name: &str) -> Option<String> {
    let name = name.strip_prefix('/').unwrap_or(name);
    if has_encoded_structure(name) {
        return None;
    }
    let decoded = percent_decode(name)?;
    if !segments_are_safe(&decoded) {
        return None;
    }
    let mut layer = decoded.clone();
    let mut layers = 0;
    while layer.contains('%') {
        if has_encoded_structure(&layer) {
            return None;
        }
        let next = percent_decode(&layer)?;
        if next == layer {
            break;
        }
        if !segments_are_safe(&next) {
            return None;
        }
        layers += 1;
        if layers >= MAX_ENCODING_LAYERS {
            return None;
        }
        layer = next;
    }
    Some(decoded.to_ascii_lowercase())
}

pub fn part_names_equivalent(a: &str, b: &str) -> bool {
    match (part_name_key(a), part_name_key(b)) {
        (Some(a), Some(b)) => a == b,
        _ => false,
    }
}

pub fn part_entry_key(name: &str) -> String {
    if name.is_empty() {
        return String::new();
    }
    part_name_key(name).unwrap_or_else(|| format!("{UNREACHABLE}{}", name.to_ascii_lowercase()))
}

fn has_encoded_structure(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    ["%2e", "%2f", "%5c"].iter().any(|e| lower.contains(e))
}

fn percent_decode(name: &str) -> Option<String> {
    let bytes = name.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut rest = bytes;
    while let Some((&byte, tail)) = rest.split_first() {
        if byte == b'%'
            && let [high, low, after @ ..] = tail
            && let (Some(high), Some(low)) = (hex(*high), hex(*low))
        {
            out.push(high * 16 + low);
            rest = after;
        } else {
            out.push(byte);
            rest = tail;
        }
    }
    String::from_utf8(out).ok()
}

fn hex(byte: u8) -> Option<u8> {
    char::from(byte)
        .to_digit(16)
        .and_then(|d| u8::try_from(d).ok())
}

fn segments_are_safe(name: &str) -> bool {
    name.split('/').all(|segment| {
        !segment.is_empty()
            && !segment.ends_with('.')
            && !segment.contains(SLASH_LOOKALIKES)
            && !segment.chars().any(|c| c == '\\' || c.is_control())
            && !segment
                .chars()
                .all(|c| matches!(c, '.' | ' ') || DOT_LOOKALIKES.contains(&c))
    })
}
