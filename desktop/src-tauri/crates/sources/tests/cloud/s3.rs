use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};

use sources::{
    bytes::ByteProvider,
    cloud::{CloudProvider, Upload},
    store,
    sums::{Sum, SumKind},
    SourceError,
};

use crate::fake::{self, Answer, Request};

#[derive(Default)]
pub(crate) struct Bucket {
    pub(crate) objects: BTreeMap<String, Vec<u8>>,
    parts: BTreeMap<u32, Vec<u8>>,
    asked: Vec<String>,
}

fn etag(bytes: &[u8]) -> String {
    let mut sum = Sum::new(SumKind::Md5);
    sum.update(bytes);
    format!("\"{}\"", sum.finish())
}

const DATE: &str = "Mon, 01 Jan 2024 00:00:00 GMT";

fn listing(bucket: &Bucket, request: &Request) -> Answer {
    let prefix = request.query("prefix").unwrap_or_default();
    let flat = request.query("delimiter").unwrap_or_default().is_empty();
    let mut files = String::new();
    let mut folders = std::collections::BTreeSet::new();
    for (key, bytes) in &bucket.objects {
        let Some(rest) = key.strip_prefix(&prefix) else {
            continue;
        };
        match rest.split_once('/') {
            Some((folder, _)) if !flat => {
                folders.insert(format!("{prefix}{folder}/"));
            }
            _ => files.push_str(&format!(
                "<Contents><Key>{key}</Key><LastModified>2024-01-01T00:00:00.000Z</LastModified><ETag>{}</ETag><Size>{}</Size></Contents>",
                etag(bytes),
                bytes.len()
            )),
        }
    }
    for folder in folders {
        files.push_str(&format!(
            "<CommonPrefixes><Prefix>{folder}</Prefix></CommonPrefixes>"
        ));
    }
    Answer::new(
        200,
        format!("<ListBucketResult><IsTruncated>false</IsTruncated>{files}</ListBucketResult>"),
    )
}

fn answer(bucket: &mut Bucket, request: &Request) -> Answer {
    bucket.asked.push(format!(
        "{} {} {}",
        request.method,
        request.path,
        request.header("if-none-match").unwrap_or("")
    ));
    let signed = request
        .header("authorization")
        .is_some_and(|value| value.starts_with("AWS4-HMAC-SHA256 Credential=key/"));
    if !signed {
        return Answer::new(403, "");
    }
    let place = request.place();
    let Some(key) = place.strip_prefix("/pictures/").map(str::to_owned) else {
        return listing(bucket, request);
    };
    if request.query("list-type").is_some() {
        return listing(bucket, request);
    }
    let in_use = bucket.objects.contains_key(&key) && request.header("if-none-match") == Some("*");
    match request.method.as_str() {
        "HEAD" | "GET" => match bucket.objects.get(&key) {
            Some(bytes) if request.method == "HEAD" => Answer::new(200, "")
                .with("Content-Length", bytes.len().to_string())
                .with("ETag", etag(bytes))
                .with("Last-Modified", DATE),
            Some(bytes) => Answer::file(request, bytes).with("ETag", etag(bytes)),
            None => Answer::new(404, ""),
        },
        "PUT" if request.query("partNumber").is_some() => {
            let number = request.query("partNumber").unwrap().parse().unwrap();
            bucket.parts.insert(number, request.body.clone());
            Answer::new(200, "").with("ETag", etag(&request.body))
        }
        "PUT" if in_use => Answer::new(412, ""),
        "PUT" => {
            let bytes = match request.header("x-amz-copy-source") {
                Some(from) => {
                    let from = fake::decode(from);
                    let from = from.trim_start_matches('/').trim_start_matches("pictures/");
                    if store::name_of(from).contains("stuck") {
                        return Answer::new(403, "");
                    }
                    bucket.objects[from].clone()
                }
                None if key.contains("spoiled") => {
                    request.body.iter().map(|byte| byte ^ 1).collect()
                }
                None => request.body.clone(),
            };
            let tag = etag(&bytes);
            bucket.objects.insert(key, bytes);
            Answer::new(200, format!("<CopyObjectResult><ETag>{tag}</ETag></CopyObjectResult>"))
                .with("ETag", tag)
        }
        "POST" if request.query("uploads").is_some() => Answer::new(
            200,
            "<InitiateMultipartUploadResult><UploadId>up</UploadId></InitiateMultipartUploadResult>",
        ),
        "POST" if in_use => Answer::new(412, ""),
        "POST" => {
            let whole: Vec<u8> = std::mem::take(&mut bucket.parts)
                .into_values()
                .flatten()
                .collect();
            let tag = etag(&whole);
            bucket.objects.insert(key, whole);
            Answer::new(
                200,
                format!("<CompleteMultipartUploadResult><ETag>{tag}</ETag></CompleteMultipartUploadResult>"),
            )
        }
        "DELETE" if request.query("uploadId").is_some() => {
            bucket.parts.clear();
            Answer::new(204, "")
        }
        "DELETE" => {
            bucket.objects.remove(&key);
            Answer::new(204, "")
        }
        _ => Answer::new(405, ""),
    }
}

pub(crate) fn start() -> (Arc<Mutex<Bucket>>, CloudProvider) {
    let bucket = Arc::new(Mutex::new(Bucket::default()));
    let held = bucket.clone();
    let endpoint = fake::serve(move |request| answer(&mut held.lock().unwrap(), request));
    let options = BTreeMap::from([
        ("bucket".to_owned(), "pictures".to_owned()),
        ("endpoint".to_owned(), endpoint),
    ]);
    let secrets = BTreeMap::from([
        ("access_key_id".to_owned(), "key".to_owned()),
        ("secret_access_key".to_owned(), "secret".to_owned()),
    ]);
    let provider = CloudProvider::from_parts("s3", "", &options, &secrets).unwrap();
    (bucket, provider)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_bucket_lists_reads_and_takes_new_files_only_under_free_names() {
    let (bucket, provider) = start();
    provider.check().await.unwrap();
    let mut upload = provider.upload("notes/plan.md", 5).await.unwrap();
    upload.put(b"first".to_vec()).await.unwrap();
    upload.finish().await.unwrap();
    assert!(matches!(
        provider.upload("notes/plan.md", 5).await,
        Err(SourceError::Taken(name)) if name == "plan.md"
    ));
    // The name is taken between the look and the write.
    let mut late = provider.upload("notes/late.md", 4).await.unwrap();
    bucket
        .lock()
        .unwrap()
        .objects
        .insert("notes/late.md".into(), b"theirs".to_vec());
    late.put(b"mine".to_vec()).await.unwrap();
    assert!(matches!(late.finish().await, Err(SourceError::Taken(_))));
    assert_eq!(bucket.lock().unwrap().objects["notes/late.md"], b"theirs");

    let stat = provider.stat("notes/plan.md").await.unwrap();
    assert_eq!((stat.size, stat.modified), (5, 1_704_067_200_000));
    assert!(stat.etag.is_some());
    assert!(provider.stat("notes").await.unwrap().folder);
    assert_eq!(
        provider.read_range("notes/plan.md", 1, 3).await.unwrap(),
        b"irs"
    );
    let listed: Vec<_> = provider
        .list("notes")
        .await
        .unwrap()
        .into_iter()
        .map(|item| (item.path, item.size))
        .collect();
    assert_eq!(
        listed,
        [("notes/late.md".into(), 6), ("notes/plan.md".into(), 5)]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_big_file_goes_up_in_pieces_and_still_never_lands_on_another() {
    let (bucket, provider) = start();
    let whole: Vec<u8> = (0..20_000_000u32).map(|n| n as u8).collect();
    async fn send(provider: &CloudProvider, whole: &[u8]) -> Upload {
        let mut upload = provider
            .upload("film.mov", whole.len() as u64)
            .await
            .unwrap();
        for chunk in whole.chunks(4 * 1024 * 1024) {
            upload.put(chunk.to_vec()).await.unwrap();
        }
        upload
    }
    send(&provider, &whole).await.finish().await.unwrap();
    assert!(bucket.lock().unwrap().objects["film.mov"] == whole);
    assert!(bucket
        .lock()
        .unwrap()
        .asked
        .iter()
        .any(|line| line.starts_with("POST")
            && line.contains("uploadId=up")
            && line.ends_with('*')));
    bucket.lock().unwrap().objects.clear();
    let late = send(&provider, &whole).await;
    bucket
        .lock()
        .unwrap()
        .objects
        .insert("film.mov".into(), b"theirs".to_vec());
    assert!(matches!(late.finish().await, Err(SourceError::Taken(_))));
    assert_eq!(bucket.lock().unwrap().objects["film.mov"], b"theirs");
}

#[tokio::test(flavor = "multi_thread")]
async fn renames_and_deletes_copy_first_and_keep_everything() {
    let (bucket, provider) = start();
    for (key, bytes) in [("trip/", ""), ("trip/a.jpg", "a"), ("trip/day/b.jpg", "b")] {
        bucket
            .lock()
            .unwrap()
            .objects
            .insert(key.into(), bytes.into());
    }
    assert_eq!(provider.rename("trip", "Holiday").await.unwrap(), "Holiday");
    let keys = |bucket: &Mutex<Bucket>| -> Vec<String> {
        let bucket = bucket.lock().unwrap();
        bucket
            .objects
            .keys()
            .filter(|key| !key.ends_with('/'))
            .cloned()
            .collect()
    };
    assert_eq!(keys(&bucket), ["Holiday/a.jpg", "Holiday/day/b.jpg"]);
    bucket
        .lock()
        .unwrap()
        .objects
        .insert("Holiday2/kept.jpg".into(), b"k".to_vec());
    assert!(!provider.keeps_trash());
    provider.delete("Holiday/a.jpg").await.unwrap();
    let walked: Vec<_> = provider
        .walk()
        .await
        .unwrap()
        .into_iter()
        .filter(|item| !item.folder)
        .map(|item| item.path)
        .collect();
    assert_eq!(walked, ["Holiday/day/b.jpg", "Holiday2/kept.jpg"]);
    provider.delete("Holiday").await.unwrap();
    assert_eq!(keys(&bucket), ["Holiday2/kept.jpg"]);
    assert!(matches!(
        provider.delete("Holiday").await,
        Err(SourceError::Missing)
    ));
    assert!(provider.delete("/").await.is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_and_a_folder_of_one_name_are_never_taken_for_each_other() {
    let keys = |bucket: &Mutex<Bucket>| -> Vec<String> {
        bucket.lock().unwrap().objects.keys().cloned().collect()
    };
    let filled = || {
        let (bucket, provider) = start();
        for key in ["photos", "photos/x.jpg"] {
            let mut bucket = bucket.lock().unwrap();
            bucket.objects.insert(key.into(), key.into());
        }
        (bucket, provider)
    };

    let (bucket, provider) = filled();
    // Which one isn't said, so nothing goes.
    assert!(provider.delete("photos").await.is_err());
    assert!(provider.rename("photos", "pictures").await.is_err());
    assert!(provider.only_one("photos").await.is_err());
    assert_eq!(keys(&bucket), ["photos", "photos/x.jpg"]);
    provider.delete_as("photos", Some(true)).await.unwrap();
    assert_eq!(keys(&bucket), ["photos"]);
    assert!(provider.only_one("photos").await.is_ok());

    let (bucket, provider) = filled();
    provider.delete_as("photos", Some(false)).await.unwrap();
    assert_eq!(keys(&bucket), ["photos/x.jpg"]);

    let (bucket, provider) = filled();
    provider
        .rename_as("photos", "trip", Some(true))
        .await
        .unwrap();
    // The empty mark keeps the folder there once its last file is gone.
    assert_eq!(keys(&bucket), ["photos", "trip/", "trip/x.jpg"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_wrong_key_is_refused_in_plain_words() {
    let endpoint =
        fake::serve(|_| Answer::new(403, "<Error><Message>key AKIA is wrong</Message></Error>"));
    let provider = CloudProvider::from_parts(
        "s3",
        "",
        &BTreeMap::from([
            ("bucket".to_owned(), "b".to_owned()),
            ("endpoint".to_owned(), endpoint),
        ]),
        &BTreeMap::from([
            ("access_key_id".to_owned(), "AKIA".to_owned()),
            ("secret_access_key".to_owned(), "s".to_owned()),
        ]),
    )
    .unwrap();
    assert_eq!(
        provider.check().await.unwrap_err().to_string(),
        "The storage refused: check the account's access."
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_name_told_from_another_only_by_its_spaces_is_never_taken_for_it() {
    let (bucket, provider) = start();
    let put = |key: &str, bytes: &str| {
        let mut bucket = bucket.lock().unwrap();
        bucket.objects.insert(key.into(), bytes.into());
    };
    for (key, bytes) in [
        ("report.txt", "plain"),
        ("report.txt ", "spaced"),
        (" report.txt", "led"),
        ("trip/a.txt", "a"),
        ("trip/a.txt ", "a spaced"),
        ("trip//a.txt", "a doubled"),
    ] {
        put(key, bytes);
    }
    let before = bucket.lock().unwrap().objects.clone();
    for name in ["report.txt ", " report.txt", "report.txt\n"] {
        for refused in [
            provider.delete(name).await,
            provider.rename(name, "new.txt").await.map(drop),
            provider.stat(name).await.map(drop),
            provider.read_range(name, 0, 9).await.map(drop),
            provider.upload(name, 1).await.map(drop),
        ] {
            let said = refused.unwrap_err().to_string();
            assert!(said.contains("Rename it in the storage itself"), "{said}");
        }
    }
    // A folder holding such a name is left whole.
    assert!(provider.delete("trip").await.is_err());
    assert!(provider.rename("trip", "Holiday").await.is_err());
    assert_eq!(bucket.lock().unwrap().objects, before);
    // The other one is still reached, and only it.
    provider.delete("report.txt").await.unwrap();
    let left = bucket.lock().unwrap().objects.clone();
    assert!(!left.contains_key("report.txt") && left.contains_key("report.txt "));
}
