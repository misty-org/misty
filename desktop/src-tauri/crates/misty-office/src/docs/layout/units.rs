use serde::{Deserialize, Serialize};

pub const TWIPS_PER_INCH: i32 = 1_440;

#[derive(
    Clone, Copy, Debug, Default, Eq, PartialEq, Ord, PartialOrd, Hash, Deserialize, Serialize,
)]
#[serde(transparent)]
pub struct Twip(pub i32);

impl Twip {
    pub const ZERO: Self = Self(0);

    #[must_use]
    pub const fn from_points(points: i32) -> Self {
        Self(points * 20)
    }

    #[must_use]
    pub const fn raw(self) -> i32 {
        self.0
    }

    #[must_use]
    pub const fn is_zero(&self) -> bool {
        self.0 == 0
    }

    #[must_use]
    pub fn to_device_px(self, dpi: f32) -> f32 {
        (self.0 as f32) * dpi / (TWIPS_PER_INCH as f32)
    }
}

impl core::ops::Add for Twip {
    type Output = Self;
    fn add(self, rhs: Self) -> Self {
        Self(self.0 + rhs.0)
    }
}

impl core::ops::Sub for Twip {
    type Output = Self;
    fn sub(self, rhs: Self) -> Self {
        Self(self.0 - rhs.0)
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Deserialize, Serialize)]
pub struct Point {
    pub x: Twip,
    pub y: Twip,
}

impl Point {
    #[must_use]
    pub const fn new(x: Twip, y: Twip) -> Self {
        Self { x, y }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Deserialize, Serialize)]
pub struct Size {
    pub width: Twip,
    pub height: Twip,
}

impl Size {
    #[must_use]
    pub const fn new(width: Twip, height: Twip) -> Self {
        Self { width, height }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Deserialize, Serialize)]
pub struct Rect {
    pub origin: Point,
    pub size: Size,
}

impl Rect {
    #[must_use]
    pub const fn new(origin: Point, size: Size) -> Self {
        Self { origin, size }
    }

    #[must_use]
    pub fn right(&self) -> Twip {
        self.origin.x + self.size.width
    }

    #[must_use]
    pub fn bottom(&self) -> Twip {
        self.origin.y + self.size.height
    }

    #[must_use]
    pub fn contains(&self, point: Point) -> bool {
        point.x >= self.origin.x
            && point.x < self.right()
            && point.y >= self.origin.y
            && point.y < self.bottom()
    }
}

pub const EMU_PER_TWIP: i64 = 635;

fn div_round_away_from_zero(dividend: i64, divisor: i64) -> i64 {
    debug_assert!(divisor > 0, "divisor must be positive");
    let quotient = dividend / divisor;
    let remainder = dividend % divisor;
    if remainder.unsigned_abs() * 2 >= divisor.unsigned_abs() {
        if dividend < 0 {
            quotient - 1
        } else {
            quotient + 1
        }
    } else {
        quotient
    }
}

#[must_use]
pub fn emu_to_twip_extent(emu: i64) -> Twip {
    Twip(div_round_away_from_zero(emu, EMU_PER_TWIP).clamp(0, i64::from(i32::MAX)) as i32)
}

#[must_use]
pub fn emu_to_twip_offset(emu: i64) -> Twip {
    Twip(
        div_round_away_from_zero(emu, EMU_PER_TWIP).clamp(i64::from(i32::MIN), i64::from(i32::MAX))
            as i32,
    )
}

#[must_use]
pub fn twip_rounded(twips: f64) -> Twip {
    Twip(
        twips
            .round()
            .clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i32,
    )
}

#[must_use]
pub fn emu_to_twip_rounded(emu: f64) -> Twip {
    Twip(
        (emu / EMU_PER_TWIP as f64)
            .round()
            .clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i32,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn point_conversion_uses_the_device_scale() {
        assert_eq!(Twip(TWIPS_PER_INCH).to_device_px(96.0), 96.0);
        assert_eq!(Twip(TWIPS_PER_INCH).to_device_px(192.0), 192.0);
        assert!((Twip::from_points(72).to_device_px(96.0) - 96.0).abs() < 1e-3);
    }

    #[test]
    fn rect_contains_is_half_open() {
        let rect = Rect::new(
            Point::new(Twip(100), Twip(200)),
            Size::new(Twip(50), Twip(60)),
        );
        assert!(rect.contains(Point::new(Twip(100), Twip(200))));
        assert!(rect.contains(Point::new(Twip(149), Twip(259))));
        assert!(!rect.contains(Point::new(Twip(150), Twip(260))));
        assert!(!rect.contains(Point::new(Twip(99), Twip(200))));
    }

    #[test]
    fn emu_to_twip_extent_rounds_and_clamps_a_negative_to_zero() {
        assert_eq!(emu_to_twip_extent(635), Twip(1));
        assert_eq!(emu_to_twip_extent(1000), Twip(2));
        assert_eq!(emu_to_twip_extent(634), Twip(1));
        assert_eq!(emu_to_twip_extent(-1000), Twip(0));
    }

    #[test]
    fn emu_to_twip_offset_rounds_and_is_mirror_symmetric() {
        assert_eq!(emu_to_twip_offset(1000), Twip(2));
        assert_eq!(emu_to_twip_offset(-1000), Twip(-2));
        for emu in [1_i64, 317, 318, 634, 635, 953, 1000, 91_440, 914_400] {
            assert_eq!(
                emu_to_twip_offset(-emu),
                Twip(-emu_to_twip_offset(emu).raw()),
                "asymmetry at {emu} EMU"
            );
        }
    }

    #[test]
    fn rounding_lands_exactly_on_the_half_twip_boundary() {
        assert_eq!(emu_to_twip_extent(317), Twip(0));
        assert_eq!(emu_to_twip_extent(318), Twip(1));
        assert_eq!(emu_to_twip_extent(952), Twip(1));
        assert_eq!(emu_to_twip_extent(953), Twip(2));
    }

    #[test]
    fn the_integer_and_float_converters_now_agree_on_every_integral_input() {
        for emu in [
            -914_400_i64,
            -1000,
            -635,
            -318,
            -317,
            0,
            317,
            318,
            635,
            1000,
            91_440,
            914_400,
            12_192_000,
        ] {
            assert_eq!(
                emu_to_twip_offset(emu),
                emu_to_twip_rounded(emu as f64),
                "integer and float paths disagree at {emu} EMU"
            );
        }
    }

    #[test]
    fn independently_rounded_terms_can_still_miss_the_authored_edge() {
        let offset_emu = 1000_i64;
        let extent_emu = 1000_i64;
        let computed = emu_to_twip_offset(offset_emu).raw() + emu_to_twip_extent(extent_emu).raw();
        let authored = emu_to_twip_offset(offset_emu + extent_emu).raw();
        assert_eq!(computed, 4);
        assert_eq!(authored, 3);
        assert_ne!(
            computed, authored,
            "double quantisation is still observable"
        );
    }

    #[test]
    fn twip_arithmetic() {
        assert_eq!(Twip(30) + Twip(12), Twip(42));
        assert_eq!(Twip(30) - Twip(42), Twip(-12));
        assert_eq!(Twip::from_points(1), Twip(20));
    }
}
