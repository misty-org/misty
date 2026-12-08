use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Default)]
pub struct Stop {
    stopped: AtomicBool,
}

impl Stop {
    pub fn stopped(&self) -> bool {
        self.stopped.load(Ordering::SeqCst)
    }
}
