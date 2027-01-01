use std::collections::BTreeMap;

pub trait ImageSource {
    fn part_bytes(&self, path: &str) -> Option<&[u8]>;
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NoImages;

impl ImageSource for BTreeMap<String, Vec<u8>> {
    fn part_bytes(&self, path: &str) -> Option<&[u8]> {
        self.get(path).map(Vec::as_slice)
    }
}

impl<T: ImageSource + ?Sized> ImageSource for &T {
    fn part_bytes(&self, path: &str) -> Option<&[u8]> {
        (**self).part_bytes(path)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum UndrawnReason {
    NotSupplied,
    UnsupportedFormat(&'static str),
    Undecodable,
    TooLarge { width: u32, height: u32 },
    UnsupportedByBackend,
}

impl UndrawnReason {
    #[must_use]
    pub fn feature(&self) -> &'static str {
        match self {
            UndrawnReason::NotSupplied => "image (media not supplied)",
            UndrawnReason::UnsupportedFormat(_) => "image (format not decoded)",
            UndrawnReason::Undecodable => "image (undecodable)",
            UndrawnReason::TooLarge { .. } => "image (over the pixel limit)",
            UndrawnReason::UnsupportedByBackend => "image (not drawn by this backend)",
        }
    }
}

impl core::fmt::Display for UndrawnReason {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            UndrawnReason::NotSupplied => f.write_str("no bytes were supplied for the part"),
            UndrawnReason::UnsupportedFormat(name) => {
                write!(f, "{name} is not an image format this backend decodes")
            }
            UndrawnReason::Undecodable => f.write_str("the PNG could not be decoded"),
            UndrawnReason::TooLarge { width, height } => write!(
                f,
                "{width}x{height} is over the {MAX_IMAGE_PIXELS}-pixel limit"
            ),
            UndrawnReason::UnsupportedByBackend => f.write_str("this backend draws no pictures"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UndrawnImage {
    pub part: String,
    pub reason: UndrawnReason,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ImageReport {
    pub drawn: u32,
    pub undrawn: Vec<UndrawnImage>,
    pub glyphs: crate::sheets::render::pdf::GlyphReport,
}

impl ImageReport {
    #[must_use]
    pub fn is_complete(&self) -> bool {
        self.undrawn.is_empty()
    }

    pub(crate) fn drew(&mut self) {
        self.drawn = self.drawn.saturating_add(1);
    }

    pub(crate) fn missed(&mut self, part: &str, reason: UndrawnReason) {
        if self
            .undrawn
            .iter()
            .any(|u| u.part == part && u.reason == reason)
        {
            return;
        }
        self.undrawn.push(UndrawnImage {
            part: part.to_owned(),
            reason,
        });
    }

    pub(crate) fn absorb(&mut self, other: ImageReport) {
        self.drawn = self.drawn.saturating_add(other.drawn);
        for miss in other.undrawn {
            self.missed(&miss.part, miss.reason);
        }
    }
}

pub const MAX_IMAGE_PIXELS: u64 = 16_000_000;

#[cfg(feature = "raster")]
pub const MAX_IMAGE_SIDE: u32 = 16_000;

fn foreign_format(bytes: &[u8]) -> Option<&'static str> {
    const PNG: &[u8] = &[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    if bytes.starts_with(PNG) {
        return None;
    }
    #[cfg(feature = "raster")]
    if raster_format(bytes).is_some() {
        return None;
    }
    let name = if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        "jpeg"
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        "gif"
    } else if bytes.starts_with(b"BM") {
        "bmp"
    } else if bytes.starts_with(b"II*\0") || bytes.starts_with(b"MM\0*") {
        "tiff"
    } else if bytes.starts_with(b"RIFF") && bytes.len() >= 12 && &bytes[8..12] == b"WEBP" {
        "webp"
    } else if bytes.len() >= 44 && bytes.starts_with(&[1, 0, 0, 0]) && &bytes[40..44] == b" EMF" {
        "emf"
    } else if bytes.starts_with(&[0xd7, 0xcd, 0xc6, 0x9a]) || bytes.starts_with(&[1, 0, 9, 0]) {
        "wmf"
    } else if bytes.starts_with(b"<?xml") || bytes.starts_with(b"<svg") {
        "svg"
    } else {
        "an unrecognised format"
    };
    Some(name)
}

#[cfg(feature = "raster")]
fn raster_format(bytes: &[u8]) -> Option<image::ImageFormat> {
    if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        Some(image::ImageFormat::Jpeg)
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some(image::ImageFormat::Gif)
    } else if bytes.starts_with(b"BM") {
        Some(image::ImageFormat::Bmp)
    } else if bytes.starts_with(b"II*\0") || bytes.starts_with(b"MM\0*") {
        Some(image::ImageFormat::Tiff)
    } else if bytes.starts_with(b"RIFF") && bytes.len() >= 12 && &bytes[8..12] == b"WEBP" {
        Some(image::ImageFormat::WebP)
    } else {
        None
    }
}

#[cfg(feature = "raster")]
fn decode_raster(
    bytes: &[u8],
    format: image::ImageFormat,
) -> Result<tiny_skia::Pixmap, UndrawnReason> {
    use image::ImageDecoder as _;

    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_IMAGE_SIDE);
    limits.max_image_height = Some(MAX_IMAGE_SIDE);
    limits.max_alloc = Some(MAX_IMAGE_PIXELS * 4);

    let reader = image::ImageReader::with_format(std::io::Cursor::new(bytes), format);
    let mut decoder = reader
        .into_decoder()
        .map_err(|_| UndrawnReason::Undecodable)?;
    let (width, height) = decoder.dimensions();
    if u64::from(width) * u64::from(height) > MAX_IMAGE_PIXELS {
        return Err(UndrawnReason::TooLarge { width, height });
    }
    decoder
        .set_limits(limits)
        .map_err(|_| UndrawnReason::TooLarge { width, height })?;

    let decoded = image::DynamicImage::from_decoder(decoder)
        .map_err(|_| UndrawnReason::Undecodable)?
        .into_rgba8();

    let mut pixmap = tiny_skia::Pixmap::new(width, height).ok_or(UndrawnReason::Undecodable)?;
    for (dst, src) in pixmap.pixels_mut().iter_mut().zip(decoded.pixels()) {
        let [r, g, b, a] = src.0;
        *dst = tiny_skia::PremultipliedColorU8::from_rgba(
            ((u16::from(r) * u16::from(a)) / 255) as u8,
            ((u16::from(g) * u16::from(a)) / 255) as u8,
            ((u16::from(b) * u16::from(a)) / 255) as u8,
            a,
        )
        .unwrap_or_else(|| {
            tiny_skia::PremultipliedColorU8::from_rgba(0, 0, 0, 0)
                .expect("transparent is always a valid premultiplied pixel")
        });
    }
    Ok(pixmap)
}

fn png_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() < 24 || &bytes[12..16] != b"IHDR" {
        return None;
    }
    let width = u32::from_be_bytes(bytes[16..20].try_into().ok()?);
    let height = u32::from_be_bytes(bytes[20..24].try_into().ok()?);
    Some((width, height))
}

pub(crate) fn decode(
    path: &str,
    images: &dyn ImageSource,
) -> Result<tiny_skia::Pixmap, UndrawnReason> {
    let Some(bytes) = images.part_bytes(path) else {
        return Err(UndrawnReason::NotSupplied);
    };
    if let Some(format) = foreign_format(bytes) {
        return Err(UndrawnReason::UnsupportedFormat(format));
    }
    #[cfg(feature = "raster")]
    if let Some(format) = raster_format(bytes) {
        return decode_raster(bytes, format);
    }
    let (width, height) = png_dimensions(bytes).ok_or(UndrawnReason::Undecodable)?;
    if u64::from(width) * u64::from(height) > MAX_IMAGE_PIXELS {
        return Err(UndrawnReason::TooLarge { width, height });
    }
    tiny_skia::Pixmap::decode_png(bytes).map_err(|_| UndrawnReason::Undecodable)
}

impl ImageSource for NoImages {
    fn part_bytes(&self, _path: &str) -> Option<&[u8]> {
        None
    }
}
