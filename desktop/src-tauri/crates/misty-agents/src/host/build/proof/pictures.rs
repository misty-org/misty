//! Copies a picture or a recording an agent made into Misty's own data. What it is comes from its first bytes, never
//! from its name.

use std::io::{Read as _, Seek as _, SeekFrom, Write as _};
use std::path::{Path, PathBuf};

use misty_core::files::fs;
use misty_core::project::path::resolve_workspace_path;

const MOST_IMAGE: u64 = 20 * 1024 * 1024;
const MOST_VIDEO: u64 = 200 * 1024 * 1024;

/// The type and the ending of a file Misty shows. An SVG can hold scripts, so it isn't one of them.
fn kind_of(start: &[u8]) -> Option<(&'static str, &'static str)> {
    let brand = start.get(8..12);
    if start.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some(("image/png", "png"))
    } else if start.starts_with(&[0xff, 0xd8, 0xff]) {
        Some(("image/jpeg", "jpg"))
    } else if start.starts_with(b"GIF87a") || start.starts_with(b"GIF89a") {
        Some(("image/gif", "gif"))
    } else if start.starts_with(b"RIFF") && brand == Some(b"WEBP".as_slice()) {
        Some(("image/webp", "webp"))
    } else if start.get(4..8) == Some(b"ftyp".as_slice()) {
        match brand? {
            b"qt  " => Some(("video/quicktime", "mov")),
            // Pictures in the same container, which windows can't show.
            b"heic" | b"heix" | b"mif1" | b"msf1" | b"avif" | b"avis" => None,
            _ => Some(("video/mp4", "mp4")),
        }
    } else if start.starts_with(&[0x1a, 0x45, 0xdf, 0xa3]) {
        Some(("video/webm", "webm"))
    } else {
        None
    }
}

#[derive(Debug)]
pub(super) struct Copied {
    pub media: &'static str,
    pub file: String,
    pub bytes: u64,
}

/// `path` is in the chat's folder, by its name from there or in full.
pub(super) fn copy(folder: &Path, path: &str, into: &Path, id: &str) -> Result<Copied, String> {
    let root = fs::canonicalize(folder).map_err(|error| error.to_string())?;
    let named = Path::new(path);
    let inside = if named.is_absolute() {
        named
            .strip_prefix(&root)
            .or_else(|_| named.strip_prefix(folder))
            .map_err(|_| "Choose a file in this chat's folder.")?
    } else {
        named
    };
    let inside = inside.to_string_lossy();
    let real: PathBuf = resolve_workspace_path(&root, &inside)?;
    let mut from = fs::File::open(&real).map_err(|_| format!("{path} couldn't be opened."))?;
    let meta = from.metadata().map_err(|error| error.to_string())?;
    if !meta.is_file() {
        return Err(format!("{path} isn't a file."));
    }
    let mut start = Vec::new();
    (&mut from)
        .take(16)
        .read_to_end(&mut start)
        .map_err(|error| error.to_string())?;
    let (media, ending) = kind_of(&start)
        .ok_or("Add a PNG, JPEG, GIF or WebP picture, or an MP4, MOV or WebM recording.")?;
    let most = if media.starts_with("image/") {
        MOST_IMAGE
    } else {
        MOST_VIDEO
    };
    if meta.len() > most {
        return Err(format!(
            "{path} is too big. The most is {} MB.",
            most / 1024 / 1024
        ));
    }
    fs::create_dir_all(into).map_err(|error| error.to_string())?;
    let file = format!("{id}.{ending}");
    let to = into.join(&file);
    let copied = (|| {
        let mut out = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&to)?;
        out.write_all(&start)?;
        // It can still grow while it is copied, so the limit holds for what is read too.
        let mut rest = from.take(most + 1 - start.len() as u64);
        let more = std::io::copy(&mut rest, &mut out)?;
        out.flush()?;
        Ok::<u64, std::io::Error>(start.len() as u64 + more)
    })();
    match copied {
        Ok(bytes) if bytes <= most => Ok(Copied { media, file, bytes }),
        Ok(_) => {
            let _ = fs::remove_file(&to);
            Err(format!("{path} is too big."))
        }
        Err(error) => {
            let _ = fs::remove_file(&to);
            Err(error.to_string())
        }
    }
}

/// A part of a kept picture, and where the next one starts.
pub(super) fn part(file: &Path, offset: u64, most: u64) -> Result<(Vec<u8>, Option<u64>), String> {
    let gone = |_| "That picture isn't kept any more.".to_owned();
    let mut from = fs::File::open(file).map_err(gone)?;
    let size = from.metadata().map_err(gone)?.len();
    from.seek(SeekFrom::Start(offset)).map_err(gone)?;
    let mut bytes = Vec::new();
    from.take(most).read_to_end(&mut bytes).map_err(gone)?;
    let next = offset + bytes.len() as u64;
    Ok((bytes, (next < size).then_some(next)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_real_pictures_from_the_folder_are_kept() {
        let folder = tempfile::tempdir().unwrap();
        let kept = tempfile::tempdir().unwrap();
        let png = b"\x89PNG\r\n\x1a\nrest of it, longer than the start";
        fs::write(folder.path().join("a.png"), png).unwrap();
        fs::write(folder.path().join("fake.png"), "<svg onload=1>").unwrap();
        let copied = copy(folder.path(), "a.png", kept.path(), "one").unwrap();
        assert_eq!(
            (copied.media, copied.bytes),
            ("image/png", png.len() as u64)
        );
        assert_eq!(fs::read(kept.path().join("one.png")).unwrap(), png);
        assert!(copy(folder.path(), "fake.png", kept.path(), "two").is_err());
        assert!(copy(folder.path(), "../a.png", kept.path(), "three").is_err());
        assert!(copy(folder.path(), "/etc/hosts", kept.path(), "four").is_err());
    }
}
