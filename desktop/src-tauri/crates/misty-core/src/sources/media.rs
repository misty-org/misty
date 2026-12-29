// Adapted from Spacedrive (Apache-2.0, Copyright 2026 Spacedrive Technology Inc.). See NOTICE.
//! What a picture, a video or a song is, read on this computer: a picture's size, when it was taken and on what camera (its EXIF), a video's or
//! song's length and format. It reads only what it needs, through any `Read + Seek`: a file here,
//! or `Ranged`, which asks a place's byte provider for the parts a reader seeks to, so a film in a
//! bucket isn't fetched whole to learn its length.
use std::{
    io::{self, BufReader, Cursor, Read, Seek, SeekFrom},
    sync::Arc,
};

use serde::{Deserialize, Serialize};

use crate::sources::bytes::ByteProvider;

const HEAD: u64 = 512 * 1024;
const BLOCK: u64 = 256 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Picture,
    Video,
    Audio,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Picture => "picture",
            Self::Video => "video",
            Self::Audio => "audio",
        }
    }
}

pub fn kind_of(name: &str) -> Option<Kind> {
    let lower = name.to_lowercase();
    let extension = lower.rsplit_once('.')?.1;
    Some(match extension {
        "jpg" | "jpeg" | "heic" | "heif" | "png" | "webp" | "tif" | "tiff" | "gif" | "avif"
        | "dng" | "cr2" | "cr3" | "nef" | "arw" | "raf" | "orf" | "rw2" => Kind::Picture,
        "mp4" | "m4v" | "mov" => Kind::Video,
        "mp3" | "m4a" | "aac" | "flac" | "ogg" | "oga" | "opus" | "wav" | "aif" | "aiff" | "wv"
        | "ape" => Kind::Audio,
        _ => return None,
    })
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Media {
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub taken_at: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub camera: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lens: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub iso: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aperture: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exposure: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub focal_length: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub latitude: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub longitude: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub orientation: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub codec: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bitrate_kbps: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sample_rate: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub channels: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub artist: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub album: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub genre: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub year: Option<u32>,
}

fn format_of(name: &str) -> Option<String> {
    name.rsplit_once('.')
        .map(|(_, extension)| extension.to_uppercase())
}

fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = (if year >= 0 { year } else { year - 399 }) / 400;
    let of_era = year - era * 400;
    let of_year = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let of_cycle = of_era * 365 + of_era / 4 - of_era / 100 + of_year;
    era * 146_097 + of_cycle - 719_468
}

fn exif_time(text: &str) -> Option<i64> {
    let text = text.trim().trim_matches('"');
    let (date, time) = text.split_once(' ')?;
    // A camera writes 2024:05:01, and the reader hands it over as 2024-05-01.
    let mut date = date.split([':', '-']).map(|part| part.parse::<i64>().ok());
    let (year, month, day) = (date.next()??, date.next()??, date.next()??);
    let mut time = time.split(':').map(|part| part.trim().parse::<i64>().ok());
    let (hour, minute, second) = (time.next()??, time.next()??, time.next()??);
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || year < 1900 {
        return None;
    }
    let seconds = days_from_civil(year, month, day) * 86_400 + hour * 3600 + minute * 60 + second;
    Some(seconds * 1000)
}

fn ascii(field: Option<&exif::Field>) -> Option<String> {
    let field = field?;
    let text = field.display_value().to_string();
    let text = text.trim().trim_matches('"').trim().to_owned();
    (!text.is_empty()).then_some(text)
}

fn picture<R: Read + Seek>(name: &str, reader: &mut R) -> Media {
    let mut media = Media {
        kind: Kind::Picture.as_str().into(),
        format: format_of(name),
        ..Media::default()
    };
    let mut head = Vec::new();
    if reader.seek(SeekFrom::Start(0)).is_err()
        || Read::by_ref(reader)
            .take(HEAD)
            .read_to_end(&mut head)
            .is_err()
    {
        return media;
    }
    if let Ok(size) = imagesize::blob_size(&head) {
        media.width = u32::try_from(size.width).ok();
        media.height = u32::try_from(size.height).ok();
    }
    let mut found = exif::Reader::new().read_from_container(&mut Cursor::new(&head));
    // These keep their EXIF anywhere in the file, and are read by seeking to it.
    if found.is_err() && matches!(media.format.as_deref(), Some("HEIC" | "HEIF" | "AVIF")) {
        found = reader
            .seek(SeekFrom::Start(0))
            .map_err(exif::Error::from)
            .and_then(|_| exif::Reader::new().read_from_container(&mut BufReader::new(reader)));
    }
    if let Ok(read) = found {
        let get = |tag| read.get_field(tag, exif::In::PRIMARY);
        media.taken_at = ascii(get(exif::Tag::DateTimeOriginal))
            .or_else(|| ascii(get(exif::Tag::DateTime)))
            .and_then(|text| exif_time(&text));
        let make = ascii(get(exif::Tag::Make));
        let model = ascii(get(exif::Tag::Model));
        media.camera = match (make, model) {
            (Some(make), Some(model)) if model.starts_with(&make) => Some(model),
            (Some(make), Some(model)) => Some(format!("{make} {model}")),
            (one, other) => one.or(other),
        };
        media.lens = ascii(get(exif::Tag::LensModel));
        media.iso =
            get(exif::Tag::PhotographicSensitivity).and_then(|field| field.value.get_uint(0));
        media.aperture = get(exif::Tag::FNumber).and_then(|field| rational(&field.value));
        media.focal_length = get(exif::Tag::FocalLength).and_then(|field| rational(&field.value));
        media.exposure = get(exif::Tag::ExposureTime).and_then(|field| match &field.value {
            exif::Value::Rational(values) => values.first().map(|value| {
                if value.num == 0 || value.denom == 0 {
                    "0 s".to_owned()
                } else if value.num < value.denom {
                    format!(
                        "1/{} s",
                        (value.denom as f64 / value.num as f64).round() as u64
                    )
                } else {
                    format!("{} s", value.num as f64 / value.denom as f64)
                }
            }),
            _ => None,
        });
        media.orientation = get(exif::Tag::Orientation).and_then(|field| field.value.get_uint(0));
        let coordinate = |value: exif::Tag, side: exif::Tag, negative: &str| {
            let field = get(value)?;
            let exif::Value::Rational(parts) = &field.value else {
                return None;
            };
            let part = |index: usize| {
                parts
                    .get(index)
                    .filter(|part| part.denom != 0)
                    .map(|part| part.num as f64 / part.denom as f64)
                    .unwrap_or(0.0)
            };
            let degrees = part(0) + part(1) / 60.0 + part(2) / 3600.0;
            let flipped = ascii(get(side)).is_some_and(|text| text.starts_with(negative));
            Some(if flipped { -degrees } else { degrees })
        };
        media.latitude = coordinate(exif::Tag::GPSLatitude, exif::Tag::GPSLatitudeRef, "S");
        media.longitude = coordinate(exif::Tag::GPSLongitude, exif::Tag::GPSLongitudeRef, "W");
        if media.width.is_none() {
            media.width = get(exif::Tag::PixelXDimension).and_then(|field| field.value.get_uint(0));
            media.height =
                get(exif::Tag::PixelYDimension).and_then(|field| field.value.get_uint(0));
        }
    }
    media
}

fn rational(value: &exif::Value) -> Option<f64> {
    match value {
        exif::Value::Rational(values) => values
            .first()
            .filter(|value| value.denom != 0)
            .map(|value| value.num as f64 / value.denom as f64),
        _ => None,
    }
}

fn video_track<R: Read + Seek>(reader: &mut R, media: &mut Media) {
    let Ok(size) = reader.seek(SeekFrom::End(0)) else {
        return;
    };
    if reader.seek(SeekFrom::Start(0)).is_err() {
        return;
    }
    let Ok(movie) = mp4::Mp4Reader::read_header(BufReader::new(&mut *reader), size) else {
        return;
    };
    for track in movie.tracks().values() {
        if track.track_type().ok() == Some(mp4::TrackType::Video) {
            media.width = Some(track.width() as u32);
            media.height = Some(track.height() as u32);
            media.codec = track.media_type().ok().map(|kind| kind.to_string());
            break;
        }
    }
}

fn timed<R: Read + Seek>(name: &str, kind: Kind, reader: &mut R) -> Media {
    use lofty::file::{AudioFile, TaggedFileExt};
    use lofty::tag::Accessor;
    let mut media = Media {
        kind: kind.as_str().into(),
        format: format_of(name),
        ..Media::default()
    };
    if reader.seek(SeekFrom::Start(0)).is_err() {
        return media;
    }
    let options = lofty::config::ParseOptions::new().read_cover_art(false);
    let probed = lofty::probe::Probe::new(BufReader::new(&mut *reader))
        .options(options)
        .guess_file_type()
        .ok()
        .and_then(|probe| probe.read().ok());
    if let Some(file) = probed {
        let properties = file.properties();
        let length = properties.duration().as_millis() as u64;
        media.duration_ms = (length > 0).then_some(length);
        media.bitrate_kbps = properties.overall_bitrate();
        media.sample_rate = properties.sample_rate();
        media.channels = properties.channels();
        if let Some(tag) = file.primary_tag() {
            media.artist = tag.artist().map(|text| text.into_owned());
            media.album = tag.album().map(|text| text.into_owned());
            media.title = tag.title().map(|text| text.into_owned());
            media.genre = tag.genre().map(|text| text.into_owned());
            media.year = tag.year();
        }
    }
    if kind == Kind::Video {
        video_track(reader, &mut media);
    }
    media
}

pub fn read<R: Read + Seek>(name: &str, reader: &mut R) -> Option<Media> {
    let kind = kind_of(name)?;
    // A damaged file can make a format library panic, which must not end the pass over a place.
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match kind {
        Kind::Picture => picture(name, reader),
        Kind::Video | Kind::Audio => timed(name, kind, reader),
    }))
    .ok()
}

pub struct Ranged {
    provider: Arc<dyn ByteProvider>,
    path: String,
    size: u64,
    at: u64,
    held: Vec<u8>,
    held_at: u64,
    runtime: tokio::runtime::Handle,
}

impl Ranged {
    pub fn new(provider: Arc<dyn ByteProvider>, path: &str, size: u64) -> Self {
        Self {
            provider,
            path: path.to_owned(),
            size,
            at: 0,
            held: Vec::new(),
            held_at: 0,
            runtime: tokio::runtime::Handle::current(),
        }
    }
}

impl Read for Ranged {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if self.at >= self.size || buffer.is_empty() {
            return Ok(0);
        }
        let inside = self.at >= self.held_at && self.at < self.held_at + self.held.len() as u64;
        if !inside {
            let wanted = BLOCK.max(buffer.len() as u64).min(self.size - self.at);
            let fetched = self
                .runtime
                .block_on(self.provider.read_range(&self.path, self.at, wanted))
                .map_err(|error| io::Error::other(error.to_string()))?;
            if fetched.is_empty() {
                return Ok(0);
            }
            self.held = fetched;
            self.held_at = self.at;
        }
        let from = (self.at - self.held_at) as usize;
        let count = (self.held.len() - from).min(buffer.len());
        buffer[..count].copy_from_slice(&self.held[from..from + count]);
        self.at += count as u64;
        Ok(count)
    }
}

impl Seek for Ranged {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let next = match to {
            SeekFrom::Start(at) => at as i128,
            SeekFrom::End(by) => self.size as i128 + by as i128,
            SeekFrom::Current(by) => self.at as i128 + by as i128,
        };
        if next < 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "That's before the start.",
            ));
        }
        self.at = next as u64;
        Ok(self.at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exif_times_read_as_their_wall_clock() {
        assert_eq!(exif_time("2024:07:01 12:30:05"), Some(1_719_837_005_000));
        assert_eq!(exif_time("0000:00:00 00:00:00"), None);
        assert_eq!(exif_time("nonsense"), None);
    }

    #[test]
    fn kinds_follow_the_name() {
        assert_eq!(kind_of("IMG_0001.HEIC"), Some(Kind::Picture));
        assert_eq!(kind_of("clip.mov"), Some(Kind::Video));
        assert_eq!(kind_of("song.flac"), Some(Kind::Audio));
        assert_eq!(kind_of("notes.txt"), None);
    }

    #[test]
    fn a_photo_s_own_details_are_read_as_a_camera_writes_them() {
        use exif::{Field, In, Rational, Tag, Value};
        let text = |tag, said: &str| Field {
            tag,
            ifd_num: In::PRIMARY,
            value: Value::Ascii(vec![said.as_bytes().to_vec()]),
        };
        let parts = |tag, parts: &[(u32, u32)]| Field {
            tag,
            ifd_num: In::PRIMARY,
            value: Value::Rational(
                parts
                    .iter()
                    .map(|(num, denom)| Rational {
                        num: *num,
                        denom: *denom,
                    })
                    .collect(),
            ),
        };
        let fields = [
            text(Tag::DateTimeOriginal, "2024:05:01 10:20:30"),
            text(Tag::Make, "Fuji"),
            text(Tag::Model, "X100"),
            parts(Tag::ExposureTime, &[(1, 250)]),
            text(Tag::GPSLatitudeRef, "S"),
            parts(Tag::GPSLatitude, &[(33, 1), (30, 1), (0, 1)]),
            text(Tag::GPSLongitudeRef, "W"),
            parts(Tag::GPSLongitude, &[(70, 1), (45, 1), (0, 1)]),
        ];
        let mut writer = exif::experimental::Writer::new();
        fields.iter().for_each(|field| writer.push_field(field));
        let mut tiff = Cursor::new(Vec::new());
        writer.write(&mut tiff, false).unwrap();
        let tiff = tiff.into_inner();
        let mut photo = b"\xff\xd8\xff\xe1".to_vec();
        photo.extend(u16::try_from(tiff.len() + 8).unwrap().to_be_bytes());
        photo.extend(b"Exif\0\0");
        photo.extend(tiff);
        photo.extend(b"\xff\xd9");

        let media = read("a.jpg", &mut Cursor::new(photo)).unwrap();
        assert_eq!(media.taken_at, exif_time("2024:05:01 10:20:30"));
        assert!(media.taken_at.is_some());
        assert_eq!(
            (media.latitude, media.longitude),
            (Some(-33.5), Some(-70.75))
        );
        assert!(media
            .camera
            .as_deref()
            .is_some_and(|name| name.contains("X100")));
        assert!(media
            .exposure
            .as_deref()
            .is_some_and(|text| text.contains("1/250")));
    }
}
