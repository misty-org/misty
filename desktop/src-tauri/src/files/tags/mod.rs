// Adapted from Kura (MIT, Copyright (c) 2026 Kura contributors). See NOTICE.
//! Finder tags, the system's own, so Finder and agents agree. macOS keeps a file's tags in the
//! `com.apple.metadata:_kMDItemUserTags` extended attribute: a binary property list holding an
//! array of strings like "Red\n6" (the name, a newline, Finder's color number). Misty reads and
//! writes that attribute directly. Off macOS there are no tags: every list is empty and setting them
//! does nothing.
use std::path::Path;

use ::files::{disk::check_disk_link, Access};

use super::entry::FinderTag;

mod plist;

const COLOR_TAGS: [(&str, u8); 7] = [
    ("Red", 6),
    ("Orange", 7),
    ("Yellow", 5),
    ("Green", 2),
    ("Blue", 4),
    ("Purple", 3),
    ("Gray", 1),
];

#[cfg(target_os = "macos")]
const TAGS_ATTRIBUTE: &[u8] = b"com.apple.metadata:_kMDItemUserTags\0";

/// An item's tags as projects and agents may read them.
pub fn read_tags(path: &Path) -> Vec<FinderTag> {
    if check_disk_link(path, Access::Read).is_err() {
        return Vec::new();
    }
    parse_attribute(path)
}

fn parse_attribute(path: &Path) -> Vec<FinderTag> {
    read_attribute(path)
        .and_then(|data| plist::parse_strings(&data))
        .unwrap_or_default()
        .iter()
        .map(|text| parse_tag(text))
        .collect()
}

pub fn write_tags(path: &Path, tags: &[FinderTag]) -> std::io::Result<()> {
    check_disk_link(path, Access::Write)?;
    set_attribute(path, tags)
}

fn set_attribute(path: &Path, tags: &[FinderTag]) -> std::io::Result<()> {
    if tags.is_empty() {
        return remove_attribute(path);
    }
    let texts: Vec<String> = tags.iter().map(tag_text).collect();
    write_attribute(path, &plist::write_strings(&texts))
}

fn tag_text(tag: &FinderTag) -> String {
    if tag.color == 0 {
        tag.name.clone()
    } else {
        format!("{}\n{}", tag.name, tag.color)
    }
}

fn parse_tag(text: &str) -> FinderTag {
    match text.rsplit_once('\n') {
        Some((name, color)) => FinderTag {
            name: name.to_owned(),
            color: color.trim().parse().unwrap_or(0),
        },
        None => FinderTag {
            color: COLOR_TAGS
                .iter()
                .find(|(standard, _)| *standard == text)
                .map(|(_, color)| *color)
                .unwrap_or(0),
            name: text.to_owned(),
        },
    }
}

#[cfg(target_os = "macos")]
fn c_path(path: &Path) -> std::io::Result<std::ffi::CString> {
    use std::os::unix::ffi::OsStrExt;
    std::ffi::CString::new(path.as_os_str().as_bytes()).map_err(|_| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "That name can't be tagged.",
        )
    })
}

#[cfg(target_os = "macos")]
fn read_attribute(path: &Path) -> Option<Vec<u8>> {
    let c_path = c_path(path).ok()?;
    let name = TAGS_ATTRIBUTE.as_ptr().cast();
    // SAFETY: both strings are NUL-terminated; a null buffer asks for the size.
    let size = unsafe {
        libc::getxattr(
            c_path.as_ptr(),
            name,
            std::ptr::null_mut(),
            0,
            0,
            libc::XATTR_NOFOLLOW,
        )
    };
    if size <= 0 {
        return None;
    }
    let mut buffer = vec![0u8; size as usize];
    // SAFETY: `buffer` has room for `size` bytes.
    let read = unsafe {
        libc::getxattr(
            c_path.as_ptr(),
            name,
            buffer.as_mut_ptr().cast(),
            buffer.len(),
            0,
            libc::XATTR_NOFOLLOW,
        )
    };
    if read <= 0 {
        return None;
    }
    buffer.truncate(read as usize);
    Some(buffer)
}

#[cfg(target_os = "macos")]
fn write_attribute(path: &Path, data: &[u8]) -> std::io::Result<()> {
    let c_path = c_path(path)?;
    // SAFETY: the path and name are NUL-terminated and `data` is `data.len()` bytes long.
    let result = unsafe {
        libc::setxattr(
            c_path.as_ptr(),
            TAGS_ATTRIBUTE.as_ptr().cast(),
            data.as_ptr().cast(),
            data.len(),
            0,
            libc::XATTR_NOFOLLOW,
        )
    };
    if result == 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}

#[cfg(target_os = "macos")]
fn remove_attribute(path: &Path) -> std::io::Result<()> {
    let c_path = c_path(path)?;
    // SAFETY: both strings are NUL-terminated.
    let result = unsafe {
        libc::removexattr(
            c_path.as_ptr(),
            TAGS_ATTRIBUTE.as_ptr().cast(),
            libc::XATTR_NOFOLLOW,
        )
    };
    if result == 0 {
        return Ok(());
    }
    let error = std::io::Error::last_os_error();
    if error.raw_os_error() == Some(libc::ENOATTR) {
        Ok(())
    } else {
        Err(error)
    }
}

#[cfg(not(target_os = "macos"))]
fn read_attribute(_path: &Path) -> Option<Vec<u8>> {
    None
}

#[cfg(not(target_os = "macos"))]
fn write_attribute(_path: &Path, _data: &[u8]) -> std::io::Result<()> {
    Ok(())
}

#[cfg(not(target_os = "macos"))]
fn remove_attribute(_path: &Path) -> std::io::Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_read_back_as_written() {
        let tags = vec![
            FinderTag {
                name: "Red".into(),
                color: 6,
            },
            FinderTag {
                name: "Projects".into(),
                color: 0,
            },
            FinderTag {
                name: "A rather long tag name".into(),
                color: 4,
            },
            FinderTag {
                name: "Café ☕".into(),
                color: 2,
            },
        ];
        let data = plist::write_strings(&tags.iter().map(tag_text).collect::<Vec<_>>());
        let read: Vec<FinderTag> = plist::parse_strings(&data)
            .expect("parse")
            .iter()
            .map(|text| parse_tag(text))
            .collect();
        assert_eq!(read, tags);
    }

    #[test]
    fn a_bare_color_name_takes_finders_color() {
        assert_eq!(
            parse_tag("Orange"),
            FinderTag {
                name: "Orange".into(),
                color: 7
            }
        );
        assert_eq!(
            parse_tag("Mine\n3"),
            FinderTag {
                name: "Mine".into(),
                color: 3
            }
        );
    }
}

#[cfg(test)]
#[path = "tags_tests.rs"]
mod tags_tests;
