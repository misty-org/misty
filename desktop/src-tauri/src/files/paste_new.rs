// Adapted from Kura (MIT, Copyright (c) 2026 Kura contributors). See NOTICE.
//! Paste, when what was copied is text or a picture and not files: it becomes a new file in the
//! folder, under a free name.
use std::{
    io::{self, Cursor, Write},
    path::Path,
};

use super::failed;
use super::files_gate::Held;
use super::listing::io_text;
use super::undo::{self, Change};

const PIXELS_MOST: usize = 100_000_000;
const NOTHING: &str = "There's nothing copied that can be pasted here.";

pub(crate) fn paste(window: &str, dir: &Path) -> Result<String, String> {
    let mut clipboard = arboard::Clipboard::new()
        .map_err(|error| format!("The clipboard couldn't be read: {error}"))?;
    if let Ok(text) = clipboard.get_text() {
        if !text.is_empty() {
            return made(window, dir, "Pasted text.txt", text.as_bytes());
        }
    }
    let picture = clipboard.get_image().map_err(|_| NOTHING.to_owned())?;
    let bytes = png(picture.width, picture.height, picture.bytes.into_owned())?;
    made(window, dir, "Pasted image.png", &bytes)
}

fn png(width: usize, height: usize, pixels: Vec<u8>) -> Result<Vec<u8>, String> {
    if width.saturating_mul(height) > PIXELS_MOST {
        return Err("The copied picture is too big to paste.".into());
    }
    let picture = u32::try_from(width)
        .ok()
        .zip(u32::try_from(height).ok())
        .and_then(|(width, height)| image::RgbaImage::from_raw(width, height, pixels))
        .ok_or("The copied picture couldn't be read.")?;
    let mut bytes = Cursor::new(Vec::new());
    picture
        .write_to(&mut bytes, image::ImageFormat::Png)
        .map_err(|error| format!("The copied picture couldn't be saved: {error}"))?;
    Ok(bytes.into_inner())
}

fn made(window: &str, dir: &Path, name: &str, bytes: &[u8]) -> Result<String, String> {
    let told = |error: io::Error| failed(&dir.join(name), io_text(&error));
    let (held, mut file) = Held::create(dir).map_err(told)?;
    file.write_all(bytes).map_err(told)?;
    let landed = held.land(file, name).map_err(told)?;
    let target = dir.join(landed);
    undo::record(window, "Paste", Change::Created(target.clone()));
    super::search::note_added(&target);
    Ok(target.display().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_pasted_gets_a_free_name() {
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        let first = made("paste-tests", &root, "Pasted text.txt", b"one").unwrap();
        let second = made("paste-tests", &root, "Pasted text.txt", b"two").unwrap();
        assert_ne!(first, second);
        assert_eq!(std::fs::read(&first).unwrap(), b"one");
        assert_eq!(std::fs::read(&second).unwrap(), b"two");
        assert_eq!(std::fs::read_dir(&root).unwrap().count(), 2);
    }

    #[test]
    fn a_picture_becomes_a_png_and_one_that_does_not_add_up_is_refused() {
        let bytes = png(2, 1, vec![255; 8]).unwrap();
        assert!(bytes.starts_with(b"\x89PNG"));
        assert!(png(2, 2, vec![0; 3]).is_err());
        assert!(png(usize::MAX, 2, Vec::new()).is_err());
    }
}
