//! Windows' own thumbnail of a file on this computer, as Explorer draws it (a video's frame, a
//! document's first page, a picture), through the shell's image factory: asked for the thumbnail
//! alone, never the file type's icon, and handed back as a PNG for the thumbnail cache.
use std::path::Path;

use windows::core::HSTRING;
use windows::Win32::Foundation::SIZE;
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, DeleteDC, DeleteObject, GetDIBits, GetObjectW, BITMAP, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP, HGDIOBJ,
};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::Shell::{
    IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_BIGGERSIZEOK, SIIGBF_THUMBNAILONLY,
};

pub(crate) fn thumbnail(path: &Path, size: u32) -> Option<(Vec<u8>, &'static str)> {
    let side = i32::try_from(size).ok()?;
    // SAFETY: COM is started for this thread and stopped once; the shell item and its bitmap are
    // released before returning, the bitmap through DeleteObject as the factory asks.
    unsafe {
        let started = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        let made = (|| {
            let factory: IShellItemImageFactory =
                SHCreateItemFromParsingName(&HSTRING::from(path), None).ok()?;
            let bitmap = factory
                .GetImage(
                    SIZE { cx: side, cy: side },
                    SIIGBF_THUMBNAILONLY | SIIGBF_BIGGERSIZEOK,
                )
                .ok()?;
            let pixels = pixels_of(bitmap);
            let _ = DeleteObject(HGDIOBJ(bitmap.0));
            pixels
        })();
        if started {
            CoUninitialize();
        }
        let (width, height, rgba) = made?;
        let picture = image::RgbaImage::from_raw(width, height, rgba)?;
        let picture = image::DynamicImage::ImageRgba8(picture).thumbnail(size, size);
        let mut out = std::io::Cursor::new(Vec::new());
        picture.write_to(&mut out, image::ImageFormat::Png).ok()?;
        Some((out.into_inner(), "image/png"))
    }
}

unsafe fn pixels_of(bitmap: HBITMAP) -> Option<(u32, u32, Vec<u8>)> {
    let mut shape = BITMAP::default();
    let read = GetObjectW(
        HGDIOBJ(bitmap.0),
        std::mem::size_of::<BITMAP>() as i32,
        Some((&mut shape as *mut BITMAP).cast()),
    );
    if read == 0 || shape.bmWidth <= 0 || shape.bmHeight == 0 {
        return None;
    }
    let width = shape.bmWidth;
    let height = shape.bmHeight.abs();
    let mut info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bgra = vec![0u8; (width * height * 4) as usize];
    let dc = CreateCompatibleDC(None);
    let copied = GetDIBits(
        dc,
        bitmap,
        0,
        height as u32,
        Some(bgra.as_mut_ptr().cast()),
        &mut info,
        DIB_RGB_COLORS,
    );
    let _ = DeleteDC(dc);
    if copied == 0 {
        return None;
    }
    let opaque = bgra.chunks_exact(4).all(|pixel| pixel[3] == 0);
    for pixel in bgra.chunks_exact_mut(4) {
        pixel.swap(0, 2);
        if opaque {
            pixel[3] = 255;
        }
    }
    Some((width as u32, height as u32, bgra))
}
