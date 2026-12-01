//! `misty-models`: Misty's helper that runs open ONNX models on this computer (embeddings for text
//! and pictures, a picture's caption, a voice speaking text), each as its registry recipe
//! says (`models_runtime::Recipe`), so it knows no model by name. It reads one request at a time
//! from stdin, answers on what was stdout (stdout itself is turned to stderr, so nothing a library
//! prints can break a frame), and ends when stdin closes. The app starts it confined to the model's
//! folder, with no network.

#![allow(clippy::disallowed_methods, clippy::disallowed_types)]

use std::collections::BTreeMap;
use std::io::{self, BufReader, Write};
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

#[cfg(unix)]
fn answers() -> Box<dyn Write> {
    use std::os::fd::FromRawFd;
    // SAFETY: dup only copies the process's own stdout descriptor and touches no memory.
    let kept = unsafe { libc::dup(libc::STDOUT_FILENO) };
    // SAFETY: dup2 points the stdout descriptor at stderr; both are the process's own descriptors.
    if kept < 0 || unsafe { libc::dup2(libc::STDERR_FILENO, libc::STDOUT_FILENO) } < 0 {
        return Box::new(io::stdout());
    }
    // SAFETY: `kept` is a fresh descriptor from dup that nothing else owns or closes.
    Box::new(unsafe { std::fs::File::from_raw_fd(kept) })
}

#[cfg(not(unix))]
fn answers() -> Box<dyn Write> {
    Box::new(io::stdout())
}

fn main() {
    let mut output = answers();
    let mut input = BufReader::new(io::stdin().lock());
    let mut open_model = None;
    while let Ok(Some((request, payload))) = protocol::read_frame::<Request>(&mut input) {
        let (answer, bytes) = answer(&mut open_model, request, &payload);
        if protocol::write_frame(&mut output, &Reply { answer }, &bytes).is_err() {
            break;
        }
    }
    std::process::exit(0);
}
