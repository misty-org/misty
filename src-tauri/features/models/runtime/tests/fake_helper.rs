use std::collections::BTreeMap;
use std::io::{BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use agents_link::{ChannelReader, ChannelWriter, Link, Priority, Service};

use models_runtime::protocol::{
    bytes_to_floats, floats_to_bytes, read_frame, vectors_to_bytes, write_frame, Answer, Reply,
    Request,
};
use models_runtime::{reason, use_worker, ModelsClient, Recipe};

const MARKER: &str = "fake-helper";

fn main() {
    let tests: &[(&str, fn())] = &[
        (
            "before_the_helper_is_known_it_is_missing",
            before_the_helper_is_known_it_is_missing,
        ),
        (
            "a_recipe_with_a_problem_never_starts_the_helper",
            a_recipe_with_a_problem_never_starts_the_helper,
        ),
        (
            "a_folder_that_isnt_there_is_a_model_error",
            a_folder_that_isnt_there_is_a_model_error,
        ),
        (
            "the_helper_opens_the_model_as_the_recipe_says",
            the_helper_opens_the_model_as_the_recipe_says,
        ),
        (
            "text_is_embedded_in_one_call_per_batch",
            text_is_embedded_in_one_call_per_batch,
        ),
        (
            "a_reply_of_the_wrong_shape_is_a_failure",
            a_reply_of_the_wrong_shape_is_a_failure,
        ),
        (
            "pictures_are_read_here_and_sent_as_the_payload",
            pictures_are_read_here_and_sent_as_the_payload,
        ),
        (
            "a_picture_that_cant_be_read_never_reaches_the_helper",
            a_picture_that_cant_be_read_never_reaches_the_helper,
        ),
        ("labels_come_back_ranked", labels_come_back_ranked),
        (
            "speech_comes_back_as_samples_at_its_rate",
            speech_comes_back_as_samples_at_its_rate,
        ),
        (
            "an_error_from_the_helper_is_passed_on",
            an_error_from_the_helper_is_passed_on,
        ),
        (
            "a_helper_that_stops_is_started_again_on_the_next_call",
            a_helper_that_stops_is_started_again_on_the_next_call,
        ),
        (
            "a_model_the_helper_refuses_never_opens",
            a_model_the_helper_refuses_never_opens,
        ),
        (
            "an_open_answered_wrongly_is_a_model_error",
            an_open_answered_wrongly_is_a_model_error,
        ),
        (
            "a_helper_that_says_nothing_is_a_model_error",
            a_helper_that_says_nothing_is_a_model_error,
        ),
        (
            "the_model_used_least_lately_closes_to_make_room",
            the_model_used_least_lately_closes_to_make_room,
        ),
    ];
    let filter: Vec<String> = std::env::args()
        .skip(1)
        .filter(|arg| !arg.starts_with('-'))
        .collect();
    let mut ran = 0;
    for (name, test) in tests {
        if !filter.is_empty() && !filter.iter().any(|wanted| name.contains(wanted.as_str())) {
            continue;
        }
        test();
        ran += 1;
        println!("test {name} ... ok");
    }
    println!("\ntest result: ok. {ran} passed");
}

fn answer(output: &mut impl Write, answer: Result<Answer, String>, payload: &[u8]) {
    write_frame(output, &Reply { answer }, payload).expect("the app reads the reply");
}

fn serve(input: impl Read, mut output: impl Write) {
    let mut input = BufReader::new(input);
    let mut mode;
    let mut opened = false;
    while let Ok(Some((request, payload))) = read_frame::<Request>(&mut input) {
        match request {
            Request::Open { recipe, dir, files } => match {
                mode = std::fs::read_to_string(dir.join(MARKER))
                    .unwrap_or_default()
                    .trim()
                    .to_owned();
                mode.as_str()
            } {
                "refuse" => answer(&mut output, Err("no such model".into()), &[]),
                "wrong_open" => answer(&mut output, Ok(Answer::Vector { width: 1 }), &[]),
                "silent" => return,
                _ if opened => answer(&mut output, Err("opened twice".into()), &[]),
                _ if files.get("model").map(String::as_str) != Some("model.onnx") => {
                    answer(&mut output, Err("files".into()), &[])
                }
                _ if recipe.text.is_none() => answer(&mut output, Err("recipe".into()), &[]),
                _ => {
                    opened = true;
                    let opens = std::fs::read_to_string(dir.join("opens")).unwrap_or_default();
                    std::fs::write(dir.join("opens"), format!("{opens}x")).unwrap();
                    answer(&mut output, Ok(Answer::Opened), &[])
                }
            },
            Request::EmbedText { texts, query } => {
                if texts.iter().any(|text| text == "crash") {
                    return;
                }
                if texts.iter().any(|text| text == "short") {
                    answer(
                        &mut output,
                        Ok(Answer::Vectors { count: 1, width: 2 }),
                        &[0; 8],
                    );
                    continue;
                }
                if texts.iter().any(|text| text == "refuse") {
                    answer(&mut output, Err(reason("text")), &[]);
                    continue;
                }
                let vectors: Vec<Vec<f32>> = texts
                    .iter()
                    .map(|text| vec![text.len() as f32, if query { 1.0 } else { 0.0 }])
                    .collect();
                let count = vectors.len();
                answer(
                    &mut output,
                    Ok(Answer::Vectors { count, width: 2 }),
                    &vectors_to_bytes(&vectors),
                );
            }
            Request::EmbedPicture => {
                let vector: Vec<f32> = payload.iter().map(|byte| f32::from(*byte)).collect();
                let width = if payload.first() == Some(&0xff) {
                    vector.len() + 1
                } else {
                    vector.len()
                };
                answer(
                    &mut output,
                    Ok(Answer::Vector { width }),
                    &floats_to_bytes(&vector),
                );
            }
            Request::Label { labels, top } => {
                let mut ranked: Vec<(String, f32)> = labels
                    .into_iter()
                    .map(|label| {
                        let score = label.len() as f32 / 10.0;
                        (label, score)
                    })
                    .collect();
                ranked.sort_by(|a, b| b.1.total_cmp(&a.1));
                ranked.truncate(top);
                answer(&mut output, Ok(Answer::Labels { labels: ranked }), &[]);
            }
            Request::Caption => {
                let text = format!("A picture of {} bytes", payload.len());
                answer(&mut output, Ok(Answer::Caption { text }), &[]);
            }
            Request::Speak {
                text,
                voice,
                language,
                speed,
            } => {
                if text == "odd" {
                    answer(&mut output, Ok(Answer::Speech { rate: 24_000 }), &[1, 2, 3]);
                    continue;
                }
                let samples = vec![
                    text.len() as f32,
                    voice.len() as f32,
                    language.map_or(0.0, |language| language.len() as f32),
                    speed,
                ];
                answer(
                    &mut output,
                    Ok(Answer::Speech { rate: 24_000 }),
                    &floats_to_bytes(&samples),
                );
            }
        }
    }
}

fn connect(priority: Priority) -> Result<(ChannelReader, ChannelWriter), String> {
    static LINK: Mutex<Option<Arc<Link>>> = Mutex::new(None);
    let mut link = LINK.lock().unwrap();
    if link.is_none() {
        let (worker_in, misty_in) = std::io::pipe().unwrap();
        let (misty_out, worker_out) = std::io::pipe().unwrap();
        std::thread::spawn(move || {
            agents_link::serve(worker_in, worker_out, |service, _, reader, writer| {
                assert_eq!(service, Service::Models);
                serve(reader, writer);
            });
        });
        *link = Some(Link::new(misty_in, misty_out, || {}).unwrap());
    }
    link.as_ref()
        .unwrap()
        .open(Service::Models, priority)
        .map_err(|error| error.to_string())
}

struct Folder(PathBuf);

impl Folder {
    fn new(mode: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("misty-models-fake-{}-{}", std::process::id(), mode));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(MARKER), mode).unwrap();
        Self(dir)
    }

    fn file(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.0.join(name);
        std::fs::write(&path, bytes).unwrap();
        path
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn text_recipe() -> Recipe {
    serde_json::from_str(r#"{"text": {}}"#).unwrap()
}

fn files() -> BTreeMap<String, String> {
    BTreeMap::from([("model".to_string(), "model.onnx".to_string())])
}

fn start(folder: &Folder) -> Result<ModelsClient, String> {
    ModelsClient::start(&folder.0, &text_recipe(), &files())
}

fn before_the_helper_is_known_it_is_missing() {
    let folder = Folder::new("normal");
    assert_eq!(start(&folder).err(), Some(reason("missing")));
    use_worker(connect);
}

fn a_recipe_with_a_problem_never_starts_the_helper() {
    let folder = Folder::new("normal");
    let error = ModelsClient::start(&folder.0, &Recipe::default(), &files()).err();
    assert_eq!(error, Some(reason("kind")));
    let speech_and_text: Recipe = serde_json::from_str(
        r#"{"text": {}, "speech": {"voices": [{"key": "a", "speaker": "a", "name": "A"}]}}"#,
    )
    .unwrap();
    let error = ModelsClient::start(&folder.0, &speech_and_text, &files()).err();
    assert_eq!(error, Some(reason("kind")));
}

fn a_folder_that_isnt_there_is_a_model_error() {
    let folder = Folder::new("normal");
    let missing = folder.0.join("not-here");
    let error = ModelsClient::start(&missing, &text_recipe(), &files()).err();
    assert_eq!(error, Some(reason("model")));
    let file = folder.file("a-file", b"x");
    let error = ModelsClient::start(&file, &text_recipe(), &files()).err();
    assert_eq!(error, Some(reason("model")));
}

fn the_helper_opens_the_model_as_the_recipe_says() {
    let folder = Folder::new("normal");
    let started = start(&folder);
    assert!(started.is_ok(), "{:?}", started.err());
    let wrong_files = BTreeMap::from([("model".to_string(), "other.onnx".to_string())]);
    let error = ModelsClient::start(&folder.0, &text_recipe(), &wrong_files).err();
    assert_eq!(error, Some("files".to_string()));
}

fn text_is_embedded_in_one_call_per_batch() {
    let folder = Folder::new("normal");
    let mut client = start(&folder).unwrap();
    assert_eq!(client.embed_text(&[], true), Ok(Vec::new()));
    let texts = vec!["one".to_string(), "three".to_string()];
    assert_eq!(
        client.embed_text(&texts, true),
        Ok(vec![vec![3.0, 1.0], vec![5.0, 1.0]])
    );
    assert_eq!(
        client.embed_text(&texts[..1], false),
        Ok(vec![vec![3.0, 0.0]])
    );
}

fn a_reply_of_the_wrong_shape_is_a_failure() {
    let folder = Folder::new("normal");
    let mut client = start(&folder).unwrap();
    let texts = vec!["short".to_string(), "two".to_string()];
    assert_eq!(client.embed_text(&texts, true), Err(reason("failed")));
    let odd = folder.file("odd.png", &[0xff, 1, 2]);
    assert_eq!(client.embed_picture(&odd), Err(reason("failed")));
    assert_eq!(client.speak("odd", "a", None, 1.0), Err(reason("failed")));
    assert_eq!(
        client.embed_text(&["fine".to_string()], true),
        Ok(vec![vec![4.0, 1.0]])
    );
}

fn pictures_are_read_here_and_sent_as_the_payload() {
    let folder = Folder::new("normal");
    let mut client = start(&folder).unwrap();
    let picture = folder.file("dog.png", &[1, 2, 3]);
    assert_eq!(client.embed_picture(&picture), Ok(vec![1.0, 2.0, 3.0]));
    assert_eq!(
        client.caption(&picture),
        Ok("A picture of 3 bytes".to_string())
    );
}

fn a_picture_that_cant_be_read_never_reaches_the_helper() {
    let folder = Folder::new("normal");
    let mut client = start(&folder).unwrap();
    let empty = folder.file("empty.png", &[]);
    assert_eq!(client.embed_picture(&empty), Err(reason("picture")));
    assert_eq!(
        client.caption(&folder.0.join("gone.png")),
        Err(reason("picture"))
    );
    let labels = vec!["cat".to_string()];
    assert_eq!(client.label(&empty, &labels, 1), Err(reason("picture")));
}

fn labels_come_back_ranked() {
    let folder = Folder::new("normal");
    let mut client = start(&folder).unwrap();
    let picture = folder.file("dog.png", &[7]);
    assert_eq!(client.label(&picture, &[], 3), Ok(Vec::new()));
    let labels = vec![
        "cat".to_string(),
        "a long dog".to_string(),
        "bird".to_string(),
    ];
    assert_eq!(client.label(&picture, &labels, 0), Ok(Vec::new()));
    let ranked = client.label(&picture, &labels, 2).unwrap();
    let names: Vec<&str> = ranked.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["a long dog", "bird"]);
}

fn speech_comes_back_as_samples_at_its_rate() {
    let folder = Folder::new("normal");
    let mut client = start(&folder).unwrap();
    let (samples, rate) = client.speak("hello", "ava", Some("en"), 1.5).unwrap();
    assert_eq!(rate, 24_000);
    assert_eq!(samples, vec![5.0, 3.0, 2.0, 1.5]);
    let (samples, _) = client.speak("hi", "ava", None, 1.0).unwrap();
    assert_eq!(samples[2], 0.0);
    assert_eq!(bytes_to_floats(&floats_to_bytes(&samples)), samples);
}

fn an_error_from_the_helper_is_passed_on() {
    let folder = Folder::new("normal");
    let mut client = start(&folder).unwrap();
    assert_eq!(
        client.embed_text(&["refuse".to_string()], false),
        Err(reason("text"))
    );
    assert_eq!(
        client.embed_text(&["ok".to_string()], false),
        Ok(vec![vec![2.0, 0.0]])
    );
}

fn a_helper_that_stops_is_started_again_on_the_next_call() {
    let folder = Folder::new("normal");
    let mut client = start(&folder).unwrap();
    assert_eq!(
        client.embed_text(&["crash".to_string()], true),
        Err(reason("failed"))
    );
    assert_eq!(
        client.embed_text(&["again".to_string()], true),
        Ok(vec![vec![5.0, 1.0]])
    );
    std::fs::remove_dir_all(&folder.0).unwrap();
    assert!(!Path::new(&folder.0).exists());
    assert_eq!(
        client.embed_text(&["ok".to_string()], true),
        Ok(vec![vec![2.0, 1.0]])
    );
}

fn a_model_the_helper_refuses_never_opens() {
    let folder = Folder::new("refuse");
    assert_eq!(start(&folder).err(), Some("no such model".to_string()));
}

fn an_open_answered_wrongly_is_a_model_error() {
    let folder = Folder::new("wrong_open");
    assert_eq!(start(&folder).err(), Some(reason("model")));
}

fn a_helper_that_says_nothing_is_a_model_error() {
    let folder = Folder::new("silent");
    assert_eq!(start(&folder).err(), Some(reason("model")));
}

fn the_model_used_least_lately_closes_to_make_room() {
    use_worker(connect);
    let folders: Vec<Folder> = (0..4).map(|n| Folder::new(&format!("room{n}"))).collect();
    let opens = |folder: &Folder| {
        std::fs::read_to_string(folder.0.join("opens"))
            .unwrap_or_default()
            .len()
    };
    let mut clients: Vec<ModelsClient> = folders
        .iter()
        .map(|folder| start(folder).unwrap())
        .collect();
    assert_eq!(folders.iter().map(opens).collect::<Vec<_>>(), [1, 1, 1, 1]);
    assert!(clients[0].embed_text(&["again".to_string()], false).is_ok());
    assert_eq!(opens(&folders[0]), 2);
    assert!(clients[3].embed_text(&["kept".to_string()], false).is_ok());
    assert_eq!(opens(&folders[3]), 1);
}
