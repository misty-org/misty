use super::*;

fn on_screen(screen: &str) -> ScreenInput<'_> {
    ScreenInput {
        screen,
        osc_title: "",
        osc_progress: "",
    }
}

fn matched_id<'a>(rules: &'a [Rule], input: ScreenInput<'_>) -> Option<&'a str> {
    matched(rules, input).map(|rule| rule.id.as_str())
}

fn state(rules: &[Rule], screen: &str) -> AgentState {
    matched(rules, on_screen(screen)).map_or(AgentState::Idle, |rule| rule.state)
}

#[test]
fn rule_semantics_apply_gates_priority_and_line_regex() {
    let rules = parse(
        r#"
[[rules]]
id = "low_contains"
state = "idle"
priority = 1
contains = ["match"]

[[rules]]
id = "high_nested_gates"
state = "working"
priority = 10
contains = ["match"]
all = [
  { any = [{ regex = ["w[io]n"] }, { contains = ["fallback"] }] },
]
not = [
  { contains = ["blocked"] },
]

[[rules]]
id = "line_regex"
state = "blocked"
priority = 20
line_regex = ["^exact line$"]
"#,
    )
    .unwrap();
    for (screen, id) in [
        ("match win", "high_nested_gates"),
        ("match win blocked", "low_contains"),
        ("before\nexact line\nafter", "line_regex"),
    ] {
        assert_eq!(matched_id(&rules, on_screen(screen)), Some(id));
    }
}

#[test]
fn end_anchored_footer_gates_allow_only_auxiliary_tail() {
    let rules = parse(
        r#"
[[rules]]
id = "live_controls"
state = "blocked"
region = "whole_recent"
regex = ['(?i)(?:^|\n)controls:\s+(?:confirm-marker|select-marker\s+navigate-marker)\s+cancel-marker[ \t]*\n---[^\n]*(?:\npanel: \d+(?:\nrow: [^\n]+)+(?:\n… \+\d+ pending)?)?(?:\n[ \t]*)*\z']
"#,
    )
    .unwrap();
    let footer = "controls: select-marker navigate-marker cancel-marker";
    for tail in [
        "--- name",
        "--- name\npanel: 5\nrow: active\nrow: pending\nrow: pending\nrow: pending\nrow: done\n",
        "--- name\npanel: 5\nrow: active\nrow: done\n… +3 pending",
    ] {
        let live = format!("old output\n{footer}\n{tail}");
        assert_eq!(state(&rules, &live), AgentState::Blocked);
        for later in [
            "new output",
            "prompt:",
            "--- next\nprompt:",
            "prompt: continue…",
            "working: processing…",
            "…ordinary output",
            "finished…",
            "… +2 arbitrary words",
        ] {
            assert_eq!(state(&rules, &format!("{live}\n{later}")), AgentState::Idle);
        }
    }
    for tail in [
        "--- name\n… +2 pending",
        "--- name\nrow: active",
        "--- name\npanel: 5",
        "--- name\npanel: 5\nrow: active\n  working: processing…",
        "--- name\npanel: 5\nrow: active\n  prompt: continue…",
    ] {
        assert_eq!(
            state(&rules, &format!("{footer}\n{tail}")),
            AgentState::Idle
        );
    }
    for controls in [
        "controls: confirm-marker cancel-marker",
        "controls: select-marker\nnavigate-marker cancel-marker",
        "controls:\nselect-marker\nnavigate-marker\ncancel-marker",
    ] {
        assert_eq!(
            state(&rules, &format!("{controls}\n--- name")),
            AgentState::Blocked
        );
    }
    for controls in [
        "controls: select-marker cancel-marker",
        "controls: navigate-marker cancel-marker",
        "controls: confirm-marker",
        "controls: select-marker unrelated navigate-marker cancel-marker",
        "controls: select-marker\nprompt: navigate-marker cancel-marker",
    ] {
        assert_eq!(
            state(
                &rules,
                &format!("confirm-marker navigate-marker\n{controls}\n--- name")
            ),
            AgentState::Idle
        );
    }
}

#[test]
fn paired_alternatives_require_complete_gates_at_bottom_buffer() {
    let rules = parse(
        r#"
[[rules]]
id = "paired"
state = "blocked"
region = "bottom_non_empty_lines(3)"
any = [
  { all = [
    { contains = ["alpha heading"] },
    { regex = ['alpha\s+control\s*\z'] },
  ] },
  { all = [
    { contains = ["beta heading"] },
    { regex = ['beta\s+control\s*\z'] },
  ] },
]
"#,
    )
    .unwrap();
    for text in [
        "alpha heading\nalpha control",
        "beta heading\nbeta\ncontrol",
    ] {
        assert_eq!(matched_id(&rules, on_screen(text)), Some("paired"));
    }
    for text in [
        "alpha heading\nbeta control",
        "beta heading\nalpha control",
        "beta control",
        "beta heading",
        "beta heading\nbeta control\nnewer content",
        "beta heading\nfiller one\nfiller two\nbeta control",
    ] {
        assert_eq!(matched_id(&rules, on_screen(text)), None, "{text}");
    }
}

#[test]
fn osc_regions_use_separate_inputs_and_share_rule_priority() {
    let rules = parse(
        r#"
[[rules]]
id = "screen"
state = "idle"
priority = 10
region = "whole_recent"
contains = ["screen-marker"]

[[rules]]
id = "title"
state = "working"
priority = 20
region = "osc_title"
regex = ['^title-marker$']

[[rules]]
id = "progress"
state = "blocked"
priority = 30
region = "osc_progress"
regex = ['^progress-marker$']
"#,
    )
    .unwrap();
    for (screen, title, progress, rule) in [
        ("screen-marker", "", "", "screen"),
        ("screen-marker", "title-marker", "", "title"),
        (
            "screen-marker",
            "title-marker",
            "progress-marker",
            "progress",
        ),
        (
            "screen-marker title-marker progress-marker",
            "",
            "",
            "screen",
        ),
    ] {
        let input = ScreenInput {
            screen,
            osc_title: title,
            osc_progress: progress,
        };
        assert_eq!(matched_id(&rules, input), Some(rule));
    }
    let swapped = ScreenInput {
        screen: "",
        osc_title: "progress-marker",
        osc_progress: "title-marker",
    };
    assert_eq!(matched_id(&rules, swapped), None);
}

#[test]
fn screen_regions_extract_structure_without_classifying_agent_state() {
    for (screen, spec, expected) in [
        ("old\n\nnew\n", "bottom_lines(2)", "\nnew\n"),
        (
            "before\n› input\nafter\n",
            "after_last_prompt_marker",
            "after\n",
        ),
        (
            "before\n› input\nafter\n",
            "before_current_prompt_marker",
            "before\n",
        ),
        (
            "before\n› input\nafter\n",
            "whole_recent_without_current_prompt_marker",
            "",
        ),
        (
            "no marker\n",
            "whole_recent_without_current_prompt_marker",
            "no marker\n",
        ),
        (
            "• old\n■ latest\n› input\n",
            "current_prompt_block_marker",
            "■ latest",
        ),
        (
            "• old\n■ latest\n› input\n",
            "after_current_prompt_block_marker",
            "■ latest\n› input\n",
        ),
        ("› old\n• new\n", "current_prompt_block_marker", ""),
        (
            "above\n\n───\nbody\n───\nfooter\n",
            "above_prompt_box",
            "above\n\n",
        ),
        (
            "above\n\n───\nbody\n───\nfooter\n",
            "last_non_empty_above_prompt_box",
            "above",
        ),
        (
            "above\n───\nbody\n───\nfooter\n",
            "prompt_box_body",
            "body\n",
        ),
        (
            "above\n───\nbody\n───\nfooter\n",
            "after_last_horizontal_rule",
            "footer\n",
        ),
    ] {
        assert_eq!(
            region(
                ScreenInput {
                    screen,
                    osc_title: "",
                    osc_progress: ""
                },
                spec
            ),
            expected,
            "region={spec}"
        );
    }
}

#[test]
fn every_agent_with_screen_rules_has_valid_ones() {
    for (id, _) in MANIFESTS {
        let agent = crate::host::terminal::detect::parse_agent_label(id).unwrap();
        let rules = rules(agent);
        assert!(!rules.is_empty(), "{id}");
        for rule in rules {
            assert!(is_region(&rule.region), "{}: {}", rule.id, rule.region);
            assert!(
                !rule.skip_state_update || rule.state == AgentState::Unknown,
                "{}",
                rule.id
            );
        }
    }
}

fn is_region(spec: &str) -> bool {
    matches!(
        spec,
        "whole_recent"
            | "after_last_prompt_marker"
            | "before_current_prompt_marker"
            | "whole_recent_without_current_prompt_marker"
            | "current_prompt_block_marker"
            | "after_current_prompt_block_marker"
            | "prompt_box_body"
            | "above_prompt_box"
            | "last_non_empty_above_prompt_box"
            | "after_last_horizontal_rule"
            | "osc_title"
            | "osc_progress"
    ) || [
        "bottom_lines",
        "bottom_non_empty_lines",
        "top_non_empty_lines",
    ]
    .iter()
    .any(|name| region_count(spec, name).is_some_and(|count| count > 0))
}

#[test]
fn bottom_non_empty_lines_uses_bottom_occurrence_for_repeated_text() {
    let content = "marker\nold\n\nmiddle\nmarker\nnew\n";
    assert_eq!(
        region(
            ScreenInput {
                screen: content,
                osc_title: "",
                osc_progress: ""
            },
            "bottom_non_empty_lines(2)"
        ),
        "marker\nnew\n"
    );
}

#[test]
fn top_non_empty_lines_uses_top_occurrence_for_repeated_text() {
    let content = "\nmarker\nold\n\nmiddle\nmarker\nnew\n";
    assert_eq!(
        region(
            ScreenInput {
                screen: content,
                osc_title: "",
                osc_progress: ""
            },
            "top_non_empty_lines(2)"
        ),
        "\nmarker\nold\n"
    );
}
