use std::ffi::c_void;

use objc2::rc::Retained;
use objc2_app_kit::NSView;

use super::{
    mist::{mist_in, mist_of, waiting_alpha},
    ring::fade_in,
    support::{on_main_later, MainOnly},
};

pub(crate) fn page_ring(view: *mut c_void, active: bool, tint: Option<(f64, f64, f64)>) {
    let page = unsafe { Retained::retain(view.cast::<NSView>()) }.map(MainOnly);
    on_main_later(move |mtm| {
        let Some(page) = page.map(MainOnly::into_inner) else {
            return;
        };
        let mist = mist_of(&page);
        if !active {
            if let Some(mist) = mist {
                mist.removeFromSuperview();
            }
            return;
        }
        match mist {
            None => {
                let mist = mist_in(mtm, &page, None);
                if let Some(tint) = tint {
                    mist.tint(tint);
                }
                fade_in::<NSView>(&mist, waiting_alpha());
            }
            Some(mist) => {
                if let Some(tint) = tint {
                    mist.tint(tint);
                }
                mist.fit();
            }
        }
    });
}
