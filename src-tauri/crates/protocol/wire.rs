// Copied from Herdr (https://github.com/herdrdev/herdr, src/protocol/wire.rs, commit fc0f99a5),
// licensed under the Apache License, Version 2.0. Changed by Misty: only the framing and the version
// check are kept, the frame cap is Misty's and holds for writing too, and async readers and writers for tokio are added. See NOTICE.

use std::io::{self, Read, Write};

use serde::{de::DeserializeOwned, Deserialize, Serialize};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use crate::messages::PROTOCOL_VERSION;

/// The largest frame either side accepts.
pub const MAX_FRAME: usize = 2 * 1024 * 1024;

const LENGTH_PREFIX_BYTES: usize = 4;

/// Errors that can occur during framing operations.
#[derive(Debug)]
pub enum FramingError {
    /// The decoded payload length exceeds the configured maximum frame size.
    Oversized { claimed: usize, max: usize },
    /// An I/O error occurred while reading or writing.
    Io(io::Error),
    /// Bincode serialization or deserialization failed.
    Bincode(String),
    /// The connection was closed before a complete frame could be read.
    UnexpectedEof,
}

impl std::fmt::Display for FramingError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FramingError::Oversized { claimed, max } => {
                write!(f, "frame size {claimed} exceeds maximum {max}")
            }
            FramingError::Io(e) => write!(f, "I/O error: {e}"),
            FramingError::Bincode(e) => write!(f, "bincode error: {e}"),
            FramingError::UnexpectedEof => write!(f, "unexpected end of stream"),
        }
    }
}

impl std::error::Error for FramingError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            FramingError::Io(e) => Some(e),
            _ => None,
        }
    }
}

impl From<io::Error> for FramingError {
    fn from(e: io::Error) -> Self {
        FramingError::Io(e)
    }
}

fn encode<M: Serialize>(msg: &M) -> Result<Vec<u8>, FramingError> {
    let payload = bincode::serde::encode_to_vec(msg, bincode::config::standard())
        .map_err(|e| FramingError::Bincode(e.to_string()))?;

    let len = payload.len();
    if len > MAX_FRAME {
        return Err(FramingError::Oversized {
            claimed: len,
            max: MAX_FRAME,
        });
    }
    let mut frame = Vec::with_capacity(LENGTH_PREFIX_BYTES + len);
    frame.extend_from_slice(&(len as u32).to_le_bytes());
    frame.extend_from_slice(&payload);
    Ok(frame)
}

fn decode<M: for<'de> Deserialize<'de>>(payload: &[u8]) -> Result<M, FramingError> {
    let claimed_len = payload.len();
    let (msg, consumed) = bincode::serde::decode_from_slice(payload, bincode::config::standard())
        .map_err(|e| FramingError::Bincode(e.to_string()))?;

    // Enforce that the decoder consumed the full payload.
    // Trailing bytes after the decoded message indicate a protocol violation
    // (e.g., a corrupted length prefix or concatenated payloads).
    if consumed != claimed_len {
        return Err(FramingError::Bincode(format!(
            "decoded {} bytes but payload length was {claimed_len}; trailing bytes are not allowed",
            consumed
        )));
    }

    Ok(msg)
}

/// Serializes a message and writes it as a length-prefixed frame:
/// `[u32LE length][bincode payload]`.
pub fn write_message<W: Write, M: Serialize>(writer: &mut W, msg: &M) -> Result<(), FramingError> {
    let frame = encode(msg)?;
    writer.write_all(&frame)?;
    writer.flush()?;
    Ok(())
}

/// Reads and deserializes a length-prefixed frame from a reader.
///
/// Reassembles partial reads correctly. Rejects frames whose declared
/// length exceeds `max_frame_size` without panicking or allocating
/// oversized buffers.
pub fn read_message<R: Read, M: for<'de> Deserialize<'de>>(
    reader: &mut R,
    max_frame_size: usize,
) -> Result<M, FramingError> {
    let mut len_buf = [0u8; LENGTH_PREFIX_BYTES];
    read_exact_or_eof(reader, &mut len_buf)?;
    let claimed_len = u32::from_le_bytes(len_buf) as usize;

    if claimed_len > max_frame_size {
        return Err(FramingError::Oversized {
            claimed: claimed_len,
            max: max_frame_size,
        });
    }

    let mut payload = vec![0u8; claimed_len];
    read_exact_or_eof(reader, &mut payload)?;
    decode(&payload)
}

/// Like `Read::read_exact`, but returns `FramingError::UnexpectedEof`
/// when the reader hits end-of-stream before filling the buffer, instead
/// of the generic `io::ErrorKind::UnexpectedEof`.
fn read_exact_or_eof<R: Read>(reader: &mut R, buf: &mut [u8]) -> Result<(), FramingError> {
    reader.read_exact(buf).map_err(|e| {
        if e.kind() == io::ErrorKind::UnexpectedEof {
            FramingError::UnexpectedEof
        } else {
            FramingError::Io(e)
        }
    })
}

pub fn encode_frame<M: Serialize>(msg: &M) -> Result<Vec<u8>, FramingError> {
    encode(msg)
}

pub async fn write_message_async<W: AsyncWrite + Unpin, M: Serialize>(
    writer: &mut W,
    msg: &M,
) -> Result<(), FramingError> {
    let frame = encode(msg)?;
    writer.write_all(&frame).await?;
    writer.flush().await?;
    Ok(())
}

pub async fn read_message_async<R: AsyncRead + Unpin, M: DeserializeOwned>(
    reader: &mut R,
    max_frame_size: usize,
) -> Result<M, FramingError> {
    let mut len_buf = [0u8; LENGTH_PREFIX_BYTES];
    read_exact_or_eof_async(reader, &mut len_buf).await?;
    let claimed_len = u32::from_le_bytes(len_buf) as usize;
    if claimed_len > max_frame_size {
        return Err(FramingError::Oversized {
            claimed: claimed_len,
            max: max_frame_size,
        });
    }
    let mut payload = vec![0u8; claimed_len];
    read_exact_or_eof_async(reader, &mut payload).await?;
    decode(&payload)
}

async fn read_exact_or_eof_async<R: AsyncRead + Unpin>(
    reader: &mut R,
    buf: &mut [u8],
) -> Result<(), FramingError> {
    match reader.read_exact(buf).await {
        Ok(_) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => Err(FramingError::UnexpectedEof),
        Err(e) => Err(FramingError::Io(e)),
    }
}

/// Result of checking a client's protocol version against the host's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VersionCheck {
    /// Versions are compatible. The host replies with its welcome.
    Compatible,
    /// Versions are incompatible. The host replies with an error and closes.
    Incompatible(String),
}

/// Checks whether a client's protocol version is compatible with this host.
pub fn check_client_version(client_version: u32) -> VersionCheck {
    if client_version == 0 {
        return VersionCheck::Incompatible("protocol version 0 is not supported".to_owned());
    }

    if client_version == PROTOCOL_VERSION {
        VersionCheck::Compatible
    } else if client_version < PROTOCOL_VERSION {
        VersionCheck::Incompatible(format!(
            "Misty speaks protocol {client_version}, older than its host's {PROTOCOL_VERSION}; update Misty"
        ))
    } else {
        VersionCheck::Incompatible(format!(
            "Misty speaks protocol {client_version}, newer than its host's {PROTOCOL_VERSION}; the host needs to be replaced"
        ))
    }
}
