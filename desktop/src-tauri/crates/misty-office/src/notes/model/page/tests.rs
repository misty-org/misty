use serde_json::json;
use yrs::{Transact, XmlFragment};

use super::*;

const PLAIN: &dyn Fn(&str) -> Option<String> = &|_| None;

fn said(page: &Page) -> String {
    page.markdown(PLAIN)
}

fn again(page: &Page) -> Page {
    Page::read(&page.file()).unwrap()
}

#[test]
fn a_new_page_says_its_title_once() {
    let page = Page::new("Notes", "# Notes\n\nHello");
    assert_eq!(page.title(), "Notes");
    assert_eq!(said(&page), "Hello");
    assert_eq!(said(&again(&page)), "Hello");
}

#[test]
fn everything_markdown_has_comes_back() {
    let text = "## Next\n\nFirst **step** with [a link](https://misty.example) and `code`\n\n- one\n  - two\n    - three\n- [x] done\n- [ ] open\n\n1. first\n2. second\n\n> said\n\n```rust\nfn main() {}\n```\n\n---\n\n| a | b |\n| --- | --- |\n| 1 | *2* |";
    let page = again(&Page::new("Plan", text));
    let back = said(&page);
    assert!(
        back.starts_with(
            "## Next\n\nFirst **step** with [a link](https://misty.example) and `code`"
        ),
        "{back}"
    );
    for piece in [
        "- one\n  - two\n    - three",
        "- [x] done\n- [ ] open",
        "1. first\n2. second",
        "> said",
        "```rust\nfn main() {}\n```",
        "\n---\n",
        "| a | b |\n| --- | --- |\n| 1 | *2* |",
    ] {
        assert!(back.contains(piece), "{piece} is missing in:\n{back}");
    }
    // Reading what was written and writing it again changes nothing.
    assert_eq!(said(&Page::new("Plan", &back)), back);
}

#[test]
fn a_line_break_stays_and_an_unsafe_link_is_only_its_words() {
    let page = Page::new("", "one\ntwo\\\nthree [x](javascript:alert(1)) <br>four");
    let back = said(&page);
    assert_eq!(back, "one\ntwo\nthree x \nfour");
}

#[test]
fn writing_goes_on_at_the_end() {
    let page = Page::read("").unwrap();
    assert_eq!(said(&page), "");
    page.append("Hello").unwrap();
    page.append("- a\n- b").unwrap();
    assert_eq!(said(&again(&page)), "Hello\n\n- a\n- b");
}

#[test]
fn a_passage_is_replaced_and_the_rest_left_alone() {
    let page = Page::new("Plan", "Send it on Tuesday.\n\n- Keep");
    assert_eq!(page.replace("Tuesday", "Friday", false), Ok(1));
    assert_eq!(said(&page), "Send it on Friday.\n\n- Keep");
    assert_eq!(
        page.replace("Send it on Friday.", "# Done\n\nSent.", false),
        Ok(1)
    );
    assert_eq!(said(&page), "# Done\n\nSent.\n\n- Keep");
    page.rewrite("Only this").unwrap();
    assert_eq!(said(&page), "Only this");
}

#[test]
fn a_passage_keeps_its_look_and_brings_its_own() {
    let page = Page::new("", "It is **ready** now");
    page.replace("ready", "done", false).unwrap();
    assert_eq!(said(&page), "It is **done** now");
    page.replace("now", "*today* and [here](https://misty.example)", false)
        .unwrap();
    assert_eq!(
        said(&page),
        "It is **done** *today* and [here](https://misty.example)"
    );
    page.replace("today", "", false).unwrap();
    assert_eq!(
        said(&page),
        "It is **done**  and [here](https://misty.example)"
    );
}

#[test]
fn a_passage_may_run_over_lines_and_be_quoted_as_markdown() {
    let page = Page::new("", "Line one.\n\nStart here.\n\nLast");
    page.replace("one.\n\nStart", "one, then start", false)
        .unwrap();
    assert_eq!(said(&page), "Line one, then start here.\n\nLast");
    let page = Page::new("", "one of **two** here");
    page.replace("of **two** here", "of three", false).unwrap();
    assert_eq!(said(&page), "one of three");
    let page = Page::new("", "- a\n  - b\n  - c\n- d");
    page.replace("a\n\nb", "x", false).unwrap();
    assert_eq!(said(&page), "- x\n  - c\n- d");
}

#[test]
fn a_block_put_inside_a_line_splits_it() {
    let page = Page::new("", "before HERE after");
    page.replace("HERE", "- a\n- b", false).unwrap();
    assert_eq!(
        said(&page),
        "before\n\n- a\n- b\n\n after".replace("before\n", "before \n")
    );
}

#[test]
fn a_passage_that_isnt_there_or_isnt_clear_is_refused() {
    let page = Page::new("", "one two one");
    assert_eq!(page.replace("three", "x", false), Err(PageError::NotFound));
    assert_eq!(
        page.replace("one", "x", false),
        Err(PageError::Ambiguous(2))
    );
    assert_eq!(page.replace(" ", "x", false), Err(PageError::NoPassage));
    assert_eq!(said(&page), "one two one");
    assert_eq!(page.replace("one", "1", true), Ok(2));
    assert_eq!(said(&page), "1 two 1");
}

#[test]
fn a_table_and_code_take_words() {
    let page = Page::new(
        "",
        "| a | b |\n|---|---|\n| 1 | 2 |\n\n```\nlet x = 1;\n```",
    );
    page.replace("2", "**3**", false).unwrap();
    page.replace("x = 1", "y = 2", false).unwrap();
    let back = said(&page);
    assert!(back.contains("| 1 | **3** |"), "{back}");
    assert!(back.contains("let y = 2;"), "{back}");
}

#[test]
fn rows_of_a_table_are_found_as_they_are_read() {
    let text = "| Tap | Euro |\n|---|---|\n| Brass | 40 |\n| Steel | 30 |";
    let after = |passage: &str, markdown: &str| {
        let page = Page::new("", text);
        page.replace(passage, markdown, false)
            .map(|_| said(&again(&page)))
    };
    let table = |rows: &str| Ok(format!("| Tap | Euro |\n| --- | --- |{rows}"));
    assert_eq!(
        after("| Brass | 40 |", "| Brass | **45** |"),
        table("\n| Brass | **45** |\n| Steel | 30 |")
    );
    assert_eq!(
        after(
            "|Brass|40|\n|Steel|30|",
            "| Steel | 30 |\n| Gold | 900 |\n| Tin | 5 |"
        ),
        table("\n| Steel | 30 |\n| Gold | 900 |\n| Tin | 5 |")
    );
    assert_eq!(after("| Steel | 30 |", ""), table("\n| Brass | 40 |"));
    assert_eq!(
        after(
            "| Tap | Euro |\n|---|---|\n| Brass | 40 |",
            "| Tap | Price |\n|---|---|\n| Brass | 41 |"
        ),
        Ok("| Tap | Price |\n| --- | --- |\n| Brass | 41 |\n| Steel | 30 |".to_owned())
    );
    assert_eq!(after(text, "No taps"), Ok("No taps".to_owned()));
    assert_eq!(after("| Steel | 31 |", "x"), Err(PageError::NotFound));
    assert_eq!(after("| Steel | 30 |", "cheap"), Err(PageError::NotRows));
    assert_eq!(
        after("| Steel | 30 |", "| a | b | c |"),
        Err(PageError::TooWide(2))
    );
}

#[test]
fn letters_of_more_than_one_byte_stay_whole() {
    let page = Page::new("Ünïcode", "Grüße 👋🏽 und **Straße** 東京");
    page.replace("👋🏽", "🎉", false).unwrap();
    page.replace("Straße", "Weg", false).unwrap();
    page.replace("東京", "大阪", false).unwrap();
    assert_eq!(said(&again(&page)), "Grüße 🎉 und **Weg** 大阪");
    assert_eq!(page.title(), "Ünïcode");
}

/// Somebody types in a page while an agent writes in the version it read: both are kept, once.
#[test]
fn a_change_merges_with_what_somebody_typed_meanwhile() {
    let start = Page::new("Plan", "First\n\nSecond\n\nThird").file();
    let (theirs, ours) = (Page::read(&start).unwrap(), Page::read(&start).unwrap());
    theirs.replace("First", "First and more", false).unwrap();
    ours.replace("Third", "Third, finished", false).unwrap();
    ours.append("Fourth").unwrap();
    merge(&theirs.doc, &state(&ours.doc)).unwrap();
    merge(&ours.doc, &state(&theirs.doc)).unwrap();
    merge(&theirs.doc, &state(&ours.doc)).unwrap();
    let both = "First and more\n\nSecond\n\nThird, finished\n\nFourth";
    assert_eq!((said(&theirs).as_str(), said(&ours).as_str()), (both, both));
}

/// Two who open the same empty page at once write the same first change.
#[test]
fn an_empty_page_gets_one_first_line_however_many_open_it() {
    let (one, two) = (Page::read("").unwrap(), Page::read("").unwrap());
    merge(&one.doc, &state(&two.doc)).unwrap();
    assert_eq!(one.rows(), vec![blank()]);
}

/// A page made and written in by the app itself, from `misty/desktop` (see `page_file_format.test.ts`).
#[test]
fn a_page_of_the_app_reads_and_takes_changes() {
    let page = Page::read(include_str!(
        "../../../../tests/notes/model/fixtures/app.page"
    ))
    .unwrap();
    assert_eq!(page.title(), "Launch");
    let back = said(&page);
    assert!(
        back.starts_with("## Goals\n\nShip **on time** 🚀"),
        "{back}"
    );
    assert!(
        back.contains("- One\n  - Two, *deeper*\n    - Three\n- Four"),
        "{back}"
    );
    page.replace("on time", "early", false).unwrap();
    assert!(said(&page).starts_with("## Goals\n\nShip **early** 🚀"));
}

/// The page the app's own test reads. `MISTY_CANVAS_UPDATE_FIXTURES=1` writes it anew.
#[test]
fn the_page_the_app_reads_is_what_is_made_here() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/notes/model/fixtures/host.page"
    );
    let made = Page::new(
        "Launch",
        include_str!("../../../../tests/notes/model/fixtures/page.md"),
    );
    made.append("- [x] Ask Ada\n- [ ] Ask Grace").unwrap();
    if std::env::var_os("MISTY_CANVAS_UPDATE_FIXTURES").is_some() {
        std::fs::write(path, made.file()).unwrap();
    }
    let kept = Page::read(&std::fs::read_to_string(path).unwrap()).unwrap();
    assert_eq!(kept.title(), "Launch");
    assert_eq!(kept.rows(), made.rows());
}

/// The empty page the app starts and the one made here are the same change.
#[test]
fn the_apps_empty_page_is_ours() {
    let theirs = Page::read(include_str!(
        "../../../../tests/notes/model/fixtures/app-empty.page"
    ))
    .unwrap();
    assert_eq!(state(&theirs.doc), blank_state());
    merge(&theirs.doc, &blank_state()).unwrap();
    assert_eq!(theirs.rows(), vec![blank()]);
}

#[test]
fn a_canvas_from_before_pages_can_be_read_but_not_written() {
    let old = crate::notes::model::new_doc();
    crate::notes::model::import::apply_markdown(&old, "# Old\n\nWords");
    let file =
        json!({ "format": "misty-canvas", "version": 1, "state": STANDARD.encode(state(&old)) });
    let page = Page::read(&file.to_string()).unwrap();
    assert_eq!(said(&page), "# Old\n\nWords");
    assert_eq!(page.append("More"), Err(PageError::Older));
    let rows = page.doc.get_or_insert_xml_fragment(PAGE);
    assert_eq!(rows.len(&page.doc.transact()), 0);
}

#[test]
fn what_isnt_a_page_is_refused() {
    for file in ["# Markdown", "{\"format\":\"other\"}", "[]"] {
        assert_eq!(Page::read(file).err(), Some(PageError::NotAPage), "{file}");
    }
    let broken = json!({ "format": "misty-page", "version": 1, "state": "AAECAw" });
    assert_eq!(
        Page::read(&broken.to_string()).err(),
        Some(PageError::Damaged)
    );
}
