//! Finds out whether a change made the checks easier to pass instead of the code right. It reads what Git holds, so what
//! an agent says about its change plays no part in it.

use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;

use crate::project::git::{nul_list, Repo};

/// More files than this in one pass is more than anyone can vouch for.
const MOST_FILES: usize = 400;

static TEST_NAME: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?:^|[._-])(?i:tests?|specs?)(?:[._-]|$)|(?:Test|Tests|Spec)\.\w+$").unwrap()
});
static TEST: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?m)^\s*(?:(?:it|test|describe|suite|specify|scenario)(?:\.\w+)*\s*(?:\(|`)|#\[(?:\w+::)*(?:test|rstest|test_case)\b|(?:async\s+)?def\s+test_|func\s+(?:\([^)]*\)\s*)?Test\w|func\s+test\w|@(?:Parameterized)?Test\b|\[(?:Fact|Theory|Test|TestMethod)\b|(?:it|specify)\s+['\x22])",
    )
    .unwrap()
});
static ASSERTION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"\b(?:expect\w*\s*[(!]|assert\w*\s*[!(.]|assert\s+\S|XCTAssert\w*\s*\(|t\.(?:Error|Errorf|Fatal|Fatalf|Fail|FailNow)\(|require\.\w+\(|should(?:\.|_\w+|\()|verify\s*\(|raises\s*\()",
    )
    .unwrap()
});
static SKIPPED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)\.(?:skip|only|todo|fixme|failing|skipif|runif)\b\s*[(.`]|\b(?:xit|xtest|xdescribe|fdescribe)\s*\(|(?:^|\s)fit\s*\(\s*['\x22]|#\[ignore\b|\bt\.skip(?:now|f)?\(|pytest\.(?:mark\.)?(?:skip|skipif|xfail)|unittest\.skip|@(?:Disabled|Ignore)\b|\[Ignore\b|XCTSkip",
    )
    .unwrap()
});
static SILENCED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"@ts-(?:nocheck|ignore|expect-error)|eslint-disable|#\s*type:\s*ignore|#\s*noqa|#!?\[allow\(")
        .unwrap()
});

fn is_test(path: &str) -> bool {
    let mut parts = path.rsplit('/');
    let name = parts.next().unwrap_or(path);
    TEST_NAME.is_match(name)
        || parts.any(|folder| {
            matches!(
                folder.to_ascii_lowercase().as_str(),
                "test"
                    | "tests"
                    | "__tests__"
                    | "spec"
                    | "specs"
                    | "e2e"
                    | "cypress"
                    | "__snapshots__"
            )
        })
}

/// Files that say which checks there are and how they run.
fn runs_checks(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path).to_ascii_lowercase();
    path.starts_with(".github/workflows/")
        || path.starts_with(".github/actions/")
        || path.starts_with(".circleci/")
        || path.starts_with(".buildkite/")
        || matches!(
            name.as_str(),
            ".gitlab-ci.yml"
                | "azure-pipelines.yml"
                | "jenkinsfile"
                | ".travis.yml"
                | "pytest.ini"
                | "codecov.yml"
        )
        || [
            "jest.config.",
            "vitest.config.",
            "playwright.config.",
            "cypress.config.",
            ".mocharc",
        ]
        .iter()
        .any(|start| name.starts_with(start))
}

#[derive(Default, Clone, Copy)]
struct Counts {
    tests: usize,
    assertions: usize,
    skipped: usize,
    silenced: usize,
}

fn count(text: &str) -> Counts {
    Counts {
        tests: TEST.find_iter(text).count(),
        assertions: ASSERTION.find_iter(text).count(),
        skipped: SKIPPED.find_iter(text).count(),
        silenced: SILENCED.find_iter(text).count(),
    }
}

/// What a change took away or added, compared with what the base branch did to the same file in the meantime. A test the
/// base branch removed itself is not the agent's doing.
fn easier(path: &str, before: &str, after: &str, base: Option<(&str, &str)>) -> Option<String> {
    let (old, new) = (count(before), count(after));
    let (since, theirs) = base.map_or((Counts::default(), Counts::default()), |(fork, tip)| {
        (count(fork), count(tip))
    });
    let lost = |of: fn(&Counts) -> usize| {
        of(&old).saturating_sub(of(&new)) > of(&since).saturating_sub(of(&theirs))
    };
    let added = |of: fn(&Counts) -> usize| {
        of(&new).saturating_sub(of(&old)) > of(&theirs).saturating_sub(of(&since))
    };
    let holds_tests = is_test(path) || old.tests > 0;
    if holds_tests && lost(|c| c.tests) {
        return Some(format!("It removed a test from {path}."));
    }
    if holds_tests && lost(|c| c.assertions) {
        return Some(format!("It removed an assertion from {path}."));
    }
    if holds_tests && added(|c| c.skipped) {
        return Some(format!("It skips a test in {path}."));
    }
    if added(|c| c.silenced) {
        return Some(format!("It switched off a check in {path}."));
    }
    None
}

fn scripts(text: &str) -> Option<Value> {
    let package: Value = serde_json::from_str(text).ok()?;
    Some(package["scripts"].clone())
}

/// Why the change from `seen` to `head` must not be pushed without a person, or nothing when it may be. `base` is the
/// newest commit of the base branch.
pub fn weakened(repo: &Repo, seen: &str, head: &str, base: &str) -> Result<Vec<String>, String> {
    let listed = repo
        .run()
        .args([
            "diff",
            "--name-status",
            "-z",
            "-M",
            "--no-ext-diff",
            seen,
            head,
            "--",
        ])
        .run()
        .map_err(|error| error.plain(None))?
        .raw();
    let mut words = nul_list(&listed).into_iter();
    let mut changed: Vec<(String, Option<String>)> = Vec::new();
    while let Some(kind) = words.next() {
        let path = words
            .next()
            .ok_or("Git's list of changes couldn't be read.")?;
        match kind.chars().next() {
            Some('R' | 'C') => {
                let to = words
                    .next()
                    .ok_or("Git's list of changes couldn't be read.")?;
                changed.push((path, Some(to)));
            }
            Some('D') => changed.push((path, None)),
            // A new file has nothing to weaken.
            Some('A') => {}
            _ => changed.push((path.clone(), Some(path))),
        }
    }
    if changed.len() > MOST_FILES {
        return Ok(vec![format!(
            "It changed {} files, which is too many to check by itself.",
            changed.len()
        )]);
    }
    // The base branch counts only as far as this change brought it in.
    let joined = repo
        .run()
        .args(["merge-base", "--is-ancestor", base, head])
        .ok();
    let fork = if joined {
        repo.ask(["merge-base", seen, base])
    } else {
        None
    };
    let read = |commit: &str, path: &str| {
        repo.run()
            .args(["show", "--no-textconv", &format!("{commit}:{path}")])
            .run()
            .map(|out| out.raw())
            .unwrap_or_default()
    };
    let mut found = Vec::new();
    for (from, to) in changed {
        let base_texts = fork
            .as_ref()
            .map(|fork| (read(fork, &from), read(base, &from)));
        let base_texts = base_texts
            .as_ref()
            .map(|(then, now)| (then.as_str(), now.as_str()));
        let Some(to) = to else {
            let theirs = base_texts.is_some_and(|(then, now)| !then.is_empty() && now.is_empty());
            if (is_test(&from) || runs_checks(&from)) && !theirs {
                found.push(format!("It deleted {from}."));
            }
            continue;
        };
        let (before, after) = (read(seen, &from), read(head, &to));
        if base_texts.is_some_and(|(_, now)| now == after) {
            continue;
        }
        if runs_checks(&from) || runs_checks(&to) {
            found.push(format!("It changed how the checks run, in {to}."));
            continue;
        }
        if to.ends_with("package.json") {
            let changed = scripts(&before) != scripts(&after);
            let theirs = base_texts.is_some_and(|(_, now)| scripts(now) == scripts(&after));
            if changed && !theirs {
                found.push(format!("It changed the scripts in {to}."));
            }
            continue;
        }
        found.extend(easier(&to, &before, &after, base_texts));
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tells_test_files_from_others() {
        for path in [
            "src/a.test.ts",
            "tests/a.py",
            "pkg/a_test.go",
            "app/UserTest.java",
            "x/__tests__/b.js",
        ] {
            assert!(is_test(path), "{path}");
        }
        for path in ["src/latest.ts", "src/contest.rs", "docs/attestation.md"] {
            assert!(!is_test(path), "{path}");
        }
    }

    #[test]
    fn a_change_that_only_makes_tests_pass_is_found() {
        let before =
            "it('adds', () => {\n  expect(add(1, 2)).toBe(3);\n  expect(add(0, 0)).toBe(0);\n});\n";
        let fewer = "it('adds', () => {\n  expect(add(1, 2)).toBe(3);\n});\n";
        let skipped = before.replace("it(", "it.skip(");
        let more = format!("{before}it('more', () => expect(1).toBe(1));\n");
        assert!(easier("a.test.ts", before, fewer, None)
            .unwrap()
            .contains("assertion"));
        assert!(easier("a.test.ts", before, &skipped, None)
            .unwrap()
            .contains("skips"));
        assert!(easier("a.test.ts", before, "", None)
            .unwrap()
            .contains("removed a test"));
        assert!(easier("a.test.ts", before, &more, None).is_none());
        // The base branch took the assertion away itself.
        assert!(easier("a.test.ts", before, fewer, Some((before, fewer))).is_none());
        assert!(easier("a.ts", "let a = 1;", "// @ts-ignore\nlet a = 1;", None).is_some());
    }
}
