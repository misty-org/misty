//! What comes next for a pull request that was just read. Every limit on what Misty does by itself is here and in
//! `misty_core::project::forge::branch`, never in what an agent is told.

use misty_core::project::forge::watch::{ChecksState, Pull, PullState};

use super::blockers::{failing_names, is_ready, waits_for, Blocker};
use super::store::{MergeStage, Row, Seen, Stage, NEVER};

/// Passes without a person in between.
pub(super) const MOST_PASSES: u32 = 10;
/// How long a commit without checks may only be one whose checks haven't started.
const CHECKS_START: i64 = 120;
const MOST_MERGE_TRIES: u32 = 3;

#[derive(Debug)]
pub(super) enum Next {
    Nothing,
    Fix(Vec<Blocker>),
    Merge,
    Enqueue,
}

pub(super) fn stop(row: &mut Row, why: impl Into<String>, until_a_new_commit: bool) {
    row.stage = Stage::Stopped;
    row.why = why.into();
    row.stopped_at = match (&row.seen, until_a_new_commit) {
        (Some(seen), true) => seen.head_sha.clone(),
        _ => String::new(),
    };
}

pub(super) fn stop_merging(row: &mut Row, why: impl Into<String>) {
    row.merge_stage = MergeStage::Stopped;
    row.merge_why = why.into();
}

/// The owner turned auto-fix on, or asked for it again.
pub(super) fn begin_fixing(row: &mut Row) {
    row.auto_fix = true;
    row.stage = if row.pass.is_some() {
        Stage::Working
    } else {
        Stage::Watching
    };
    row.why.clear();
    row.stopped_at.clear();
    row.passes = 0;
    row.tried.clear();
    row.handled.clear();
}

pub(super) fn begin_merging(row: &mut Row) {
    row.auto_merge = true;
    row.merge_stage = MergeStage::Waiting;
    row.merge_why.clear();
    row.merge_tries = 0;
    row.queued = 0;
    if let Some(seen) = &row.seen {
        row.queue_seen = seen.left_queue.clone();
    }
}

pub(super) fn remember(row: &mut Row, pull: &Pull, now: i64) {
    let newer = row
        .seen
        .as_ref()
        .is_none_or(|seen| seen.head_sha != pull.head_sha);
    if newer {
        row.head_since = now;
        row.merge_tries = 0;
    }
    row.had_checks |= !pull.checks.is_empty();
    row.problem.clear();
    row.misses = 0;
    if row.seen.is_none() {
        if let Some((id, _)) = &pull.left_queue {
            row.queue_seen = id.clone();
        }
    }
    row.seen = Some(Seen {
        url: pull.url.clone(),
        title: pull.title.clone(),
        head: pull.head.clone(),
        head_sha: pull.head_sha.clone(),
        base: pull.base.clone(),
        default_branch: pull.default_branch.clone(),
        state: pull.state,
        checks: pull.checks_state,
        conflicts: pull.conflicts == Some(true),
        open_comments: pull.threads.len(),
        ready: is_ready(pull),
        failing: failing_names(pull),
        methods: pull.methods.clone(),
        method: pull.method.clone(),
        from_fork: pull.from_fork,
        may_push: pull.may_push,
        left_queue: pull
            .left_queue
            .as_ref()
            .map(|(id, _)| id.clone())
            .unwrap_or_default(),
        waits: waits_for(pull),
        at: now,
    });
}

/// Writes down what was read and answers with what to do now.
pub(super) fn decide(row: &mut Row, pull: &Pull, blockers: Vec<Blocker>, now: i64) -> Next {
    remember(row, pull, now);
    if !pull.is_open() {
        let why = waits_for(pull);
        if row.auto_fix {
            row.stage = Stage::Finished;
            row.why = why.clone();
        }
        if row.auto_merge {
            row.merge_stage = if pull.state == PullState::Merged {
                MergeStage::Merged
            } else {
                MergeStage::Stopped
            };
            row.merge_why = why;
        }
        row.auto_fix = false;
        row.auto_merge = false;
        row.next_look = if row.pass.is_some() { now + 60 } else { NEVER };
        return Next::Nothing;
    }
    let fix = fix(row, pull, blockers);
    let next = match fix {
        Some(blockers) => Next::Fix(blockers),
        None => merge(row, pull, now),
    };
    row.next_look = now + pause(row, pull);
    next
}

fn pause(row: &Row, pull: &Pull) -> i64 {
    if row.pass.is_some() {
        return 60;
    }
    let fixing = row.auto_fix && row.stage != Stage::Stopped;
    let merging = matches!(row.merge_stage, MergeStage::Waiting | MergeStage::Queued);
    if !fixing && !merging {
        return 600;
    }
    if pull.checks_running() || row.merge_stage == MergeStage::Queued {
        45
    } else if row.stage == Stage::Finished {
        180
    } else {
        90
    }
}

fn fix(row: &mut Row, pull: &Pull, blockers: Vec<Blocker>) -> Option<Vec<Blocker>> {
    if !row.auto_fix || row.pass.is_some() {
        return None;
    }
    if row.stage == Stage::Stopped {
        // A new commit after a stop is someone else's: Misty pushes nothing while it is stopped.
        if row.stopped_at.is_empty() || row.stopped_at == pull.head_sha {
            return None;
        }
        begin_fixing(row);
    }
    if pull.from_fork {
        stop(
            row,
            "Its branch is in someone's fork, where Misty never pushes.",
            false,
        );
        return None;
    }
    if !pull.may_push {
        stop(
            row,
            "Your GitHub sign-in may not push to this repository.",
            false,
        );
        return None;
    }
    let settled = !pull.checks_running() && pull.checks_state != ChecksState::Unreadable;
    let ids: Vec<&str> = blockers.iter().map(|blocker| blocker.id.as_str()).collect();
    if !row.tried.is_empty() && settled {
        if row.tried.iter().all(|id| ids.contains(&id.as_str())) {
            let what = if pull.failing().next().is_some() {
                format!("{} still fails", failing_names(pull).join(", "))
            } else {
                waits_for(pull).trim_end_matches('.').to_owned()
            };
            stop(row, format!("The last pass didn't help: {what}."), true);
            return None;
        }
        row.tried.clear();
    }
    let open: Vec<Blocker> = blockers
        .into_iter()
        // A check can still pass, or fail for another reason, until all of them have ended.
        .filter(|blocker| settled || !blocker.is_check())
        .filter(|blocker| !row.handled.contains(&blocker.id))
        .collect();
    if open.is_empty() {
        let green = matches!(pull.checks_state, ChecksState::Passing | ChecksState::None)
            && pull.conflicts == Some(false);
        (row.stage, row.why) = if green && pull.threads.is_empty() {
            (Stage::Finished, "Nothing is left to fix.".to_owned())
        } else if green {
            let left = match pull.threads.len() {
                1 => "One comment is".to_owned(),
                count => format!("{count} comments are"),
            };
            (Stage::Finished, format!("{left} left for you."))
        } else if pull.checks_state == ChecksState::Unreadable {
            (
                Stage::Watching,
                "The checks couldn't be read, so they don't count as passed.".to_owned(),
            )
        } else if pull.checks_running() {
            (Stage::Watching, "Waits for the checks to end.".to_owned())
        } else {
            (
                Stage::Watching,
                "Waits for GitHub to look at the newest commit.".to_owned(),
            )
        };
        return None;
    }
    if row.passes >= MOST_PASSES {
        stop(
            row,
            format!("{MOST_PASSES} passes went by without you. Write in the chat or turn auto-fix on again to go on."),
            true,
        );
        return None;
    }
    row.stage = Stage::Watching;
    row.why.clear();
    Some(open)
}

fn merge(row: &mut Row, pull: &Pull, now: i64) -> Next {
    if !row.auto_merge || row.merge_stage == MergeStage::Stopped {
        return Next::Nothing;
    }
    if pull.in_queue {
        row.merge_stage = MergeStage::Queued;
        row.merge_why = "In the merge queue.".into();
        return Next::Nothing;
    }
    if let Some((id, reason)) = pull
        .left_queue
        .as_ref()
        .filter(|(id, _)| *id != row.queue_seen)
    {
        row.queue_seen = id.clone();
        // The first time and one more. After that a person looks at why it keeps falling out.
        if row.queued >= 2 {
            let reason: String = reason
                .trim()
                .trim_end_matches('.')
                .chars()
                .take(200)
                .collect();
            let why = if reason.is_empty() {
                "It was taken out of the merge queue twice.".to_owned()
            } else {
                format!("It was taken out of the merge queue twice: {reason}.")
            };
            stop_merging(row, why);
            return Next::Nothing;
        }
    } else if row.merge_stage == MergeStage::Queued {
        // GitHub was asked and hasn't said that it left the queue.
        return Next::Nothing;
    }
    row.merge_stage = MergeStage::Waiting;
    if let Some(why) = holds_merge(row, pull, now) {
        row.merge_why = why;
        return Next::Nothing;
    }
    if row.merge_tries >= MOST_MERGE_TRIES {
        let why = Some(std::mem::take(&mut row.merge_why))
            .filter(|why| !why.is_empty())
            .unwrap_or_else(|| "GitHub refused to merge it.".to_owned());
        stop_merging(row, why);
        return Next::Nothing;
    }
    if pull.has_queue {
        if row.queued >= 2 {
            stop_merging(row, "It was already put back into the merge queue once.");
            return Next::Nothing;
        }
        // Counted before it is asked for, so that a restart in between can't add a try.
        row.queued += 1;
        row.merge_tries += 1;
        Next::Enqueue
    } else {
        row.merge_tries += 1;
        Next::Merge
    }
}

/// The first thing that keeps auto-merge waiting.
fn holds_merge(row: &Row, pull: &Pull, now: i64) -> Option<String> {
    let why = if row.pass.is_some() {
        "Waits for the fix the chat works on."
    } else if row.auto_fix && row.stage == Stage::Stopped {
        "Waits because auto-fix stopped."
    } else if row.auto_fix && row.stage != Stage::Finished {
        "Waits for auto-fix to finish."
    } else if pull.state == PullState::Draft {
        "Waits because it is still a draft."
    } else if pull.conflicts == Some(true) {
        "Waits because it conflicts with its base branch."
    } else if pull.conflicts.is_none() || pull.merge_state == "UNKNOWN" {
        "Waits for GitHub to look at the newest commit."
    } else if pull.checks_state == ChecksState::Unreadable {
        "Waits because its checks couldn't be read."
    } else if pull.checks_state == ChecksState::None
        && (row.had_checks || now - row.head_since < CHECKS_START)
    {
        "Waits for the checks of the newest commit to start."
    } else if !pull.checks_let_it_merge() {
        if pull.checks_state == ChecksState::Failing {
            "Waits because checks fail."
        } else {
            "Waits for the checks to pass."
        }
    } else if !pull.threads.is_empty() {
        "Waits because it has open comments."
    } else if pull.decision == "CHANGES_REQUESTED" {
        "Waits because a reviewer asked for changes."
    } else if pull.decision == "REVIEW_REQUIRED" {
        "Waits for an approving review."
    } else if pull.merge_state == "BEHIND" {
        "Waits because its branch has to be updated first."
    } else if !pull.may_push || (pull.methods.is_empty() && !pull.has_queue) {
        "Waits because your GitHub sign-in may not merge here."
    } else if !pull.has_queue
        && !matches!(
            pull.merge_state.as_str(),
            "CLEAN" | "HAS_HOOKS" | "UNSTABLE"
        )
    {
        "Waits because of this repository's rules on GitHub."
    } else if pull.merge_state == "UNSTABLE"
        && !pull.checks.iter().any(|check| check.required)
        && pull.checks_state != ChecksState::Passing
    {
        "Waits for the checks to pass."
    } else {
        return None;
    };
    Some(why.to_owned())
}

#[cfg(test)]
mod tests {
    use misty_core::project::forge::watch::{Author, Check, Comment, Outcome, Thread};

    use super::super::blockers::find;
    use super::*;

    fn pull(sha: &str, outcome: Outcome) -> Pull {
        let check = Check {
            name: "test".into(),
            outcome,
            required: true,
            url: String::new(),
            job: None,
        };
        Pull {
            id: "PR".into(),
            number: 7,
            url: "https://github.com/a/b/pull/7".into(),
            title: String::new(),
            author: "me".into(),
            state: PullState::Open,
            from_fork: false,
            head: "fix".into(),
            head_sha: sha.into(),
            base: "main".into(),
            default_branch: "main".into(),
            conflicts: Some(false),
            merge_state: "CLEAN".into(),
            decision: String::new(),
            checks: vec![check],
            checks_state: match outcome {
                Outcome::Failed => ChecksState::Failing,
                Outcome::Pending => ChecksState::Pending,
                _ => ChecksState::Passing,
            },
            threads: Vec::new(),
            reviews: Vec::new(),
            has_queue: false,
            in_queue: false,
            left_queue: None,
            methods: vec!["squash".into()],
            method: "squash".into(),
            may_push: true,
            viewer: "me".into(),
        }
    }

    fn step(row: &mut Row, pull: &Pull) -> Next {
        let found = find(pull, |by| by.login == "writer");
        decide(row, pull, found, 1_000)
    }

    fn fixing() -> Row {
        let mut row = Row::default();
        begin_fixing(&mut row);
        row
    }

    #[test]
    fn a_pass_that_helps_nothing_is_the_last() {
        let mut row = fixing();
        assert!(matches!(
            step(&mut row, &pull("a", Outcome::Pending)),
            Next::Nothing
        ));
        assert!(matches!(
            step(&mut row, &pull("a", Outcome::Failed)),
            Next::Fix(_)
        ));
        row.tried = vec!["check:test:0".into()];
        assert!(matches!(
            step(&mut row, &pull("b", Outcome::Pending)),
            Next::Nothing
        ));
        assert_eq!(row.stage, Stage::Watching);
        assert!(matches!(
            step(&mut row, &pull("b", Outcome::Failed)),
            Next::Nothing
        ));
        assert_eq!(row.stage, Stage::Stopped);
        // Someone else's commit starts it again.
        assert!(matches!(
            step(&mut row, &pull("c", Outcome::Failed)),
            Next::Fix(_)
        ));
    }

    #[test]
    fn ten_passes_are_the_most() {
        let mut row = fixing();
        row.passes = MOST_PASSES;
        assert!(matches!(
            step(&mut row, &pull("a", Outcome::Failed)),
            Next::Nothing
        ));
        assert_eq!(row.stage, Stage::Stopped);
    }

    #[test]
    fn only_people_who_may_write_are_heard() {
        let said = |login: &str| Thread {
            id: login.into(),
            path: "a.rs".into(),
            line: Some(1),
            comments: vec![Comment {
                author: Author {
                    login: login.into(),
                    app: false,
                },
                body: "Change this".into(),
            }],
        };
        let mut pull = pull("a", Outcome::Passed);
        pull.threads = vec![said("stranger")];
        assert!(matches!(step(&mut fixing(), &pull), Next::Nothing));
        pull.threads.push(said("writer"));
        assert!(matches!(step(&mut fixing(), &pull), Next::Fix(found) if found.len() == 1));
    }

    #[test]
    fn merging_waits_for_readable_green_checks_and_auto_fix() {
        let mut row = Row::default();
        begin_merging(&mut row);
        let mut hidden = pull("a", Outcome::Passed);
        hidden.checks_state = ChecksState::Unreadable;
        assert!(matches!(step(&mut row, &hidden), Next::Nothing));
        assert!(matches!(
            step(&mut row, &pull("a", Outcome::Failed)),
            Next::Nothing
        ));
        row.auto_fix = true;
        row.stage = Stage::Stopped;
        assert!(matches!(
            step(&mut row, &pull("a", Outcome::Passed)),
            Next::Nothing
        ));
        begin_fixing(&mut row);
        assert!(matches!(
            step(&mut row, &pull("a", Outcome::Passed)),
            Next::Merge
        ));
    }

    #[test]
    fn the_queue_gets_it_back_once() {
        let mut row = Row::default();
        begin_merging(&mut row);
        let mut queue = pull("a", Outcome::Passed);
        queue.has_queue = true;
        assert!(matches!(step(&mut row, &queue), Next::Enqueue));
        queue.left_queue = Some(("one".into(), "failed checks".into()));
        assert!(matches!(step(&mut row, &queue), Next::Enqueue));
        queue.left_queue = Some(("two".into(), "failed checks".into()));
        assert!(matches!(step(&mut row, &queue), Next::Nothing));
        assert_eq!(row.merge_stage, MergeStage::Stopped);
    }
}
