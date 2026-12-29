use rusqlite::Connection;

use super::*;

struct Desk {
    dir: tempfile::TempDir,
    data: Connection,
}

fn desk() -> Desk {
    let dir = tempfile::Builder::new()
        .prefix("misty-access-")
        .tempdir()
        .unwrap();
    let data = misty_core::storage::store::Store::at(dir.path().join("misty.db"))
        .connect()
        .unwrap();
    Desk { dir, data }
}

impl Desk {
    fn folder(&self, name: &str) -> PathBuf {
        let folder = misty_core::files::resolve_real_path(self.dir.path())
            .unwrap()
            .join(name);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    fn allowed(&self, folder: &Path) -> Option<Allowed> {
        listed(&self.data, Some("scout"))
            .unwrap()
            .into_iter()
            .find(|row| Path::new(&row.path) == folder)
            .map(|row| row.allowed)
    }

    fn allow(&self, folder: &Path, access: Access) {
        allow(&self.data, "scout", folder, access).unwrap();
    }

    fn refuse(&self, folder: &Path, access: Access) {
        refuse(&self.data, "scout", folder, access).unwrap();
    }
}

#[test]
fn a_yes_to_reading_is_not_a_yes_to_changing() {
    let desk = desk();
    let folder = desk.folder("budget");
    desk.allow(&folder, Access::Read);
    assert_eq!(desk.allowed(&folder), Some(Allowed::Ask));
    desk.allow(&folder, Access::Write);
    assert_eq!(desk.allowed(&folder), Some(Allowed::Change));
}

#[test]
fn a_late_yes_to_reading_leaves_the_yes_to_changing() {
    let desk = desk();
    let folder = desk.folder("budget");
    desk.allow(&folder, Access::Write);
    desk.allow(&folder, Access::Read);
    assert_eq!(desk.allowed(&folder), Some(Allowed::Change));
}

#[test]
fn the_newest_answer_takes_the_other_one_away() {
    let desk = desk();
    let folder = desk.folder("budget");
    desk.allow(&folder, Access::Write);
    desk.refuse(&folder, Access::Read);
    assert_eq!(desk.allowed(&folder), Some(Allowed::Nothing));
    assert!(file_grants::live_on(&desk.data, "scout")
        .unwrap()
        .is_empty());

    desk.allow(&folder, Access::Write);
    assert_eq!(desk.allowed(&folder), Some(Allowed::Change));
    assert!(refusals(&desk.data, "scout").unwrap().is_empty());
}

#[test]
fn a_no_to_changing_leaves_reading() {
    let desk = desk();
    let folder = desk.folder("budget");
    desk.allow(&folder, Access::Write);
    desk.refuse(&folder, Access::Write);
    assert_eq!(desk.allowed(&folder), Some(Allowed::Read));

    let other = desk.folder("notes");
    desk.refuse(&other, Access::Write);
    assert_eq!(desk.allowed(&other), Some(Allowed::NeverChange));
    desk.allow(&other, Access::Read);
    assert_eq!(desk.allowed(&other), Some(Allowed::Read));
}

#[test]
fn a_no_is_never_a_row_other_code_reads_as_a_grant() {
    let desk = desk();
    desk.refuse(&desk.folder("budget"), Access::Read);
    let rows: i64 = desk
        .data
        .query_row("SELECT count(*) FROM agent_file_grants", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert_eq!(rows, 0);
}

#[test]
fn settings_changes_an_answer_and_takes_it_away() {
    let desk = desk();
    let folder = desk.folder("budget");
    desk.refuse(&folder, Access::Read);
    for to in [
        Allowed::Change,
        Allowed::Ask,
        Allowed::Read,
        Allowed::NeverChange,
        Allowed::Nothing,
        Allowed::Change,
    ] {
        set(&desk.data, "scout", &folder, to).unwrap();
        assert_eq!(desk.allowed(&folder), Some(to));
    }
    forget(&desk.data, "scout", &folder).unwrap();
    assert_eq!(desk.allowed(&folder), None);
}

#[test]
fn what_settings_takes_back_is_gone_for_a_run_that_had_it_once() {
    let desk = desk();
    let folder = desk.folder("budget");
    let run = uuid::Uuid::new_v4().to_string();
    let may_change = || {
        let reach = agent_reach::Reach::load(&desk.data, "scout", &run, None).unwrap();
        matches!(
            reach.standing(&folder, Access::Write),
            agent_reach::Standing::Open { .. }
        )
    };
    for to in [None, Some(Allowed::Ask), Some(Allowed::Nothing)] {
        desk.allow(&folder, Access::Read);
        agent_reach::allow_once(&run, "scout", &folder, Access::Write);
        assert!(may_change());
        match to {
            None => forget(&desk.data, "scout", &folder).unwrap(),
            Some(to) => set(&desk.data, "scout", &folder, to).unwrap(),
        }
        assert!(!may_change(), "{to:?}");
    }
}

#[test]
fn a_window_can_t_open_a_folder_by_naming_it() {
    let desk = desk();
    let folder = desk.folder("private");
    assert!(set(&desk.data, "scout", &folder, Allowed::Change).is_err());
    assert_eq!(desk.allowed(&folder), None);
    // Nor with another agent's answer.
    desk.allow(&folder, Access::Read);
    assert!(set(&desk.data, "atlas", &folder, Allowed::Change).is_err());
}

#[test]
fn a_no_moves_with_its_folder() {
    let desk = desk();
    let (old, new) = (desk.folder("budget"), desk.folder("x").join("budget 2027"));
    desk.refuse(&old, Access::Read);
    std::fs::rename(&old, &new).unwrap();
    let refusal = refusals(&desk.data, "scout").unwrap().remove(0);
    assert_eq!(refusal.identity, identity_of(&new));

    follow(&desk.data, &refusal, &new).unwrap();
    assert_eq!(desk.allowed(&old), None);
    assert_eq!(desk.allowed(&new), Some(Allowed::Nothing));
}

#[test]
fn a_no_stays_where_another_folder_took_the_name() {
    let desk = desk();
    let (old, new) = (desk.folder("budget"), desk.folder("x").join("moved"));
    desk.refuse(&old, Access::Read);
    std::fs::rename(&old, &new).unwrap();
    std::fs::create_dir(&old).unwrap();
    let refusal = refusals(&desk.data, "scout").unwrap().remove(0);
    follow(&desk.data, &refusal, &new).unwrap();
    assert_eq!(desk.allowed(&old), Some(Allowed::Nothing));
}

#[test]
fn an_older_answer_about_another_computer_counts_for_nothing_and_stays() {
    let desk = desk();
    let folder = desk.folder("budget");
    desk.data
        .execute(
            "INSERT INTO agent_file_refusals
             (agent_id, computer, computer_name, root, access, identity, created_at)
             VALUES ('scout', 'd2', 'Studio', ?1, 'read', NULL, 1)",
            [folder.to_string_lossy()],
        )
        .unwrap();

    assert!(refusals(&desk.data, "scout").unwrap().is_empty());
    assert!(listed(&desk.data, None).unwrap().is_empty());
    assert_eq!(desk.allowed(&folder), None);

    desk.allow(&folder, Access::Write);
    forget(&desk.data, "scout", &folder).unwrap();
    let left: i64 = desk
        .data
        .query_row("SELECT count(*) FROM agent_file_refusals", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert_eq!(left, 1);
}

#[test]
fn only_an_answer_that_takes_something_away_ends_the_agent_s_runs() {
    use Allowed::{Ask, Change, NeverChange, Nothing, Read};
    for (before, now) in [
        (Change, Some(Ask)),
        (Change, Some(Nothing)),
        (Ask, Some(Read)),
        (Read, Some(NeverChange)),
        (Read, None),
        (Change, None),
    ] {
        assert!(lower(Some(before), now), "{before:?} {now:?}");
    }
    for (before, now) in [
        (Some(Nothing), Some(Change)),
        (Some(Ask), Some(Ask)),
        (Some(Nothing), None),
        (Some(NeverChange), None),
        (None, None),
    ] {
        assert!(!lower(before, now), "{before:?} {now:?}");
    }
}
