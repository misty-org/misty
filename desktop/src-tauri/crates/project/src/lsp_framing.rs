//! Standard LSP JSON-RPC `Content-Length` message framing with bounded memory allocation.

use std::io::{BufRead, Write};

/// Maximum permitted LSP JSON-RPC payload size (16 MiB).
pub const MAX_LSP_FRAME_BYTES: usize = 16 * 1024 * 1024;

/// Encodes a JSON-RPC payload string as an LSP wire frame (`Content-Length: N\r\n\r\n<payload>`).
pub fn encode_lsp_frame(payload: &str) -> Result<Vec<u8>, String> {
    let bytes = payload.as_bytes();
    if bytes.len() > MAX_LSP_FRAME_BYTES {
        return Err(format!(
            "LSP message exceeds the {} byte safety limit.",
            MAX_LSP_FRAME_BYTES
        ));
    }
    let header = format!("Content-Length: {}\r\n\r\n", bytes.len());
    let mut out = Vec::with_capacity(header.len() + bytes.len());
    out.extend_from_slice(header.as_bytes());
    out.extend_from_slice(bytes);
    Ok(out)
}

/// Writes one LSP wire frame and flushes the sink.
pub fn write_lsp_frame<W: Write>(writer: &mut W, payload: &str) -> Result<(), String> {
    let frame = encode_lsp_frame(payload)?;
    writer
        .write_all(&frame)
        .map_err(|err| format!("Failed writing LSP frame: {err}"))?;
    writer
        .flush()
        .map_err(|err| format!("Failed flushing LSP frame: {err}"))?;
    Ok(())
}

/// Reads the next LSP JSON-RPC frame from a buffered stream.
/// Returns `Ok(None)` on clean EOF before any header line.
pub fn read_lsp_frame<R: BufRead>(reader: &mut R) -> Result<Option<String>, String> {
    let mut content_length: Option<usize> = None;
    let mut saw_any_header = false;
    let mut line = String::new();

    loop {
        line.clear();
        let n = reader
            .read_line(&mut line)
            .map_err(|err| format!("Failed reading LSP header: {err}"))?;
        if n == 0 {
            if !saw_any_header {
                return Ok(None);
            }
            return Err("Unexpected EOF while reading LSP headers.".into());
        }

        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            if saw_any_header {
                break;
            }
            // Skip stray leading empty lines safely.
            continue;
        }
        saw_any_header = true;
        if let Some((name, value)) = trimmed.split_once(':') {
            if name.trim().eq_ignore_ascii_case("Content-Length") {
                let parsed = value
                    .trim()
                    .parse::<usize>()
                    .map_err(|_| format!("Invalid LSP Content-Length header: {}", value.trim()))?;
                if parsed > MAX_LSP_FRAME_BYTES {
                    return Err(format!(
                        "LSP frame length {} exceeds {} byte limit.",
                        parsed, MAX_LSP_FRAME_BYTES
                    ));
                }
                content_length = Some(parsed);
            }
        }
    }

    let length = content_length.ok_or_else(|| "Missing LSP Content-Length header.".to_string())?;
    let mut buf = vec![0u8; length];
    reader
        .read_exact(&mut buf)
        .map_err(|err| format!("Unexpected EOF reading LSP body: {err}"))?;
    String::from_utf8(buf)
        .map(Some)
        .map_err(|err| format!("Invalid UTF-8 in LSP body: {err}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn round_trips_multibyte_and_extra_headers() {
        let payload = r#"{"jsonrpc":"2.0","id":1,"result":{"label":"héllo 🚀"}}"#;
        let framed = encode_lsp_frame(payload).expect("encode");
        let mut cursor = Cursor::new(framed);
        let read = read_lsp_frame(&mut cursor).expect("read").expect("some");
        assert_eq!(read, payload);
        assert!(read_lsp_frame(&mut cursor).expect("eof").is_none());

        let with_extra = format!(
            "Content-Type: application/vscode-jsonrpc; charset=utf-8\r\nContent-Length: {}\r\n\r\n{}",
            payload.len(),
            payload
        );
        let mut cursor2 = Cursor::new(with_extra.into_bytes());
        assert_eq!(
            read_lsp_frame(&mut cursor2).expect("read2").expect("some2"),
            payload
        );
    }

    #[test]
    fn rejects_oversized_content_length() {
        let bad = format!("Content-Length: {}\r\n\r\n", MAX_LSP_FRAME_BYTES + 1);
        let mut cursor = Cursor::new(bad.into_bytes());
        let err = read_lsp_frame(&mut cursor).unwrap_err();
        assert!(err.contains("exceeds"));
    }
}
