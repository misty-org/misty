use std::cmp::Ordering;

const E48: f64 = 1.0 / 281_474_976_710_656.0;
const TWO_53: f64 = 9_007_199_254_740_992.0;

fn representable_integer(x: f64) -> bool {
    x.abs() <= TWO_53 && x.fract() == 0.0
}

pub(crate) fn approx_eq(a: f64, b: f64) -> bool {
    if a == b {
        return true;
    }
    if a == 0.0 || b == 0.0 {
        return false;
    }
    let d = (a - b).abs();
    if !d.is_finite() {
        return false;
    }
    let (a, b) = (a.abs(), b.abs());
    if representable_integer(d) && representable_integer(a) && representable_integer(b) {
        return false;
    }
    d < a * E48 && d < b * E48
}

pub(crate) fn approx_cmp(a: f64, b: f64) -> Option<Ordering> {
    if approx_eq(a, b) {
        Some(Ordering::Equal)
    } else {
        a.partial_cmp(&b)
    }
}

pub(crate) fn snapped_add(a: f64, b: f64) -> f64 {
    if (a < 0.0) != (b < 0.0) && approx_eq(a, -b) {
        0.0
    } else {
        a + b
    }
}

pub(crate) fn snapped_sub(a: f64, b: f64) -> f64 {
    if approx_eq(a, b) { 0.0 } else { a - b }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tolerance_is_the_last_bits_only() {
        assert!(approx_eq(0.1 + 0.2, 0.3));
        assert!(approx_eq(-(0.1 + 0.2), -0.3));
        assert!(!approx_eq(1.0, 1.0 + 1e-10));
        assert!(!approx_eq(0.0, 1e-300));
        assert!(!approx_eq(f64::MAX, -f64::MAX));
        assert!(!approx_eq(999_999_999_999_999.0, 999_999_999_999_998.0));
        assert_eq!(approx_cmp(0.1 + 0.2, 0.3), Some(Ordering::Equal));
        assert_eq!(approx_cmp(1.0, 2.0), Some(Ordering::Less));
    }

    #[test]
    fn snapping_needs_cancellation() {
        assert_eq!(snapped_sub(0.5 - 0.4, 0.1), 0.0);
        assert_eq!(snapped_add(0.1 + 0.2, -0.3), 0.0);
        assert_eq!(snapped_add(0.1, 0.2), 0.1 + 0.2);
        assert_eq!(snapped_sub(1.0, 0.999), 1.0 - 0.999);
    }
}
