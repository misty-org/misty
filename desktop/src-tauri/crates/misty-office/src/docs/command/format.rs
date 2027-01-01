// SPDX-License-Identifier: Apache-2.0

use crate::docs::edit::{FormatDelta, Operation, Pos, Range};
use crate::docs::model::NodeId;
use crate::docs::model::v1::{HighlightColor, RgbColor};

#[must_use]
pub fn parse_color(value: &str) -> Option<RgbColor> {
    let hex = value.strip_prefix('#').unwrap_or(value);
    let bytes = hex.as_bytes();
    if bytes.len() != 6 || !bytes.iter().all(u8::is_ascii_hexdigit) {
        return None;
    }
    Some(RgbColor {
        r: u8::from_str_radix(&hex[0..2], 16).ok()?,
        g: u8::from_str_radix(&hex[2..4], 16).ok()?,
        b: u8::from_str_radix(&hex[4..6], 16).ok()?,
    })
}

#[must_use]
pub fn parse_highlight(name: &str) -> Option<HighlightColor> {
    Some(match name.to_ascii_lowercase().as_str() {
        "none" | "" => HighlightColor::None,
        "black" => HighlightColor::Black,
        "blue" => HighlightColor::Blue,
        "cyan" => HighlightColor::Cyan,
        "green" => HighlightColor::Green,
        "magenta" => HighlightColor::Magenta,
        "red" => HighlightColor::Red,
        "white" => HighlightColor::White,
        "darkgray" | "gray" | "grey" => HighlightColor::DarkGray,
        "lightgray" => HighlightColor::LightGray,
        "darkblue" => HighlightColor::DarkBlue,
        "darkcyan" => HighlightColor::DarkCyan,
        "darkgreen" => HighlightColor::DarkGreen,
        "darkmagenta" => HighlightColor::DarkMagenta,
        "darkred" => HighlightColor::DarkRed,
        "darkyellow" => HighlightColor::DarkYellow,
        "yellow" => HighlightColor::Yellow,
        _ => return None,
    })
}

pub fn half_points(points: f32) -> Result<u32, String> {
    if !points.is_finite() || !(1.0..=1638.0).contains(&points) || (points * 2.0).fract() != 0.0 {
        return Err("font size must be between 1 and 1638 points in 0.5 point steps".to_owned());
    }
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "checked above: positive, at most 3276, and integral"
    )]
    Ok((points * 2.0) as u32)
}

#[must_use]
pub fn format_ranges(ranges: &[(NodeId, u32, u32)], delta: &FormatDelta) -> Vec<Operation> {
    ranges
        .iter()
        .map(|&(node, start, end)| Operation::FormatText {
            range: Range {
                start: Pos::new(node, start),
                end: Pos::new(node, end),
            },
            delta: delta.clone(),
        })
        .collect()
}

#[must_use]
pub fn clear_ranges(ranges: &[(NodeId, u32, u32)]) -> Vec<Operation> {
    ranges
        .iter()
        .map(|&(node, start, end)| Operation::ClearFormatting {
            range: Range {
                start: Pos::new(node, start),
                end: Pos::new(node, end),
            },
        })
        .collect()
}
