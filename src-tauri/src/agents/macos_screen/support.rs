use dispatch2::DispatchQueue;
use objc2::MainThreadMarker;
use objc2_app_kit::NSWorkspace;

pub(crate) fn on_main_later(work: impl FnOnce(MainThreadMarker) + Send + 'static) {
    match MainThreadMarker::new() {
        Some(mtm) => work(mtm),
        None => DispatchQueue::main().exec_async(move || {
            work(unsafe { MainThreadMarker::new_unchecked() })
        }),
    }
}

pub(crate) struct MainOnly<T>(pub T);
unsafe impl<T> Send for MainOnly<T> {}
impl<T> MainOnly<T> {
    pub(crate) fn into_inner(self) -> T {
        self.0
    }
}

pub(crate) fn reduce_motion() -> bool {
    NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
}
