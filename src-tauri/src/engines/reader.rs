// Adapted from desktop-cc-gui (MIT, Copyright (c) 2026 zhukunpenglinyutong), src-tauri/src/engine/reader.rs.
//! What engine processes outside a turn still share: the capped line reader, the stderr tail and
//! the staging folders. Turns are read by the engine layer (`engine`).

use std::path::PathBuf;

use tokio::io::{AsyncBufReadExt, BufReader};

pub(crate) const MAX_LINE_BYTES: usize = 16 * 1024 * 1024;
pub fn sweep_staging_dirs() {
    let home = crate::engines::support::paths::app_home();
    for name in ["claude-staging", "grok-staging", "codex-plan-staging"] {
        let dir = home.join(name);
        if ::files::fs::exists(&dir) {
            if let Err(error) = ::files::fs::remove_dir_all(&dir) {
                eprintln!(
                    "[engine] failed to sweep staging dir {}: {error}",
                    dir.display()
                );
            }
        }
    }
}
pub(crate) fn cleanup_staged_files(paths: &[PathBuf]) {
    for path in paths {
        let result = if ::files::fs::is_dir(path) {
            ::files::fs::remove_dir_all(path)
        } else {
            ::files::fs::remove_file(path)
        };
        if let Err(error) = result {
            if error.kind() != std::io::ErrorKind::NotFound {
                eprintln!(
                    "[engine] failed to remove staging path {}: {error}",
                    path.display()
                );
            }
        }
    }
}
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
mod staging_tests {
    



}
