// SPDX-License-Identifier: Apache-2.0

//! Yjs updates applied to a canvas, and this crate's error.

use yrs::updates::decoder::Decode;
use yrs::{Doc, Transact, Update};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("zip: {0}")]
    Zip(#[from] zip::result::ZipError),
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("update could not be applied")]
    BadUpdate,
    #[error("render failed: {0}")]
    Render(String),
}

pub fn apply_update_bytes(doc: &Doc, bytes: &[u8]) -> Result<(), Error> {
    let update = if bytes.first() == Some(&0) && bytes.len() > 2 {
        Update::decode_v2(bytes).or_else(|_| Update::decode_v1(bytes))
    } else {
        Update::decode_v1(bytes).or_else(|_| Update::decode_v2(bytes))
    }
    .map_err(|_| Error::BadUpdate)?;
    crate::notes::model::sync::apply_update(&mut doc.transact_mut(), update)
        .map_err(|_| Error::BadUpdate)
}
