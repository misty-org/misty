pub const MAX_COL_TWIPS: i64 = 26_850;

pub const MAX_ROW_TWIPS: i64 = 8_190;

pub const MAX_COL_CHARS: f64 = 255.0;

pub const MAX_ROW_POINTS: f64 = 409.5;

#[must_use]
pub fn col_width_to_twips(chars: f64) -> i64 {
    let px = (chars * 7.0 + 5.0).round();
    if !px.is_finite() || px <= 0.0 {
        return 0;
    }
    let max_px = (MAX_COL_TWIPS / 15) as f64;
    if px > max_px {
        return MAX_COL_TWIPS;
    }
    (px as i64) * 15
}

#[must_use]
pub fn row_height_to_twips(points: f64) -> i64 {
    let twips = (points * 20.0).round();
    if !twips.is_finite() || twips <= 0.0 {
        return 0;
    }
    if twips > MAX_ROW_TWIPS as f64 {
        return MAX_ROW_TWIPS;
    }
    twips as i64
}

#[must_use]
pub fn twips_to_col_chars(twips: i64) -> f64 {
    ((twips as f64 / 15.0) - 5.0) / 7.0
}

#[must_use]
pub fn twips_to_row_points(twips: i64) -> f64 {
    twips as f64 / 20.0
}

#[must_use]
pub fn col_chars_for_display(twips: i64) -> f64 {
    let chars = twips_to_col_chars(twips);
    ((chars * 100.0 + 0.5).trunc() / 100.0).max(0.0)
}

#[must_use]
pub fn row_points_for_display(twips: i64) -> f64 {
    (twips_to_row_points(twips) * 100.0).round() / 100.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_round_trip_through_the_dialog_units() {
        assert_eq!(col_width_to_twips(8.43), 64 * 15);
        assert_eq!(col_chars_for_display(64 * 15), 8.43);
        assert_eq!(row_height_to_twips(15.0), 20 * 15);
        assert_eq!(row_points_for_display(20 * 15), 15.0);
    }

    #[test]
    fn display_rounding_is_ecma_376s() {
        assert_eq!(col_chars_for_display(100 * 15), 13.57);
        assert_eq!(col_chars_for_display(3 * 15), 0.0);
        assert_eq!(col_width_to_twips(MAX_COL_CHARS), MAX_COL_TWIPS);
        assert_eq!(row_height_to_twips(MAX_ROW_POINTS), MAX_ROW_TWIPS);
    }
}
