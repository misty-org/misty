//! What a move, a copy and a replacement must never lose, asked of every storage the same way.
use sources::{
    bytes::{ByteProvider, Stat},
    cloud::{CloudProvider, CloudSwap},
    sums::{Summed, Sums},
    SourceError,
};

use crate::{drives, s3, webdav};

type Put = Box<dyn Fn(&str, Option<&[u8]>)>;

/// A stand-in and what is in it, past the provider.
struct Stand {
    name: &'static str,
    provider: CloudProvider,
    put: Put,
    all: Box<dyn Fn() -> Vec<(String, Vec<u8>)>>,
}

impl Stand {
    fn put(&self, path: &str, bytes: &[u8]) {
        (self.put)(path, Some(bytes));
    }

    /// Every file, except those in a trash.
    fn files(&self) -> Vec<(String, String)> {
        (self.all)()
            .into_iter()
            .filter(|(path, _)| !path.starts_with(".trash/"))
            .map(|(path, bytes)| (path, String::from_utf8(bytes).unwrap()))
            .collect()
    }

    fn has(&self, files: &[(&str, &str)]) {
        let there = self.files();
        let there: Vec<(&str, &str)> = there
            .iter()
            .map(|(path, bytes)| (path.as_str(), bytes.as_str()))
            .collect();
        assert_eq!(there, files, "{}", self.name);
    }

    async fn stat(&self, path: &str) -> Stat {
        self.provider.stat(path).await.unwrap()
    }
}

fn drive(name: &'static str) -> Stand {
    let (_, answer) = drives::SERVICES
        .into_iter()
        .find(|(service, _)| *service == name)
        .unwrap();
    let (shelf, provider) = drives::start(name, answer);
    let look = shelf.clone();
    Stand {
        name,
        provider,
        put: Box::new(move |path, bytes| {
            shelf.lock().unwrap().put(path, bytes);
        }),
        all: Box::new(move || {
            let shelf = look.lock().unwrap();
            let paths = shelf.paths().into_iter();
            paths
                .filter(|path| !shelf.is_folder(path))
                .map(|path| {
                    let bytes = shelf.bytes(&path).to_vec();
                    (path, bytes)
                })
                .collect()
        }),
    }
}

fn bucket() -> Stand {
    let (bucket, provider) = s3::start();
    let look = bucket.clone();
    Stand {
        name: "s3",
        provider,
        put: Box::new(move |path, bytes| {
            let (key, bytes) = match bytes {
                Some(bytes) => (path.to_owned(), bytes.to_vec()),
                None => (format!("{path}/"), Vec::new()),
            };
            bucket.lock().unwrap().objects.insert(key, bytes);
        }),
        all: Box::new(move || {
            let bucket = look.lock().unwrap();
            let objects = bucket.objects.iter();
            objects
                .filter(|(key, _)| !key.ends_with('/'))
                .map(|(key, bytes)| (key.clone(), bytes.clone()))
                .collect()
        }),
    }
}

fn files_below(top: &std::path::Path, at: &std::path::Path, into: &mut Vec<(String, Vec<u8>)>) {
    for entry in std::fs::read_dir(at).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            files_below(top, &path, into);
        } else {
            let name = path.strip_prefix(top).unwrap().to_string_lossy();
            into.push((name.into_owned(), std::fs::read(&path).unwrap()));
        }
    }
}

fn dav() -> Stand {
    let dav = std::sync::Arc::new(webdav::Dav::start());
    let look = dav.clone();
    Stand {
        name: "webdav",
        provider: dav.provider(&[]),
        put: Box::new(move |path, bytes| {
            let path = dav.at(path);
            let folder = if bytes.is_some() {
                path.parent().unwrap()
            } else {
                &path
            };
            std::fs::create_dir_all(folder).unwrap();
            if let Some(bytes) = bytes {
                std::fs::write(&path, bytes).unwrap();
            }
        }),
        all: Box::new(move || {
            let mut found = Vec::new();
            let top = look.at("");
            files_below(&top, &top, &mut found);
            found.sort();
            found
        }),
    }
}

fn stands() -> Vec<Stand> {
    vec![
        bucket(),
        dav(),
        drive("gdrive"),
        drive("onedrive"),
        drive("dropbox"),
    ]
}

fn summed(from: &CloudProvider, to: &CloudProvider, bytes: &[u8]) -> Sums {
    let mut sums = Summed::of([from.sum_kind(), to.sum_kind()]);
    sums.update(bytes);
    sums.finish()
}

async fn send(to: &CloudProvider, path: &str, bytes: &[u8]) {
    let mut upload = to.upload(path, bytes.len() as u64).await.unwrap();
    upload.put(bytes.to_vec()).await.unwrap();
    upload.finish().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_copy_counts_only_once_its_bytes_are_known_to_be_there() {
    for stand in stands() {
        let provider = &stand.provider;
        let sums = summed(provider, provider, b"the plan");
        send(provider, "Work/plan.txt", b"the plan").await;
        let made = provider.confirm("Work/plan.txt", 8, &sums).await.unwrap();
        assert_eq!((made.path.as_str(), made.size), ("Work/plan.txt", 8));
        // Too short, or not there.
        assert!(provider.confirm("Work/plan.txt", 9, &sums).await.is_err());
        assert!(provider.confirm("Work/none.txt", 8, &sums).await.is_err());
        // The same size with other bytes shows wherever the storage gives a checksum.
        if provider.sum_kind().is_some() {
            send(provider, "Work/spoiled.txt", b"the plan").await;
            let said = provider.confirm("Work/spoiled.txt", 8, &sums).await;
            assert!(said.is_err(), "{}", stand.name);
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn originals_go_only_while_they_are_exactly_what_was_copied() {
    for stand in stands() {
        let provider = &stand.provider;
        (stand.put)("trip", None);
        stand.put("trip/a.jpg", b"aaa");
        stand.put("trip/b.jpg", b"b");
        stand.put("trip2/kept.jpg", b"kept");
        let copied = [
            stand.stat("trip").await,
            stand.stat("trip/a.jpg").await,
            stand.stat("trip/b.jpg").await,
        ];
        // One that wasn't copied is in there.
        assert!(provider.remove_copied(&copied[..2]).await.is_err());
        // One changed since it was copied.
        let mut older = copied.clone();
        older[1].etag = Some("another version".into());
        older[1].size += 1;
        assert!(provider.remove_copied(&older).await.is_err());
        stand.has(&[
            ("trip/a.jpg", "aaa"),
            ("trip/b.jpg", "b"),
            ("trip2/kept.jpg", "kept"),
        ]);
        provider.remove_copied(&copied).await.unwrap();
        stand.has(&[("trip2/kept.jpg", "kept")]);
        assert!(!provider.taken("trip").await.unwrap(), "{}", stand.name);
        // Asked again after a restart, they are gone already.
        provider.remove_copied(&copied).await.unwrap();
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_move_inside_a_storage_never_lands_on_something() {
    for stand in stands() {
        let provider = &stand.provider;
        stand.put("Work/plan.txt", b"mine");
        stand.put("Old/plan.txt", b"theirs");
        for moved in [
            provider.carry("Work/plan.txt", "Old/plan.txt").await,
            provider.carry_on("Work/plan.txt", "Old/plan.txt").await,
            provider.carry("Work", "Old").await,
        ] {
            assert!(
                matches!(moved, Err(SourceError::Taken(_))),
                "{}",
                stand.name
            );
        }
        assert!(provider.carry("Work", "Work/in/Work").await.is_err());
        stand.has(&[("Old/plan.txt", "theirs"), ("Work/plan.txt", "mine")]);
        // Into a folder that isn't there yet, and once more as after a restart.
        provider
            .carry("Work/plan.txt", "New/deep/plan.txt")
            .await
            .unwrap();
        provider
            .carry_on("Work/plan.txt", "New/deep/plan.txt")
            .await
            .unwrap();
        stand.has(&[("New/deep/plan.txt", "mine"), ("Old/plan.txt", "theirs")]);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_move_that_stops_leaves_the_original_whole_and_nothing_else() {
    for stand in stands() {
        let provider = &stand.provider;
        stand.put("stuck/a.jpg", b"a");
        stand.put("stuck/z-stuck.jpg", b"z");
        assert!(provider.carry("stuck", "Trips/new").await.is_err());
        stand.has(&[("stuck/a.jpg", "a"), ("stuck/z-stuck.jpg", "z")]);
        assert!(!provider.taken("Trips/new").await.unwrap());
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_bucket_goes_on_with_a_move_that_was_cut_off() {
    let stand = bucket();
    stand.put("trip/a.jpg", b"a");
    stand.put("trip/b.jpg", b"b");
    // One was copied, and neither original is gone yet.
    stand.put("new/a.jpg", b"a");
    stand.provider.carry_on("trip", "new").await.unwrap();
    stand.has(&[("new/a.jpg", "a"), ("new/b.jpg", "b")]);
    // What someone else put there is not taken for that copy.
    stand.put("trip/a.jpg", b"a");
    stand.put("other/a.jpg", b"x");
    assert!(stand.provider.carry_on("trip", "other").await.is_err());
    assert!(stand.files().contains(&("trip/a.jpg".into(), "a".into())));
    assert!(stand.files().contains(&("other/a.jpg".into(), "x".into())));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_replacement_that_fails_gives_the_old_item_back() {
    for stand in stands() {
        let provider = &stand.provider;
        stand.put("Work/plan.txt", b"old");
        stand.put("Work/new-stuck.txt", b"new");
        let was = stand.stat("Work/plan.txt").await;
        let both = [("Work/new-stuck.txt", "new"), ("Work/plan.txt", "old")];

        // The new one can't take the name.
        let mut swap = provider.swap_of("Work/plan.txt", "Work/new-stuck.txt", &was);
        let done = provider.swap(&mut swap, None, &mut |_| Ok(())).await;
        assert!(done.is_err(), "{}", stand.name);
        stand.has(&both);

        // Someone changed the old one after the person was asked about it.
        let mut seen = was.clone();
        seen.etag = Some("another version".into());
        seen.size += 1;
        let mut swap = provider.swap_of("Work/plan.txt", "Work/new-stuck.txt", &seen);
        let done = provider.swap(&mut swap, None, &mut |_| Ok(())).await;
        assert!(matches!(done, Err(SourceError::Changed)), "{}", stand.name);
        stand.has(&both);

        // Both names lead to one item, seen through two places.
        let mut swap = provider.swap_of("Work/plan.txt", "Work/plan.txt", &was);
        let done = provider
            .swap(&mut swap, Some((provider, &was)), &mut |_| Ok(()))
            .await;
        assert!(done.is_err(), "{}", stand.name);
        stand.has(&both);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_replacement_cut_off_between_its_two_moves_is_finished_by_the_next_try() {
    // Misty quit right after the old one stepped aside, before and after it noted that.
    for noted in [false, true] {
        for stand in stands() {
            let provider = &stand.provider;
            stand.put("Work/plan.txt", b"old");
            stand.put("Work/part.txt", b"new");
            let was = stand.stat("Work/plan.txt").await;
            let swap = provider.swap_of("Work/plan.txt", "Work/part.txt", &was);
            let mut saved = serde_json::to_value(&swap).unwrap();
            let held = saved["held"].as_str().unwrap().to_owned();
            saved["aside"] = noted.into();
            provider.carry("Work/plan.txt", &held).await.unwrap();
            let mut swap: CloudSwap = serde_json::from_value(saved).unwrap();
            // A try that finds it all done changes nothing.
            for _ in 0..2 {
                provider
                    .swap(&mut swap, None, &mut |_| Ok(()))
                    .await
                    .unwrap();
                stand.has(&[("Work/plan.txt", "new")]);
            }
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn giving_up_on_a_replacement_halfway_gives_the_old_item_its_name_back() {
    for stand in stands() {
        let provider = &stand.provider;
        stand.put("Work/plan.txt", b"old");
        stand.put("Work/part.txt", b"new");
        let was = stand.stat("Work/plan.txt").await;
        let swap = provider.swap_of("Work/plan.txt", "Work/part.txt", &was);
        let held = serde_json::to_value(&swap).unwrap()["held"].clone();
        provider
            .carry("Work/plan.txt", held.as_str().unwrap())
            .await
            .unwrap();
        provider.give_up_swap(&swap).await;
        stand.has(&[("Work/part.txt", "new"), ("Work/plan.txt", "old")]);
        // One that never began, or is done, stays as it is.
        provider.give_up_swap(&swap).await;
        stand.has(&[("Work/part.txt", "new"), ("Work/plan.txt", "old")]);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn clearing_a_stopped_copy_leaves_what_others_put_there() {
    for stand in stands() {
        let provider = &stand.provider;
        provider.make_folder("trip/day").await.unwrap();
        send(provider, "trip/a.jpg", b"aaa").await;
        send(provider, "trip/b.jpg", b"bbb").await;
        let mut made = [
            stand.stat("trip").await,
            stand.stat("trip/day").await,
            stand.stat("trip/a.jpg").await,
            stand.stat("trip/b.jpg").await,
        ];
        // Someone wrote over one of them, and put another in the folder.
        made[3].etag = Some("another version".into());
        made[3].size += 1;
        stand.put("trip/theirs.jpg", b"theirs");
        provider.clear_made(&made).await;
        stand.has(&[("trip/b.jpg", "bbb"), ("trip/theirs.jpg", "theirs")]);
        assert!(!provider.taken("trip/day").await.unwrap(), "{}", stand.name);
    }
}
