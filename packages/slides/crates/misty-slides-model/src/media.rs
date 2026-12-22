//! Audio, video and the parts that hold pictures and media (`docs/spec/MEDIA.md`).
//!
//! Every reference is a relationship id: the engine never parses media (`SEC-C06`) and
//! never fetches a target (`SEC-N01`). A media part is known by its [`ContentHash`], and
//! several relationships can share it, so nothing here can name "the" owner of a part.
//!
//! The poster frame of a video is the blip of the `p:pic` it sits on (`MS-PPTX` "Media").
//! [`ShapeNode::poster`](crate::shape::ShapeNode::poster) answers it.
//!
//! `MS-OI29500` v20260818, 20.1.3.2 and 20.1.3.6: Office ignores `contentType` on
//! `audioFile` and `videoFile` and does not round trip it. It is kept here all the same,
//! since nothing the file says is dropped.

use crate::properties::token_enum;
use crate::shape::MediaKind;

/// `a:CT_AudioFile`, `a:CT_VideoFile` and `a:CT_QuickTimeFile`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MediaFile {
    /// `@r:link`, which the schema requires. An internal or an external relationship.
    pub link: Option<String>,
    /// `@contentType`. `a:CT_QuickTimeFile` has none.
    pub content_type: Option<String>,
}

/// `a:CT_EmbeddedWAVAudioFile`, as `wavAudioFile` and as a hyperlink's `snd`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EmbeddedWavAudioFile {
    /// `@r:embed`, which the schema requires.
    pub embed: Option<String>,
    /// `@name`.
    pub name: Option<String>,
}

/// `a:CT_AudioCDTime`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AudioCdTime {
    /// `@track`, which the schema requires.
    pub track: Option<u8>,
    /// `@time`. The schema default, 0, is not filled in.
    pub time: Option<u32>,
}

/// `a:CT_AudioCD`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AudioCd {
    /// `st`.
    pub st: Option<AudioCdTime>,
    /// `end`.
    pub end: Option<AudioCdTime>,
}

/// `a:EG_Media`: the one media child `nvPr` holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Media {
    /// `audioCd`.
    AudioCd(AudioCd),
    /// `wavAudioFile`.
    WavAudioFile(EmbeddedWavAudioFile),
    /// `audioFile`.
    AudioFile(MediaFile),
    /// `videoFile`.
    VideoFile(MediaFile),
    /// `quickTimeFile`.
    QuickTimeFile(MediaFile),
}

impl Media {
    /// Which element it is.
    pub fn kind(&self) -> MediaKind {
        match self {
            Self::AudioCd(_) => MediaKind::AudioCd,
            Self::WavAudioFile(_) => MediaKind::WavAudioFile,
            Self::AudioFile(_) => MediaKind::AudioFile,
            Self::VideoFile(_) => MediaKind::VideoFile,
            Self::QuickTimeFile(_) => MediaKind::QuickTimeFile,
        }
    }
}

/// `p14:CT_MediaTrim`. Times are `ST_UniversalTimeOffset`, a string in the schema and
/// milliseconds in `MS-PPTX`'s example, and are kept as written.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MediaTrim {
    /// `@st`.
    pub st: Option<String>,
    /// `@end`.
    pub end: Option<String>,
}

/// `p14:CT_MediaFade`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MediaFade {
    /// `@in`.
    pub fade_in: Option<String>,
    /// `@out`.
    pub fade_out: Option<String>,
}

/// `p14:CT_MediaBookmark`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MediaBookmark {
    /// `@name`.
    pub name: Option<String>,
    /// `@time`.
    pub time: Option<String>,
}

token_enum!(
    /// `p173:ST_DisplayLocation`.
    DisplayLocation {
        Media = "media",
        Slide = "slide",
    }
);

/// `p173:CT_Track`: a caption file, itself a relationship.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MediaTrack {
    /// `@id`, a GUID.
    pub id: Option<String>,
    /// `@label`.
    pub label: Option<String>,
    /// `@lang`.
    pub lang: Option<String>,
    /// `@r:embed`.
    pub embed: Option<String>,
    /// `@r:link`. Never followed.
    pub link: Option<String>,
}

/// `p173:CT_TrackList`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TrackList {
    /// `track`.
    pub track: Vec<MediaTrack>,
}

/// `p173:CT_TracksInfo`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TracksInfo {
    /// `@displayLoc`, which the schema requires.
    pub display_loc: Option<DisplayLocation>,
    /// `trackLst`. An absent list and an empty one differ.
    pub track_lst: Option<TrackList>,
}

/// `p14:CT_Media`, from `nvPr/p:extLst`: where PowerPoint keeps embedded media, its
/// trim, fade and bookmarks. Beside `a:videoFile` or `a:audioFile`, not instead of it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MediaExtension {
    /// `@r:embed`.
    pub embed: Option<String>,
    /// `@r:link`. Never followed.
    pub link: Option<String>,
    /// `trim`.
    pub trim: Option<MediaTrim>,
    /// `fade`.
    pub fade: Option<MediaFade>,
    /// `bmkLst`. An absent list and an empty one differ.
    pub bookmarks: Option<Vec<MediaBookmark>>,
    /// `extLst/ext/p173:tracksInfo`.
    pub tracks: Option<TracksInfo>,
}
