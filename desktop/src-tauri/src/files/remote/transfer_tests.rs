//! Sending and receiving, each with a queue of its own as two computers have, over the stand-in.
use std::{
    os::unix::fs::{symlink, MetadataExt, PermissionsExt},
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use jobs::{JobId, Jobs, Kinds, Outcome, Status};

use super::{
    expected::Expected,
    receive::ReceiveJob,
    send::{item_at, SendJob},
    stand_in::{Fault, StandIn, TRANSFER},
    work::QUIT,
};
use crate::files::transfer::{Resolution, TransferResult};

struct Scratch {
    _dir: tempfile::TempDir,
    root: PathBuf,
}

impl Scratch {
    fn landing(&self) -> PathBuf {
        self.root.join("into")
    }
}

fn scratch() -> Scratch {
    let dir = tempfile::Builder::new()
        .prefix("misty-remote-")
        .tempdir()
        .unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    std::fs::create_dir_all(root.join("into")).unwrap();
    std::fs::create_dir_all(root.join("from")).unwrap();
    Scratch { _dir: dir, root }
}

fn names(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

fn queue() -> Jobs {
    let mut kinds = Kinds::new();
    crate::files::jobs::register(&mut kinds);
    let jobs = Jobs::in_memory(kinds, tokio::runtime::Handle::current(), 2).unwrap();
    jobs.start().unwrap();
    jobs
}

fn date(seconds: u64, nanos: u32) -> SystemTime {
    UNIX_EPOCH + Duration::new(seconds, nanos)
}

fn dated(path: &Path, at: SystemTime) {
    std::fs::File::open(path).unwrap().set_modified(at).unwrap();
}

fn modified(path: &Path) -> SystemTime {
    std::fs::symlink_metadata(path).unwrap().modified().unwrap()
}

/// Bytes that differ from part to part, so one in the wrong place shows.
fn body(length: usize) -> Vec<u8> {
    (0..length).map(|at| (at / 7 + at / 65_537) as u8).collect()
}

struct Both {
    sender: Jobs,
    receiver: Jobs,
    sending: JobId,
    receiving: JobId,
}

/// Both devices are the same person's, and a test process has one session for each address.
const PERSON: &str = "person";

fn sending(stand_in: &StandIn, path: &Path) -> (SendJob, super::send::Item) {
    let (item, real) = item_at(path).unwrap();
    let job = SendJob::new(stand_in.server(PERSON), TRANSFER, real, &item, None);
    (job, item)
}

fn receiving(stand_in: &StandIn, item: &super::send::Item, into: &Path) -> ReceiveJob {
    ReceiveJob {
        transfer: TRANSFER.into(),
        into: into.to_path_buf(),
        name: item.name.clone(),
        folder: item.folder,
        size: item.size,
        modified_ms: item.modified_ms,
        conflict: Resolution::KeepBoth,
        expected: None,
        for_agent: false,
        server: Some(stand_in.server(PERSON)),
        quiet: None,
        admits: None,
        room: None,
        before_landing: None,
    }
}

fn begin(
    stand_in: &StandIn,
    path: &Path,
    into: &Path,
    change: impl FnOnce(&mut ReceiveJob),
) -> Both {
    let (send, item) = sending(stand_in, path);
    let mut receive = receiving(stand_in, &item, into);
    change(&mut receive);
    start(send, receive)
}

fn start(send: SendJob, receive: ReceiveJob) -> Both {
    let (sender, receiver) = (queue(), queue());
    Both {
        sending: sender.dispatch(send).unwrap(),
        receiving: receiver.dispatch(receive).unwrap(),
        sender,
        receiver,
    }
}

impl Both {
    async fn ends(&self) -> (Outcome, Outcome) {
        let both = async {
            (
                self.sender.wait(self.sending).await,
                self.receiver.wait(self.receiving).await,
            )
        };
        tokio::time::timeout(Duration::from_secs(60), both)
            .await
            .expect("both ends finish")
    }
}

fn created(outcome: Outcome) -> Vec<String> {
    match outcome {
        Outcome::Completed(value) => {
            let result: TransferResult = serde_json::from_value(value).unwrap();
            assert!(result.failed.is_empty());
            result.created
        }
        other => panic!("it ended {other:?}"),
    }
}

fn failed(outcome: Outcome) -> String {
    match outcome {
        Outcome::Failed(why) => why,
        other => panic!("it ended {other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_large_file_arrives_whole_with_its_date() {
    let scratch = scratch();
    let file = scratch.root.join("from/film.mov");
    std::fs::write(&file, body(20 * 1024 * 1024 + 5)).unwrap();
    dated(&file, date(1_600_000_000, 123_000_000));
    let stand_in = StandIn::start(&[]).await;
    let both = begin(&stand_in, &file, &scratch.landing(), |_| {});
    let (sent, received) = both.ends().await;
    assert!(created(sent).is_empty());
    let landed = scratch.landing().join("film.mov");
    assert_eq!(created(received), [landed.display().to_string()]);
    assert!(std::fs::read(&landed).unwrap() == std::fs::read(&file).unwrap());
    assert_eq!(modified(&landed), modified(&file));
    assert_eq!(names(&scratch.landing()), ["film.mov"]);
    let mut puts = stand_in.puts();
    puts.dedup();
    assert_eq!(puts, [0, 1, 2]);
    assert!(stand_in.ended());

    let row = both.receiver.get(both.receiving).unwrap().unwrap();
    let view = super::work::view(row);
    assert_eq!(view.state, Status::Completed);
    assert_eq!(
        (view.done, view.total),
        (20 * 1024 * 1024 + 5, 20 * 1024 * 1024 + 5)
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn an_empty_file_and_one_that_ends_with_a_part_arrive() {
    let scratch = scratch();
    for (name, length, parts) in [("empty.txt", 0, 1), ("full.bin", 16 * 1024 * 1024, 2)] {
        let file = scratch.root.join("from").join(name);
        std::fs::write(&file, body(length)).unwrap();
        let stand_in = StandIn::start(&[]).await;
        let (_, received) = begin(&stand_in, &file, &scratch.landing(), |_| {})
            .ends()
            .await;
        assert_eq!(created(received).len(), 1);
        let landed = std::fs::read(scratch.landing().join(name)).unwrap();
        assert!(landed == body(length), "{name}");
        let mut sent = stand_in.puts();
        sent.dedup();
        assert_eq!(sent.len(), parts, "{name}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_lost_connection_costs_one_part_wherever_it_breaks() {
    let faults = [
        Fault::Busy(0),
        Fault::ReaderLost(0),
        Fault::ReaderLost(1),
        Fault::SenderLost(1),
        Fault::AnswerLost(1),
        Fault::SenderLost(2),
        Fault::ReaderLost(2),
    ];
    let scratch = scratch();
    let file = scratch.root.join("from/film.mov");
    std::fs::write(&file, body(18 * 1024 * 1024)).unwrap();
    let stand_in = StandIn::start(&faults).await;
    let (sent, received) = begin(&stand_in, &file, &scratch.landing(), |_| {})
        .ends()
        .await;
    assert!(created(sent).is_empty());
    assert_eq!(created(received).len(), 1);
    assert!(std::fs::read(scratch.landing().join("film.mov")).unwrap() == body(18 * 1024 * 1024));
    assert!(
        stand_in.faults_left().is_empty(),
        "{:?}",
        stand_in.faults_left()
    );
    let puts = stand_in.puts();
    assert!(
        puts.is_sorted(),
        "only the part that was lost goes again: {puts:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn the_last_part_goes_again_until_the_receiver_has_everything() {
    let scratch = scratch();
    let file = scratch.root.join("from/notes.txt");
    std::fs::write(&file, "a few words").unwrap();
    for fault in [
        Fault::ReaderLost(0),
        Fault::ReaderLostLate(0),
        Fault::AnswerLost(0),
    ] {
        let stand_in = StandIn::start(&[fault]).await;
        let (sent, received) = begin(&stand_in, &file, &scratch.landing(), |_| {})
            .ends()
            .await;
        assert!(created(sent).is_empty(), "{fault:?}");
        let landed = created(received);
        assert_eq!(std::fs::read_to_string(&landed[0]).unwrap(), "a few words");
        assert!(stand_in.faults_left().is_empty());
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_slow_line_gets_smaller_parts_and_one_too_slow_ends_both() {
    let scratch = scratch();
    let file = scratch.root.join("from/film.mov");
    std::fs::write(&file, body(10 * 1024 * 1024)).unwrap();
    let stand_in = StandIn::start(&[Fault::TooSlow(0)]).await;
    let (sent, received) = begin(&stand_in, &file, &scratch.landing(), |_| {})
        .ends()
        .await;
    assert!(created(sent).is_empty());
    assert!(std::fs::read(&created(received)[0]).unwrap() == body(10 * 1024 * 1024));
    let mut puts = stand_in.puts();
    puts.dedup();
    assert_eq!(puts, [0, 1, 2], "two halves, then the rest");

    let small = scratch.root.join("from/small.bin");
    std::fs::write(&small, body(100 * 1024)).unwrap();
    let stand_in = StandIn::start(&[Fault::TooSlow(0), Fault::TooSlow(0)]).await;
    let (sent, received) = begin(&stand_in, &small, &scratch.landing(), |_| {})
        .ends()
        .await;
    assert_eq!(
        failed(sent),
        "The connection is too slow for this. Try again later."
    );
    assert!(matches!(received, Outcome::Cancelled), "{received:?}");
    assert_eq!(names(&scratch.landing()), ["film.mov"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_folder_keeps_its_dates_permissions_and_links() {
    let scratch = scratch();
    let outside = scratch.root.join("outside.txt");
    std::fs::write(&outside, "not part of it").unwrap();
    let folder = scratch.root.join("from/Caf\u{e9} plans");
    let long = "a name that is long enough to need more room than an old archive has ".repeat(3);
    std::fs::create_dir_all(folder.join("deep").join(long.trim())).unwrap();
    std::fs::create_dir_all(folder.join("empty")).unwrap();
    let inner = folder.join("deep").join(long.trim()).join("run.sh");
    std::fs::write(&inner, "#!/bin/sh\n").unwrap();
    std::fs::write(folder.join(".hidden"), body(9 * 1024 * 1024)).unwrap();
    std::fs::write(folder.join("locked.txt"), "read only").unwrap();
    symlink("deep", folder.join("inside link")).unwrap();
    symlink(&outside, folder.join("outside link")).unwrap();
    symlink(
        format!("nowhere/{}", long.trim()),
        folder.join("broken link"),
    )
    .unwrap();
    let mode = |path: &Path, mode| {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
    };
    mode(&inner, 0o755);
    mode(&folder.join("locked.txt"), 0o444);
    dated(&inner, date(1_500_000_000, 987_654_321));
    dated(&folder.join("empty"), date(1_400_000_000, 5));
    dated(&folder.join("deep"), date(1_300_000_000, 0));
    mode(&folder.join("empty"), 0o500);
    dated(&folder, date(1_200_000_000, 42));

    let stand_in = StandIn::start(&[Fault::ReaderLost(0), Fault::ReaderLost(1)]).await;
    let (sent, received) = begin(&stand_in, &folder, &scratch.landing(), |_| {})
        .ends()
        .await;
    created(sent);
    let landed = PathBuf::from(&created(received)[0]);
    assert_eq!(landed, scratch.landing().join("Caf\u{e9} plans"));
    assert_eq!(names(&scratch.landing()).len(), 1);

    let mut checked = 0;
    let mut left = vec![PathBuf::new()];
    while let Some(relative) = left.pop() {
        let (from, to) = (folder.join(&relative), landed.join(&relative));
        let (before, after) = (
            std::fs::symlink_metadata(&from).unwrap(),
            std::fs::symlink_metadata(&to).unwrap(),
        );
        assert_eq!(before.file_type(), after.file_type(), "{relative:?}");
        checked += 1;
        if before.file_type().is_symlink() {
            assert_eq!(
                std::fs::read_link(&from).unwrap(),
                std::fs::read_link(&to).unwrap()
            );
            continue;
        }
        assert_eq!(before.mode(), after.mode(), "{relative:?}");
        assert_eq!(
            before.modified().unwrap(),
            after.modified().unwrap(),
            "{relative:?}"
        );
        if before.is_dir() {
            assert_eq!(names(&from), names(&to));
            left.extend(names(&from).iter().map(|name| relative.join(name)));
        } else {
            #[cfg(target_os = "macos")]
            assert_eq!(
                before.created().unwrap(),
                after.created().unwrap(),
                "{relative:?}"
            );
            assert!(std::fs::read(&from).unwrap() == std::fs::read(&to).unwrap());
        }
    }
    assert_eq!(checked, 10);
    for root in [&folder, &landed] {
        mode(&root.join("empty"), 0o700);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_wrong_hash_leaves_nothing_and_keeps_what_was_there() {
    let scratch = scratch();
    let file = scratch.root.join("from/plan.md");
    std::fs::write(&file, "new").unwrap();
    let folder = scratch.root.join("from/plans");
    std::fs::create_dir_all(folder.join("in")).unwrap();
    std::fs::write(scratch.landing().join("plan.md"), "old").unwrap();
    for item in [&file, &folder] {
        let stand_in = StandIn::start(&[Fault::WrongHash]).await;
        let (_, received) = begin(&stand_in, item, &scratch.landing(), |job| {
            job.conflict = Resolution::Replace;
        })
        .ends()
        .await;
        assert_eq!(failed(received), "It was damaged on the way. Try again.");
        assert_eq!(names(&scratch.landing()), ["plan.md"]);
        assert!(stand_in.ended());
    }
    assert_eq!(
        std::fs::read_to_string(scratch.landing().join("plan.md")).unwrap(),
        "old"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_full_disk_ends_both_and_leaves_nothing() {
    let scratch = scratch();
    let file = scratch.root.join("from/film.mov");
    std::fs::write(&file, body(20 * 1024 * 1024)).unwrap();
    let folder = scratch.root.join("from/films");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("one.mov"), body(20 * 1024 * 1024)).unwrap();
    for item in [&file, &folder] {
        let stand_in = StandIn::start(&[]).await;
        let both = begin(&stand_in, item, &scratch.landing(), |job| {
            job.room = Some(9 * 1024 * 1024);
        });
        let (sent, received) = both.ends().await;
        assert!(failed(received).ends_with("There isn't enough room on this disk."));
        assert!(matches!(sent, Outcome::Cancelled), "{sent:?}");
        assert!(names(&scratch.landing()).is_empty());
    }
}

#[test]
fn what_cannot_fit_is_refused_before_anything_is_made() {
    let scratch = scratch();
    let target = crate::files::files_gate::dir(&scratch.landing(), ::files::Access::Write).unwrap();
    super::receive::check_room(&target, "a.txt", 10).unwrap();
    let why = super::receive::check_room(&target, "a.txt", u64::MAX).unwrap_err();
    assert_eq!(why, "a.txt: There isn't enough room on this disk.");
    assert!(names(&scratch.landing()).is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stop_on_either_side_ends_both_and_leaves_nothing() {
    let scratch = scratch();
    let file = scratch.root.join("from/film.mov");
    std::fs::write(&file, body(30 * 1024 * 1024)).unwrap();
    for receiver_stops in [true, false] {
        let stand_in = StandIn::waiting(&[], Duration::from_secs(5)).await;
        let (send, item) = sending(&stand_in, &file);
        let receive = receiving(&stand_in, &item, &scratch.landing());
        // The one that stops is alone at first, so it surely stops in the middle.
        let (sender, receiver) = (queue(), queue());
        let wait = Duration::from_millis(300);
        let (sent, received) = if receiver_stops {
            let receiving = receiver.dispatch(receive).unwrap();
            tokio::time::sleep(wait).await;
            receiver.cancel(receiving).unwrap();
            let received = receiver.wait(receiving).await;
            let sending = sender.dispatch(send).unwrap();
            (sender.wait(sending).await, received)
        } else {
            let sending = sender.dispatch(send).unwrap();
            tokio::time::sleep(wait).await;
            sender.cancel(sending).unwrap();
            let sent = sender.wait(sending).await;
            let receiving = receiver.dispatch(receive).unwrap();
            (sent, receiver.wait(receiving).await)
        };
        assert!(matches!(sent, Outcome::Cancelled), "{sent:?}");
        assert!(matches!(received, Outcome::Cancelled), "{received:?}");
        assert!(stand_in.ended());
        assert!(names(&scratch.landing()).is_empty());
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stop_in_the_middle_of_a_file_clears_the_part_that_came() {
    let scratch = scratch();
    let file = scratch.root.join("from/film.mov");
    std::fs::write(&file, body(12 * 1024 * 1024)).unwrap();
    let stand_in = StandIn::waiting(&[], Duration::from_secs(5)).await;
    let (_, item) = sending(&stand_in, &file);
    let receiver = queue();
    let receiving = receiver
        .dispatch(receiving(&stand_in, &item, &scratch.landing()))
        .unwrap();
    let parts = crate::server_api::Parts::new(stand_in.server(PERSON), TRANSFER).unwrap();
    parts
        .put(0, body(8 * 1024 * 1024).into(), None)
        .await
        .ok()
        .unwrap();
    for _ in 0..500 {
        if !names(&scratch.landing()).is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let half = names(&scratch.landing());
    assert!(
        half.len() == 1 && half[0].starts_with(".misty-"),
        "{half:?}"
    );
    receiver.cancel(receiving).unwrap();
    assert!(matches!(receiver.wait(receiving).await, Outcome::Cancelled));
    assert!(names(&scratch.landing()).is_empty());
}

#[tokio::test(flavor = "multi_thread")]
#[allow(clippy::await_holding_lock)]
async fn a_taken_name_is_skipped_numbered_or_replaced_as_asked() {
    let _serial = crate::files::versions::tests::serial();
    for (conflict, expected, there) in [
        (Resolution::Skip, vec!["plan.md"], "old"),
        (Resolution::KeepBoth, vec!["plan 2.md", "plan.md"], "old"),
        (Resolution::Replace, vec!["plan.md"], "new"),
    ] {
        let scratch = scratch();
        let file = scratch.root.join("from/plan.md");
        std::fs::write(&file, "new").unwrap();
        std::fs::write(scratch.landing().join("plan.md"), "old").unwrap();
        let stand_in = StandIn::start(&[]).await;
        let (_, received) = begin(&stand_in, &file, &scratch.landing(), |job| {
            job.conflict = conflict;
            job.before_landing = Some(Box::new(|held| {
                let old = held.with_file_name("plan.md");
                assert_eq!(std::fs::read_to_string(old).unwrap(), "old");
                assert_eq!(std::fs::read_to_string(held).unwrap(), "new");
            }));
        })
        .ends()
        .await;
        let made = created(received);
        assert_eq!(made.is_empty(), conflict == Resolution::Skip);
        let now = names(&scratch.landing());
        assert_eq!(now, expected);
        assert_eq!(
            std::fs::read_to_string(scratch.landing().join("plan.md")).unwrap(),
            there
        );
        if let Some(path) = made.first() {
            assert_eq!(std::fs::read_to_string(path).unwrap(), "new");
        }
    }
}

fn as_it_is(path: &Path) -> Expected {
    let since = modified(path).duration_since(UNIX_EPOCH).unwrap();
    Expected {
        size: std::fs::metadata(path).unwrap().len(),
        modified_ms: i64::try_from(since.as_millis()).unwrap(),
    }
}

#[tokio::test(flavor = "multi_thread")]
#[allow(clippy::await_holding_lock)]
async fn a_file_is_replaced_only_while_it_is_as_it_was_opened() {
    let _serial = crate::files::versions::tests::serial();
    type Meanwhile = fn(&Path);
    let cases: [(Meanwhile, Option<&str>, &str); 5] = [
        (|_| {}, Some("new"), ""),
        (
            |old| std::fs::write(old, "someone's words").unwrap(),
            Some("someone's words"),
            "changed",
        ),
        // As long as before, so only its date tells.
        (
            |old| {
                std::fs::write(old, "OLD").unwrap();
                dated(old, date(1_700_000_000, 0));
            },
            Some("OLD"),
            "changed",
        ),
        (
            |old| std::fs::remove_file(old).unwrap(),
            None,
            "moved or deleted",
        ),
        (
            |old| {
                std::fs::remove_file(old).unwrap();
                std::fs::create_dir(old).unwrap();
            },
            None,
            "changed",
        ),
    ];
    for (meanwhile, there, why) in cases {
        let scratch = scratch();
        let file = scratch.root.join("from/plan.md");
        std::fs::write(&file, "new").unwrap();
        let old = scratch.landing().join("plan.md");
        std::fs::write(&old, "old").unwrap();
        dated(&old, date(1_600_000_000, 123_000_000));
        let stand_in = StandIn::start(&[]).await;
        let both = begin(&stand_in, &file, &scratch.landing(), |job| {
            job.conflict = Resolution::Replace;
            job.expected = Some(as_it_is(&old));
            job.before_landing = Some(Box::new(move |held| {
                meanwhile(&held.with_file_name("plan.md"));
            }));
        });
        let (_, received) = both.ends().await;
        let view = super::work::view(both.receiver.get(both.receiving).unwrap().unwrap());
        if why.is_empty() {
            assert_eq!(created(received), [old.display().to_string()]);
            assert_eq!((view.code, view.error), (None, None));
        } else {
            let error = failed(received);
            let here = crate::server_api::device::computer_name();
            assert_eq!(
                error,
                format!("plan.md was {why} on {here} after you opened it.")
            );
            assert_eq!(view.code, Some("changed"));
            assert_eq!(view.error, Some(error));
        }
        // Nothing half made is left beside it, and it is what the other person made of it.
        assert!(names(&scratch.landing())
            .iter()
            .all(|name| name == "plan.md"));
        if let Some(text) = there {
            assert_eq!(std::fs::read_to_string(&old).unwrap(), text);
        }
        assert!(stand_in.ended());
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_folder_that_changes_while_it_is_sent_is_not_kept_there() {
    let scratch = scratch();
    let folder = scratch.root.join("plans");
    std::fs::create_dir_all(folder.join("deep")).unwrap();
    std::fs::write(folder.join("deep/a.txt"), "words").unwrap();
    let stand_in = StandIn::start(&[]).await;
    let (mut job, item) = sending(&stand_in, &folder);
    // By then all of it was read.
    job.before_last = Some(Box::new(|folder| {
        std::fs::write(folder.join("deep/b.txt"), "newer").unwrap();
    }));
    let both = start(job, receiving(&stand_in, &item, &scratch.landing()));
    let (sent, received) = both.ends().await;
    assert!(failed(sent).contains("changed"));
    assert!(!matches!(received, Outcome::Completed(_)));
    assert!(names(&scratch.landing()).is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_side_that_goes_quiet_ends_the_other() {
    let scratch = scratch();
    let file = scratch.root.join("from/a.txt");
    std::fs::write(&file, "words").unwrap();
    let stand_in = StandIn::start(&[]).await;
    let (_, item) = sending(&stand_in, &file);
    let mut job = receiving(&stand_in, &item, &scratch.landing());
    job.quiet = Some(Duration::from_millis(500));
    let jobs = queue();
    let id = jobs.dispatch(job).unwrap();
    assert_eq!(
        failed(jobs.wait(id).await),
        "The other device stopped answering. Try again."
    );
    assert!(names(&scratch.landing()).is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_that_changed_or_a_job_from_before_a_restart_fails() {
    let scratch = scratch();
    let file = scratch.root.join("from/a.txt");
    std::fs::write(&file, "words").unwrap();
    let stand_in = StandIn::start(&[]).await;
    let (job, item) = sending(&stand_in, &file);
    std::fs::write(&file, "more words").unwrap();
    let jobs = queue();
    let id = jobs.dispatch(job).unwrap();
    assert!(failed(jobs.wait(id).await).contains("It changed while it was being sent"));
    assert!(stand_in.ended());

    let mut late = receiving(&stand_in, &item, &scratch.landing());
    late.server = None;
    let id = jobs.dispatch(late).unwrap();
    assert_eq!(failed(jobs.wait(id).await), QUIT);
    assert!(names(&scratch.landing()).is_empty());
}

mod hostile {
    use super::*;
    use crate::files::{files_gate, remote::unpack::Unpacker};
    use ::files::Access;
    use std::ffi::OsStr;
    use tar::{Builder, EntryType, Header};

    /// One entry with exactly this name, which the usual way of making one would refuse.
    fn add(out: &mut Builder<Vec<u8>>, kind: EntryType, name: &str, link: &str, data: &str) {
        let mut header = Header::new_gnu();
        header.set_entry_type(kind);
        header.set_mode(0o777);
        header.set_mtime(1);
        header.set_size(data.len() as u64);
        header.as_mut_bytes()[..name.len()].copy_from_slice(name.as_bytes());
        header.as_mut_bytes()[157..157 + link.len()].copy_from_slice(link.as_bytes());
        header.set_cksum();
        out.append(&header, data.as_bytes()).unwrap();
    }

    fn unpack(scratch: &Scratch, for_agent: bool, stream: &[u8]) -> Result<(), String> {
        let target = files_gate::dir(&scratch.landing(), Access::Write).unwrap();
        let unpacker = Unpacker {
            target: &target,
            held: OsStr::new("held"),
            for_agent,
            moved: &|_, _| Ok(()),
        };
        unpacker
            .run(stream)
            .map(drop)
            .map_err(|error| error.to_string())
    }

    type Entry<'a> = (EntryType, &'a str, &'a str, &'a str);

    fn stream(entries: &[Entry<'_>]) -> Vec<u8> {
        let mut out = Builder::new(Vec::new());
        for (kind, name, link, data) in entries {
            add(&mut out, *kind, name, link, data);
        }
        out.into_inner().unwrap()
    }

    #[test]
    fn nothing_leaves_the_folder_it_arrives_in() {
        const DIR: EntryType = EntryType::Directory;
        const FILE: EntryType = EntryType::Regular;
        const LINK: EntryType = EntryType::Symlink;
        let absolute = scratch();
        let planted = absolute.root.join("planted.txt");
        let planted = planted.to_str().unwrap();
        let cases: Vec<(&str, Vec<Entry<'_>>)> = vec![
            (
                "up",
                vec![(DIR, "a/", "", ""), (FILE, "a/../../planted.txt", "", "x")],
            ),
            (
                "only up",
                vec![(DIR, "a/", "", ""), (FILE, "../planted.txt", "", "x")],
            ),
            ("up first", vec![(DIR, "../a/", "", "")]),
            ("dot", vec![(DIR, "a/", "", ""), (FILE, "a/./x", "", "x")]),
            (
                "absolute",
                vec![(DIR, "a/", "", ""), (FILE, planted, "", "x")],
            ),
            (
                "through a link",
                vec![
                    (DIR, "a/", "", ""),
                    (LINK, "a/out", "../..", ""),
                    (FILE, "a/out/planted.txt", "", "x"),
                ],
            ),
            (
                "over a link",
                vec![
                    (DIR, "a/", "", ""),
                    (LINK, "a/out", "../../planted.txt", ""),
                    (FILE, "a/out", "", "x"),
                ],
            ),
            (
                "a hard link",
                vec![
                    (DIR, "a/", "", ""),
                    (EntryType::Link, "a/hard", "/etc/hosts", ""),
                ],
            ),
            (
                "a pipe",
                vec![(DIR, "a/", "", ""), (EntryType::Fifo, "a/pipe", "", "")],
            ),
            (
                "a device",
                vec![(DIR, "a/", "", ""), (EntryType::Char, "a/null", "", "")],
            ),
            (
                "a disk",
                vec![(DIR, "a/", "", ""), (EntryType::Block, "a/disk", "", "")],
            ),
            (
                "a second folder",
                vec![(DIR, "a/", "", ""), (DIR, "b/", "", "")],
            ),
            (
                "no folder made for it",
                vec![(DIR, "a/", "", ""), (FILE, "a/b/c", "", "x")],
            ),
            ("a file at the top", vec![(FILE, "a", "", "x")]),
            (
                "the same name twice",
                vec![
                    (DIR, "a/", "", ""),
                    (FILE, "a/x", "", "1"),
                    (FILE, "a/x", "", "2"),
                ],
            ),
            ("nothing", vec![]),
        ];
        for (what, entries) in cases {
            let scratch = scratch();
            assert!(
                unpack(&scratch, false, &stream(&entries)).is_err(),
                "{what}"
            );
            assert_eq!(names(&scratch.root), ["from", "into"], "{what}");
        }
        assert_eq!(names(&absolute.root), ["from", "into"]);
    }

    #[test]
    fn names_that_differ_only_by_case_are_not_mixed_up() {
        let scratch = scratch();
        std::fs::write(scratch.root.join("from/Case"), "").unwrap();
        let tells_apart = !scratch.root.join("from/case").exists();
        let entries = [
            (EntryType::Directory, "a/", "", ""),
            (EntryType::Regular, "a/Readme", "", "one"),
            (EntryType::Regular, "a/README", "", "two"),
        ];
        let unpacked = unpack(&scratch, false, &stream(&entries));
        if tells_apart {
            unpacked.unwrap();
        } else {
            assert!(unpacked
                .unwrap_err()
                .contains("can't tell its name from another"));
        }
        let first = std::fs::read_to_string(scratch.landing().join("held/Readme")).unwrap();
        assert_eq!(first, "one");
    }

    #[test]
    fn an_agent_cannot_bring_in_what_is_closed_to_it() {
        for name in ["a/.env", "a/.git/config", "a/AGENTS.md"] {
            let scratch = scratch();
            let mut entries = vec![(EntryType::Directory, "a/", "", "")];
            if name.contains(".git/") {
                entries.push((EntryType::Directory, "a/.git/", "", ""));
            }
            entries.push((EntryType::Regular, name, "", "x"));
            let stream = stream(&entries);
            assert!(unpack(&scratch, true, &stream).is_err(), "{name}");
            unpack(&super::scratch(), false, &stream).unwrap();
        }
    }

    #[test]
    fn a_stream_that_breaks_off_is_an_error() {
        let whole = stream(&[
            (EntryType::Directory, "a/", "", ""),
            (EntryType::Regular, "a/x", "", "some words"),
        ]);
        assert!(unpack(&scratch(), false, &whole[..512 + 512 + 4]).is_err());
        assert!(unpack(&scratch(), false, &whole[..700]).is_err());
    }
}

#[test]
fn dates_keep_their_fraction_on_both_sides_of_1970() {
    use super::{pack::time_text, unpack::time_of};
    for time in [
        date(0, 0),
        date(1_700_000_000, 1),
        date(1, 999_999_999),
        UNIX_EPOCH - Duration::new(12, 500_000_000),
    ] {
        assert_eq!(time_of(&time_text(time)), Some(time));
    }
    assert_eq!(time_of("12"), Some(date(12, 0)));
    for odd in ["", "x", "1.x", "--1", "1.-5"] {
        assert_eq!(time_of(odd), None, "{odd}");
    }
}
