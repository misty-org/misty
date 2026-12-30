//! Skips setting a pointer that is already showing.
//!
//! Chromium sets the pointer again on every mouse move. When a person has chosen their own pointer
//! color or size, macOS redraws the pointer's image each time, which takes about 2 ms.

use std::{
    cell::Cell,
    mem::transmute,
    sync::OnceLock,
    time::{Duration, Instant},
};

use objc2::{
    ClassType, MainThreadMarker,
    runtime::{Imp, Sel},
    sel,
};
use objc2_app_kit::NSCursor;

/// An unchanged pointer is still set this often, so one that another app replaced comes back.
const REPEAT_AFTER: Duration = Duration::from_millis(250);

type SetCursor = unsafe extern "C-unwind" fn(&NSCursor, Sel);

static SET_CURSOR: OnceLock<SetCursor> = OnceLock::new();

thread_local! {
  static LAST_SET: Cell<Option<Instant>> = const { Cell::new(None) };
}

pub(super) fn skip_repeated_sets(_mtm: MainThreadMarker) {
    let Some(method) = NSCursor::class().instance_method(sel!(set)) else {
        return;
    };
    if SET_CURSOR.get().is_some() {
        return;
    }
    // SAFETY: `-[NSCursor set]` takes no arguments and returns nothing, as `SetCursor` says, and the
    // replacement passes every call it doesn't skip to the original.
    unsafe {
        if SET_CURSOR
            .set(transmute::<Imp, SetCursor>(method.implementation()))
            .is_ok()
        {
            let _ = method.set_implementation(transmute::<SetCursor, Imp>(set_cursor));
        }
    }
}

unsafe extern "C-unwind" fn set_cursor(cursor: &NSCursor, selector: Sel) {
    if MainThreadMarker::new().is_some() {
        let now = Instant::now();
        let current = std::ptr::eq(&*NSCursor::currentCursor(), cursor);
        if is_repeat(current, LAST_SET.get(), now) {
            return;
        }
        LAST_SET.set(Some(now));
    }
    if let Some(original) = SET_CURSOR.get() {
        unsafe { original(cursor, selector) };
    }
}

fn is_repeat(current: bool, last_set: Option<Instant>, now: Instant) -> bool {
    current && last_set.is_some_and(|last| now.saturating_duration_since(last) < REPEAT_AFTER)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_recent_unchanged_pointer_is_skipped() {
        let last = Instant::now();
        let soon = last + Duration::from_millis(10);
        assert!(is_repeat(true, Some(last), soon));
        assert!(!is_repeat(false, Some(last), soon));
        assert!(!is_repeat(true, None, soon));
        assert!(!is_repeat(true, Some(last), last + REPEAT_AFTER));
    }
}
