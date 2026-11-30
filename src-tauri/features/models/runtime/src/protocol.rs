//! The frames between the app and `misty-models`, framed as the speech helper's are: a JSON header
//! and a byte payload, each after its little-endian u32 length. A picture travels as the payload of
//! its request, and vectors come back as the payload of their reply, as little-endian f32s. Faces
//! come back in the reply's header, each with its place as fractions of the upright picture's
//! width and height and its unit-length vector.

use std::collections::BTreeMap;
use std::io::{self, Read, Write};
use std::path::PathBuf;

use serde::{de::DeserializeOwned, Deserialize, Serialize};

pub const MOST_FRAME_BYTES: usize = 1 << 30;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Request {
    Open {
        recipe: crate::Recipe,
        dir: PathBuf,
        files: BTreeMap<String, String>,
    },
    EmbedText {
        texts: Vec<String>,
        query: bool,
    },
    EmbedPicture,
    Label {
        labels: Vec<String>,
        top: usize,
    },
    Faces,
    Caption,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct Face {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub score: f32,
    pub vector: Vec<f32>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Answer {
    Opened,
    Vectors { count: usize, width: usize },
    Vector { width: usize },
    Labels { labels: Vec<(String, f32)> },
    Faces { faces: Vec<Face> },
    Caption { text: String },
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct Reply {
    pub answer: Result<Answer, String>,
}

pub fn encode(header: &impl Serialize, payload: &[u8]) -> io::Result<Vec<u8>> {
    let header = serde_json::to_vec(header).map_err(io::Error::other)?;
    if header.len() > MOST_FRAME_BYTES || payload.len() > MOST_FRAME_BYTES {
        return Err(io::Error::other(
            "the message is over the models helper's limit",
        ));
    }
    let mut frame = Vec::with_capacity(8 + header.len() + payload.len());
    frame.extend_from_slice(&(header.len() as u32).to_le_bytes());
    frame.extend_from_slice(&header);
    frame.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    frame.extend_from_slice(payload);
    Ok(frame)
}

pub fn write_frame(
    output: &mut impl Write,
    header: &impl Serialize,
    payload: &[u8],
) -> io::Result<()> {
    let frame = encode(header, payload)?;
    output.write_all(&frame)?;
    output.flush()
}

fn read_length(input: &mut impl Read) -> io::Result<Option<usize>> {
    let mut bytes = [0u8; 4];
    let mut filled = 0;
    while filled < bytes.len() {
        match input.read(&mut bytes[filled..]) {
            Ok(0) if filled == 0 => return Ok(None),
            Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
            Ok(read) => filled += read,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
    let length = u32::from_le_bytes(bytes) as usize;
    if length > MOST_FRAME_BYTES {
        return Err(io::Error::other(
            "the message is over the models helper's limit",
        ));
    }
    Ok(Some(length))
}

fn read_bytes(input: &mut impl Read, length: usize) -> io::Result<Vec<u8>> {
    let mut bytes = vec![0u8; length];
    input.read_exact(&mut bytes)?;
    Ok(bytes)
}

pub fn read_frame<T: DeserializeOwned>(input: &mut impl Read) -> io::Result<Option<(T, Vec<u8>)>> {
    let Some(header_length) = read_length(input)? else {
        return Ok(None);
    };
    let header = read_bytes(input, header_length)?;
    let payload_length = read_length(input)?.ok_or(io::ErrorKind::UnexpectedEof)?;
    let payload = read_bytes(input, payload_length)?;
    let value = serde_json::from_slice(&header).map_err(io::Error::other)?;
    Ok(Some((value, payload)))
}

pub fn floats_to_bytes(floats: &[f32]) -> Vec<u8> {
    floats.iter().flat_map(|float| float.to_le_bytes()).collect()
}

pub fn bytes_to_floats(bytes: &[u8]) -> Vec<f32> {
    bytes
        .chunks_exact(4)
        .map(|four| f32::from_le_bytes([four[0], four[1], four[2], four[3]]))
        .collect()
}

pub fn vectors_to_bytes(vectors: &[Vec<f32>]) -> Vec<u8> {
    vectors
        .iter()
        .flat_map(|vector| floats_to_bytes(vector))
        .collect()
}

pub fn bytes_to_vectors(bytes: &[u8], count: usize, width: usize) -> Option<Vec<Vec<f32>>> {
    if width == 0 || bytes.len() != count.checked_mul(width)?.checked_mul(4)? {
        return (count == 0 && bytes.is_empty()).then(Vec::new);
    }
    Some(
        bytes_to_floats(bytes)
            .chunks_exact(width)
            .map(<[f32]>::to_vec)
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_and_its_picture_come_back_as_they_were_sent() {
        let open = Request::Open {
            recipe: serde_json::from_str(r#"{"picture": {}}"#).unwrap(),
            dir: PathBuf::from("/models/siglip"),
            files: BTreeMap::from([("model".into(), "vision_model.onnx".into())]),
        };
        let mut wire = Vec::new();
        write_frame(&mut wire, &open, &[]).unwrap();
        write_frame(&mut wire, &Request::EmbedPicture, &[9, 8, 7]).unwrap();
        let mut reading = wire.as_slice();
        let (first, empty) = read_frame::<Request>(&mut reading).unwrap().unwrap();
        assert_eq!(first, open);
        assert!(empty.is_empty());
        let (second, picture) = read_frame::<Request>(&mut reading).unwrap().unwrap();
        assert_eq!(second, Request::EmbedPicture);
        assert_eq!(picture, [9, 8, 7]);
        assert!(read_frame::<Request>(&mut reading).unwrap().is_none());
    }

    #[test]
    fn faces_and_captions_come_back_as_they_were_sent() {
        let faces = Reply {
            answer: Ok(Answer::Faces {
                faces: vec![Face {
                    x: 0.25,
                    y: 0.5,
                    w: 0.125,
                    h: 0.25,
                    score: 0.75,
                    vector: vec![0.5, -0.5],
                }],
            }),
        };
        let caption = Reply {
            answer: Ok(Answer::Caption {
                text: "A dog on a beach".into(),
            }),
        };
        let mut wire = Vec::new();
        write_frame(&mut wire, &Request::Faces, &[1]).unwrap();
        write_frame(&mut wire, &faces, &[]).unwrap();
        write_frame(&mut wire, &caption, &[]).unwrap();
        let mut reading = wire.as_slice();
        let (request, picture) = read_frame::<Request>(&mut reading).unwrap().unwrap();
        assert_eq!((request, picture), (Request::Faces, vec![1]));
        assert_eq!(read_frame::<Reply>(&mut reading).unwrap().unwrap().0, faces);
        assert_eq!(read_frame::<Reply>(&mut reading).unwrap().unwrap().0, caption);
    }

    #[test]
    fn vectors_come_back_in_their_rows() {
        let vectors = vec![vec![0.5f32, -1.0, 0.25], vec![1.0, 0.0, -0.5]];
        let bytes = vectors_to_bytes(&vectors);
        assert_eq!(bytes_to_vectors(&bytes, 2, 3), Some(vectors));
        assert_eq!(bytes_to_vectors(&bytes, 3, 3), None);
        assert_eq!(bytes_to_vectors(&[], 0, 0), Some(Vec::new()));
    }

    #[test]
    fn a_cut_off_frame_is_an_error_not_an_end() {
        let mut wire = Vec::new();
        let reply = Reply {
            answer: Ok(Answer::Vector { width: 1 }),
        };
        write_frame(&mut wire, &reply, &[1, 2, 3, 4]).unwrap();
        wire.truncate(wire.len() - 2);
        assert!(read_frame::<Reply>(&mut wire.as_slice()).is_err());
    }
}
