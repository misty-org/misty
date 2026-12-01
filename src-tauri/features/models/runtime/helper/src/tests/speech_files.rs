use std::collections::BTreeMap;
use std::fs::File;
use std::path::PathBuf;

use models_runtime::protocol::Request;
use models_runtime::reason;
use serde_json::json;

use super::{ids, layer, matrix, npy_shape, tokenizer, Matrix, Shape, Table};
use crate::model::Files;
use crate::tests::Folder;

fn npy(shape: &str, values: &[f32]) -> Vec<u8> {
    npy_with("<f4", "False", shape, values, 1)
}

fn npy_with(kind: &str, fortran: &str, shape: &str, values: &[f32], version: u8) -> Vec<u8> {
    let mut header =
        format!("{{'descr': '{kind}', 'fortran_order': {fortran}, 'shape': ({shape}), }}");
    while (header.len() + 11) % 16 != 0 {
        header.push(' ');
    }
    header.push('\n');
    let mut bytes = b"\x93NUMPY".to_vec();
    bytes.extend([version, 0]);
    if version == 1 {
        bytes.extend((header.len() as u16).to_le_bytes());
    } else {
        bytes.extend((header.len() as u32).to_le_bytes());
    }
    bytes.extend(header.as_bytes());
    for value in values {
        bytes.extend(value.to_le_bytes());
    }
    bytes
}

fn put(folder: &Folder, name: &str, bytes: Vec<u8>) -> PathBuf {
    folder.put(name, bytes);
    folder.0.join(name)
}

#[test]
fn a_matrix_is_read_whole_in_rows() {
    let folder = Folder::new();
    let path = put(
        &folder,
        "m.npy",
        npy("2, 3", &[1.0, 2.0, 3.0, 4.0, 5.0, 6.0]),
    );
    let read = matrix(&path).unwrap();
    assert_eq!((read.rows(), read.width), (2, 3));
    assert_eq!(read.row(1), Some(&[4.0, 5.0, 6.0][..]));
    assert_eq!(read.row(2), None);
    let path = put(
        &folder,
        "v.npy",
        npy_with("<f4", "False", "3,", &[7.0, 8.0, 9.0], 2),
    );
    let read = matrix(&path).unwrap();
    assert_eq!((read.rows(), read.width), (1, 3));
}

#[test]
fn files_that_arent_little_endian_floats_in_c_order_are_refused() {
    let folder = Folder::new();
    let cases = [
        npy_with("<f8", "False", "1, 1", &[1.0, 1.0], 1),
        npy_with("<f4", "True", "1, 1", &[1.0], 1),
        npy("2, 2", &[1.0, 2.0, 3.0]),
        npy("0, 2", &[]),
        npy("1, 1, 1", &[1.0]),
        npy("x, 1", &[1.0]),
        b"PK\x03\x04 not numpy at all".to_vec(),
        b"\x93NUM".to_vec(),
    ];
    for (index, bytes) in cases.into_iter().enumerate() {
        let path = put(&folder, &format!("{index}.npy"), bytes);
        assert_eq!(matrix(&path).err(), Some(reason("model")), "case {index}");
    }
    assert!(matrix(&folder.0.join("absent.npy")).is_err());
}

#[test]
fn a_table_reads_only_the_row_it_is_asked_for() {
    let folder = Folder::new();
    let values: Vec<f32> = (0..12).map(|value| value as f32).collect();
    let path = put(&folder, "table.npy", npy("4, 3", &values));
    let mut table = Table::open(&path).unwrap();
    assert_eq!(table.row(2).unwrap(), [6.0, 7.0, 8.0]);
    assert_eq!(table.row(0).unwrap(), [0.0, 1.0, 2.0]);
    assert_eq!(table.row(4), Err(reason("text")));
    let (offset, rows, width) = npy_shape(&mut File::open(&path).unwrap()).unwrap();
    assert_eq!((offset % 16, rows, width), (0, 4, 3));
}

#[test]
fn a_layer_is_a_weighted_sum_plus_its_bias() {
    let weight = Matrix {
        data: vec![1.0, 0.0, 2.0, 0.0, 1.0, -1.0],
        width: 3,
    };
    let bias = Matrix {
        data: vec![0.5, -0.5],
        width: 2,
    };
    assert_eq!(
        layer(&weight, &bias, &[1.0, 2.0, 3.0]).unwrap(),
        [7.5, -1.5]
    );
    assert!(layer(&weight, &bias, &[1.0, 2.0]).is_err());
    let short = Matrix {
        data: vec![0.0],
        width: 1,
    };
    assert!(layer(&weight, &short, &[1.0, 2.0, 3.0]).is_err());
    let wide: Vec<f32> = (0..19).map(|value| value as f32).collect();
    let row = Matrix {
        data: vec![1.0; 19],
        width: 19,
    };
    let zero = Matrix {
        data: vec![0.0],
        width: 1,
    };
    assert_eq!(layer(&row, &zero, &wide).unwrap(), [171.0]);
}

fn config() -> serde_json::Value {
    json!({
        "talker": {
            "hidden_size": 4, "num_hidden_layers": 2, "num_key_value_heads": 1, "head_dim": 4,
            "vocab_size": 10, "num_code_groups": 3, "codec_eos_token_id": 9,
            "codec_think_id": 1, "codec_nothink_id": 2, "codec_think_bos_id": 3,
            "codec_think_eos_id": 4, "codec_pad_id": 5, "codec_bos_id": 6
        },
        "code_predictor": {
            "vocab_size": 8, "num_hidden_layers": 1, "num_key_value_heads": 1, "head_dim": 4,
            "hidden_size": 4
        },
        "tts": {
            "tts_pad_token_id": 0, "tts_bos_token_id": 1, "tts_eos_token_id": 2,
            "im_start_token_id": 3, "im_end_token_id": 4
        }
    })
}

#[test]
fn a_talker_config_reads_into_its_shape_only_when_its_parts_fit() {
    let shape = Shape::read(&config()).unwrap();
    assert_eq!((shape.hidden, shape.groups, shape.end), (4, 3, 9));
    assert_eq!((shape.turn_start, shape.turn_end), (3, 4));
    let breaks: [fn(&mut serde_json::Value); 5] = [
        |config| config["talker"]["num_code_groups"] = json!(1),
        |config| config["talker"]["codec_eos_token_id"] = json!(10),
        |config| config["code_predictor"]["hidden_size"] = json!(8),
        |config| config["code_predictor"]["vocab_size"] = json!(11),
        |config| config["tts"]["im_end_token_id"] = json!(-1),
    ];
    for change in breaks {
        let mut broken = config();
        change(&mut broken);
        assert!(Shape::read(&broken).is_err());
    }
    let mut missing = config();
    missing["talker"]
        .as_object_mut()
        .unwrap()
        .remove("head_dim");
    assert!(Shape::read(&missing).is_err());
}

#[test]
fn ids_are_named_in_lower_case_and_must_be_numbers() {
    let found = ids(Some(json!({"Ryan": 3, "aiden": 7}))).unwrap();
    assert_eq!((found["ryan"], found["aiden"]), (3, 7));
    assert!(ids(Some(json!({"ryan": "three"}))).is_err());
    assert!(ids(Some(json!([1, 2]))).is_err());
    assert!(ids(None).is_err());
}

#[test]
fn the_byte_level_tokenizer_reads_its_vocabulary_and_merges() {
    let folder = Folder::new();
    folder.put(
        "vocab.json",
        json!({"a": 0, "b": 1, "Ġ": 2, "ab": 3, "Ġa": 4}).to_string(),
    );
    folder.put("merges.txt", "#version: 0.2\nĠ a\na b\n");
    let roles = BTreeMap::from([
        ("vocab".to_string(), "vocab.json".to_string()),
        ("merges".to_string(), "merges.txt".to_string()),
    ]);
    let made = tokenizer(&Files::new(&folder.0, &roles)).unwrap();
    let encoding = made.encode("ab ab", false).unwrap();
    assert_eq!(encoding.get_ids(), [3, 4, 1]);
    let without = BTreeMap::from([("vocab".to_string(), "vocab.json".to_string())]);
    assert!(tokenizer(&Files::new(&folder.0, &without)).is_err());
}

#[test]
fn a_voice_model_missing_its_parts_never_opens() {
    let folder = Folder::new();
    let recipe =
        r#"{"speech": {"voices": [{"key": "qwen-ryan", "speaker": "Ryan", "name": "Ryan"}]}}"#;
    let mut speakers = BTreeMap::from([("config".to_string(), "config.json".to_string())]);
    let open = |files: &BTreeMap<String, String>| {
        let mut model = None;
        let request = Request::Open {
            recipe: serde_json::from_str(recipe).unwrap(),
            dir: folder.0.clone(),
            files: files.clone(),
        };
        let reply = crate::answer(&mut model, request, &[]).0;
        assert!(model.is_none());
        reply
    };
    assert_eq!(open(&speakers), Err(reason("model")));
    let mut with_languages = config();
    with_languages["language_ids"] = json!({"english": 7});
    folder.put("config.json", with_languages.to_string());
    folder.put("speakers.json", json!({"aiden": 1}).to_string());
    speakers.insert("speakers".into(), "speakers.json".into());
    assert_eq!(open(&speakers), Err(reason("model")));
    folder.put("speakers.json", json!({"ryan": 1}).to_string());
    assert_eq!(open(&speakers), Err(reason("model")));
}
