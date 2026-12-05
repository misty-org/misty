//! The worker's models: runs open ONNX models on this computer (embeddings for text and pictures, a
//! picture's caption, a voice speaking text), each as its registry recipe says
//! (`models_runtime::Recipe`), so it knows no model by name. Each model Misty loads is one channel
//! of the worker: the first request opens it, and it is unloaded when the channel closes.

#![allow(clippy::disallowed_methods, clippy::disallowed_types)]

use std::collections::BTreeMap;
use std::io::{BufReader, Read, Write};
use std::path::Path;

use models_runtime::protocol::{self, floats_to_bytes, vectors_to_bytes, Answer, Reply, Request};
use models_runtime::{reason, Recipe};

mod caption;
mod model;
mod picture;
mod speech;
mod text;

#[cfg(test)]
mod tests;

use caption::Captioner;
use model::Files;
use picture::PictureModel;
use speech::Speaker;
use text::TextModel;

type Answered = (Result<Answer, String>, Vec<u8>);

struct Open {
    words: Option<TextModel>,
    pictures: Option<PictureModel>,
    label: Option<String>,
    captioner: Option<Captioner>,
    speaker: Option<Speaker>,
}

fn failed(error: String) -> Answered {
    (Err(error), Vec::new())
}

fn open(recipe: &Recipe, dir: &Path, names: &BTreeMap<String, String>) -> Result<Open, String> {
    if let Some(problem) = recipe.problem() {
        return Err(reason(problem));
    }
    let files = Files::new(dir, names);
    Ok(Open {
        words: recipe
            .text
            .as_ref()
            .map(|text| TextModel::open(&files, text))
            .transpose()?,
        pictures: recipe
            .picture
            .as_ref()
            .map(|picture| PictureModel::open(&files, picture))
            .transpose()?,
        label: recipe.label.clone(),
        captioner: recipe
            .caption
            .as_ref()
            .map(|caption| Captioner::open(&files, caption))
            .transpose()?,
        speaker: recipe
            .speech
            .as_ref()
            .map(|speech| Speaker::open(&files, speech))
            .transpose()?,
    })
}

fn vectors(found: Result<Vec<Vec<f32>>, String>) -> Answered {
    match found {
        Ok(vectors) => {
            let count = vectors.len();
            let width = vectors.first().map_or(0, Vec::len);
            if vectors.iter().any(|vector| vector.len() != width) {
                return failed(reason("model"));
            }
            (
                Ok(Answer::Vectors { count, width }),
                vectors_to_bytes(&vectors),
            )
        }
        Err(error) => failed(error),
    }
}

fn label(
    pictures: &mut PictureModel,
    words: &mut TextModel,
    template: &str,
    picture: &[u8],
    labels: Vec<String>,
    top: usize,
) -> Result<Vec<(String, f32)>, String> {
    let seen = pictures.embed(picture)?;
    let phrases = labels
        .iter()
        .map(|label| template.replacen("{}", label.trim(), 1))
        .collect();
    let said = words.embed(phrases)?;
    let mut scored: Vec<(String, f32)> = labels
        .into_iter()
        .zip(said.iter().map(|vector| model::cosine(&seen, vector)))
        .collect();
    scored.sort_by(|left, right| right.1.total_cmp(&left.1));
    scored.truncate(top);
    Ok(scored)
}

fn answer(open_model: &mut Option<Open>, request: Request, payload: &[u8]) -> Answered {
    if let Request::Open { recipe, dir, files } = &request {
        *open_model = None;
        return match open(recipe, dir, files) {
            Ok(opened) => {
                *open_model = Some(opened);
                (Ok(Answer::Opened), Vec::new())
            }
            Err(error) => failed(error),
        };
    }
    let Some(model) = open_model.as_mut() else {
        return failed(reason("not_open"));
    };
    let Open {
        words,
        pictures,
        label: template,
        captioner,
        speaker,
    } = model;
    match request {
        Request::EmbedText { texts, query } => match words {
            Some(words) => vectors(words.embed_marked(texts, query)),
            None => failed(reason("kind")),
        },
        Request::EmbedPicture => match pictures {
            Some(pictures) => match pictures.embed(payload) {
                Ok(vector) => (
                    Ok(Answer::Vector {
                        width: vector.len(),
                    }),
                    floats_to_bytes(&vector),
                ),
                Err(error) => failed(error),
            },
            None => failed(reason("kind")),
        },
        Request::Label { labels, top } => match (pictures, words, template.as_deref()) {
            (Some(pictures), Some(words), Some(template)) => {
                match label(pictures, words, template, payload, labels, top) {
                    Ok(labels) => (Ok(Answer::Labels { labels }), Vec::new()),
                    Err(error) => failed(error),
                }
            }
            _ => failed(reason("kind")),
        },
        Request::Caption => match captioner {
            Some(captioner) => match captioner.caption(payload) {
                Ok(text) => (Ok(Answer::Caption { text }), Vec::new()),
                Err(error) => failed(error),
            },
            None => failed(reason("kind")),
        },
        Request::Speak {
            text,
            voice,
            language,
            speed,
        } => match speaker {
            Some(speaker) => match speaker.speak(&text, &voice, language.as_deref(), speed) {
                Ok(samples) => (
                    Ok(Answer::Speech {
                        rate: speaker.rate(),
                    }),
                    floats_to_bytes(&samples),
                ),
                Err(error) => failed(error),
            },
            None => failed(reason("kind")),
        },
        Request::Open { .. } => failed(reason("kind")),
    }
}
fn use_linked_runtime() {
    // SAFETY: OrtGetApiBase is ONNX Runtime's own entry point, linked in statically, and returns a
    // pointer to a static table that lives as long as the program.
    let api = unsafe {
        let base = ort::sys::OrtGetApiBase();
        if base.is_null() {
            return;
        }
        ((*base).GetApi)(ort::sys::ORT_API_VERSION)
    };
    if !api.is_null() {
        // SAFETY: a non-null table from GetApi is valid for the program's life, and set_api copies it.
        ort::set_api(unsafe { std::ptr::read(api) });
    }
}
pub fn serve(input: impl Read, mut output: impl Write) {
    let mut input = BufReader::new(input);
    let mut open_model = None;
    while let Ok(Some((request, payload))) = protocol::read_frame::<Request>(&mut input) {
        let (answer, bytes) = answer(&mut open_model, request, &payload);
        if protocol::write_frame(&mut output, &Reply { answer }, &bytes).is_err() {
            break;
        }
    }
}
