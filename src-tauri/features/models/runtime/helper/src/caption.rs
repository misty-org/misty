//! A picture's caption, as the recipe says: the picture scaled as its encoder expects (the recipe's
//! size, mean and spread, else the model's `preprocessor` config), run once through the encoder,
//! then the decoder asked for one token at a time from the start token, taking the likeliest each
//! time, until the end token or the recipe's most tokens. The decoder is the export without past
//! keys and values; whatever else it asks for (an attention mask, the cache branch) is answered
//! with what a first pass would give. The tokens become words through the model's tokenizer.

use std::borrow::Cow;

use models_runtime::{reason, CaptionRecipe};
use ort::session::{Session, SessionInputValue};
use ort::value::Tensor;
use tokenizers::Tokenizer;

use crate::model::{self, Files};
use crate::picture::Scaling;

#[derive(Clone, Copy)]
enum Fed {
    Ids,
    Hidden,
    Mask,
    HiddenMask,
    CacheBranch,
}

pub(crate) struct Captioner {
    encoder: Session,
    encoder_input: String,
    encoder_output: String,
    decoder: Session,
    decoder_inputs: Vec<(String, Fed)>,
    decoder_output: String,
    tokenizer: Tokenizer,
    scaling: Scaling,
    most: usize,
    start: i64,
    end: i64,
}

fn output_named(session: &Session, wanted: &str) -> Result<String, String> {
    let outputs = session.outputs();
    outputs
        .iter()
        .find(|output| output.name() == wanted)
        .or_else(|| outputs.first())
        .map(|output| output.name().to_string())
        .ok_or_else(|| reason("model"))
}

fn ran(error: impl std::fmt::Display) -> String {
    eprintln!("misty-models: {error}");
    reason("failed")
}

impl Captioner {
    pub(crate) fn open(files: &Files, recipe: &CaptionRecipe) -> Result<Self, String> {
        let encoder = model::session(&files.required(&recipe.encoder)?)?;
        let names = model::input_names(&encoder);
        let encoder_input = match names.as_slice() {
            [only] => only.clone(),
            _ if names.iter().any(|name| name == "pixel_values") => "pixel_values".to_string(),
            _ => return Err(reason("model")),
        };
        let encoder_output = output_named(&encoder, "last_hidden_state")?;
        let decoder = model::session(&files.required(&recipe.decoder)?)?;
        let mut decoder_inputs = Vec::new();
        for name in model::input_names(&decoder) {
            let fed = match name.as_str() {
                "input_ids" => Fed::Ids,
                "encoder_hidden_states" => Fed::Hidden,
                "attention_mask" | "decoder_attention_mask" => Fed::Mask,
                "encoder_attention_mask" => Fed::HiddenMask,
                "use_cache_branch" => Fed::CacheBranch,
                _ => return Err(reason("model")),
            };
            decoder_inputs.push((name, fed));
        }
        let feeds = |wanted: fn(&Fed) -> bool| decoder_inputs.iter().any(|(_, fed)| wanted(fed));
        if !feeds(|fed| matches!(fed, Fed::Ids)) || !feeds(|fed| matches!(fed, Fed::Hidden)) {
            return Err(reason("model"));
        }
        let decoder_output = output_named(&decoder, "logits")?;
        let tokenizer =
            Tokenizer::from_file(files.required("tokenizer")?).map_err(|_| reason("model"))?;
        Ok(Self {
            encoder,
            encoder_input,
            encoder_output,
            decoder,
            decoder_inputs,
            decoder_output,
            tokenizer,
            scaling: Scaling::read(files, recipe.size, recipe.mean, recipe.std)?,
            most: recipe.max_tokens,
            start: recipe.start_token,
            end: recipe.end_token,
        })
    }

    fn encode(&mut self, bytes: &[u8]) -> Result<(Tensor<f32>, usize), String> {
        let pixels = self.scaling.pixels(bytes)?;
        let side = self.scaling.side as usize;
        let tensor =
            Tensor::from_array(([1, 3, side, side], pixels)).map_err(|_| reason("failed"))?;
        let outputs = self
            .encoder
            .run(ort::inputs![self.encoder_input.as_str() => tensor])
            .map_err(ran)?;
        let value = outputs
            .get(self.encoder_output.as_str())
            .ok_or_else(|| reason("model"))?;
        let (dims, data) = value
            .try_extract_tensor::<f32>()
            .map_err(|_| reason("model"))?;
        let (length, width) = match **dims {
            [1, length, width] if length > 0 && width > 0 => (length as usize, width as usize),
            _ => return Err(reason("model")),
        };
        if data.len() != length * width {
            return Err(reason("model"));
        }
        let hidden = Tensor::from_array(([1, length, width], data.to_vec()))
            .map_err(|_| reason("failed"))?;
        Ok((hidden, length))
    }

    fn next(&mut self, ids: &[i64], hidden: &Tensor<f32>, length: usize) -> Result<i64, String> {
        let steps = ids.len();
        let mut inputs: Vec<(Cow<'_, str>, SessionInputValue<'_>)> =
            Vec::with_capacity(self.decoder_inputs.len());
        for (name, fed) in &self.decoder_inputs {
            let value: SessionInputValue<'_> = match fed {
                Fed::Ids => Tensor::from_array(([1, steps], ids.to_vec()))
                    .map_err(|_| reason("failed"))?
                    .into(),
                Fed::Mask => Tensor::from_array(([1, steps], vec![1i64; steps]))
                    .map_err(|_| reason("failed"))?
                    .into(),
                Fed::HiddenMask => Tensor::from_array(([1, length], vec![1i64; length]))
                    .map_err(|_| reason("failed"))?
                    .into(),
                Fed::CacheBranch => Tensor::from_array(([1usize], vec![false]))
                    .map_err(|_| reason("failed"))?
                    .into(),
                Fed::Hidden => hidden.into(),
            };
            inputs.push((Cow::Owned(name.clone()), value));
        }
        let outputs = self.decoder.run(inputs).map_err(ran)?;
        let value = outputs
            .get(self.decoder_output.as_str())
            .ok_or_else(|| reason("model"))?;
        let (dims, data) = value
            .try_extract_tensor::<f32>()
            .map_err(|_| reason("model"))?;
        let vocabulary = match **dims {
            [1, rows, vocabulary] if rows as usize == steps && vocabulary > 0 => {
                vocabulary as usize
            }
            _ => return Err(reason("model")),
        };
        if data.len() != steps * vocabulary {
            return Err(reason("model"));
        }
        data[(steps - 1) * vocabulary..]
            .iter()
            .enumerate()
            .max_by(|left, right| left.1.total_cmp(right.1))
            .map(|(token, _)| token as i64)
            .ok_or_else(|| reason("model"))
    }

    pub(crate) fn caption(&mut self, bytes: &[u8]) -> Result<String, String> {
        let (hidden, length) = self.encode(bytes)?;
        let mut ids = vec![self.start];
        for _ in 0..self.most {
            let token = self.next(&ids, &hidden, length)?;
            if token == self.end {
                break;
            }
            ids.push(token);
        }
        let tokens: Vec<u32> = ids
            .iter()
            .skip(1)
            .filter_map(|token| u32::try_from(*token).ok())
            .collect();
        let text = self
            .tokenizer
            .decode(&tokens, true)
            .map_err(|_| reason("model"))?;
        let text = text.trim();
        let mut letters = text.chars();
        Ok(match letters.next() {
            Some(first) => first.to_uppercase().chain(letters).collect(),
            None => String::new(),
        })
    }
}
