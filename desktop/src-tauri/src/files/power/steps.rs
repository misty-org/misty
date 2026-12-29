// Adapted from Kura (MIT, Copyright (c) 2026 Kura contributors). See NOTICE.
//! Rename many in steps, each on the name the one before it left: find and replace, letter case,
//! text before and after, a date and a number. A name typed by hand stands as typed. Extensions
//! stay as they are, unless a typed name changes one.
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

use chrono::{DateTime, Local, TimeZone};
use regex::{NoExpand, Regex, RegexBuilder};
use serde::Deserialize;

use super::super::{arrange::media_of, entry::millis, files_gate};
use super::{
    display_name,
    rename::{split, At},
};

const PATTERN_MOST: usize = 1 << 20;
const DIGITS_MOST: u8 = 12;

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, ts_rs::TS)]
#[serde(rename_all = "lowercase")]
pub enum Letters {
    #[default]
    Same,
    Lower,
    Upper,
    Title,
    Sentence,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, ts_rs::TS)]
#[serde(rename_all = "lowercase")]
pub enum DateFrom {
    Modified,
    Created,
    Taken,
}

#[derive(Clone, Debug, Deserialize, ts_rs::TS)]
pub struct Numbering {
    #[ts(type = "number")]
    pub start: u64,
    #[ts(type = "number")]
    pub step: u64,
    pub digits: u8,
    pub at: At,
}

#[derive(Clone, Debug, Deserialize, ts_rs::TS)]
pub struct Dating {
    pub from: DateFrom,
    pub at: At,
}

/// `case` tells capitals from small letters, and `pattern` reads what to find as a regular
/// expression.
#[derive(Clone, Debug, Default, Deserialize, ts_rs::TS)]
pub struct Steps {
    pub find: String,
    pub replace: String,
    pub case: bool,
    pub pattern: bool,
    pub letters: Letters,
    pub prefix: String,
    pub suffix: String,
    pub date: Option<Dating>,
    pub number: Option<Numbering>,
}

/// The whole new name of one item, as typed.
#[derive(Clone, Debug, Deserialize, ts_rs::TS)]
pub struct Typed {
    pub path: String,
    pub name: String,
}

fn finder(steps: &Steps) -> Result<Option<Regex>, String> {
    if steps.find.is_empty() {
        return Ok(None);
    }
    let text = if steps.pattern {
        steps.find.clone()
    } else {
        regex::escape(&steps.find)
    };
    RegexBuilder::new(&text)
        .case_insensitive(!steps.case)
        .size_limit(PATTERN_MOST)
        .build()
        .map(Some)
        .map_err(|error| match error {
            regex::Error::CompiledTooBig(_) => "That pattern is too big.".to_owned(),
            other => {
                let said = other.to_string();
                let why = said
                    .lines()
                    .rev()
                    .find_map(|line| line.trim().strip_prefix("error: "))
                    .unwrap_or("it can't be read");
                format!("That pattern isn't right: {why}.")
            }
        })
}

fn capital(word: &str) -> String {
    let mut letters = word.chars();
    letters.next().map_or_else(String::new, |first| {
        first
            .to_uppercase()
            .chain(letters.flat_map(char::to_lowercase))
            .collect()
    })
}

fn lettered(text: &str, letters: Letters) -> String {
    match letters {
        Letters::Same => text.to_owned(),
        Letters::Lower => text.to_lowercase(),
        Letters::Upper => text.to_uppercase(),
        Letters::Title => text
            .split_inclusive([' ', '-', '_', '.', '('])
            .map(capital)
            .collect(),
        Letters::Sentence => {
            let start = text.len() - text.trim_start().len();
            format!("{}{}", &text[..start], capital(&text[start..]))
        }
    }
}

fn day(ms: i64) -> Option<String> {
    let time: DateTime<Local> = Local.timestamp_millis_opt(ms).single()?;
    Some(time.format("%Y-%m-%d").to_string())
}

/// The day the date comes from, or None where the file doesn't say. A date taken is only the
/// picture's own, never one made up from the file.
fn day_of(path: &Path, from: DateFrom) -> Option<String> {
    let ms = match from {
        DateFrom::Taken => media_of(path).ok().flatten()?.taken_at?,
        DateFrom::Modified => millis(files_gate::stat(path).ok()?.modified()),
        DateFrom::Created => millis(files_gate::stat(path).ok()?.created()),
    };
    (ms > 0).then(|| day(ms)).flatten()
}

fn joined(stem: &str, piece: &str, at: At) -> String {
    match (stem.is_empty(), at) {
        (true, _) => piece.to_owned(),
        (_, At::Before) => format!("{piece} {stem}"),
        (_, At::After) => format!("{stem} {piece}"),
    }
}

fn stepped(
    name: &str,
    folder: bool,
    position: u64,
    steps: &Steps,
    find: Option<&Regex>,
    day: Option<&str>,
) -> String {
    let (stem, ext) = split(name, folder);
    let mut stem = match find {
        Some(find) if steps.pattern => find.replace_all(stem, steps.replace.as_str()).into_owned(),
        Some(find) => find
            .replace_all(stem, NoExpand(&steps.replace))
            .into_owned(),
        None => stem.to_owned(),
    };
    stem = lettered(&stem, steps.letters);
    stem = format!("{}{stem}{}", steps.prefix, steps.suffix);
    if let (Some(date), Some(day)) = (&steps.date, day) {
        stem = joined(&stem, day, date.at);
    }
    if let Some(number) = &steps.number {
        let value = number
            .start
            .saturating_add(number.step.saturating_mul(position));
        let digits = usize::from(number.digits.min(DIGITS_MOST));
        stem = joined(&stem, &format!("{value:0digits$}"), number.at);
    }
    if stem.trim().is_empty() {
        return String::new();
    }
    format!("{stem}{ext}")
}

/// Each item with its name now and its new one.
pub(super) fn names(
    paths: &[PathBuf],
    steps: &Steps,
    typed: &[Typed],
) -> Result<Vec<(PathBuf, String, String)>, String> {
    let find = finder(steps)?;
    let typed: HashMap<&Path, &str> = typed
        .iter()
        .map(|each| (Path::new(&each.path), each.name.as_str()))
        .collect();
    Ok(paths
        .iter()
        .enumerate()
        .map(|(position, path)| {
            let from = display_name(path);
            let to = match typed.get(path.as_path()) {
                Some(name) => (*name).to_owned(),
                None => {
                    let day = steps.date.as_ref().and_then(|date| day_of(path, date.from));
                    stepped(
                        &from,
                        files_gate::is_dir(path),
                        position as u64,
                        steps,
                        find.as_ref(),
                        day.as_deref(),
                    )
                }
            };
            (path.clone(), from, to)
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(name: &str, position: u64, steps: &Steps) -> String {
        let find = finder(steps).unwrap();
        stepped(
            name,
            false,
            position,
            steps,
            find.as_ref(),
            Some("2024-05-01"),
        )
    }

    fn steps() -> Steps {
        Steps::default()
    }

    #[test]
    fn text_is_found_with_or_without_its_case_and_patterns_can_move_parts() {
        let plain = Steps {
            find: "img".into(),
            replace: "Trip $1".into(),
            ..steps()
        };
        assert_eq!(named("IMG_4.jpg", 0, &plain), "Trip $1_4.jpg");
        let exact = Steps {
            case: true,
            ..plain.clone()
        };
        assert_eq!(named("IMG_4.jpg", 0, &exact), "IMG_4.jpg");
        let dots = Steps {
            find: ".".into(),
            replace: "-".into(),
            ..steps()
        };
        assert_eq!(named("a.b.txt", 0, &dots), "a-b.txt");
        let swapped = Steps {
            find: r"(\d+)-(\w+)".into(),
            replace: "${2} ${1}".into(),
            pattern: true,
            ..steps()
        };
        assert_eq!(named("12-May.txt", 0, &swapped), "May 12.txt");
    }

    #[test]
    fn a_pattern_that_cannot_be_used_says_so() {
        let bad = Steps {
            find: "(".into(),
            pattern: true,
            ..steps()
        };
        assert!(finder(&bad).unwrap_err().starts_with("That pattern isn't"));
        let huge = Steps {
            find: "(\\w{900}){900}".into(),
            pattern: true,
            ..steps()
        };
        assert_eq!(finder(&huge).unwrap_err(), "That pattern is too big.");
    }

    #[test]
    fn letters_change_case_and_the_extension_stays() {
        let with = |letters| Steps { letters, ..steps() };
        let name = "my BIG trip-to rome.JPG";
        assert_eq!(
            named(name, 0, &with(Letters::Lower)),
            "my big trip-to rome.JPG"
        );
        assert_eq!(
            named(name, 0, &with(Letters::Upper)),
            "MY BIG TRIP-TO ROME.JPG"
        );
        assert_eq!(
            named(name, 0, &with(Letters::Title)),
            "My Big Trip-To Rome.JPG"
        );
        assert_eq!(
            named(name, 0, &with(Letters::Sentence)),
            "My big trip-to rome.JPG"
        );
    }

    #[test]
    fn numbers_dates_and_text_go_where_they_are_asked_to() {
        let all = Steps {
            prefix: "a".into(),
            suffix: "z".into(),
            date: Some(Dating {
                from: DateFrom::Modified,
                at: At::Before,
            }),
            number: Some(Numbering {
                start: 5,
                step: 10,
                digits: 3,
                at: At::After,
            }),
            ..steps()
        };
        assert_eq!(named("m.txt", 0, &all), "2024-05-01 amz 005.txt");
        assert_eq!(named("m.txt", 2, &all), "2024-05-01 amz 025.txt");
        let only = Steps {
            find: "m".into(),
            number: all.number.clone(),
            ..steps()
        };
        assert_eq!(named("m.txt", 0, &only), "005.txt");
        let last = Steps {
            number: Some(Numbering {
                start: u64::MAX,
                step: u64::MAX,
                digits: u8::MAX,
                at: At::Before,
            }),
            ..steps()
        };
        assert_eq!(named("m", u64::MAX, &last), format!("{} m", u64::MAX));
    }

    #[test]
    fn a_name_with_nothing_left_is_no_name() {
        let gone = Steps {
            find: "note".into(),
            ..steps()
        };
        assert_eq!(named("note.txt", 0, &gone), "");
    }

    #[test]
    fn a_typed_name_stands_as_typed() {
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        let (first, second) = (root.join("a.txt"), root.join("b.txt"));
        std::fs::write(&first, "").unwrap();
        std::fs::write(&second, "").unwrap();
        let steps = Steps {
            suffix: "!".into(),
            ..steps()
        };
        let typed = [Typed {
            path: second.display().to_string(),
            name: "Mine.md".into(),
        }];
        let new: Vec<_> = names(&[first, second], &steps, &typed)
            .unwrap()
            .into_iter()
            .map(|(_, _, to)| to)
            .collect();
        assert_eq!(new, ["a!.txt", "Mine.md"]);
    }
}
