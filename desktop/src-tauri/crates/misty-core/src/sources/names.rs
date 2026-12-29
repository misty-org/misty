//! Names and paths as every place spells them: relative to its top, with `/` between names.
use unicode_normalization::UnicodeNormalization;

pub fn parent_of(path: &str) -> &str {
    path.rfind('/').map(|at| &path[..at]).unwrap_or("")
}

pub fn name_of(path: &str) -> &str {
    path.rfind('/').map(|at| &path[at + 1..]).unwrap_or(path)
}

/// A name or path as a disk or a service compares it that takes no note of capitals, or of the two
/// ways to write an accent.
pub fn folded(path: &str) -> String {
    path.nfd().flat_map(char::to_lowercase).nfc().collect()
}

/// Whether two names are one to such a disk or service.
pub fn same_name(one: &str, other: &str) -> bool {
    folded(one) == folded(other)
}

/// Whether a name a place gave can stand for one item on this computer. A server may answer with
/// any text, and one such as `..` must never climb out of a folder.
pub fn nameable(name: &str) -> bool {
    !(name.is_empty()
        || name == "."
        || name == ".."
        || name.contains(['/', '\0'])
        || (cfg!(windows) && name.contains(['\\', ':'])))
}

/// Whether every name in a path below a place's top is one `nameable` takes.
pub fn plain_path(path: &str) -> bool {
    path.is_empty() || path.split('/').all(nameable)
}

/// The names an item can take beside one that is in use: `a 2.txt`, then `a 3.txt`.
pub(crate) fn numbered(name: &str) -> impl Iterator<Item = String> + '_ {
    let (stem, end) = match name.rsplit_once('.') {
        Some((stem, end)) if !stem.is_empty() && !end.is_empty() => (stem, &name[stem.len()..]),
        _ => (name, ""),
    };
    let counted = stem.rsplit_once(' ').and_then(|(base, number)| {
        let number = number.parse::<u32>().ok().filter(|number| *number >= 2)?;
        (!base.is_empty()).then_some((base, number.saturating_add(1)))
    });
    let (base, start) = counted.unwrap_or((stem, 2));
    (start..start.saturating_add(10_000)).map(move |number| format!("{base} {number}{end}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_taken_name_is_counted_before_its_ending() {
        let first = |name: &str| numbered(name).next().unwrap();
        assert_eq!(first("a.txt"), "a 2.txt");
        assert_eq!(first("a 2.txt"), "a 3.txt");
        assert_eq!(first(".env"), ".env 2");
        assert_eq!(first("Notes"), "Notes 2");
    }
}
