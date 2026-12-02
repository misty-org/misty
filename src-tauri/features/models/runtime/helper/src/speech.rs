//! Text spoken in one of a voice model's voices, as its recipe says, for a model built as a talker
//! over audio codes: the text is wrapped in the model's chat turn and cut into tokens, each token's
//! embedding read from its table and passed through the model's text projection, and the talker
//! run once over the whole prompt (its prefill) and then one 12 Hz frame at a time (its decode, with
//! the keys and values it keeps). Each frame's first code is sampled from the talker; the code
//! predictor fills in the frame's other codes one at a time; and once the talker ends the speech,
//! the codec decoder turns every frame into samples. The voice is the speaker the recipe names for
//! its key, and the language the one the recipe maps the person's language to, else the model's own
//! guess. The table of text embeddings stays on disk and only the rows a prompt uses are read.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use models_runtime::{reason, SpeechRecipe};
use ort::session::{Session, SessionInputValue};
use ort::value::{DynValue, Tensor};
use serde_json::Value;
use tokenizers::models::bpe::BPE;
use tokenizers::pre_tokenizers::byte_level::ByteLevel;
use tokenizers::pre_tokenizers::sequence::Sequence;
use tokenizers::pre_tokenizers::split::{Split, SplitPattern};
use tokenizers::{SplitDelimiterBehavior, Tokenizer};

use crate::model::{self, Files};

const SPLIT: &str = r"(?i:'s|'t|'re|'ve|'m|'ll|'d)|[^\r\n\p{L}\p{N}]?\p{L}+|\p{N}| ?[^\s\p{L}\p{N}]+[\r\n]*|\s*[\r\n]+|\s+(?!\S)|\s+";
const MOST_CHARACTERS: usize = 4_000;
const FIRST_FRAMES_WITHOUT_END: usize = 2;
const CACHED_TOKENS: usize = 20_000;

fn ran(error: impl std::fmt::Display) -> String {
    eprintln!("misty-models: {error}");
    reason("failed")
}

fn broken() -> String {
    reason("model")
}

struct Matrix {
    data: Vec<f32>,
    width: usize,
}

impl Matrix {
    fn rows(&self) -> usize {
        self.data.len() / self.width.max(1)
    }

    fn row(&self, index: usize) -> Option<&[f32]> {
        self.data.get(index * self.width..(index + 1) * self.width)
    }
}

fn npy_header(file: &mut File) -> Result<(u64, Vec<usize>), String> {
    let mut start = [0u8; 10];
    file.read_exact(&mut start).map_err(|_| broken())?;
    if &start[..6] != b"\x93NUMPY" {
        return Err(broken());
    }
    let (length, offset) = if start[6] == 1 {
        (u16::from_le_bytes([start[8], start[9]]) as usize, 10)
    } else {
        let mut more = [0u8; 2];
        file.read_exact(&mut more).map_err(|_| broken())?;
        (
            u32::from_le_bytes([start[8], start[9], more[0], more[1]]) as usize,
            12,
        )
    };
    if length > 64 * 1024 {
        return Err(broken());
    }
    let mut header = vec![0u8; length];
    file.read_exact(&mut header).map_err(|_| broken())?;
    let header = String::from_utf8_lossy(&header);
    let squeezed: String = header.chars().filter(|c| !c.is_whitespace()).collect();
    if !squeezed.contains("'descr':'<f4'") || !squeezed.contains("'fortran_order':False") {
        return Err(broken());
    }
    let shape = squeezed
        .split("'shape':(")
        .nth(1)
        .and_then(|rest| rest.split(')').next())
        .ok_or_else(broken)?;
    let shape = shape
        .split(',')
        .filter(|dim| !dim.is_empty())
        .map(|dim| dim.parse::<usize>().map_err(|_| broken()))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(((offset + length) as u64, shape))
}

fn npy_shape(file: &mut File) -> Result<(u64, usize, usize), String> {
    let (offset, shape) = npy_header(file)?;
    let (rows, width) = match shape.as_slice() {
        [width] => (1, *width),
        [rows, width] => (*rows, *width),
        _ => return Err(broken()),
    };
    if rows == 0 || width == 0 {
        return Err(broken());
    }
    let wanted = offset + (rows * width * 4) as u64;
    if file.metadata().map_err(|_| broken())?.len() < wanted {
        return Err(broken());
    }
    Ok((offset, rows, width))
}

fn matrix(path: &Path) -> Result<Matrix, String> {
    let mut file = File::open(path).map_err(|_| broken())?;
    let (offset, rows, width) = npy_shape(&mut file)?;
    file.seek(SeekFrom::Start(offset)).map_err(|_| broken())?;
    let mut bytes = vec![0u8; rows * width * 4];
    file.read_exact(&mut bytes).map_err(|_| broken())?;
    Ok(Matrix {
        data: bytes
            .chunks_exact(4)
            .map(|four| f32::from_le_bytes([four[0], four[1], four[2], four[3]]))
            .collect(),
        width,
    })
}

struct Table {
    file: File,
    offset: u64,
    rows: usize,
    width: usize,
}

impl Table {
    fn open(path: &Path) -> Result<Self, String> {
        let mut file = File::open(path).map_err(|_| broken())?;
        let (offset, rows, width) = npy_shape(&mut file)?;
        Ok(Self {
            file,
            offset,
            rows,
            width,
        })
    }

    fn row(&mut self, index: usize) -> Result<Vec<f32>, String> {
        if index >= self.rows {
            return Err(reason("text"));
        }
        let start = self.offset + (index * self.width * 4) as u64;
        self.file
            .seek(SeekFrom::Start(start))
            .map_err(|_| broken())?;
        let mut bytes = vec![0u8; self.width * 4];
        self.file.read_exact(&mut bytes).map_err(|_| broken())?;
        Ok(bytes
            .chunks_exact(4)
            .map(|four| f32::from_le_bytes([four[0], four[1], four[2], four[3]]))
            .collect())
    }
}

fn dot(left: &[f32], right: &[f32]) -> f32 {
    let mut lanes = [0f32; 8];
    let mut left_chunks = left.chunks_exact(8);
    let mut right_chunks = right.chunks_exact(8);
    for (a, b) in (&mut left_chunks).zip(&mut right_chunks) {
        for lane in 0..8 {
            lanes[lane] += a[lane] * b[lane];
        }
    }
    let rest: f32 = left_chunks
        .remainder()
        .iter()
        .zip(right_chunks.remainder())
        .map(|(a, b)| a * b)
        .sum();
    lanes.iter().sum::<f32>() + rest
}

fn layer(weight: &Matrix, bias: &Matrix, input: &[f32]) -> Result<Vec<f32>, String> {
    if weight.width != input.len() || bias.data.len() != weight.rows() {
        return Err(broken());
    }
    Ok((0..weight.rows())
        .map(|row| dot(weight.row(row).unwrap_or_default(), input) + bias.data[row])
        .collect())
}

fn add(into: &mut [f32], other: &[f32]) {
    for (value, more) in into.iter_mut().zip(other) {
        *value += more;
    }
}

fn number(config: &Value, path: &[&str]) -> Result<usize, String> {
    model::number(Some(config), path)
        .filter(|value| *value >= 0.0)
        .map(|value| value as usize)
        .ok_or_else(broken)
}

struct Shape {
    hidden: usize,
    layers: usize,
    heads: usize,
    head: usize,
    vocabulary: usize,
    groups: usize,
    end: usize,
    think: usize,
    no_think: usize,
    think_start: usize,
    think_end: usize,
    pad: usize,
    start: usize,
    predictor_vocabulary: usize,
    predictor_layers: usize,
    predictor_heads: usize,
    predictor_head: usize,
    text_pad: usize,
    text_start: usize,
    text_end: usize,
    turn_start: u32,
    turn_end: u32,
}

impl Shape {
    fn read(config: &Value) -> Result<Self, String> {
        let talker = |key: &str| number(config, &["talker", key]);
        let predictor = |key: &str| number(config, &["code_predictor", key]);
        let text = |key: &str| number(config, &["tts", key]);
        let shape = Self {
            hidden: talker("hidden_size")?,
            layers: talker("num_hidden_layers")?,
            heads: talker("num_key_value_heads")?,
            head: talker("head_dim")?,
            vocabulary: talker("vocab_size")?,
            groups: talker("num_code_groups")?,
            end: talker("codec_eos_token_id")?,
            think: talker("codec_think_id")?,
            no_think: talker("codec_nothink_id")?,
            think_start: talker("codec_think_bos_id")?,
            think_end: talker("codec_think_eos_id")?,
            pad: talker("codec_pad_id")?,
            start: talker("codec_bos_id")?,
            predictor_vocabulary: predictor("vocab_size")?,
            predictor_layers: predictor("num_hidden_layers")?,
            predictor_heads: predictor("num_key_value_heads")?,
            predictor_head: predictor("head_dim")?,
            text_pad: text("tts_pad_token_id")?,
            text_start: text("tts_bos_token_id")?,
            text_end: text("tts_eos_token_id")?,
            turn_start: u32::try_from(text("im_start_token_id")?).map_err(|_| broken())?,
            turn_end: u32::try_from(text("im_end_token_id")?).map_err(|_| broken())?,
        };
        let fits = shape.hidden > 0
            && shape.groups > 1
            && shape.end < shape.vocabulary
            && shape.predictor_vocabulary <= shape.vocabulary
            && predictor("hidden_size")? == shape.hidden;
        fits.then_some(shape).ok_or_else(broken)
    }
}

struct Random(u64);

impl Random {
    fn seeded() -> Self {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|elapsed| elapsed.as_nanos() as u64)
            .unwrap_or(0x9e37_79b9_7f4a_7c15);
        Self(now ^ u64::from(std::process::id()).rotate_left(32))
    }

    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        mixed ^= mixed >> 31;
        (mixed >> 11) as f64 / (1u64 << 53) as f64
    }

    fn pick(&mut self, scores: &[f32], temperature: f32, top_k: usize) -> usize {
        let mut order: Vec<usize> = (0..scores.len())
            .filter(|index| scores[*index].is_finite())
            .collect();
        if order.is_empty() {
            return 0;
        }
        let keep = top_k.min(order.len());
        order.select_nth_unstable_by(keep - 1, |a, b| scores[*b].total_cmp(&scores[*a]));
        order.truncate(keep);
        let best = order
            .iter()
            .map(|index| scores[*index])
            .fold(f32::NEG_INFINITY, f32::max);
        let weights: Vec<f64> = order
            .iter()
            .map(|index| f64::from((scores[*index] - best) / temperature).exp())
            .collect();
        let total: f64 = weights.iter().sum();
        let mut target = self.next() * total;
        for (index, weight) in order.iter().zip(&weights) {
            if target < *weight {
                return *index;
            }
            target -= weight;
        }
        order[0]
    }
}

pub(crate) struct Speaker {
    recipe: SpeechRecipe,
    shape: Shape,
    prefill: Session,
    decode: Session,
    predictor: Session,
    codec: Session,
    codec_input: String,
    tokenizer: Tokenizer,
    words: Table,
    first: (Matrix, Matrix),
    second: (Matrix, Matrix),
    codes: Matrix,
    predictor_codes: Vec<Matrix>,
    speakers: HashMap<String, usize>,
    languages: HashMap<String, usize>,
    dialects: HashMap<String, String>,
    projected: HashMap<usize, Vec<f32>>,
    random: Random,
}

fn tokenizer(files: &Files) -> Result<Tokenizer, String> {
    let vocabulary = files.required("vocab")?;
    let merges = files.required("merges")?;
    let path = |path: &Path| path.to_str().map(str::to_string).ok_or_else(broken);
    let bpe = BPE::from_file(&path(&vocabulary)?, &path(&merges)?)
        .build()
        .map_err(|_| broken())?;
    let mut tokenizer = Tokenizer::new(bpe);
    let split = Split::new(
        SplitPattern::Regex(SPLIT.into()),
        SplitDelimiterBehavior::Isolated,
        false,
    )
    .map_err(|_| broken())?;
    tokenizer.with_pre_tokenizer(Some(Sequence::new(vec![
        split.into(),
        ByteLevel::new(false, false, false).into(),
    ])));
    Ok(tokenizer)
}

fn ids(config: Option<Value>) -> Result<HashMap<String, usize>, String> {
    let Some(Value::Object(entries)) = config else {
        return Err(broken());
    };
    entries
        .into_iter()
        .map(|(name, id)| {
            id.as_u64()
                .map(|id| (name.to_ascii_lowercase(), id as usize))
                .ok_or_else(broken)
        })
        .collect()
}

impl Speaker {
    pub(crate) fn open(files: &Files, recipe: &SpeechRecipe) -> Result<Self, String> {
        let config = files.json("config")?.ok_or_else(broken)?;
        let shape = Shape::read(&config)?;
        let languages = ids(config.get("language_ids").cloned())?;
        let dialects = config
            .get("speaker_dialect")
            .and_then(Value::as_object)
            .map(|entries| {
                entries
                    .iter()
                    .filter_map(|(speaker, dialect)| {
                        Some((speaker.to_ascii_lowercase(), dialect.as_str()?.to_string()))
                    })
                    .collect()
            })
            .unwrap_or_default();
        let speakers = ids(files.json("speakers")?)?;
        if recipe
            .voices
            .iter()
            .any(|voice| !speakers.contains_key(&voice.speaker.to_ascii_lowercase()))
        {
            return Err(broken());
        }
        let codec = model::session(&files.required(&recipe.codec)?)?;
        let codec_input = model::input_names(&codec)
            .into_iter()
            .next()
            .ok_or_else(broken)?;
        let predictor_codes = (0..shape.groups - 1)
            .map(|group| matrix(&files.required(&format!("predictor_codes_{group}"))?))
            .collect::<Result<Vec<_>, _>>()?;
        let codes = matrix(&files.required("codes")?)?;
        let words = Table::open(&files.required("text_embedding")?)?;
        let first = (
            matrix(&files.required("text_projection_1_weight")?)?,
            matrix(&files.required("text_projection_1_bias")?)?,
        );
        let second = (
            matrix(&files.required("text_projection_2_weight")?)?,
            matrix(&files.required("text_projection_2_bias")?)?,
        );
        let fits = codes.width == shape.hidden
            && codes.rows() == shape.vocabulary
            && second.0.rows() == shape.hidden
            && first.0.width == words.width
            && predictor_codes.iter().all(|table| {
                table.width == shape.hidden && table.rows() >= shape.predictor_vocabulary
            });
        if !fits {
            return Err(broken());
        }
        Ok(Self {
            recipe: recipe.clone(),
            prefill: model::session(&files.required(&recipe.prefill)?)?,
            decode: model::session(&files.required(&recipe.decode)?)?,
            predictor: model::session(&files.required(&recipe.predictor)?)?,
            codec,
            codec_input,
            tokenizer: tokenizer(files)?,
            words,
            first,
            second,
            codes,
            predictor_codes,
            speakers,
            languages,
            dialects,
            projected: HashMap::new(),
            random: Random::seeded(),
            shape,
        })
    }

    fn encode(&self, text: &str) -> Result<Vec<u32>, String> {
        self.tokenizer
            .encode(text, false)
            .map(|encoding| encoding.get_ids().to_vec())
            .map_err(|_| reason("text"))
    }

    fn project(&mut self, token: usize) -> Result<Vec<f32>, String> {
        if let Some(found) = self.projected.get(&token) {
            return Ok(found.clone());
        }
        let row = self.words.row(token)?;
        let mut middle = layer(&self.first.0, &self.first.1, &row)?;
        for value in &mut middle {
            *value /= 1.0 + (-*value).exp();
        }
        let out = layer(&self.second.0, &self.second.1, &middle)?;
        if self.projected.len() >= CACHED_TOKENS {
            self.projected.clear();
        }
        self.projected.insert(token, out.clone());
        Ok(out)
    }

    fn code(&self, code: usize) -> Result<&[f32], String> {
        self.codes.row(code).ok_or_else(broken)
    }

    fn prompt(&mut self, text: &str) -> Result<Vec<usize>, String> {
        let shape = &self.shape;
        let (start, end) = (shape.turn_start, shape.turn_end);
        let mut ids = vec![start];
        ids.extend(self.encode("assistant\n")?);
        let opening = ids.len();
        ids.extend(self.encode(text)?);
        if ids.len() == opening {
            return Ok(Vec::new());
        }
        ids.push(end);
        ids.extend(self.encode("\n")?);
        ids.push(start);
        ids.extend(self.encode("assistant\n")?);
        Ok(ids.into_iter().map(|id| id as usize).collect())
    }

    fn language(&self, speaker: &str, language: Option<&str>) -> Option<usize> {
        let named = self.recipe.language(language);
        if matches!(named, None | Some("chinese")) {
            if let Some(dialect) = self.dialects.get(speaker) {
                return self.languages.get(dialect).copied();
            }
        }
        named.and_then(|name| self.languages.get(name).copied())
    }

    fn rows(
        &mut self,
        ids: &[usize],
        speaker: usize,
        language: Option<usize>,
    ) -> Result<(Vec<f32>, usize, Vec<Vec<f32>>, Vec<f32>), String> {
        let shape = &self.shape;
        let mut prefix = match language {
            Some(language) => vec![shape.think, shape.think_start, language, shape.think_end],
            None => vec![shape.no_think, shape.think_start, shape.think_end],
        };
        prefix.extend([speaker, shape.pad, shape.start]);
        let (pad_id, start_id, end_id, codec_start) = (
            shape.text_pad,
            shape.text_start,
            shape.text_end,
            shape.start,
        );
        let pad = self.project(pad_id)?;
        let opening = self.project(start_id)?;
        let closing = self.project(end_id)?;
        let mut rows: Vec<Vec<f32>> = Vec::new();
        for id in &ids[..3] {
            rows.push(self.project(*id)?);
        }
        for (index, code) in prefix[..prefix.len() - 1].iter().enumerate() {
            let mut row = if index + 2 == prefix.len() {
                opening.clone()
            } else {
                pad.clone()
            };
            add(&mut row, self.code(*code)?);
            rows.push(row);
        }
        let mut first = self.project(ids[3])?;
        add(&mut first, self.code(codec_start)?);
        rows.push(first);
        let mut trailing = Vec::new();
        for id in &ids[4..ids.len() - 5] {
            trailing.push(self.project(*id)?);
        }
        trailing.push(closing);
        let count = rows.len();
        Ok((rows.concat(), count, trailing, pad))
    }

    fn run_prefill(
        &mut self,
        rows: Vec<f32>,
        count: usize,
    ) -> Result<(Vec<f32>, Vec<f32>, DynValue, DynValue), String> {
        let shape = &self.shape;
        let positions: Vec<i64> = (0..3).flat_map(|_| 0..count as i64).collect();
        let inputs = ort::inputs![
            "inputs_embeds" => Tensor::from_array(([1, count, shape.hidden], rows)).map_err(ran)?,
            "attention_mask" => Tensor::from_array(([1, count], vec![1i64; count])).map_err(ran)?,
            "position_ids" => Tensor::from_array(([3, 1, count], positions)).map_err(ran)?,
        ];
        let (layers, heads, head) = (shape.layers, shape.heads, shape.head);
        let outputs = self.prefill.run(inputs).map_err(ran)?;
        let floats = |name: &str| -> Result<Vec<f32>, String> {
            let value = outputs.get(name).ok_or_else(broken)?;
            let (_, data) = value.try_extract_tensor::<f32>().map_err(|_| broken())?;
            Ok(data.to_vec())
        };
        let logits = floats("logits")?;
        let hidden = floats("hidden_states")?;
        let mut keys = Vec::with_capacity(layers * heads * count * head);
        let mut values = Vec::with_capacity(layers * heads * count * head);
        for index in 0..layers {
            keys.extend(floats(&format!("present_key_{index}"))?);
            values.extend(floats(&format!("present_value_{index}"))?);
        }
        if keys.len() != layers * heads * count * head || values.len() != keys.len() {
            return Err(broken());
        }
        let dims = [layers, 1, heads, count, head];
        Ok((
            logits,
            hidden,
            Tensor::from_array((dims, keys)).map_err(ran)?.into_dyn(),
            Tensor::from_array((dims, values)).map_err(ran)?.into_dyn(),
        ))
    }

    fn fill_frame(&mut self, hidden: &[f32], first: usize) -> Result<Vec<usize>, String> {
        let shape = &self.shape;
        let (width, vocabulary) = (shape.hidden, shape.predictor_vocabulary);
        let dims = [
            shape.predictor_layers,
            1,
            shape.predictor_heads,
            0,
            shape.predictor_head,
        ];
        let last = hidden
            .get(hidden.len().saturating_sub(width)..)
            .ok_or_else(broken)?;
        let mut input = last.to_vec();
        input.extend_from_slice(self.code(first)?);
        let mut keys: DynValue = Tensor::from_array((dims, Vec::<f32>::new()))
            .map_err(ran)?
            .into_dyn();
        let mut values: DynValue = Tensor::from_array((dims, Vec::<f32>::new()))
            .map_err(ran)?
            .into_dyn();
        let mut frame = vec![first];
        for group in 1..shape.groups {
            let steps = input.len() / width;
            let inputs: Vec<(Cow<'_, str>, SessionInputValue<'_>)> = vec![
                (
                    "inputs_embeds".into(),
                    Tensor::from_array(([1, steps, width], std::mem::take(&mut input)))
                        .map_err(ran)?
                        .into(),
                ),
                (
                    "generation_steps".into(),
                    Tensor::from_array(([1usize], vec![group as i64 - 1]))
                        .map_err(ran)?
                        .into(),
                ),
                ("past_keys".into(), keys.into()),
                ("past_values".into(), values.into()),
            ];
            let mut outputs = self.predictor.run(inputs).map_err(ran)?;
            let scores = {
                let value = outputs.get("logits").ok_or_else(broken)?;
                let (_, data) = value.try_extract_tensor::<f32>().map_err(|_| broken())?;
                data.get(data.len().saturating_sub(vocabulary)..)
                    .filter(|scores| scores.len() == vocabulary)
                    .ok_or_else(broken)?
                    .to_vec()
            };
            keys = outputs.remove("present_keys").ok_or_else(broken)?;
            values = outputs.remove("present_values").ok_or_else(broken)?;
            drop(outputs);
            let code = self
                .random
                .pick(&scores, self.recipe.temperature, self.recipe.top_k);
            frame.push(code);
            if group + 1 < shape.groups {
                input = self.predictor_codes[group - 1]
                    .row(code)
                    .ok_or_else(broken)?
                    .to_vec();
            }
        }
        Ok(frame)
    }

    fn next_input(&self, frame: &[usize], text: &[f32]) -> Result<Vec<f32>, String> {
        let mut input = self.code(frame[0])?.to_vec();
        for (group, code) in frame.iter().enumerate().skip(1) {
            add(
                &mut input,
                self.predictor_codes[group - 1]
                    .row(*code)
                    .ok_or_else(broken)?,
            );
        }
        add(&mut input, text);
        Ok(input)
    }

    fn first_code(&mut self, logits: &[f32], step: usize, said: &HashSet<usize>) -> usize {
        let shape = &self.shape;
        let mut scores = logits[logits.len() - shape.vocabulary..].to_vec();
        for code in said {
            let score = &mut scores[*code];
            *score = if *score > 0.0 {
                *score / self.recipe.repetition_penalty
            } else {
                *score * self.recipe.repetition_penalty
            };
        }
        for (code, score) in scores.iter_mut().enumerate() {
            let ends = code == shape.end;
            if (code >= shape.predictor_vocabulary && !ends)
                || (ends && step < FIRST_FRAMES_WITHOUT_END)
            {
                *score = f32::NEG_INFINITY;
            }
        }
        self.random
            .pick(&scores, self.recipe.temperature, self.recipe.top_k)
    }

    fn frames(
        &mut self,
        text: &str,
        voice: &str,
        language: Option<&str>,
    ) -> Result<Vec<Vec<usize>>, String> {
        let speaker_name = self
            .recipe
            .voice(voice)
            .map(|voice| voice.speaker.to_ascii_lowercase())
            .ok_or_else(|| reason("voice"))?;
        let speaker = *self
            .speakers
            .get(&speaker_name)
            .ok_or_else(|| reason("voice"))?;
        let language = self.language(&speaker_name, language);
        let ids = self.prompt(text)?;
        if ids.len() < 9 {
            return Ok(Vec::new());
        }
        let (rows, count, trailing, pad) = self.rows(&ids, speaker, language)?;
        let (mut logits, mut hidden, mut keys, mut values) = self.run_prefill(rows, count)?;
        let most = self.recipe.max_frames.min(24 + 4 * text.chars().count());
        let width = self.shape.hidden;
        let mut frames = Vec::new();
        let mut said = HashSet::new();
        for step in 0..most {
            if logits.len() < self.shape.vocabulary {
                return Err(broken());
            }
            let first = self.first_code(&logits, step, &said);
            if first == self.shape.end {
                break;
            }
            said.insert(first);
            let frame = self.fill_frame(&hidden, first)?;
            let text_row = trailing.get(step).unwrap_or(&pad);
            let input = self.next_input(&frame, text_row)?;
            frames.push(frame);
            let seen = count + step + 1;
            let inputs: Vec<(Cow<'_, str>, SessionInputValue<'_>)> = vec![
                (
                    "inputs_embeds".into(),
                    Tensor::from_array(([1, 1, width], input))
                        .map_err(ran)?
                        .into(),
                ),
                (
                    "attention_mask".into(),
                    Tensor::from_array(([1, seen], vec![1i64; seen]))
                        .map_err(ran)?
                        .into(),
                ),
                (
                    "position_ids".into(),
                    Tensor::from_array(([3, 1, 1], vec![(seen - 1) as i64; 3]))
                        .map_err(ran)?
                        .into(),
                ),
                ("past_keys".into(), keys.into()),
                ("past_values".into(), values.into()),
            ];
            let mut outputs = self.decode.run(inputs).map_err(ran)?;
            let floats = |name: &str| -> Result<Vec<f32>, String> {
                let value = outputs.get(name).ok_or_else(broken)?;
                let (_, data) = value.try_extract_tensor::<f32>().map_err(|_| broken())?;
                Ok(data.to_vec())
            };
            logits = floats("logits")?;
            hidden = floats("hidden_states")?;
            keys = outputs.remove("present_keys").ok_or_else(broken)?;
            values = outputs.remove("present_values").ok_or_else(broken)?;
        }
        Ok(frames)
    }

    fn samples(&mut self, frames: &[Vec<usize>]) -> Result<Vec<f32>, String> {
        let groups = self.shape.groups;
        let count = frames.len();
        let mut codes = vec![0i64; groups * count];
        for (step, frame) in frames.iter().enumerate() {
            for (group, code) in frame.iter().enumerate() {
                codes[group * count + step] = *code as i64;
            }
        }
        let tensor = Tensor::from_array(([1, groups, count], codes)).map_err(ran)?;
        let outputs = self
            .codec
            .run(ort::inputs![self.codec_input.as_str() => tensor])
            .map_err(ran)?;
        let value = outputs.values().next().ok_or_else(broken)?;
        let (_, data) = value.try_extract_tensor::<f32>().map_err(|_| broken())?;
        Ok(data.iter().map(|sample| sample.clamp(-1.0, 1.0)).collect())
    }

    pub(crate) fn rate(&self) -> u32 {
        self.recipe.rate
    }

    pub(crate) fn speak(
        &mut self,
        text: &str,
        voice: &str,
        language: Option<&str>,
        speed: f32,
    ) -> Result<Vec<f32>, String> {
        let text: String = text.trim().chars().take(MOST_CHARACTERS).collect();
        if text.is_empty() {
            return Ok(Vec::new());
        }
        let frames = self.frames(&text, voice, language)?;
        if frames.is_empty() {
            return Ok(Vec::new());
        }
        let samples = self.samples(&frames)?;
        Ok(stretch(&samples, speed, self.recipe.rate))
    }
}

fn stretch(samples: &[f32], speed: f32, rate: u32) -> Vec<f32> {
    let speed = if speed.is_finite() {
        speed.clamp(0.5, 2.0)
    } else {
        1.0
    };
    if (speed - 1.0).abs() < 0.02 || samples.len() < 4 {
        return samples.to_vec();
    }
    let window = (rate as usize / 25).max(64);
    let hop_out = window / 2;
    let hop_in = (hop_out as f32 * speed) as usize;
    let search = window / 4;
    let shape: Vec<f32> = (0..window)
        .map(|index| {
            let phase = std::f32::consts::PI * 2.0 * index as f32 / window as f32;
            0.5 - 0.5 * phase.cos()
        })
        .collect();
    let length = (samples.len() as f32 / speed) as usize + window;
    let mut out = vec![0f32; length];
    let mut weight = vec![0f32; length];
    let mut previous: Option<usize> = None;
    let mut written = 0;
    let mut nominal = 0usize;
    while nominal + window < samples.len() && written + window < length {
        let start = match previous {
            None => nominal,
            Some(last) => {
                let natural = last + hop_out;
                let low = nominal.saturating_sub(search);
                let high = (nominal + search).min(samples.len() - window);
                (low..=high)
                    .max_by(|a, b| {
                        let score = |at: usize| {
                            dot(
                                &samples[at..at + hop_out],
                                &samples[natural.min(samples.len() - hop_out)..][..hop_out],
                            )
                        };
                        score(*a).total_cmp(&score(*b))
                    })
                    .unwrap_or(nominal)
            }
        };
        for index in 0..window {
            out[written + index] += samples[start + index] * shape[index];
            weight[written + index] += shape[index];
        }
        previous = Some(start);
        written += hop_out;
        nominal += hop_in;
    }
    out.truncate(written + hop_out);
    for (value, total) in out.iter_mut().zip(&weight) {
        if *total > 1e-3 {
            *value /= total;
        }
    }
    out
}

#[cfg(test)]
#[path = "tests/speech_files.rs"]
mod files;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn faster_speech_is_shorter_and_slower_longer() {
        let samples: Vec<f32> = (0..24_000)
            .map(|index| (index as f32 * 0.05).sin())
            .collect();
        let quick = stretch(&samples, 1.5, 24_000);
        let slow = stretch(&samples, 0.75, 24_000);
        assert!((quick.len() as f32 - 16_000.0).abs() < 2_000.0);
        assert!((slow.len() as f32 - 32_000.0).abs() < 2_000.0);
        assert_eq!(stretch(&samples, 1.0, 24_000).len(), samples.len());
    }

    #[test]
    fn sampling_keeps_to_the_likeliest() {
        let mut random = Random(7);
        let scores = vec![0.0, 10.0, f32::NEG_INFINITY, 9.5];
        for _ in 0..50 {
            let picked = random.pick(&scores, 0.9, 2);
            assert!(picked == 1 || picked == 3);
        }
    }
}
