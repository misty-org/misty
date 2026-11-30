//! How to run one model, as its registry entry says, so a new model needs a registry entry and no
//! new Misty: which of its files embeds text and which pictures, how text is marked, cut and
//! padded, which output to read and how to pool it, how a picture is sized and scaled, which files
//! find and recognize faces and how sure they must be, and which encoder and decoder caption a
//! picture. What a recipe leaves out comes from the model's own configs (`config`,
//! `tokenizer_config`, `preprocessor`), then from the common defaults below.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Pooling {
    #[default]
    Mean,
    First,
    Pooled,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct TextRecipe {
    #[serde(default = "model_role")]
    pub model: String,
    #[serde(default)]
    pub query_prefix: String,
    #[serde(default)]
    pub passage_prefix: String,
    #[serde(default = "max_tokens")]
    pub max_tokens: usize,
    #[serde(default)]
    pub pad_to_max: bool,
    #[serde(default)]
    pub attend_padding: bool,
    #[serde(default = "hidden_state")]
    pub output: String,
    #[serde(default)]
    pub pooling: Pooling,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct PictureRecipe {
    #[serde(default = "model_role")]
    pub model: String,
    #[serde(default = "pixel_values")]
    pub input: String,
    #[serde(default = "pooler_output")]
    pub output: String,
    #[serde(default = "pooled")]
    pub pooling: Pooling,
    #[serde(default)]
    pub size: Option<u32>,
    #[serde(default)]
    pub mean: Option<[f32; 3]>,
    #[serde(default)]
    pub std: Option<[f32; 3]>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct FacesRecipe {
    #[serde(default = "detector_role")]
    pub detector: String,
    #[serde(default = "model_role")]
    pub recognizer: String,
    #[serde(default = "detector_input")]
    pub input: u32,
    #[serde(default = "face_score")]
    pub score: f32,
    #[serde(default = "face_overlap")]
    pub nms: f32,
    #[serde(default = "same_face")]
    pub same: f32,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct CaptionRecipe {
    #[serde(default = "encoder_role")]
    pub encoder: String,
    #[serde(default = "decoder_role")]
    pub decoder: String,
    #[serde(default = "caption_tokens")]
    pub max_tokens: usize,
    pub start_token: i64,
    pub end_token: i64,
    #[serde(default)]
    pub size: Option<u32>,
    #[serde(default)]
    pub mean: Option<[f32; 3]>,
    #[serde(default)]
    pub std: Option<[f32; 3]>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Recipe {
    #[serde(default)]
    pub text: Option<TextRecipe>,
    #[serde(default)]
    pub picture: Option<PictureRecipe>,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub faces: Option<FacesRecipe>,
    #[serde(default)]
    pub caption: Option<CaptionRecipe>,
}

fn model_role() -> String {
    "model".into()
}

fn max_tokens() -> usize {
    512
}

fn hidden_state() -> String {
    "last_hidden_state".into()
}

fn pixel_values() -> String {
    "pixel_values".into()
}

fn pooler_output() -> String {
    "pooler_output".into()
}

fn pooled() -> Pooling {
    Pooling::Pooled
}

fn detector_role() -> String {
    "detector".into()
}

fn detector_input() -> u32 {
    640
}

fn face_score() -> f32 {
    0.9
}

fn face_overlap() -> f32 {
    0.3
}

fn same_face() -> f32 {
    0.363
}

fn encoder_role() -> String {
    "encoder".into()
}

fn decoder_role() -> String {
    "decoder".into()
}

fn caption_tokens() -> usize {
    20
}

fn fraction(value: f32) -> bool {
    value.is_finite() && (0.0..=1.0).contains(&value)
}

impl Recipe {
    pub fn problem(&self) -> Option<&'static str> {
        if self.text.is_none()
            && self.picture.is_none()
            && self.faces.is_none()
            && self.caption.is_none()
        {
            return Some("kind");
        }
        if self.label.is_some() && (self.text.is_none() || self.picture.is_none()) {
            return Some("kind");
        }
        if let Some(label) = &self.label {
            if !label.contains("{}") {
                return Some("model");
            }
        }
        if let Some(text) = &self.text {
            if text.max_tokens == 0 || text.max_tokens > 8192 || text.output.is_empty() {
                return Some("model");
            }
        }
        if let Some(picture) = &self.picture {
            if picture.size.is_some_and(|size| !(16..=1024).contains(&size))
                || picture.std.is_some_and(|std| std.iter().any(|value| *value <= 0.0))
            {
                return Some("model");
            }
        }
        if let Some(faces) = &self.faces {
            if faces.detector.is_empty()
                || faces.recognizer.is_empty()
                || !(32..=2048).contains(&faces.input)
                || faces.input % 32 != 0
                || !fraction(faces.score)
                || !fraction(faces.nms)
                || !faces.same.is_finite()
                || !(-1.0..=1.0).contains(&faces.same)
            {
                return Some("model");
            }
        }
        if let Some(caption) = &self.caption {
            if caption.encoder.is_empty()
                || caption.decoder.is_empty()
                || caption.max_tokens == 0
                || caption.max_tokens > 256
                || caption.start_token < 0
                || caption.end_token < 0
                || caption.size.is_some_and(|size| !(16..=1024).contains(&size))
                || caption.std.is_some_and(|std| std.iter().any(|value| *value <= 0.0))
            {
                return Some("model");
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_registry_recipe_reads_with_its_defaults() {
        let recipe: Recipe = serde_json::from_str(
            r#"{"text": {"query_prefix": "query: ", "passage_prefix": "passage: "}}"#,
        )
        .unwrap();
        let text = recipe.text.unwrap();
        assert_eq!(text.model, "model");
        assert_eq!(text.max_tokens, 512);
        assert_eq!(text.pooling, Pooling::Mean);
        assert!(recipe.picture.is_none());
    }

    #[test]
    fn labels_need_both_halves() {
        let recipe = Recipe {
            text: None,
            picture: Some(serde_json::from_str("{}").unwrap()),
            label: Some("a photo of a {}.".into()),
            ..Recipe::default()
        };
        assert_eq!(recipe.problem(), Some("kind"));
    }

    #[test]
    fn faces_or_a_caption_alone_make_a_recipe() {
        let faces: Recipe = serde_json::from_str(r#"{"faces": {}}"#).unwrap();
        let found = faces.faces.as_ref().unwrap();
        assert_eq!(found.detector, "detector");
        assert_eq!(found.recognizer, "model");
        assert_eq!(found.input, 640);
        assert_eq!(faces.problem(), None);
        let caption: Recipe =
            serde_json::from_str(r#"{"caption": {"start_token": 50256, "end_token": 50256}}"#)
                .unwrap();
        assert_eq!(caption.caption.as_ref().unwrap().max_tokens, 20);
        assert_eq!(caption.problem(), None);
        assert_eq!(Recipe::default().problem(), Some("kind"));
    }
}
