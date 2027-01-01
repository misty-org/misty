pub trait Cancel {
    fn cancelled(&self) -> bool;
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Never;

impl Cancel for Never {
    fn cancelled(&self) -> bool {
        false
    }
}

impl<F: Fn() -> bool> Cancel for F {
    fn cancelled(&self) -> bool {
        self()
    }
}

pub const CANCEL_CHECK_INTERVAL: usize = 4096;

#[must_use]
pub fn should_check(progress: usize) -> bool {
    progress.is_multiple_of(CANCEL_CHECK_INTERVAL)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn never_never_does() {
        assert!(!Never.cancelled());
    }

    #[test]
    fn a_closure_is_a_token() {
        let asks = std::cell::Cell::new(0);
        let token = || {
            asks.set(asks.get() + 1);
            asks.get() > 3
        };
        assert!(!token.cancelled());
        assert!(!token.cancelled());
        assert!(!token.cancelled());
        assert!(token.cancelled(), "the fourth ask stops it");
    }

    #[test]
    fn the_check_interval_is_periodic() {
        assert!(!should_check(1));
        assert!(!should_check(CANCEL_CHECK_INTERVAL - 1));
        assert!(should_check(CANCEL_CHECK_INTERVAL));
        assert!(should_check(CANCEL_CHECK_INTERVAL * 2));
        assert!(!should_check(CANCEL_CHECK_INTERVAL + 1));
    }
}
