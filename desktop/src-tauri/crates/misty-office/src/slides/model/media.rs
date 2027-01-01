use crate::slides::model::properties::token_enum;
use crate::slides::model::shape::MediaKind;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MediaFile {
    pub link: Option<String>,
    pub content_type: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EmbeddedWavAudioFile {
    pub embed: Option<String>,
    pub name: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AudioCdTime {
    pub track: Option<u8>,
    pub time: Option<u32>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AudioCd {
    pub st: Option<AudioCdTime>,
    pub end: Option<AudioCdTime>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Media {
    AudioCd(AudioCd),
    WavAudioFile(EmbeddedWavAudioFile),
    AudioFile(MediaFile),
    VideoFile(MediaFile),
    QuickTimeFile(MediaFile),
}

impl Media {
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

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MediaTrim {
    pub st: Option<String>,
    pub end: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MediaFade {
    pub fade_in: Option<String>,
    pub fade_out: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MediaBookmark {
    pub name: Option<String>,
    pub time: Option<String>,
}

token_enum!(
    DisplayLocation {
        Media = "media",
        Slide = "slide",
    }
);

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MediaTrack {
    pub id: Option<String>,
    pub label: Option<String>,
    pub lang: Option<String>,
    pub embed: Option<String>,
    pub link: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TrackList {
    pub track: Vec<MediaTrack>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TracksInfo {
    pub display_loc: Option<DisplayLocation>,
    pub track_lst: Option<TrackList>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MediaExtension {
    pub embed: Option<String>,
    pub link: Option<String>,
    pub trim: Option<MediaTrim>,
    pub fade: Option<MediaFade>,
    pub bookmarks: Option<Vec<MediaBookmark>>,
    pub tracks: Option<TracksInfo>,
}
