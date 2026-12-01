//! Text into vectors, as the model's recipe says: each text marked as a query or a passage, cut to
//! its most tokens and padded to the longest in the batch or to that many, run through the recipe's
//! model file, and its output pooled (averaged over the real tokens, the first token, or the
//! model's own pooled output). Every vector comes back with unit length.

use models_runtime::{reason, Pooling, TextRecipe};
use ort::session::Session;
use ort::value::Tensor;
use serde_json::Value;
use tokenizers::{PaddingParams, PaddingStrategy, Tokenizer, TruncationParams};

use crate::model::{self, Files};

const BATCH: usize = 16;

pub(crate) struct TextModel {
    session: Session,
    tokenizer: Tokenizer,
    inputs: Vec<String>,
    output: String,
    pooling: Pooling,
    attend_padding: bool,
    query_prefix: String,
    passage_prefix: String,
}

fn pad_token(tokenizer: &Tokenizer, configs: &[Option<&Value>]) -> (u32, String) {
    if let Some(padding) = tokenizer.get_padding() {
        return (padding.pad_id, padding.pad_token.clone());
    }
    for config in configs {
        let id = model::number(*config, &["pad_token_id"])
            .or_else(|| model::number(*config, &["text_config", "pad_token_id"]));
        if let Some(id) = id.map(|id| id as u32) {
            if let Some(token) = tokenizer.id_to_token(id) {
                return (id, token);
            }
        }
        if let Some(token) = model::text(*config, "pad_token") {
            if let Some(id) = tokenizer.token_to_id(&token) {
                return (id, token);
            }
        }
    }
    for token in ["<pad>", "</s>", "[PAD]"] {
        if let Some(id) = tokenizer.token_to_id(token) {
            return (id, token.to_string());
        }
    }
    (0, String::new())
}

fn tokenizer(
    files: &Files,
    length: usize,
    strategy: PaddingStrategy,
) -> Result<Tokenizer, String> {
    let mut tokenizer =
        Tokenizer::from_file(files.required("tokenizer")?).map_err(|_| reason("model"))?;
    let config = files.json("config")?;
    let tokenizer_config = files.json("tokenizer_config")?;
    let (pad_id, pad_token) = pad_token(&tokenizer, &[tokenizer_config.as_ref(), config.as_ref()]);
    tokenizer
        .with_truncation(Some(TruncationParams {
            max_length: length,
            ..TruncationParams::default()
        }))
        .map_err(|_| reason("model"))?;
    tokenizer.with_padding(Some(PaddingParams {
        strategy,
        pad_id,
        pad_token,
        ..PaddingParams::default()
    }));
    Ok(tokenizer)
}

impl TextModel {
    pub(crate) fn open(files: &Files, recipe: &TextRecipe) -> Result<Self, String> {
        let session = model::session(&files.required(&recipe.model)?)?;
        let strategy = if recipe.pad_to_max {
            PaddingStrategy::Fixed(recipe.max_tokens)
        } else {
            PaddingStrategy::BatchLongest
        };
        Ok(Self {
            inputs: model::input_names(&session),
            session,
            tokenizer: tokenizer(files, recipe.max_tokens, strategy)?,
            output: recipe.output.clone(),
            pooling: recipe.pooling,
            attend_padding: recipe.attend_padding,
            query_prefix: recipe.query_prefix.clone(),
            passage_prefix: recipe.passage_prefix.clone(),
        })
    }

    pub(crate) fn embed_marked(
        &mut self,
        texts: Vec<String>,
        query: bool,
    ) -> Result<Vec<Vec<f32>>, String> {
        let prefix = if query {
            &self.query_prefix
        } else {
            &self.passage_prefix
        };
        let texts = texts
            .into_iter()
            .map(|text| format!("{prefix}{text}"))
            .collect();
        self.embed(texts)
    }

    pub(crate) fn embed(&mut self, texts: Vec<String>) -> Result<Vec<Vec<f32>>, String> {
        let mut vectors = Vec::with_capacity(texts.len());
        for batch in texts.chunks(BATCH) {
            vectors.extend(self.batch(batch.to_vec())?);
        }
        Ok(vectors)
    }

    fn batch(&mut self, texts: Vec<String>) -> Result<Vec<Vec<f32>>, String> {
        let encodings = self
            .tokenizer
            .encode_batch(texts, true)
            .map_err(|_| reason("text"))?;
        let rows = encodings.len();
        let length = encodings
            .iter()
            .map(|encoding| encoding.get_ids().len())
            .max()
            .unwrap_or(0);
        if rows == 0 || length == 0 {
            return Err(reason("text"));
        }
        let pad_id = self
            .tokenizer
            .get_padding()
            .map(|padding| padding.pad_id)
            .unwrap_or_default();
        let mut ids = Vec::with_capacity(rows * length);
        let mut mask = Vec::with_capacity(rows * length);
        let mut types = Vec::with_capacity(rows * length);
        for encoding in &encodings {
            let (row_ids, row_mask, row_types) = (
                encoding.get_ids(),
                encoding.get_attention_mask(),
                encoding.get_type_ids(),
            );
            for place in 0..length {
                ids.push(i64::from(row_ids.get(place).copied().unwrap_or(pad_id)));
                mask.push(i64::from(row_mask.get(place).copied().unwrap_or(0)));
                types.push(i64::from(row_types.get(place).copied().unwrap_or(0)));
            }
        }
        let real = mask.clone();
        if self.attend_padding {
            mask.iter_mut().for_each(|kept| *kept = 1);
        }
        let positions: Vec<i64> = (0..rows).flat_map(|_| 0..length as i64).collect();
        let shape = [rows, length];
        let mut inputs = Vec::with_capacity(self.inputs.len());
        for name in &self.inputs {
            let values = match name.as_str() {
                "input_ids" => ids.clone(),
                "attention_mask" => mask.clone(),
                "token_type_ids" => types.clone(),
                "position_ids" => positions.clone(),
                _ => return Err(reason("model")),
            };
            let tensor = Tensor::from_array((shape, values)).map_err(|_| reason("failed"))?;
            inputs.push((name.clone(), tensor));
        }
        let outputs = self.session.run(inputs).map_err(|error| {
            eprintln!("misty-models: {error}");
            reason("failed")
        })?;
        let value = outputs
            .get(self.output.as_str())
            .ok_or_else(|| reason("model"))?;
        let (dims, data) = value
            .try_extract_tensor::<f32>()
            .map_err(|_| reason("model"))?;
        match self.pooling {
            Pooling::Mean => mean(dims, data, &real, rows, length),
            Pooling::First => first(dims, data, rows),
            Pooling::Pooled => pooled(dims, data, rows),
        }
    }
}

fn mean(
    dims: &[i64],
    data: &[f32],
    mask: &[i64],
    rows: usize,
    length: usize,
) -> Result<Vec<Vec<f32>>, String> {
    let [count, tokens, width] = dims else {
        return Err(reason("model"));
    };
    let (count, tokens, width) = (*count as usize, *tokens as usize, *width as usize);
    if count != rows || tokens != length || width == 0 || data.len() != rows * length * width {
        return Err(reason("model"));
    }
    let mut vectors = Vec::with_capacity(rows);
    for row in 0..rows {
        let mut sum = vec![0f32; width];
        let mut kept = 0f32;
        for token in 0..length {
            if mask[row * length + token] == 0 {
                continue;
            }
            kept += 1.0;
            let start = (row * length + token) * width;
            for (total, value) in sum.iter_mut().zip(&data[start..start + width]) {
                *total += value;
            }
        }
        let kept = kept.max(1.0);
        sum.iter_mut().for_each(|total| *total /= kept);
        vectors.push(model::normalized(sum));
    }
    Ok(vectors)
}

pub(crate) fn first(dims: &[i64], data: &[f32], rows: usize) -> Result<Vec<Vec<f32>>, String> {
    let [count, tokens, width] = dims else {
        return Err(reason("model"));
    };
    let (count, tokens, width) = (*count as usize, *tokens as usize, *width as usize);
    if count != rows || tokens == 0 || width == 0 || data.len() != rows * tokens * width {
        return Err(reason("model"));
    }
    Ok((0..rows)
        .map(|row| {
            let start = row * tokens * width;
            model::normalized(data[start..start + width].to_vec())
        })
        .collect())
}

pub(crate) fn averaged(dims: &[i64], data: &[f32], rows: usize) -> Result<Vec<Vec<f32>>, String> {
    let [_, tokens, _] = dims else {
        return Err(reason("model"));
    };
    let tokens = *tokens as usize;
    mean(dims, data, &vec![1; rows * tokens], rows, tokens)
}

pub(crate) fn pooled(dims: &[i64], data: &[f32], rows: usize) -> Result<Vec<Vec<f32>>, String> {
    let [count, width] = dims else {
        return Err(reason("model"));
    };
    let (count, width) = (*count as usize, *width as usize);
    if count != rows || width == 0 || data.len() != rows * width {
        return Err(reason("model"));
    }
    Ok(data
        .chunks_exact(width)
        .map(|vector| model::normalized(vector.to_vec()))
        .collect())
}

#[cfg(test)]
#[path = "tests/text_padding.rs"]
mod padding;
