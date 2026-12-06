use std::time::Duration;

use objc2::rc::Retained;
use objc2_foundation::NSError;
use objc2_screen_capture_kit::{SCDisplay, SCShareableContent, SCWindow};

pub(crate) const WAIT: Duration = Duration::from_secs(8);

pub(crate) fn error_text(error: *mut NSError) -> Option<String> {
    // SAFETY: the framework passes null or a live error for the call's duration.
    unsafe { error.as_ref() }.map(|error| error.localizedDescription().to_string())
}

pub(crate) fn own_windows(
    content: &SCShareableContent,
    titles: &[&str],
) -> Vec<Retained<SCWindow>> {
    let own = std::process::id() as i32;
    // SAFETY: plain property reads on live framework objects.
    unsafe {
        content
            .windows()
            .iter()
            .filter(|window| {
                window
                    .owningApplication()
                    .is_some_and(|app| app.processID() == own)
                    && window
                        .title()
                        .is_some_and(|title| titles.contains(&title.to_string().as_str()))
            })
            .collect()
    }
}

pub(crate) fn display_for(content: &SCShareableContent, id: u32) -> Option<Retained<SCDisplay>> {
    // SAFETY: plain property reads on live framework objects.
    unsafe {
        content
            .displays()
            .iter()
            .find(|display| display.displayID() == id)
    }
}
