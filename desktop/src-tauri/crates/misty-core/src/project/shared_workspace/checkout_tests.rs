use super::*;
use crate::project::shared_workspace::test_team::{git, Team};

#[test]
fn getting_the_project_makes_the_shared_branch_and_the_next_person_follows_it() {
    let team = Team::new();
    let ana = team.person("ana");
    assert_eq!(ana.root.file_name().unwrap(), "app");
    assert_eq!(ana.git(&["branch", "--show-current"]), "misty/shared/app");
    assert_eq!(
        team.remote_git(&["rev-parse", "misty/shared/app"]),
        team.remote_git(&["rev-parse", "main"])
    );
    let ben = team.person("ben");
    assert_eq!(
        ben.git(&["rev-parse", "HEAD"]),
        ana.git(&["rev-parse", "HEAD"])
    );
    let here = look(&ben.place, &team.workspace);
    assert_eq!(
        (here.folder.as_ref(), here.problem),
        (Some(&ben.root), None)
    );
    // Getting it again changes nothing.
    assert_eq!(get_from(&ben.place, &team.workspace).unwrap(), ben.root);
}

#[test]
fn a_turn_saves_own_edits_first_then_the_agents_work_and_main_never_moves() {
    let team = Team::new();
    let ana = team.person("ana");
    let main = team.remote_git(&["rev-parse", "main"]);
    ana.write("typed.txt", "by hand\n");
    ana.write("ignored.txt", "stays here\n");
    let root = begin_turn(&ana.place, &team.workspace).unwrap();
    assert_eq!(
        root.canonicalize().unwrap(),
        ana.root.canonicalize().unwrap()
    );
    assert_eq!(
        ana.git(&["log", "-1", "--format=%an|%s"]),
        "ana|Edit typed.txt"
    );
    // Nothing leaves before the agent is done.
    assert_eq!(team.remote_git(&["rev-parse", "misty/shared/app"]), main);

    ana.write("agent.txt", "from the agent\n");
    let message = turn_message("Add a file\nplease", "Ana", "Claude Code", "App");
    let saved = finish_turn(&ana.place, &team.workspace, &message).unwrap();
    assert_eq!(saved.files, 1);
    assert_eq!(
        saved.commit,
        Some(team.remote_git(&["rev-parse", "misty/shared/app"]))
    );
    assert_eq!(
        team.remote_git(&["log", "--format=%s", "main..misty/shared/app"]),
        "Add a file please\nEdit typed.txt"
    );
    assert_eq!(team.remote_git(&["rev-parse", "main"]), main);
    assert!(!team
        .remote_git(&["ls-tree", "-r", "--name-only", "misty/shared/app"])
        .contains("ignored.txt"));
}

#[test]
fn the_next_person_starts_with_everyones_changes() {
    let team = Team::new();
    let (ana, ben) = (team.person("ana"), team.person("ben"));
    begin_turn(&ana.place, &team.workspace).unwrap();
    ana.write("a.txt", "ana\n");
    finish_turn(&ana.place, &team.workspace, "ana's turn").unwrap();
    begin_turn(&ben.place, &team.workspace).unwrap();
    assert_eq!(ben.read("a.txt"), "ana\n");
}

#[test]
fn someone_elses_push_in_between_is_brought_in_and_nothing_is_forced() {
    let team = Team::new();
    let (ana, ben) = (team.person("ana"), team.person("ben"));
    begin_turn(&ana.place, &team.workspace).unwrap();
    // Ben sends what he typed while Ana's agent works.
    ben.write("ben.txt", "typed\n");
    let sent = save_edits(&ben.place, &team.workspace).unwrap();
    assert_eq!(sent.files, 1);
    ana.write("ana.txt", "agent\n");
    let saved = finish_turn(&ana.place, &team.workspace, "ana's turn").unwrap();
    assert_eq!(ana.read("ben.txt"), "typed\n");
    assert_eq!(
        team.remote_git(&["log", "--format=%s", "main..misty/shared/app"]),
        "ana's turn\nEdit ben.txt"
    );
    assert_eq!(saved.commit, Some(ana.git(&["rev-parse", "HEAD"])));
}

#[test]
fn own_commits_go_on_top_of_what_others_pushed_before_the_turn() {
    let team = Team::new();
    let (ana, ben) = (team.person("ana"), team.person("ben"));
    ben.write("ben.txt", "typed\n");
    save_edits(&ben.place, &team.workspace).unwrap();
    ana.write("ana.txt", "typed too\n");
    begin_turn(&ana.place, &team.workspace).unwrap();
    assert_eq!(
        ana.git(&["log", "-2", "--format=%s"]),
        "Edit ana.txt\nEdit ben.txt"
    );
}

#[test]
fn the_same_lines_stop_the_turn_and_leave_the_files_alone() {
    let team = Team::new();
    let (ana, ben) = (team.person("ana"), team.person("ben"));
    ben.write("file.txt", "ben's line\n");
    save_edits(&ben.place, &team.workspace).unwrap();
    ana.write("file.txt", "ana's line\n");
    let stopped = begin_turn(&ana.place, &team.workspace).unwrap_err();
    assert_eq!(stopped.code(), "pull_failed");
    assert!(
        stopped.reason().contains("file.txt"),
        "{}",
        stopped.reason()
    );
    assert_eq!(ana.read("file.txt"), "ana's line\n");
    assert_eq!(ana.git(&["status", "--porcelain"]), "");
    assert_eq!(ana.git(&["branch", "--show-current"]), "misty/shared/app");
}

#[test]
fn the_same_lines_after_the_agent_worked_say_the_push_failed() {
    let team = Team::new();
    let (ana, ben) = (team.person("ana"), team.person("ben"));
    begin_turn(&ana.place, &team.workspace).unwrap();
    ben.write("file.txt", "ben's line\n");
    save_edits(&ben.place, &team.workspace).unwrap();
    ana.write("file.txt", "the agent's line\n");
    let stopped = finish_turn(&ana.place, &team.workspace, "ana's turn").unwrap_err();
    assert_eq!(stopped.code(), "push_failed");
    assert_eq!(ana.read("file.txt"), "the agent's line\n");
    assert_eq!(
        team.remote_git(&["show", "misty/shared/app:file.txt"]),
        "ben's line"
    );
}

#[test]
fn a_protected_branch_stops_the_turn_with_what_the_server_said() {
    let team = Team::new();
    let ana = team.person("ana");
    let hook = team.remote.path().join("app.git/hooks/pre-receive");
    std::fs::create_dir_all(hook.parent().unwrap()).unwrap();
    std::fs::write(
        &hook,
        "#!/bin/sh\necho 'protected branch hook declined' >&2\nexit 1\n",
    )
    .unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    begin_turn(&ana.place, &team.workspace).unwrap();
    ana.write("a.txt", "work\n");
    let stopped = finish_turn(&ana.place, &team.workspace, "ana's turn").unwrap_err();
    assert_eq!(stopped.code(), "push_failed");
    assert!(
        stopped.words().contains("protected branch"),
        "{}",
        stopped.words()
    );
    assert_eq!(ana.read("a.txt"), "work\n");
}

#[test]
fn a_secret_stops_the_turn_with_the_files_name_only() {
    let team = Team::new();
    let ana = team.person("ana");
    let before = team.remote_git(&["rev-parse", "misty/shared/app"]);
    begin_turn(&ana.place, &team.workspace).unwrap();
    let value = ["q7Rz", "K2mX", "9vBt", "4LpW", "s8Nd"].concat();
    ana.write("config/app.yml", &format!("api_key: {value}\n"));
    ana.write("fine.txt", "ok\n");
    let stopped = finish_turn(&ana.place, &team.workspace, "ana's turn").unwrap_err();
    assert_eq!(stopped, Stopped::Secret(vec!["config/app.yml".into()]));
    assert!(!stopped.reason().contains(&value));
    assert_eq!(team.remote_git(&["rev-parse", "misty/shared/app"]), before);
    // Nothing was saved either, so taking the value out is enough.
    assert_eq!(ana.git(&["rev-parse", "HEAD"]), before);
    ana.write("config/app.yml", "api_key: read from the keychain\n");
    assert_eq!(
        finish_turn(&ana.place, &team.workspace, "again")
            .unwrap()
            .files,
        2
    );
}

#[test]
fn a_secret_the_agent_committed_itself_is_found_too() {
    let team = Team::new();
    let ana = team.person("ana");
    begin_turn(&ana.place, &team.workspace).unwrap();
    ana.write(".env", "NAME=value\n");
    ana.git(&["add", "-A"]);
    ana.git(&["commit", "-q", "--no-gpg-sign", "-m", "by the agent"]);
    // Taking it out in a later commit doesn't help: it would still be in the history.
    ana.git(&["rm", "-q", ".env"]);
    ana.git(&["commit", "-q", "--no-gpg-sign", "-m", "removed"]);
    let stopped = finish_turn(&ana.place, &team.workspace, "ana's turn").unwrap_err();
    assert_eq!(stopped, Stopped::Secret(vec![".env".into()]));
}

#[test]
fn another_branch_is_never_pushed() {
    let team = Team::new();
    let ana = team.person("ana");
    let mut wrong = team.workspace.clone();
    wrong.branch = "main".into();
    assert_eq!(
        begin_turn(&ana.place, &wrong).unwrap_err().code(),
        "checkout_missing"
    );
    begin_turn(&ana.place, &team.workspace).unwrap();
    ana.git(&["checkout", "-q", "-b", "elsewhere"]);
    ana.write("a.txt", "work\n");
    let stopped = finish_turn(&ana.place, &team.workspace, "ana's turn").unwrap_err();
    assert_eq!(stopped.code(), "push_failed");
    assert!(!team.remote_git(&["branch", "--list"]).contains("elsewhere"));
}

#[test]
fn a_rewritten_branch_is_not_followed() {
    let team = Team::new();
    let (ana, ben) = (team.person("ana"), team.person("ben"));
    ben.write("b.txt", "1\n");
    save_edits(&ben.place, &team.workspace).unwrap();
    begin_turn(&ana.place, &team.workspace).unwrap();
    git(
        &ben.root,
        &[
            "commit",
            "-q",
            "--amend",
            "--no-gpg-sign",
            "-m",
            "other history",
        ],
    );
    git(&ben.root, &["push", "-q", "--force", "origin", "HEAD"]);
    let stopped = begin_turn(&ana.place, &team.workspace).unwrap_err();
    assert_eq!(stopped.code(), "pull_failed");
    assert!(stopped.words().contains("rewrote"), "{}", stopped.words());
}

#[test]
fn work_that_was_not_sent_is_noticed_before_anything_is_deleted() {
    let team = Team::new();
    let ana = team.person("ana");
    assert_eq!(unsent(&ana.place, &team.workspace.branch), None);
    ana.write("a.txt", "typed\n");
    assert!(unsent(&ana.place, &team.workspace.branch).is_some());
    begin_turn(&ana.place, &team.workspace).unwrap();
    assert!(unsent(&ana.place, &team.workspace.branch)
        .unwrap()
        .contains("commits"));
    save_edits(&ana.place, &team.workspace).unwrap();
    assert_eq!(unsent(&ana.place, &team.workspace.branch), None);
}

#[test]
fn a_turn_with_nothing_to_save_still_finishes() {
    let team = Team::new();
    let ana = team.person("ana");
    begin_turn(&ana.place, &team.workspace).unwrap();
    let saved = finish_turn(&ana.place, &team.workspace, "just a question").unwrap();
    assert_eq!(saved.files, 0);
    assert_eq!(
        saved.commit,
        Some(team.remote_git(&["rev-parse", "misty/shared/app"]))
    );
}

#[test]
fn force_staged_or_committed_ignored_files_are_refused_before_push() {
    let team = Team::new();
    let ana = team.person("ana");
    let before = team.remote_git(&["rev-parse", "misty/shared/app"]);
    begin_turn(&ana.place, &team.workspace).unwrap();

    // Case 1: agent runs `git add -f ignored.txt` without committing.
    ana.write("ignored.txt", "local only\n");
    ana.git(&["add", "-f", "ignored.txt"]);
    let stopped = finish_turn(&ana.place, &team.workspace, "ana's turn").unwrap_err();
    assert_eq!(stopped.code(), "push_failed");
    assert!(
        stopped.words().contains("ignored.txt"),
        "{}",
        stopped.words()
    );
    assert_eq!(team.remote_git(&["rev-parse", "misty/shared/app"]), before);
    assert_eq!(ana.git(&["rev-parse", "HEAD"]), before);

    // Case 2: agent runs `git add -f ignored.txt && git commit`.
    ana.git(&["add", "-f", "ignored.txt"]);
    ana.git(&[
        "commit",
        "-q",
        "--no-gpg-sign",
        "-m",
        "committed ignored file",
    ]);
    let stopped = finish_turn(&ana.place, &team.workspace, "ana's turn").unwrap_err();
    assert_eq!(stopped.code(), "push_failed");
    assert!(
        stopped.words().contains("ignored.txt"),
        "{}",
        stopped.words()
    );
    assert_eq!(team.remote_git(&["rev-parse", "misty/shared/app"]), before);
}
