//! Read audio and video references (`docs/spec/MEDIA.md`), and list a deck's media.
//!
//! A reference is a relationship id, checked against the part's relationships and no
//! further. An external target is reported as `SLIDES-MED-0001` and never followed
//! (`SEC-N01`); nothing here can follow one, since the engine has no network.
//!
//! [`catalog_media`] is the only thing that reads a media part, and only when asked:
//! opening a deck never does (`docs/28`). It hashes the bytes, and for a raster image
//! reads the header for its size, in bounds and without decoding (`SEC-C01`). An SVG is
//! hashed like any other part and otherwise not looked at: the XML walker never sees it,
//! so nothing in it can act (`SEC-C03`). Audio and video likewise (`SEC-C06`).
//!
//! Evidence: `MS-PPTX` "Media Part", "Track Part", "Media", "TracksInfo Extensions"; `MS-OI29500`
//! v20260818 20.1.3.2 and 20.1.3.6. The relationship types `a:audioFile`, `a:videoFile`
//! and `a:quickTimeFile` may use are Inferred from those and the standard's part list,
//! so any of `audio`, `video` and `media` is accepted on all three. The content types
//! compared with an image's first bytes, and the default bounds, are Inferred.

use misty_slides_model::media::{
    AudioCd, AudioCdTime, EmbeddedWavAudioFile, Media, MediaBookmark, MediaExtension, MediaFade,
    MediaFile, MediaTrack, MediaTrim, TrackList, TracksInfo,
};
use misty_slides_ooxml::{Relationship, TargetMode};

use crate::properties::{Elem, ImportError, ImportFindingKind as K, Reader, is_guid, ns};

/// `p14:`, PowerPoint 2010.
pub const P14: &[&str] = &["http://schemas.microsoft.com/office/powerpoint/2010/main"];
/// `p173:`, PowerPoint 2017, where caption tracks live.
pub const P173: &[&str] = &["http://schemas.microsoft.com/office/powerpoint/2017/3/main"];
/// `asvg:`, Office 2016 SVG.
pub const ASVG: &[&str] = &["http://schemas.microsoft.com/office/drawing/2016/SVG/main"];
/// `woe:`, online content.
pub const WOE: &[&str] = &["http://schemas.microsoft.com/office/word/2020/oembed"];
/// `aif:`, a picture's formula.
pub const AIF: &[&str] = &["http://schemas.microsoft.com/office/drawing/2022/imageformula"];

/// Bounds on media references and on [`catalog_media`]. Over one, what crossed it is
/// left out and reported, and stays in the tree or the package.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MediaLimits {
    /// `bmk` in one `bmkLst`. The whole `p14:media` is left out over it. `SLIDES-MED-0002`.
    pub max_bookmarks: usize,
    /// `track` in one `trackLst`. The whole `p14:media` is left out over it. `SLIDES-MED-0002`.
    pub max_tracks: usize,
    /// Bytes one part may declare and still be read for a catalog, checked before anything
    /// is inflated. `SLIDES-MED-0003`.
    pub max_part_bytes: u64,
    /// Parts listed by one catalog. `SLIDES-MED-0008`.
    pub max_catalog_parts: usize,
    /// Bytes read by one catalog. It stops well short of the package's budget, which is
    /// cumulative (`PKG-01`), so listing media cannot use up what editing needs.
    /// `SLIDES-MED-0003`.
    pub max_catalog_bytes: u64,
    /// Pixels an image may declare before it is reported as too large to decode. Nothing
    /// decodes here; a renderer is to check this answer first (`SEC-C01`). `SLIDES-MED-0004`.
    pub max_image_pixels: u64,
}

impl Default for MediaLimits {
    fn default() -> Self {
        Self {
            max_bookmarks: 4_096,
            max_tracks: 1_024,
            max_part_bytes: 256 << 20,
            max_catalog_parts: 100_000,
            max_catalog_bytes: 2 << 30,
            max_image_pixels: 1 << 28,
        }
    }
}

/// What a media reader noticed, under its own codes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum MediaFinding {
    /// A picture, clip, track or online-content URL outside the package. Never fetched.
    ExternalTarget,
    /// A bookmark or track list over a [`MediaLimits`] bound. The whole `p14:media` is
    /// left out of the model, and stays in the tree.
    OverLimit,
    /// A part over the capped read, or the catalog's bytes spent. Not hashed.
    PartOverCap,
    /// An image declaring more pixels than [`MediaLimits::max_image_pixels`].
    OverPixelCap,
    /// A raster part whose first bytes are not what its content type says. A file
    /// claiming to be a PNG and holding an SVG is one. Nothing acts on it.
    FormatMismatch,
    /// A relationship's target is not in the package.
    MissingPart,
    /// `asvg:svgBlip` on a blip naming no picture to fall back on. Kept.
    SvgWithoutFallback,
    /// More parts than [`MediaLimits::max_catalog_parts`]. The rest are not listed.
    CatalogOverBound,
    /// A part that would not read for a reason other than a bound.
    UnreadablePart,
}

impl MediaFinding {
    /// The stable diagnostic code.
    pub fn code(self) -> &'static str {
        match self {
            Self::ExternalTarget => "SLIDES-MED-0001",
            Self::OverLimit => "SLIDES-MED-0002",
            Self::PartOverCap => "SLIDES-MED-0003",
            Self::OverPixelCap => "SLIDES-MED-0004",
            Self::FormatMismatch => "SLIDES-MED-0005",
            Self::MissingPart => "SLIDES-MED-0006",
            Self::SvgWithoutFallback => "SLIDES-MED-0007",
            Self::CatalogOverBound => "SLIDES-MED-0008",
            Self::UnreadablePart => "SLIDES-MED-0009",
        }
    }
}

/// Whether an extension's item is this one, named with its conventional prefix.
pub(crate) fn is_extension(item: &Elem, qualified: &str) -> bool {
    let Some((prefix, local)) = qualified.split_once(':') else {
        return false;
    };
    let uris = match prefix {
        "asvg" => ASVG,
        "woe" => WOE,
        "aif" => AIF,
        "p173" => P173,
        _ => return false,
    };
    item.is(uris, local)
}

/// What a relationship id should reach.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Expect {
    /// `.../image`.
    Image,
    /// `.../audio`, `.../video` or `.../media`.
    Clip,
    /// `.../audio`.
    Wav,
    /// `.../media`.
    Media,
    /// `.../track`.
    Track,
}

impl Expect {
    fn allows(self, rel_type: &str) -> bool {
        let tail = rel_type.rsplit('/').next().unwrap_or_default();
        match self {
            Self::Image => tail == "image",
            Self::Clip => matches!(tail, "audio" | "video" | "media"),
            Self::Wav => tail == "audio",
            Self::Media => tail == "media",
            Self::Track => tail == "track",
        }
    }
}

/// Take a relationship attribute and check what it names. An `r:embed` reaching outside
/// the package is wrong; an `r:link` doing so is what a link is, and is reported. Neither
/// is followed. Both are kept, since the tree says so.
pub(crate) fn read_rel(
    r: &mut Reader<'_>,
    rels: &[Relationship],
    e: &mut Elem,
    local: &'static str,
    expect: Expect,
) -> Option<String> {
    let id = e.take_ns(ns::REL, local)?;
    if id.is_empty() {
        return Some(id);
    }
    let Some(rel) = rels.iter().find(|r| r.id == id) else {
        r.note(K::DanglingRelationship, e, Some(local));
        return Some(id);
    };
    let external = rel.mode == TargetMode::External;
    if external {
        r.note(K::Media(MediaFinding::ExternalTarget), e, Some(local));
    }
    if !expect.allows(&rel.rel_type) || (external && local == "embed") {
        r.note(K::WrongRelationship, e, Some(local));
    }
    Some(id)
}

/// `ST_UniversalTimeOffset`'s form in `MS-PPTX`'s example: a decimal. The schema says
/// only that it is a string, so another form is reported and kept as written.
fn time(r: &mut Reader<'_>, e: &mut Elem, name: &str) -> Result<Option<String>, ImportError> {
    let value: Option<String> = r.attr(e, name)?;
    if let Some(v) = &value {
        let digits = v.strip_prefix(['+', '-']).unwrap_or(v);
        let mut pieces = digits.splitn(2, '.');
        let all_digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
        let whole = pieces.next().is_some_and(all_digits);
        if !whole || !pieces.next().is_none_or(all_digits) {
            r.note(K::MalformedValue, e, Some(name));
        }
    }
    Ok(value)
}

fn report_kids(r: &mut Reader<'_>, el: &Elem) -> Result<(), ImportError> {
    for kid in r.children(el)? {
        r.retained(&kid);
    }
    Ok(())
}

fn cd_time(r: &mut Reader<'_>, el: &Elem) -> Result<AudioCdTime, ImportError> {
    let mut e = el.clone();
    let time = AudioCdTime {
        track: r.required(&mut e, "track", |_: &u8| true)?,
        time: r.attr(&mut e, "time")?,
    };
    r.finish(&e);
    report_kids(r, el)?;
    Ok(time)
}

fn read_audio_cd(r: &mut Reader<'_>, el: &Elem) -> Result<AudioCd, ImportError> {
    r.finish(el);
    let mut cd = AudioCd::default();
    for kid in r.children(el)? {
        if kid.in_namespace(ns::DML) && kid.local == "st" {
            if cd.st.is_some() {
                r.note(K::DuplicateElement, &kid, None);
            } else {
                cd.st = Some(cd_time(r, &kid)?);
            }
        } else if kid.in_namespace(ns::DML) && kid.local == "end" {
            if cd.end.is_some() {
                r.note(K::DuplicateElement, &kid, None);
            } else {
                cd.end = Some(cd_time(r, &kid)?);
            }
        } else {
            r.retained(&kid);
        }
    }
    Ok(cd)
}

/// `a:CT_EmbeddedWAVAudioFile`, as `wavAudioFile` and `snd`.
pub(crate) fn read_wav(
    r: &mut Reader<'_>,
    rels: &[Relationship],
    el: &Elem,
) -> Result<EmbeddedWavAudioFile, ImportError> {
    let mut e = el.clone();
    let embed = read_rel(r, rels, &mut e, "embed", Expect::Wav);
    if embed.is_none() {
        r.note(K::MissingRequired, el, Some("r:embed"));
    }
    let wav = EmbeddedWavAudioFile {
        embed,
        name: r.attr(&mut e, "name")?,
    };
    r.finish(&e);
    report_kids(r, el)?;
    Ok(wav)
}

/// The element of `a:EG_Media` this is, if it is one.
pub(crate) fn is_media_element(el: &Elem) -> bool {
    el.in_namespace(ns::DML)
        && matches!(
            el.local.as_str(),
            "audioCd" | "wavAudioFile" | "audioFile" | "videoFile" | "quickTimeFile"
        )
}

/// The end of reading a clip's element: what is left of it is reported.
fn media_file(
    r: &mut Reader<'_>,
    el: &Elem,
    e: &Elem,
    link: Option<String>,
    content_type: Option<String>,
) -> Result<MediaFile, ImportError> {
    if link.is_none() {
        r.note(K::MissingRequired, el, Some("r:link"));
    }
    r.finish(e);
    report_kids(r, el)?;
    Ok(MediaFile { link, content_type })
}

fn read_audio_file(
    r: &mut Reader<'_>,
    rels: &[Relationship],
    el: &Elem,
) -> Result<MediaFile, ImportError> {
    let mut e = el.clone();
    let link = read_rel(r, rels, &mut e, "link", Expect::Clip);
    let content_type = r.attr(&mut e, "contentType")?;
    media_file(r, el, &e, link, content_type)
}

fn read_video_file(
    r: &mut Reader<'_>,
    rels: &[Relationship],
    el: &Elem,
) -> Result<MediaFile, ImportError> {
    let mut e = el.clone();
    let link = read_rel(r, rels, &mut e, "link", Expect::Clip);
    let content_type = r.attr(&mut e, "contentType")?;
    media_file(r, el, &e, link, content_type)
}

fn read_quick_time_file(
    r: &mut Reader<'_>,
    rels: &[Relationship],
    el: &Elem,
) -> Result<MediaFile, ImportError> {
    let mut e = el.clone();
    let link = read_rel(r, rels, &mut e, "link", Expect::Clip);
    media_file(r, el, &e, link, None)
}

/// One element of `a:EG_Media`, which [`is_media_element`] has said it is.
pub(crate) fn read_media(
    r: &mut Reader<'_>,
    rels: &[Relationship],
    el: &Elem,
) -> Result<Media, ImportError> {
    Ok(match el.local.as_str() {
        "audioCd" => Media::AudioCd(read_audio_cd(r, el)?),
        "wavAudioFile" => Media::WavAudioFile(read_wav(r, rels, el)?),
        "audioFile" => Media::AudioFile(read_audio_file(r, rels, el)?),
        "videoFile" => Media::VideoFile(read_video_file(r, rels, el)?),
        _ => Media::QuickTimeFile(read_quick_time_file(r, rels, el)?),
    })
}

/// `extLst/p:ext/`, the items inside.
fn extension_items(r: &mut Reader<'_>, el: &Elem) -> Result<Vec<Elem>, ImportError> {
    r.finish(el);
    let mut items = Vec::new();
    for ext in r.children(el)? {
        if ext.is(ns::PML, "ext") {
            items.extend(r.children(&ext)?);
        } else {
            r.retained(&ext);
        }
    }
    Ok(items)
}

/// Over a list bound anywhere in this `p14:media`, before any of it is read.
fn over_limit(r: &Reader<'_>, el: &Elem, limits: &MediaLimits) -> Result<bool, ImportError> {
    for kid in r.children(el)? {
        if kid.is(P14, "bmkLst") && r.tree.child_elements(kid.id).len() > limits.max_bookmarks {
            return Ok(true);
        }
        if !kid.is(P14, "extLst") {
            continue;
        }
        for ext in r.children(&kid)? {
            for info in r.children(&ext)? {
                for list in r.children(&info)? {
                    if list.is(P173, "trackLst")
                        && r.tree.child_elements(list.id).len() > limits.max_tracks
                    {
                        return Ok(true);
                    }
                }
            }
        }
    }
    Ok(false)
}

fn track(r: &mut Reader<'_>, rels: &[Relationship], el: &Elem) -> Result<MediaTrack, ImportError> {
    let mut e = el.clone();
    let id: Option<String> = r.required(&mut e, "id", |_: &String| true)?;
    if id.as_deref().is_some_and(|id| !is_guid(id)) {
        r.note(K::MalformedValue, el, Some("id"));
    }
    let t = MediaTrack {
        id,
        label: r.required(&mut e, "label", |_: &String| true)?,
        lang: r.attr(&mut e, "lang")?,
        embed: read_rel(r, rels, &mut e, "embed", Expect::Track),
        link: read_rel(r, rels, &mut e, "link", Expect::Track),
    };
    r.finish(&e);
    report_kids(r, el)?;
    Ok(t)
}

fn read_track_lst(
    r: &mut Reader<'_>,
    rels: &[Relationship],
    el: &Elem,
) -> Result<TrackList, ImportError> {
    r.finish(el);
    let mut list = TrackList::default();
    for item in r.children(el)? {
        if item.is(P173, "track") {
            list.track.push(track(r, rels, &item)?);
        } else {
            r.retained(&item);
        }
    }
    Ok(list)
}

fn tracks_info(
    r: &mut Reader<'_>,
    rels: &[Relationship],
    el: &Elem,
) -> Result<TracksInfo, ImportError> {
    let mut e = el.clone();
    let mut info = TracksInfo {
        display_loc: r.required(&mut e, "displayLoc", |_| true)?,
        track_lst: None,
    };
    r.finish(&e);
    for kid in r.children(el)? {
        if !kid.is(P173, "trackLst") {
            r.retained(&kid);
        } else if info.track_lst.is_some() {
            r.note(K::DuplicateElement, &kid, None);
        } else {
            info.track_lst = Some(read_track_lst(r, rels, &kid)?);
        }
    }
    Ok(info)
}

/// `p14:CT_Media`. `None`, reported, if a list in it crosses a bound.
pub(crate) fn read_media_extension(
    r: &mut Reader<'_>,
    rels: &[Relationship],
    limits: &MediaLimits,
    el: &Elem,
) -> Result<Option<MediaExtension>, ImportError> {
    if over_limit(r, el, limits)? {
        r.note(K::Media(MediaFinding::OverLimit), el, None);
        return Ok(None);
    }
    let mut e = el.clone();
    let mut media = MediaExtension {
        embed: read_rel(r, rels, &mut e, "embed", Expect::Media),
        link: read_rel(r, rels, &mut e, "link", Expect::Media),
        ..MediaExtension::default()
    };
    r.finish(&e);
    let mut seen = std::collections::HashSet::new();
    for kid in r.children(el)? {
        // `extLst` is `p14:` too, by the schema's `elementFormDefault`, and holds `p:ext`.
        let known = kid.in_namespace(P14)
            && matches!(kid.local.as_str(), "trim" | "fade" | "bmkLst" | "extLst");
        if !known {
            r.retained(&kid);
            continue;
        }
        if !seen.insert(kid.local.clone()) {
            r.note(K::DuplicateElement, &kid, None);
            continue;
        }
        let mut k = kid.clone();
        match kid.local.as_str() {
            "trim" => {
                media.trim = Some(MediaTrim {
                    st: time(r, &mut k, "st")?,
                    end: time(r, &mut k, "end")?,
                });
                r.finish(&k);
                report_kids(r, &kid)?;
            }
            "fade" => {
                media.fade = Some(MediaFade {
                    fade_in: time(r, &mut k, "in")?,
                    fade_out: time(r, &mut k, "out")?,
                });
                r.finish(&k);
                report_kids(r, &kid)?;
            }
            "bmkLst" => {
                r.finish(&k);
                let mut list = Vec::new();
                for item in r.children(&kid)? {
                    if !item.is(P14, "bmk") {
                        r.retained(&item);
                        continue;
                    }
                    let mut b = item.clone();
                    list.push(MediaBookmark {
                        name: r.attr(&mut b, "name")?,
                        time: time(r, &mut b, "time")?,
                    });
                    r.finish(&b);
                    report_kids(r, &item)?;
                }
                media.bookmarks = Some(list);
            }
            _ => {
                for item in extension_items(r, &kid)? {
                    if is_extension(&item, "p173:tracksInfo") && media.tracks.is_none() {
                        media.tracks = Some(tracks_info(r, rels, &item)?);
                    } else {
                        r.retained(&item);
                    }
                }
            }
        }
    }
    Ok(Some(media))
}

/// `nvPr/p:extLst`: `p14:media`, and the rest reported.
pub(crate) fn read_app_extensions(
    r: &mut Reader<'_>,
    rels: &[Relationship],
    limits: &MediaLimits,
    el: &Elem,
) -> Result<Option<Box<MediaExtension>>, ImportError> {
    let mut found = None;
    let mut seen = false;
    for item in extension_items(r, el)? {
        if !item.is(P14, "media") {
            r.retained(&item);
        } else if seen {
            r.note(K::DuplicateElement, &item, None);
        } else {
            seen = true;
            found = read_media_extension(r, rels, limits, &item)?.map(Box::new);
        }
    }
    Ok(found)
}
