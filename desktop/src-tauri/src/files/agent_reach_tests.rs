use std::os::unix::fs::symlink;

use misty_core::storage::store::Store;

use super::*;
use crate::files::agent_access::{allow, refuse};
use crate::files::agent_authorize::resolve;
use rusqlite::Connection;
use std::path::PathBuf;

struct Desk {
    _dir: tempfile::TempDir,
    root: PathBuf,
    data: Connection,
    run: String,
}

fn desk() -> Desk {
    let dir = tempfile::Builder::new()
        .prefix("misty-reach-")
        .tempdir()
        .unwrap();
    let root = misty_core::files::resolve_real_path(dir.path()).unwrap();
    let data = Store::at(root.join("misty.db")).connect().unwrap();
    Desk {
        _dir: dir,
        root,
        data,
        run: uuid::Uuid::new_v4().to_string(),
    }
}

impl Desk {
    fn folder(&self, name: &str) -> PathBuf {
        let folder = self.root.join(name);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    fn reach(&self) -> Reach {
        Reach::load(&self.data, "scout", &self.run, None).unwrap()
    }

    fn at(&self, path: &Path, access: Access) -> &'static str {
        match self.reach().standing(&resolve(path).unwrap(), access) {
            Standing::Open { .. } => "open",
            Standing::Closed { .. } => "closed",
            Standing::Outside => "outside",
        }
    }

    fn yes(&self, folder: &Path, access: Access) {
        allow(&self.data, "scout", folder, access).unwrap();
    }

    fn no(&self, folder: &Path, access: Access) {
        refuse(&self.data, "scout", folder, access).unwrap();
    }
}

#[test]
fn each_answer_counts_for_its_folder_what_is_in_it_and_its_agent() {
    let desk = desk();
    let (budget, beside) = (desk.folder("budget"), desk.folder("budget-old"));
    desk.yes(&budget, Access::Read);

    assert_eq!(desk.at(&budget.join("a/b.txt"), Access::Read), "open");
    assert_eq!(desk.at(&budget.join("a/b.txt"), Access::Write), "outside");
    assert_eq!(desk.at(&beside, Access::Read), "outside");
    let other = Reach::load(&desk.data, "atlas", &desk.run, None).unwrap();
    assert!(matches!(
        other.standing(&budget, Access::Read),
        Standing::Outside
    ));
}

#[test]
fn a_no_covers_what_is_in_the_folder_for_that_access() {
    let desk = desk();
    let (notes, plans) = (desk.folder("notes"), desk.folder("plans"));
    desk.no(&notes, Access::Read);
    desk.no(&plans, Access::Write);

    assert_eq!(desk.at(&notes.join("deep/a.txt"), Access::Read), "closed");
    assert_eq!(desk.at(&notes.join("deep/a.txt"), Access::Write), "closed");
    assert_eq!(desk.at(&plans.join("a.txt"), Access::Write), "closed");
    assert_eq!(desk.at(&plans.join("a.txt"), Access::Read), "outside");
}

#[test]
fn the_answer_nearest_to_the_item_counts() {
    let desk = desk();
    let work = desk.folder("work");
    let private = desk.folder("work/private");
    let shared = desk.folder("work/private/shared");
    desk.yes(&work, Access::Write);
    desk.no(&private, Access::Read);
    desk.yes(&shared, Access::Read);

    assert_eq!(desk.at(&work.join("a.txt"), Access::Write), "open");
    assert_eq!(desk.at(&private.join("a.txt"), Access::Read), "closed");
    assert_eq!(desk.at(&shared.join("a.txt"), Access::Read), "open");
    assert_eq!(desk.at(&shared.join("a.txt"), Access::Write), "closed");
}

#[test]
fn a_no_reaches_into_the_folders_that_are_the_agent_s_own() {
    let desk = desk();
    let (chat, project) = (desk.folder("chat"), desk.folder("site"));
    let private = desk.folder("site/private");
    desk.no(&private, Access::Read);
    let reach = Reach::load(&desk.data, "scout", "", [chat.clone(), project.clone()]).unwrap();
    assert!(matches!(
        reach.standing(&project.join("a.txt"), Access::Write),
        Standing::Open { grant: None }
    ));
    assert!(matches!(
        reach.standing(&chat.join("a.txt"), Access::Write),
        Standing::Open { grant: None }
    ));
    assert!(matches!(
        reach.standing(&private.join("a.txt"), Access::Read),
        Standing::Closed { .. }
    ));
}

#[test]
fn a_link_out_of_a_folder_leads_outside_it() {
    let desk = desk();
    let (given, outside, closed) = (
        desk.folder("given"),
        desk.folder("outside"),
        desk.folder("closed"),
    );
    symlink(&outside, given.join("out")).unwrap();
    symlink(&closed, given.join("shut")).unwrap();
    desk.yes(&given, Access::Write);
    desk.no(&closed, Access::Read);

    assert_eq!(desk.at(&given.join("out/a.txt"), Access::Read), "outside");
    assert_eq!(desk.at(&given.join("shut/a.txt"), Access::Read), "closed");
    // And a link into the folder from elsewhere is as good as the folder.
    symlink(&given, outside.join("in")).unwrap();
    assert_eq!(desk.at(&outside.join("in/a.txt"), Access::Read), "open");
}

#[test]
fn a_renamed_folder_keeps_its_no_and_loses_its_yes() {
    let desk = desk();
    let (shut, given) = (desk.folder("shut"), desk.folder("given"));
    desk.no(&shut, Access::Read);
    desk.yes(&given, Access::Read);
    let (shut_now, given_now) = (desk.root.join("shut 2"), desk.root.join("given 2"));
    std::fs::rename(&shut, &shut_now).unwrap();
    std::fs::rename(&given, &given_now).unwrap();

    assert_eq!(desk.at(&shut_now.join("a.txt"), Access::Read), "closed");
    assert_eq!(desk.at(&given_now.join("a.txt"), Access::Read), "outside");
}

#[test]
fn only_this_time_ends_with_its_run_and_stays_with_it() {
    let desk = desk();
    let folder = desk.folder("once");
    allow_once(&desk.run, "scout", &folder, Access::Read);
    assert_eq!(desk.at(&folder, Access::Read), "open");
    assert_eq!(desk.at(&folder, Access::Write), "outside");
    let other = Reach::load(&desk.data, "scout", "another run", None).unwrap();
    assert!(matches!(
        other.standing(&folder, Access::Read),
        Standing::Outside
    ));
    end_once(&desk.run);
    assert_eq!(desk.at(&folder, Access::Read), "outside");
}

#[test]
fn a_folder_taken_back_ends_only_this_time_too() {
    let desk = desk();
    let (folder, other) = (desk.folder("once"), desk.folder("other"));
    desk.yes(&folder, Access::Read);
    for once in [&folder, &folder.join("deep"), &other] {
        allow_once(&desk.run, "scout", once, Access::Write);
    }
    assert_eq!(desk.at(&folder, Access::Write), "open");
    forget_once("atlas", &folder);
    assert_eq!(desk.at(&folder, Access::Write), "open");
    forget_once("scout", &folder);
    assert_eq!(desk.at(&folder, Access::Write), "outside");
    assert_eq!(desk.at(&folder.join("deep"), Access::Write), "outside");
    assert_eq!(desk.at(&other, Access::Write), "open");
    end_once(&desk.run);
}

#[test]
fn a_folder_with_a_closed_one_inside_is_never_taken_whole() {
    let desk = desk();
    let work = desk.folder("work");
    let private = desk.folder("work/a/private");
    desk.yes(&work, Access::Write);
    assert_eq!(
        desk.reach().closed_within(&work, Access::Read).unwrap(),
        None
    );
    desk.no(&private, Access::Read);
    assert_eq!(
        desk.reach().closed_within(&work, Access::Read).unwrap(),
        Some(private.clone())
    );

    let renamed = desk.root.join("work/a/other name");
    std::fs::rename(&private, &renamed).unwrap();
    assert_eq!(
        desk.reach().closed_within(&work, Access::Write).unwrap(),
        Some(renamed)
    );
    assert_eq!(
        desk.reach()
            .closed_within(&desk.folder("elsewhere"), Access::Write)
            .unwrap(),
        None
    );
}
