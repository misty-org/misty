use super::*;

const INDEX_TEXT: &str = "# Memory\n\n\
- [Deploy notes](deploy-notes.md) — how staging ships\n\
* [Team preferences](team.md) — tabs, not spaces\n\
- [Broken](../escape.md) — never a topic\n";

#[test]
fn slugs_name_files_after_titles() {
    assert_eq!(slug("Deploy Notes: Staging!"), "deploy-notes-staging");
    assert_eq!(slug("  --Ünïcode  Café--  "), "ünïcode-café");
    assert_eq!(slug("???"), "topic");
    assert_eq!(slug("Memory"), "memory-notes");
    assert_eq!(slug(&"a".repeat(200)).len(), 80);
    assert_eq!(slug(&format!("{} tail", "b".repeat(79))), "b".repeat(79));
}

#[test]
fn index_entries_are_markdown_links_to_topic_files() {
    assert_eq!(
        index_entry("- [Deploy notes](deploy-notes.md) — how staging ships"),
        Some(("Deploy notes".into(), "deploy-notes.md".into()))
    );
    assert_eq!(
        index_entry("   * [ Team ]( team.md )"),
        Some(("Team".into(), "team.md".into()))
    );
    assert_eq!(index_entry("[Deploy](deploy.md)"), None);
    assert_eq!(index_entry("- Deploy (deploy.md)"), None);
    assert_eq!(index_entry("- [Escape](../escape.md)"), None);
    assert_eq!(index_entry("- [Index](MEMORY.md)"), None);
    assert_eq!(index_entry("- [Image](picture.png)"), None);
}

#[test]
fn only_plain_markdown_names_are_topic_files() {
    assert!(good_file("notes.md"));
    assert!(good_file("Notes.MD"));
    assert!(!good_file(""));
    assert!(!good_file(".hidden.md"));
    assert!(!good_file("dir/notes.md"));
    assert!(!good_file("dir\\notes.md"));
    assert!(!good_file("nul\0.md"));
    assert!(!good_file("notes.txt"));
    assert!(!good_file("memory.md"));
    assert!(!good_file(&format!("{}.md", "x".repeat(200))));
}

#[test]
fn a_topic_is_found_by_title_file_or_stem_before_a_new_file_is_named() {
    assert_eq!(
        topic_file("deploy notes", INDEX_TEXT).unwrap(),
        "deploy-notes.md"
    );
    assert_eq!(topic_file("TEAM.md", INDEX_TEXT).unwrap(), "team.md");
    assert_eq!(topic_file("team", INDEX_TEXT).unwrap(), "team.md");
    assert_eq!(
        topic_file("Release checklist", INDEX_TEXT).unwrap(),
        "release-checklist.md"
    );
    assert_eq!(topic_file("ideas.md", "").unwrap(), "ideas.md");
}

#[test]
fn a_topic_name_that_cannot_be_a_topic_is_refused() {
    assert!(topic_file("   ", INDEX_TEXT).is_err());
    assert!(topic_file("memory.md", INDEX_TEXT)
        .unwrap_err()
        .contains("index"));
    assert!(topic_file("../escape.md", INDEX_TEXT).is_err());
    assert!(topic_file("a\\b", INDEX_TEXT).is_err());
}

#[test]
fn a_hook_is_the_first_line_of_prose() {
    assert_eq!(
        hook_of("# Title\n\n---\n\n- Ship from main\n- Tag after"),
        "Ship from main"
    );
    assert_eq!(hook_of("* starred line"), "starred line");
    assert_eq!(hook_of("# Only a heading"), "");
    assert_eq!(hook_of(&"word ".repeat(100)).chars().count(), 149);
}

#[test]
fn one_line_folds_whitespace_and_cuts() {
    assert_eq!(one_line("  a\n\tb   c ", 80), "a b c");
    assert_eq!(one_line("abcdef", 3), "abc");
    assert_eq!(one_line("ab cd", 3), "ab");
}

#[test]
fn index_lines_drop_brackets_and_an_empty_hook() {
    assert_eq!(
        index_line("[Draft] plan", "draft-plan.md", "  the\nplan "),
        "- [Draft plan](draft-plan.md) — the plan"
    );
    assert_eq!(index_line("Plan", "plan.md", " "), "- [Plan](plan.md)");
    let line = index_line("Plan", "plan.md", "hook");
    assert_eq!(index_entry(&line), Some(("Plan".into(), "plan.md".into())));
}

#[test]
fn listed_reads_only_real_entries() {
    assert!(listed(INDEX_TEXT, "team.md"));
    assert!(!listed(INDEX_TEXT, "../escape.md"));
    assert!(!listed(INDEX_TEXT, "missing.md"));
}

#[test]
fn with_line_replaces_a_topic_in_place_or_appends_it() {
    let replaced = with_line(INDEX_TEXT, "team.md", "- [Team](team.md) — spaces now");
    let lines: Vec<&str> = replaced.lines().collect();
    assert_eq!(lines[3], "- [Team](team.md) — spaces now");
    assert_eq!(lines.len(), 5);

    let appended = with_line("# Memory\n\n- [A](a.md)\n\n\n", "b.md", "- [B](b.md)");
    assert_eq!(appended, "# Memory\n\n- [A](a.md)\n- [B](b.md)\n");

    assert_eq!(with_line("", "a.md", "- [A](a.md)"), "- [A](a.md)\n");
}

#[test]
fn without_line_drops_the_topic_and_empties_a_blank_index() {
    let left = without_line(INDEX_TEXT, "deploy-notes.md");
    assert!(!listed(&left, "deploy-notes.md"));
    assert!(listed(&left, "team.md"));
    assert!(left.contains("- [Broken](../escape.md)"));
    assert_eq!(without_line("\n- [A](a.md)\n\n", "a.md"), "");
}

#[test]
fn limits_refuse_an_index_or_topic_too_large() {
    let lines = "- [A](a.md)\n".repeat(MOST_INDEX_LINES);
    assert!(index_fits(&lines).is_ok());
    let over = format!("{lines}- [B](b.md)\n");
    assert!(index_fits(&over).unwrap_err().contains("201 lines"));
    let wide = "x".repeat(MOST_INDEX_BYTES + 1);
    assert!(index_fits(&wide).is_err());

    assert!(topic_fits(&"x".repeat(MOST_TOPIC_BYTES)).is_ok());
    assert!(topic_fits(&"x".repeat(MOST_TOPIC_BYTES + 1))
        .unwrap_err()
        .contains("65 KB"));
}

#[test]
fn capped_keeps_the_index_within_its_line_and_byte_limits() {
    let long = (0..300)
        .map(|n| format!("- [T{n}](t{n}.md)"))
        .collect::<Vec<_>>()
        .join("\n");
    let kept = capped(&long);
    assert_eq!(kept.lines().count(), MOST_INDEX_LINES);
    assert!(kept.ends_with("- [T199](t199.md)"));

    let wide = format!("{}\n{}\n", "a".repeat(20_000), "b".repeat(10_000));
    assert_eq!(capped(&wide), "a".repeat(20_000));
}

#[test]
fn split_reads_front_matter_and_keeps_plain_text_whole() {
    let topic = split("\u{feff}---\r\ntitle: \"Plan\"\r\ntags: [a]\r\n---\r\n\nBody here\n");
    assert_eq!(topic.front, vec!["title: \"Plan\"", "tags: [a]"]);
    assert_eq!(topic.body, "Body here");

    let plain = split("  just text \n");
    assert!(plain.front.is_empty());
    assert_eq!(plain.body, "just text");

    let unclosed = split("---\ntitle: x\nno end");
    assert!(unclosed.front.is_empty());
    assert_eq!(unclosed.body, "---\ntitle: x\nno end");
}

#[test]
fn titles_come_from_front_matter_or_the_file_name() {
    let front = vec!["title: \"Quoted \\\"title\\\"\"".to_string()];
    assert_eq!(title_of(&front, "x.md"), "Quoted \"title\"");
    assert_eq!(title_of(&["name: 'Named'".into()], "x.md"), "Named");
    assert_eq!(
        title_of(&["title:   ".into()], "deploy_notes-v2.md"),
        "deploy notes v2"
    );
    assert_eq!(title_of(&[], "plain.MD"), "plain");
}

#[test]
fn a_written_topic_reads_back_with_its_title_and_body() {
    let text = written(
        "Deploy \"prod\"",
        "2026-11-30T10:00:00Z",
        "Ana, run r1",
        &["ops".into(), "release".into()],
        "\n  Ship from main.\n",
    );
    assert!(text.starts_with("---\ntitle: \"Deploy \\\"prod\\\"\"\n"));
    assert!(text.contains("updated: 2026-11-30T10:00:00Z\nby: \"Ana, run r1\"\n"));
    assert!(text.contains("tags: [\"ops\", \"release\"]\n"));
    let topic = split(&text);
    assert_eq!(title_of(&topic.front, "deploy.md"), "Deploy \"prod\"");
    assert_eq!(topic.body, "Ship from main.");

    let untagged = written("T", "now", "me", &[], "b");
    assert!(!untagged.contains("tags:"));
}

#[test]
fn restamping_replaces_the_stamp_and_keeps_other_front_matter() {
    let old = split(
        "---\ntags: [\"a\"]\nupdated: 2020-01-01\nby: \"Old\"\ntitle: \"Kept\"\n---\n\nOld body\n",
    );
    let next = restamped(&old, "kept.md", "2026-11-30", "New, run r2", "New body");
    assert_eq!(
        next,
        "---\ntags: [\"a\"]\ntitle: \"Kept\"\nupdated: 2026-11-30\nby: \"New, run r2\"\n---\n\nNew body\n"
    );

    let bare = split("Body only");
    let titled = restamped(&bare, "my-notes.md", "now", "me", "Body only");
    let topic = split(&titled);
    assert_eq!(topic.front[0], "title: \"my notes\"");
    assert_eq!(topic.front[1], "updated: now");
    assert_eq!(topic.front[2], "by: \"me\"");
    assert_eq!(topic.body, "Body only");
}
