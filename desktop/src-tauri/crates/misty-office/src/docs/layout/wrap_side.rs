// SPDX-License-Identifier: Apache-2.0

use crate::docs::model::v1::{DrawingAnchor, WrapSide};

use crate::docs::layout::text::InlineFloatSide;
use crate::docs::layout::units::Twip;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum WrapSides {
    #[default]
    BothSides,
    Left,
    Right,
    Largest,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct SideExclusion {
    pub(crate) side: InlineFloatSide,
    pub(crate) width: Twip,
}

impl From<WrapSide> for WrapSides {
    fn from(side: WrapSide) -> Self {
        match side {
            WrapSide::BothSides => Self::BothSides,
            WrapSide::Left => Self::Left,
            WrapSide::Right => Self::Right,
            WrapSide::Largest => Self::Largest,
        }
    }
}

pub(crate) fn wrap_sides(anchor: &DrawingAnchor) -> WrapSides {
    anchor.wrap_side().into()
}

pub(crate) fn band_exclusion(
    band_start: Twip,
    band_end: Twip,
    measure_start: Twip,
    measure_end: Twip,
    sides: WrapSides,
) -> Option<SideExclusion> {
    let measure_width = measure_end.raw() - measure_start.raw();
    if measure_width <= 0 || band_end <= measure_start || band_start >= measure_end {
        return None;
    }
    let gap_before = band_start.raw() - measure_start.raw();
    let gap_after = measure_end.raw() - band_end.raw();
    let text_before = match sides {
        WrapSides::Left => true,
        WrapSides::Right => false,
        WrapSides::Largest | WrapSides::BothSides => gap_before >= gap_after,
    };
    let (side, raw_width) = if text_before {
        (InlineFloatSide::Right, measure_end.raw() - band_start.raw())
    } else {
        (InlineFloatSide::Left, band_end.raw() - measure_start.raw())
    };
    let width = Twip(raw_width.clamp(1, (measure_width - 1).max(1)));
    Some(SideExclusion { side, width })
}

#[cfg(test)]
mod tests {
    use super::{WrapSides, band_exclusion};
    use crate::docs::layout::text::InlineFloatSide;
    use crate::docs::layout::units::Twip;

    fn resolve(band_start: i32, band_end: i32, sides: WrapSides) -> (InlineFloatSide, i32) {
        let exclusion = band_exclusion(
            Twip(band_start),
            Twip(band_end),
            Twip::ZERO,
            Twip(9_000),
            sides,
        )
        .expect("band overlaps the measure");
        (exclusion.side, exclusion.width.raw())
    }

    #[test]
    fn a_flush_leading_band_excludes_the_leading_edge() {
        assert_eq!(
            resolve(0, 2_000, WrapSides::BothSides),
            (InlineFloatSide::Left, 2_000)
        );
    }

    #[test]
    fn a_flush_trailing_band_excludes_the_trailing_edge() {
        assert_eq!(
            resolve(7_000, 9_000, WrapSides::BothSides),
            (InlineFloatSide::Right, 2_000)
        );
    }

    #[test]
    fn a_mid_column_band_keeps_the_wider_gap_rather_than_the_whole_near_side() {
        assert_eq!(
            resolve(5_000, 7_000, WrapSides::BothSides),
            (InlineFloatSide::Right, 4_000)
        );
        assert_eq!(
            resolve(2_000, 4_000, WrapSides::BothSides),
            (InlineFloatSide::Left, 4_000)
        );
    }

    #[test]
    fn authored_sides_override_the_geometry() {
        assert_eq!(
            resolve(5_000, 7_000, WrapSides::Right),
            (InlineFloatSide::Left, 7_000)
        );
        assert_eq!(
            resolve(2_000, 4_000, WrapSides::Left),
            (InlineFloatSide::Right, 7_000)
        );
    }

    #[test]
    fn a_band_outside_the_measure_excludes_nothing() {
        assert!(
            band_exclusion(
                Twip(-3_000),
                Twip(-100),
                Twip::ZERO,
                Twip(9_000),
                WrapSides::BothSides
            )
            .is_none()
        );
        assert!(
            band_exclusion(
                Twip(9_000),
                Twip(11_000),
                Twip::ZERO,
                Twip(9_000),
                WrapSides::BothSides
            )
            .is_none()
        );
    }

    #[test]
    fn a_band_wider_than_the_measure_still_leaves_a_twip() {
        let exclusion = band_exclusion(
            Twip(-500),
            Twip(9_500),
            Twip::ZERO,
            Twip(9_000),
            WrapSides::BothSides,
        )
        .expect("overlapping band");
        assert_eq!(exclusion.width, Twip(8_999));
    }
}
