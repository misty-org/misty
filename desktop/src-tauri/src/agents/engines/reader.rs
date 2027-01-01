//! What engine processes outside a turn still share: the capped line reader, the stderr tail and
//! the staging folders. Turns are read by the engine layer (`engine`).

pub(crate) use misty_agents::starts::reader::*;

use tokio::io::{AsyncBufReadExt, BufReader};

pub(crate) const MAX_LINE_BYTES: usize = 16 * 1024 * 1024;
pub(crate) enum LineRead {
    Line(Vec<u8>),
    Eof,
    TooLong,
}
pub(crate) async fn read_line_capped<R: tokio::io::AsyncRead + Unpin>(
    reader: &mut BufReader<R>,
    line: &mut Vec<u8>,
) -> std::io::Result<LineRead> {
    loop {
        let available = reader.fill_buf().await?;
        if available.is_empty() {
            return Ok(if line.is_empty() {
                LineRead::Eof
            } else {
                LineRead::Line(std::mem::take(line))
            });
        }
        let end = available
            .iter()
            .position(|b| *b == b'\n')
            .unwrap_or(available.len());
        if line.len() + end > MAX_LINE_BYTES {
            return Ok(LineRead::TooLong);
        }
        line.extend_from_slice(&available[..end]);
        let has_newline = end < available.len();
        reader.consume(end + usize::from(has_newline));
        if has_newline {
            return Ok(LineRead::Line(std::mem::take(line)));
        }
    }
}

#[cfg(test)]
mod staging_tests {}
