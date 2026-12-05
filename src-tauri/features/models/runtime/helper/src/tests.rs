pub(crate) mod onnx;

use sherpa_onnx as _;

use std::collections::BTreeMap;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use image::{ImageFormat, Rgb, RgbImage};
use models_runtime::protocol::{bytes_to_floats, bytes_to_vectors, Answer, Request};
use models_runtime::{reason, Recipe};

use onnx::{floats, ints, node, value, Attribute, Dim, FLOAT, INT64};

use crate::{answer, Open};

pub(crate) const WORDS: [&str; 7] = ["[PAD]", "a", "cat", "sits", "</s>", "big", "dog"];

pub(crate) struct Folder(pub(crate) PathBuf);

impl Folder {
    pub(crate) fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "misty-models-helper-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    pub(crate) fn put(&self, name: &str, bytes: impl AsRef<[u8]>) {
        std::fs::write(self.0.join(name), bytes).unwrap();
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn text_model(input: &'static str) -> Vec<u8> {
    onnx::model(
        vec![
            node("Cast", vec![input], "ids").with(Attribute::Int("to", FLOAT)),
            node("Unsqueeze", vec!["ids", "last"], "column"),
            node("Mul", vec!["column", "weight"], "scaled"),
            node("Add", vec!["scaled", "bias"], "last_hidden_state"),
        ],
        vec![
            ints("last", vec![1], vec![-1]),
            floats("weight", vec![1, 1, 3], vec![1.0, 0.0, 0.0]),
            floats("bias", vec![1, 1, 3], vec![0.0, 0.0, 1.0]),
        ],
        vec![
            value(input, INT64, vec![Dim::Named("rows"), Dim::Named("tokens")]),
            value(
                "attention_mask",
                INT64,
                vec![Dim::Named("rows"), Dim::Named("tokens")],
            ),
        ],
        vec![value(
            "last_hidden_state",
            FLOAT,
            vec![Dim::Named("rows"), Dim::Named("tokens"), Dim::Fixed(3)],
        )],
    )
}

fn picture_model() -> Vec<u8> {
    onnx::model(
        vec![node("ReduceMean", vec!["pixel_values"], "pooler_output")
            .with(Attribute::Ints("axes", vec![2, 3]))
            .with(Attribute::Int("keepdims", 0))],
        Vec::new(),
        vec![value(
            "pixel_values",
            FLOAT,
            vec![
                Dim::Fixed(1),
                Dim::Fixed(3),
                Dim::Named("h"),
                Dim::Named("w"),
            ],
        )],
        vec![value(
            "pooler_output",
            FLOAT,
            vec![Dim::Fixed(1), Dim::Fixed(3)],
        )],
    )
}

fn caption_encoder() -> Vec<u8> {
    onnx::model(
        vec![node(
            "Reshape",
            vec!["pixel_values", "shape"],
            "last_hidden_state",
        )],
        vec![ints("shape", vec![3], vec![1, -1, 3])],
        vec![value(
            "pixel_values",
            FLOAT,
            vec![
                Dim::Fixed(1),
                Dim::Fixed(3),
                Dim::Named("h"),
                Dim::Named("w"),
            ],
        )],
        vec![value(
            "last_hidden_state",
            FLOAT,
            vec![Dim::Fixed(1), Dim::Named("length"), Dim::Fixed(3)],
        )],
    )
}

fn caption_decoder(extra: Option<&'static str>) -> Vec<u8> {
    let mut inputs = vec![
        value("input_ids", INT64, vec![Dim::Fixed(1), Dim::Named("steps")]),
        value(
            "encoder_hidden_states",
            FLOAT,
            vec![Dim::Fixed(1), Dim::Named("length"), Dim::Fixed(3)],
        ),
    ];
    if let Some(name) = extra {
        inputs.push(value(name, INT64, vec![Dim::Fixed(1), Dim::Named("steps")]));
    }
    onnx::model(
        vec![
            node("Add", vec!["input_ids", "one"], "following"),
            node("OneHot", vec!["following", "depth", "values"], "logits")
                .with(Attribute::Int("axis", -1)),
        ],
        vec![
            ints("one", vec![1], vec![1]),
            ints("depth", vec![1], vec![WORDS.len() as i64]),
            floats("values", vec![2], vec![0.0, 1.0]),
        ],
        inputs,
        vec![value(
            "logits",
            FLOAT,
            vec![
                Dim::Fixed(1),
                Dim::Named("steps"),
                Dim::Fixed(WORDS.len() as i64),
            ],
        )],
    )
}

fn red_picture() -> Vec<u8> {
    let mut bytes = Vec::new();
    RgbImage::from_pixel(8, 8, Rgb([255, 0, 0]))
        .write_to(&mut Cursor::new(&mut bytes), ImageFormat::Png)
        .unwrap();
    bytes
}

fn names(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(role, file)| (role.to_string(), file.to_string()))
        .collect()
}

fn opened(folder: &Folder, recipe: &str, files: &[(&str, &str)]) -> Option<Open> {
    let mut model = None;
    let request = Request::Open {
        recipe: serde_json::from_str::<Recipe>(recipe).unwrap(),
        dir: folder.0.clone(),
        files: names(files),
    };
    let (reply, bytes) = answer(&mut model, request, &[]);
    assert_eq!(reply, Ok(Answer::Opened));
    assert!(bytes.is_empty());
    model
}

fn text_folder() -> Folder {
    let folder = Folder::new();
    folder.put("model.onnx", text_model("input_ids"));
    folder.put("tokenizer.json", onnx::word_tokenizer(&WORDS));
    folder
}

const TEXT_FILES: [(&str, &str); 2] = [("model", "model.onnx"), ("tokenizer", "tokenizer.json")];

fn embedded(model: &mut Option<Open>, texts: &[&str], query: bool) -> Vec<Vec<f32>> {
    let request = Request::EmbedText {
        texts: texts.iter().map(|text| text.to_string()).collect(),
        query,
    };
    match answer(model, request, &[]) {
        (Ok(Answer::Vectors { count, width }), bytes) => {
            assert_eq!(count, texts.len());
            bytes_to_vectors(&bytes, count, width).unwrap()
        }
        other => panic!("{other:?}"),
    }
}

fn unit(values: [f32; 3]) -> [f32; 3] {
    let length = values.iter().map(|value| value * value).sum::<f32>().sqrt();
    values.map(|value| value / length)
}

fn close(left: &[f32], right: &[f32]) {
    assert_eq!(left.len(), right.len(), "{left:?} {right:?}");
    for (a, b) in left.iter().zip(right) {
        assert!((a - b).abs() < 1e-5, "{left:?} {right:?}");
    }
}

#[test]
fn nothing_is_answered_before_a_model_opens() {
    let mut model = None;
    let (reply, bytes) = answer(&mut model, Request::Caption, &[1, 2]);
    assert_eq!(reply, Err(reason("not_open")));
    assert!(bytes.is_empty());
}

#[test]
fn a_recipe_with_a_problem_leaves_nothing_open() {
    let folder = text_folder();
    let mut model = opened(&folder, r#"{"text": {}}"#, &TEXT_FILES);
    let broken = Request::Open {
        recipe: Recipe::default(),
        dir: folder.0.clone(),
        files: names(&TEXT_FILES),
    };
    assert_eq!(answer(&mut model, broken, &[]).0, Err(reason("kind")));
    assert!(model.is_none());
    let embed = Request::EmbedText {
        texts: vec!["cat".into()],
        query: false,
    };
    assert_eq!(answer(&mut model, embed, &[]).0, Err(reason("not_open")));
}

#[test]
fn a_file_outside_the_model_folder_or_missing_is_a_model_error() {
    let folder = text_folder();
    for files in [
        names(&[("model", "../model.onnx"), ("tokenizer", "tokenizer.json")]),
        names(&[
            ("model", "/etc/model.onnx"),
            ("tokenizer", "tokenizer.json"),
        ]),
        names(&[("model", "model.onnx")]),
        names(&[("model", "absent.onnx"), ("tokenizer", "tokenizer.json")]),
    ] {
        let mut model = None;
        let request = Request::Open {
            recipe: serde_json::from_str(r#"{"text": {}}"#).unwrap(),
            dir: folder.0.clone(),
            files,
        };
        assert_eq!(answer(&mut model, request, &[]).0, Err(reason("model")));
        assert!(model.is_none());
    }
}

#[test]
fn text_is_averaged_over_its_own_tokens_with_unit_length() {
    let folder = text_folder();
    let mut model = opened(&folder, r#"{"text": {}}"#, &TEXT_FILES);
    let alone = embedded(&mut model, &["cat"], false);
    close(&alone[0], &unit([2.0, 0.0, 1.0]));
    let together = embedded(&mut model, &["cat", "cat dog", "a big dog"], false);
    close(&together[0], &alone[0]);
    close(&together[1], &unit([4.0, 0.0, 1.0]));
    close(&together[2], &unit([4.0, 0.0, 1.0]));
}

#[test]
fn queries_and_passages_take_their_own_marks() {
    let folder = text_folder();
    let recipe = r#"{"text": {"query_prefix": "big ", "passage_prefix": "a "}}"#;
    let mut model = opened(&folder, recipe, &TEXT_FILES);
    close(
        &embedded(&mut model, &["cat"], true)[0],
        &unit([3.5, 0.0, 1.0]),
    );
    close(
        &embedded(&mut model, &["cat"], false)[0],
        &unit([1.5, 0.0, 1.0]),
    );
}

#[test]
fn many_texts_come_back_in_order_across_batches() {
    let folder = text_folder();
    let mut model = opened(&folder, r#"{"text": {}}"#, &TEXT_FILES);
    let texts: Vec<&str> = (0..37)
        .map(|index| if index % 2 == 0 { "dog" } else { "a" })
        .collect();
    let vectors = embedded(&mut model, &texts, false);
    for (index, vector) in vectors.iter().enumerate() {
        let id = if index % 2 == 0 { 6.0 } else { 1.0 };
        close(vector, &unit([id, 0.0, 1.0]));
    }
}

#[test]
fn the_first_token_pools_and_long_text_is_cut() {
    let folder = text_folder();
    let recipe = r#"{"text": {"pooling": "first", "max_tokens": 2, "pad_to_max": true}}"#;
    let mut model = opened(&folder, recipe, &TEXT_FILES);
    let vectors = embedded(&mut model, &["sits dog dog", "a"], false);
    close(&vectors[0], &unit([3.0, 0.0, 1.0]));
    close(&vectors[1], &unit([1.0, 0.0, 1.0]));
    let mean = r#"{"text": {"max_tokens": 2}}"#;
    let mut model = opened(&folder, mean, &TEXT_FILES);
    close(
        &embedded(&mut model, &["sits dog dog"], false)[0],
        &unit([4.5, 0.0, 1.0]),
    );
}

#[test]
fn a_model_asking_for_inputs_it_cant_be_given_fails_to_embed() {
    let folder = Folder::new();
    folder.put("model.onnx", text_model("pixel_ids"));
    folder.put("tokenizer.json", onnx::word_tokenizer(&WORDS));
    let mut model = opened(&folder, r#"{"text": {}}"#, &TEXT_FILES);
    let request = Request::EmbedText {
        texts: vec!["cat".into()],
        query: false,
    };
    assert_eq!(answer(&mut model, request, &[]).0, Err(reason("model")));
}

#[test]
fn an_output_the_model_lacks_is_a_model_error() {
    let folder = text_folder();
    let mut model = opened(&folder, r#"{"text": {"output": "pooled"}}"#, &TEXT_FILES);
    let request = Request::EmbedText {
        texts: vec!["cat".into()],
        query: false,
    };
    assert_eq!(answer(&mut model, request, &[]).0, Err(reason("model")));
}

#[test]
fn a_text_model_does_nothing_else() {
    let folder = text_folder();
    let mut model = opened(&folder, r#"{"text": {}}"#, &TEXT_FILES);
    for request in [
        Request::EmbedPicture,
        Request::Caption,
        Request::Label {
            labels: vec!["cat".into()],
            top: 1,
        },
        Request::Speak {
            text: "hi".into(),
            voice: "ryan".into(),
            language: None,
            speed: 1.0,
        },
    ] {
        assert_eq!(answer(&mut model, request, &[]).0, Err(reason("kind")));
    }
}

fn picture_folder() -> Folder {
    let folder = text_folder();
    folder.put("vision.onnx", picture_model());
    folder
}

const PICTURE_RECIPE: &str =
    r#"{"picture": {"model": "vision", "size": 16, "mean": [0, 0, 0], "std": [1, 1, 1]}}"#;

#[test]
fn a_picture_is_scaled_and_pooled_into_one_vector() {
    let folder = picture_folder();
    let mut model = opened(&folder, PICTURE_RECIPE, &[("vision", "vision.onnx")]);
    let (reply, bytes) = answer(&mut model, Request::EmbedPicture, &red_picture());
    assert_eq!(reply, Ok(Answer::Vector { width: 3 }));
    close(&bytes_to_floats(&bytes), &[1.0, 0.0, 0.0]);
    let (reply, bytes) = answer(&mut model, Request::EmbedPicture, b"not a picture");
    assert_eq!(reply, Err(reason("picture")));
    assert!(bytes.is_empty());
}

#[test]
fn a_preprocessor_config_sets_the_scaling_the_recipe_leaves_out() {
    let folder = picture_folder();
    folder.put(
        "preprocessor.json",
        r#"{"size": {"height": 32}, "rescale_factor": 0.00392156862745098,
            "image_mean": [0.5], "image_std": [0.5, 0.5, 0.5]}"#,
    );
    let files = [
        ("vision", "vision.onnx"),
        ("preprocessor", "preprocessor.json"),
    ];
    let mut model = opened(&folder, r#"{"picture": {"model": "vision"}}"#, &files);
    let (reply, bytes) = answer(&mut model, Request::EmbedPicture, &red_picture());
    assert_eq!(reply, Ok(Answer::Vector { width: 3 }));
    close(&bytes_to_floats(&bytes), &unit([1.0, -1.0, -1.0]));
    folder.put("preprocessor.json", r#"{"image_std": [0, 1, 1]}"#);
    let mut nothing = None;
    let request = Request::Open {
        recipe: serde_json::from_str(r#"{"picture": {"model": "vision"}}"#).unwrap(),
        dir: folder.0.clone(),
        files: names(&files),
    };
    assert_eq!(answer(&mut nothing, request, &[]).0, Err(reason("model")));
}

#[test]
fn labels_are_ranked_by_how_close_their_phrase_is_to_the_picture() {
    let folder = picture_folder();
    let recipe = r#"{"text": {}, "label": "a {}",
        "picture": {"model": "vision", "size": 16, "mean": [0, 0, 0], "std": [1, 1, 1]}}"#;
    let files = [
        ("model", "model.onnx"),
        ("tokenizer", "tokenizer.json"),
        ("vision", "vision.onnx"),
    ];
    let mut model = opened(&folder, recipe, &files);
    let request = Request::Label {
        labels: vec![" cat ".into(), "dog".into(), "sits".into()],
        top: 2,
    };
    match answer(&mut model, request, &red_picture()) {
        (Ok(Answer::Labels { labels }), _) => {
            let order: Vec<&str> = labels.iter().map(|(label, _)| label.as_str()).collect();
            assert_eq!(order, ["dog", "sits"]);
            assert!((labels[0].1 - unit([3.5, 0.0, 1.0])[0]).abs() < 1e-5);
        }
        other => panic!("{other:?}"),
    }
}

fn caption_folder(extra: Option<&'static str>) -> Folder {
    let folder = Folder::new();
    folder.put("encoder.onnx", caption_encoder());
    folder.put("decoder.onnx", caption_decoder(extra));
    folder.put("tokenizer.json", onnx::word_tokenizer(&WORDS));
    folder
}

const CAPTION_FILES: [(&str, &str); 3] = [
    ("encoder", "encoder.onnx"),
    ("decoder", "decoder.onnx"),
    ("tokenizer", "tokenizer.json"),
];

fn captioned(model: &mut Option<Open>, picture: &[u8]) -> Result<String, String> {
    match answer(model, Request::Caption, picture) {
        (Ok(Answer::Caption { text }), _) => Ok(text),
        (Ok(other), _) => panic!("{other:?}"),
        (Err(error), _) => Err(error),
    }
}

#[test]
fn a_caption_is_decoded_token_by_token_until_its_end() {
    let folder = caption_folder(Some("attention_mask"));
    let recipe = r#"{"caption": {"start_token": 0, "end_token": 4, "size": 16}}"#;
    let mut model = opened(&folder, recipe, &CAPTION_FILES);
    assert_eq!(captioned(&mut model, &red_picture()).unwrap(), "A cat sits");
    assert_eq!(captioned(&mut model, b"nothing"), Err(reason("picture")));
}

#[test]
fn a_caption_stops_at_its_most_tokens() {
    let folder = caption_folder(None);
    let recipe = r#"{"caption": {"start_token": 1, "end_token": 0, "max_tokens": 2, "size": 16}}"#;
    let mut model = opened(&folder, recipe, &CAPTION_FILES);
    assert_eq!(captioned(&mut model, &red_picture()).unwrap(), "Cat sits");
    let silent = r#"{"caption": {"start_token": 3, "end_token": 4, "size": 16}}"#;
    let mut model = opened(&folder, silent, &CAPTION_FILES);
    assert_eq!(captioned(&mut model, &red_picture()).unwrap(), "");
}

#[test]
fn a_decoder_asking_for_something_unknown_never_opens() {
    let folder = caption_folder(Some("past_key_values"));
    let mut model = None;
    let request = Request::Open {
        recipe: serde_json::from_str(r#"{"caption": {"start_token": 0, "end_token": 4}}"#).unwrap(),
        dir: folder.0.clone(),
        files: names(&CAPTION_FILES),
    };
    assert_eq!(answer(&mut model, request, &[]).0, Err(reason("model")));
}

#[test]
fn pooled_outputs_of_the_wrong_shape_are_refused() {
    use crate::text::{averaged, first, pooled};
    assert_eq!(
        pooled(&[2, 2], &[3.0, 4.0, 0.0, 2.0], 2).unwrap()[0],
        [0.6, 0.8]
    );
    assert!(pooled(&[1, 2], &[3.0, 4.0], 2).is_err());
    assert!(pooled(&[1, 2, 1], &[3.0, 4.0], 1).is_err());
    assert!(first(&[1, 2, 2], &[1.0, 0.0], 1).is_err());
    assert_eq!(first(&[1, 2, 1], &[5.0, 7.0], 1).unwrap(), [[1.0]]);
    let mean = averaged(&[1, 2, 2], &[1.0, 0.0, 3.0, 0.0], 1).unwrap();
    close(&mean[0], &[1.0, 0.0]);
    assert!(averaged(&[1, 2], &[1.0, 0.0], 1).is_err());
}

#[test]
fn files_are_found_by_role_inside_the_folder_only() {
    let folder = Folder::new();
    folder.put(
        "config.json",
        r#"{"hidden": {"size": 8}, "pad_token": "x"}"#,
    );
    folder.put("bad.json", "{");
    let roles = names(&[
        ("config", "config.json"),
        ("bad", "bad.json"),
        ("empty", ""),
        ("up", "nested/../../x"),
    ]);
    let files = crate::model::Files::new(Path::new(&folder.0), &roles);
    assert_eq!(files.optional("absent"), Ok(None));
    assert_eq!(files.required("absent"), Err(reason("model")));
    assert_eq!(files.optional("empty"), Err(reason("model")));
    assert_eq!(files.optional("up"), Err(reason("model")));
    let config = files.json("config").unwrap();
    assert_eq!(
        crate::model::number(config.as_ref(), &["hidden", "size"]),
        Some(8.0)
    );
    assert_eq!(
        crate::model::number(config.as_ref(), &["hidden", "gone"]),
        None
    );
    assert_eq!(
        crate::model::text(config.as_ref(), "pad_token").as_deref(),
        Some("x")
    );
    assert_eq!(files.json("bad"), Err(reason("model")));
}
