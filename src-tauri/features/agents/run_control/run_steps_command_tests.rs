use super::*;
use crate::agents::run_control::step_pictures::tests::Fixture;

#[tokio::test]
async fn only_a_profile_window_reads_a_runs_steps() {
    let fixture = Fixture::new();
    let main = fixture.window("settings", "");
    let refused = "Only a profile's window can read a run's steps.";
    assert_eq!(
        agent_run_steps(fixture.handle(), main.clone(), "r".into())
            .await
            .unwrap_err(),
        refused
    );
    assert_eq!(
        agent_run_latest_steps(fixture.handle(), main.clone(), vec!["r".into()])
            .await
            .unwrap_err(),
        refused
    );
    assert_eq!(
        agent_run_steps_clear(fixture.handle(), main)
            .await
            .unwrap_err(),
        refused
    );
}

#[tokio::test]
async fn a_window_reads_only_its_own_accounts_steps() {
    let fixture = Fixture::new();
    fixture.start("steps-1", "me", "");
    fixture.step("steps-1", "c1", "browser.click");
    fixture.step("steps-1", "c2", "Edit");
    let mine = fixture.window("window-7201", "me");
    let theirs = fixture.window("window-7202", "someone-else");
    let steps = agent_run_steps(fixture.handle(), mine.clone(), "steps-1".into())
        .await
        .unwrap();
    assert_eq!(
        steps
            .iter()
            .map(|step| step.call_id.as_str())
            .collect::<Vec<_>>(),
        ["steps-1:c1", "steps-1:c2"]
    );
    assert!(
        agent_run_steps(fixture.handle(), theirs.clone(), "steps-1".into())
            .await
            .unwrap()
            .is_empty()
    );
    let latest = agent_run_latest_steps(
        fixture.handle(),
        mine,
        vec!["steps-1".into(), "nobody".into()],
    )
    .await
    .unwrap();
    assert_eq!(latest.len(), 1);
    assert_eq!(
        (latest[0].run_id.as_str(), latest[0].step.call_id.as_str()),
        ("steps-1", "steps-1:c2")
    );
    assert!(
        agent_run_latest_steps(fixture.handle(), theirs, vec!["steps-1".into()])
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn at_most_sixty_four_runs_are_asked_about_at_once() {
    let fixture = Fixture::new();
    let runs: Vec<String> = (0..70).map(|index| format!("many-{index}")).collect();
    for run in &runs {
        fixture.start(run, "me", "");
        fixture.step(run, "c", "Edit");
    }
    let latest =
        agent_run_latest_steps(fixture.handle(), fixture.window("window-7203", "me"), runs)
            .await
            .unwrap();
    assert_eq!(latest.len(), 64);
    assert_eq!(latest[63].run_id, "many-63");
}

#[tokio::test]
async fn clearing_drops_this_accounts_steps_and_their_pictures() {
    let fixture = Fixture::new();
    fixture.start("clear-mine", "me", "");
    fixture.step("clear-mine", "c1", "browser.click");
    fixture.start("clear-theirs", "other", "");
    fixture.step("clear-theirs", "c1", "browser.click");
    let (store, base) = (fixture.store(), fixture.pictures());
    super::super::step_pictures::tests::keep(&store, &base, "clear-mine", "c1");
    super::super::step_pictures::tests::keep(&store, &base, "clear-theirs", "c1");
    agent_run_steps_clear(fixture.handle(), fixture.window("window-7204", "me"))
        .await
        .unwrap();
    assert!(!base.join("clear-mine").exists());
    assert!(base.join("clear-theirs").exists());
    let connection = store.connect().unwrap();
    assert!(rows(&connection, "me", "clear-mine").unwrap().is_empty());
    assert_eq!(rows(&connection, "other", "clear-theirs").unwrap().len(), 1);
}
