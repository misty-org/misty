//! Frames across a video, for the scrub sheet a tile steps through under the pointer: AVFoundation's
//! image generator on the video's own file, one frame at a fraction of its length, as a JPEG the
//! thumbnail cache keeps.
use std::path::Path;

use objc2_av_foundation::{AVAssetImageGenerator, AVURLAsset};
use objc2_core_foundation::CGSize;
use objc2_core_media::CMTime;
use objc2_foundation::{NSString, NSURL};

pub(crate) const FRAMES: u8 = 10;

#[allow(deprecated)]
pub(crate) fn frame(path: &Path, index: u8, size: u32) -> Option<(Vec<u8>, &'static str)> {
    let url = NSURL::fileURLWithPath(&NSString::from_str(path.to_str()?));
    // SAFETY: plain AVFoundation calls on objects this function owns; the actual-time out
    // pointer may be null.
    let image = unsafe {
        let asset = AVURLAsset::URLAssetWithURL_options(&url, None);
        let length = asset.duration().seconds();
        if !length.is_finite() || length <= 0.0 {
            return None;
        }
        let at = length * (f64::from(index) + 0.5) / f64::from(FRAMES);
        let generator = AVAssetImageGenerator::assetImageGeneratorWithAsset(&asset);
        generator.setAppliesPreferredTrackTransform(true);
        generator.setMaximumSize(CGSize::new(f64::from(size), f64::from(size)));
        generator
            .copyCGImageAtTime_actualTime_error(CMTime::with_seconds(at, 600), std::ptr::null_mut())
            .ok()?
    };
    super::system_thumbnail::encode(&image)
}
