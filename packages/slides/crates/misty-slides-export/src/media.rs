//! Patch audio and video references into `nvPr`, and replace a picture or a clip in the
//! model (ADR-013, Tier 1H).
//!
//! Replacing media changes relationship ids in a part and says what must follow in its
//! `.rels`: [`MediaReplacement`] is the plan, and [`MediaReplacement::parts_released`]
//! says which parts lose their last referrer. Writing relationship parts, and removing
//! parts, is the writer's (Tier 1N); nothing here touches them, or a media part's bytes,
//! so a shared part cannot be overwritten from here (`INV-SP-02`, `INV-SP-04`).

use misty_slides_import::media::{P14, P173};
use misty_slides_import::properties::{Elem, ns};
use misty_slides_model::media::{
    AudioCd, AudioCdTime, EmbeddedWavAudioFile, Media, MediaExtension, MediaFile, MediaTrack,
    TrackList, TracksInfo,
};
use misty_slides_model::shape::AppNonVisual;

use crate::drawing::{Node, Space, insert_new, landmark, patch};
use crate::properties::{ExportError, Writer};

/// `MS-PPTX` "Media Extensions".
const MEDIA_EXTENSION_URI: &str = "{DAA4B4D4-6D71-4841-9C94-3DE7FCFB9230}";
/// `MS-PPTX` "TracksInfo Extensions".
const TRACKS_EXTENSION_URI: &str = "{3AFAAA56-56D3-431D-BCD4-E75A35582382}";

fn audio_file(f: &MediaFile) -> Node {
    Node::a("audioFile")
        .rel("link", f.link.as_ref())
        .lex("contentType", f.content_type.as_ref())
}

fn video_file(f: &MediaFile) -> Node {
    Node::a("videoFile")
        .rel("link", f.link.as_ref())
        .lex("contentType", f.content_type.as_ref())
}

fn quick_time_file(f: &MediaFile) -> Node {
    Node::a("quickTimeFile")
        .rel("link", f.link.as_ref())
        .lex("contentType", f.content_type.as_ref())
}

fn cd_time(node: Node, t: &AudioCdTime) -> Node {
    node.lex("track", t.track.as_ref())
        .lex("time", t.time.as_ref())
}

fn st(t: &AudioCdTime) -> Node {
    cd_time(Node::a("st"), t)
}

fn audio_cd(cd: &AudioCd) -> Node {
    Node::a("audioCd")
        .opt(cd.st.as_ref().map(st))
        .opt(cd.end.as_ref().map(|t| cd_time(Node::a("end"), t)))
}

fn wav(node: Node, w: &EmbeddedWavAudioFile) -> Node {
    node.rel("embed", w.embed.as_ref())
        .lex("name", w.name.as_ref())
}

fn wav_audio_file(w: &EmbeddedWavAudioFile) -> Node {
    wav(Node::a("wavAudioFile"), w)
}

/// A hyperlink's sound.
pub(crate) fn snd(w: &EmbeddedWavAudioFile) -> Node {
    wav(Node::a("snd"), w)
}

fn media_node(m: &Media) -> Node {
    match m {
        Media::AudioCd(cd) => audio_cd(cd),
        Media::WavAudioFile(w) => wav_audio_file(w),
        Media::AudioFile(f) => audio_file(f),
        Media::VideoFile(f) => video_file(f),
        Media::QuickTimeFile(f) => quick_time_file(f),
    }
}

/// `p14:media`, its `extLst` apart: [`patch_extension`] writes that.
fn extension_node(m: &MediaExtension) -> Node {
    let trim = m.trim.as_ref().map(|t| {
        Node::new(Space::P14, "trim")
            .lex("st", t.st.as_ref())
            .lex("end", t.end.as_ref())
    });
    let fade = m.fade.as_ref().map(|f| {
        Node::new(Space::P14, "fade")
            .lex("in", f.fade_in.as_ref())
            .lex("out", f.fade_out.as_ref())
    });
    let bookmarks = m.bookmarks.as_ref().map(|list| {
        Node::new(Space::P14, "bmkLst").list(list.iter().map(|b| {
            Node::new(Space::P14, "bmk")
                .lex("name", b.name.as_ref())
                .lex("time", b.time.as_ref())
        }))
    });
    Node::new(Space::P14, "media")
        .rel("embed", m.embed.as_ref())
        .rel("link", m.link.as_ref())
        .opt(trim)
        .opt(fade)
        .opt(bookmarks)
}

fn track(t: &MediaTrack) -> Node {
    Node::extension("p173:track")
        .lex("id", t.id.as_ref())
        .lex("label", t.label.as_ref())
        .lex("lang", t.lang.as_ref())
        .rel("embed", t.embed.as_ref())
        .rel("link", t.link.as_ref())
}

fn track_lst(list: &TrackList) -> Node {
    Node::extension("p173:trackLst").list(list.track.iter().map(track))
}

fn tracks_info(t: &TracksInfo) -> Node {
    Node::extension("p173:tracksInfo")
        .lex("displayLoc", t.display_loc.as_ref())
        .opt(t.track_lst.as_ref().map(track_lst))
}

/// Where an element keeps its extension list. `nvPr` has `p:extLst`. `p14:media` has
/// `p14:extLst`, by its schema's `elementFormDefault`, and `p:ext` inside either.
#[derive(Clone, Copy)]
struct ListSpace {
    uris: &'static [&'static str],
    prefix: &'static str,
}

const NV_PR_LIST: ListSpace = ListSpace {
    uris: ns::PML,
    prefix: "p",
};
const MEDIA_LIST: ListSpace = ListSpace {
    uris: P14,
    prefix: "p14",
};

/// An item in `el`'s extension list, with its holders.
fn find_item(
    w: &Writer<'_>,
    el: &Elem,
    space: ListSpace,
    uris: &[&str],
    local: &str,
) -> Result<Option<(Elem, Elem, Elem)>, ExportError> {
    let Some(list) = el.first_child(w.tree, w.part, space.uris, "extLst")? else {
        return Ok(None);
    };
    for ext in list.children(w.tree, w.part)? {
        if !ext.is(ns::PML, "ext") {
            continue;
        }
        for item in ext.children(w.tree, w.part)? {
            if item.is(uris, local) {
                return Ok(Some((list, ext, item)));
            }
        }
    }
    Ok(None)
}

/// Bring one `p:ext` entry from `before` to `after`. Another's entry is left where it is,
/// and keeps the holders.
fn patch_extension(
    w: &mut Writer<'_>,
    el: &Elem,
    space: ListSpace,
    uris: &[&str],
    uri: &str,
    before: Option<&Node>,
    after: Option<&Node>,
) -> Result<(), ExportError> {
    if before == after {
        return Ok(());
    }
    let Some(local) = after.or(before).map(Node::local) else {
        return Ok(());
    };
    let found = find_item(w, el, space, uris, local)?;
    let Some(after) = after else {
        if let Some((list, ext, item)) = found {
            w.tree.remove_child(ext.id, item.id);
            w.changes += 1;
            if ext.children(w.tree, w.part)?.is_empty() {
                w.tree.remove_child(list.id, ext.id);
                if list.children(w.tree, w.part)?.is_empty() {
                    w.tree.remove_child(el.id, list.id);
                }
            }
        }
        return Ok(());
    };
    if let Some((_, _, item)) = found {
        return patch(w, &item, before, after);
    }
    let list = match el.first_child(w.tree, w.part, space.uris, "extLst")? {
        Some(list) => list,
        None => {
            let list = w.new_child(el, space.uris, space.prefix, "extLst")?;
            let anchor = landmark(w, el, "extLst")?.map(|l| l.id);
            w.tree.insert_child(el.id, anchor, list.id);
            list
        }
    };
    let ext = w.new_child(&list, ns::PML, "p", "ext")?;
    w.tree.insert_child(list.id, None, ext.id);
    w.attr(&ext, "uri", None::<&String>, Some(&uri.to_owned()))?;
    insert_new(w, &ext, None, after)
}

/// What the schema requires of a media element, for an edit to supply. A file that
/// arrived without it is reported on reading, and left as it is until someone edits it.
fn media_is_complete(media: &Media) -> bool {
    match media {
        Media::AudioCd(cd) => [cd.st, cd.end]
            .iter()
            .all(|t| t.is_some_and(|t| t.track.is_some())),
        Media::WavAudioFile(w) => w.embed.is_some(),
        Media::AudioFile(f) | Media::VideoFile(f) | Media::QuickTimeFile(f) => f.link.is_some(),
    }
}

fn tracks_are_complete(info: &TracksInfo) -> bool {
    info.display_loc.is_some()
        && info
            .track_lst
            .iter()
            .flat_map(|l| &l.track)
            .all(|t| t.id.is_some() && t.label.is_some())
}

/// Bring `nvPr`'s `EG_Media` child and `p14:media` from `b` to `a`.
pub(crate) fn patch_app_media(
    w: &mut Writer<'_>,
    el: &Elem,
    b: &AppNonVisual,
    a: &AppNonVisual,
) -> Result<(), ExportError> {
    let incomplete = |what| ExportError::UnsupportedEdit {
        what,
        part: w.part.to_owned(),
    };
    if b.media != a.media && !a.media.as_ref().is_none_or(media_is_complete) {
        return Err(incomplete("media leaving out what the schema requires"));
    }
    let tracks = |app: &AppNonVisual| app.media_extension.as_ref().and_then(|m| m.tracks.clone());
    let wanted_tracks = tracks(a);
    if tracks(b) != wanted_tracks && !wanted_tracks.as_ref().is_none_or(tracks_are_complete) {
        return Err(incomplete("a track leaving out what the schema requires"));
    }
    let holder = |app: &AppNonVisual| Node::a("nvPr").opt(app.media.as_ref().map(media_node));
    if b.media != a.media {
        patch(w, el, Some(&holder(b)), &holder(a))?;
    }
    let (be, ae) = (b.media_extension.as_deref(), a.media_extension.as_deref());
    if be == ae {
        return Ok(());
    }
    let (bn, an) = (be.map(extension_node), ae.map(extension_node));
    patch_extension(
        w,
        el,
        NV_PR_LIST,
        P14,
        MEDIA_EXTENSION_URI,
        bn.as_ref(),
        an.as_ref(),
    )?;
    let Some(after) = ae else {
        return Ok(());
    };
    let Some((_, _, item)) = find_item(w, el, NV_PR_LIST, P14, "media")? else {
        return Ok(());
    };
    let (bt, at) = (
        be.and_then(|m| m.tracks.as_ref()).map(tracks_info),
        after.tracks.as_ref().map(tracks_info),
    );
    patch_extension(
        w,
        &item,
        MEDIA_LIST,
        P173,
        TRACKS_EXTENSION_URI,
        bt.as_ref(),
        at.as_ref(),
    )
}
