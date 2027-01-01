// SPDX-License-Identifier: Apache-2.0

use crate::docs::layout::display::PathCommand;
use crate::docs::layout::units::{Point, Twip};

pub const FULL_TURN: i32 = 360 * 60_000;

const MAX_SEGMENT_ANGLE: i32 = FULL_TURN / 4;

pub const MAX_RADIAL_ERROR_RATIO: f64 = 2.8e-4;

fn radians(angle: i32) -> f64 {
    f64::from(angle) / 60_000.0 * core::f64::consts::PI / 180.0
}

fn on_circle(center: Point, radius: f64, angle: f64) -> Point {
    Point::new(
        Twip(round_to_twip(
            f64::from(center.x.raw()) + radius * angle.cos(),
        )),
        Twip(round_to_twip(
            f64::from(center.y.raw()) + radius * angle.sin(),
        )),
    )
}

fn round_to_twip(value: f64) -> i32 {
    if value.is_nan() {
        return 0;
    }
    let rounded = value.round();
    if rounded >= f64::from(i32::MAX) {
        i32::MAX
    } else if rounded <= f64::from(i32::MIN) {
        i32::MIN
    } else {
        #[allow(clippy::cast_possible_truncation)]
        {
            rounded as i32
        }
    }
}

fn append_arc(out: &mut Vec<PathCommand>, center: Point, radius: f64, start: i32, sweep: i32) {
    if sweep == 0 || radius <= 0.0 {
        return;
    }
    let segments = sweep
        .unsigned_abs()
        .div_ceil(MAX_SEGMENT_ANGLE.unsigned_abs())
        .max(1);
    let begin_angle = radians(start);
    let end_angle = radians(start.saturating_add(sweep));
    let step = (end_angle - begin_angle) / f64::from(segments);
    let handle = 4.0 / 3.0 * (step / 4.0).tan() * radius;
    for index in 0..segments {
        let from = begin_angle + step * f64::from(index);
        let to = if index + 1 == segments {
            end_angle
        } else {
            begin_angle + step * f64::from(index + 1)
        };
        let begin = on_circle(center, radius, from);
        let end = on_circle(center, radius, to);
        out.push(PathCommand::CubicTo {
            control1: Point::new(
                Twip(round_to_twip(
                    f64::from(begin.x.raw()) - handle * from.sin(),
                )),
                Twip(round_to_twip(
                    f64::from(begin.y.raw()) + handle * from.cos(),
                )),
            ),
            control2: Point::new(
                Twip(round_to_twip(f64::from(end.x.raw()) + handle * to.sin())),
                Twip(round_to_twip(f64::from(end.y.raw()) - handle * to.cos())),
            ),
            point: end,
        });
    }
}

#[must_use]
pub fn sector(
    center: Point,
    outer_radius: Twip,
    inner_radius: Twip,
    start: i32,
    sweep: i32,
) -> Vec<PathCommand> {
    if outer_radius.raw() <= 0 || sweep == 0 {
        return Vec::new();
    }
    let outer = f64::from(outer_radius.raw());
    let inner = f64::from(inner_radius.raw().clamp(0, outer_radius.raw() - 1));

    let mut out = Vec::new();
    if sweep.unsigned_abs() >= FULL_TURN.unsigned_abs() {
        let full = if sweep.is_negative() {
            -FULL_TURN
        } else {
            FULL_TURN
        };
        out.push(PathCommand::MoveTo {
            point: on_circle(center, outer, radians(start)),
        });
        append_arc(&mut out, center, outer, start, full);
        if inner > 0.0 {
            out.push(PathCommand::MoveTo {
                point: on_circle(center, inner, radians(start)),
            });
            append_arc(&mut out, center, inner, start, -full);
        }
        return out;
    }

    let end = start.saturating_add(sweep);
    out.push(PathCommand::MoveTo {
        point: on_circle(center, outer, radians(start)),
    });
    append_arc(&mut out, center, outer, start, sweep);
    if inner > 0.0 {
        out.push(PathCommand::LineTo {
            point: on_circle(center, inner, radians(end)),
        });
        append_arc(&mut out, center, inner, end, -sweep);
    } else {
        out.push(PathCommand::LineTo { point: center });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flatten(commands: &[PathCommand], steps: usize) -> Vec<(f64, f64)> {
        let mut out = Vec::new();
        let mut pen = (0.0, 0.0);
        for command in commands {
            match *command {
                PathCommand::MoveTo { point } => {
                    pen = (f64::from(point.x.raw()), f64::from(point.y.raw()));
                    out.push(pen);
                }
                PathCommand::LineTo { point } => {
                    let to = (f64::from(point.x.raw()), f64::from(point.y.raw()));
                    for step in 1..=steps {
                        let t = step as f64 / steps as f64;
                        out.push((pen.0 + (to.0 - pen.0) * t, pen.1 + (to.1 - pen.1) * t));
                    }
                    pen = to;
                }
                PathCommand::CubicTo {
                    control1,
                    control2,
                    point,
                } => {
                    let p0 = pen;
                    let p1 = (f64::from(control1.x.raw()), f64::from(control1.y.raw()));
                    let p2 = (f64::from(control2.x.raw()), f64::from(control2.y.raw()));
                    let p3 = (f64::from(point.x.raw()), f64::from(point.y.raw()));
                    for step in 1..=steps {
                        let t = step as f64 / steps as f64;
                        let u = 1.0 - t;
                        let bez = |a: f64, b: f64, c: f64, d: f64| {
                            u * u * u * a
                                + 3.0 * u * u * t * b
                                + 3.0 * u * t * t * c
                                + t * t * t * d
                        };
                        out.push((bez(p0.0, p1.0, p2.0, p3.0), bez(p0.1, p1.1, p2.1, p3.1)));
                    }
                    pen = p3;
                }
                PathCommand::QuadTo { point, .. } => {
                    pen = (f64::from(point.x.raw()), f64::from(point.y.raw()));
                    out.push(pen);
                }
                PathCommand::Close => {}
            }
        }
        out
    }

    const CENTER: Point = Point {
        x: Twip(5_000),
        y: Twip(5_000),
    };

    #[test]
    fn a_quarter_arc_stays_on_the_circle_within_the_published_error() {
        let radius = 2_000.0;
        let commands = sector(CENTER, Twip(2_000), Twip::ZERO, 0, FULL_TURN / 4);
        let tolerance = radius * MAX_RADIAL_ERROR_RATIO + 1.0;
        let rim = &commands[..commands.len() - 1];
        let samples = flatten(rim, 24);
        assert!(
            samples.len() > 20,
            "the rim must be sampled, not just visited"
        );
        for (x, y) in &samples {
            let distance = (x - 5_000.0).hypot(y - 5_000.0);
            assert!(
                (distance - radius).abs() <= tolerance,
                "sampled rim point ({x}, {y}) is {distance} from the centre, off the \
                 {radius}-twip circle by more than {tolerance}"
            );
        }
        assert!(
            samples
                .iter()
                .any(|(x, y)| (*x - 5_000.0).abs() < 2.0 && (*y - 7_000.0).abs() < 2.0),
            "a quarter turn from three o'clock must reach six o'clock"
        );
    }

    #[test]
    fn three_equal_slices_close_the_circle_and_do_not_overlap() {
        let sweeps: Vec<i32> = (0..3).map(|_| FULL_TURN / 3).collect();
        let total: i32 = sweeps.iter().sum();
        assert_eq!(
            total, FULL_TURN,
            "three thirds must be a whole turn exactly"
        );

        let mut start = 0;
        let mut spans = Vec::new();
        for sweep in sweeps {
            let commands = sector(CENTER, Twip(2_000), Twip::ZERO, start, sweep);
            assert!(!commands.is_empty(), "a third of a circle must paint");
            spans.push((start, start + sweep));
            start += sweep;
        }
        for pair in spans.windows(2) {
            assert_eq!(
                pair[0].1, pair[1].0,
                "slice boundaries must coincide: {:?} then {:?}",
                pair[0], pair[1]
            );
        }
        assert_eq!(
            spans.last().expect("three spans").1,
            FULL_TURN,
            "the last slice must land back at the start angle"
        );

        let first = sector(CENTER, Twip(2_000), Twip::ZERO, 0, FULL_TURN / 3);
        let second = sector(
            CENTER,
            Twip(2_000),
            Twip::ZERO,
            FULL_TURN / 3,
            FULL_TURN / 3,
        );
        let first_end = first
            .iter()
            .rev()
            .find(|command| matches!(command, PathCommand::CubicTo { .. }))
            .expect("an outer arc")
            .endpoint();
        let second_start = second.first().expect("a move").endpoint();
        assert_eq!(
            first_end, second_start,
            "slice 1's rim must end where slice 2's rim begins"
        );
    }

    #[test]
    fn a_zero_value_slice_paints_nothing_rather_than_a_sliver() {
        assert!(
            sector(CENTER, Twip(2_000), Twip::ZERO, 0, 0).is_empty(),
            "a zero sweep must yield no commands at all"
        );
        assert!(
            sector(CENTER, Twip(2_000), Twip(900), 0, 0).is_empty(),
            "a zero sweep must yield nothing for a doughnut either"
        );
    }

    #[test]
    fn a_doughnut_leaves_its_hole_empty() {
        let hole = 800.0;
        let commands = sector(CENTER, Twip(2_000), Twip(800), 0, FULL_TURN / 3);
        assert!(!commands.is_empty(), "a doughnut sector must paint");
        for (x, y) in flatten(&commands, 24) {
            let distance = (x - 5_000.0).hypot(y - 5_000.0);
            assert!(
                distance >= hole - 1.0,
                "({x}, {y}) is {distance} from the centre, inside the {hole}-twip hole"
            );
        }
        let pie = sector(CENTER, Twip(2_000), Twip::ZERO, 0, FULL_TURN / 3);
        assert!(
            flatten(&pie, 24)
                .iter()
                .any(|(x, y)| (x - 5_000.0).hypot(y - 5_000.0) < 1.0),
            "a pie wedge must reach the centre"
        );
    }

    #[test]
    fn a_full_turn_is_a_circle_with_no_radial_seam() {
        let commands = sector(CENTER, Twip(2_000), Twip::ZERO, 0, FULL_TURN);
        assert!(
            !commands
                .iter()
                .any(|command| matches!(command, PathCommand::LineTo { .. })),
            "a whole-circle pie has no slice boundary to draw: {commands:?}"
        );
        assert_eq!(commands.len(), 5, "a full turn is four quadrants");
    }

    #[test]
    fn a_full_turn_doughnut_keeps_its_hole_as_a_reversed_subpath() {
        let commands = sector(CENTER, Twip(2_000), Twip(800), 0, FULL_TURN);
        let moves = commands
            .iter()
            .filter(|command| matches!(command, PathCommand::MoveTo { .. }))
            .count();
        assert_eq!(moves, 2, "a whole ring is two subpaths: {commands:?}");
        let inner: Vec<_> = flatten(&commands[5..], 24);
        for (x, y) in &inner {
            let distance = (x - 5_000.0).hypot(y - 5_000.0);
            assert!(
                (distance - 800.0).abs() <= 2.0,
                "the inner subpath must trace the hole: ({x}, {y}) is {distance} out"
            );
        }
    }

    #[test]
    fn a_hole_as_large_as_the_circle_degenerates_rather_than_inverting() {
        let commands = sector(CENTER, Twip(2_000), Twip(5_000), 0, FULL_TURN / 4);
        assert!(!commands.is_empty(), "an over-large hole must still paint");
        for (x, y) in flatten(&commands, 8) {
            let distance = (x - 5_000.0).hypot(y - 5_000.0);
            assert!(
                distance <= 2_001.0,
                "nothing may escape the outer radius: ({x}, {y}) at {distance}"
            );
        }
    }

    #[test]
    fn a_sweep_wider_than_a_quadrant_is_split_into_equal_segments() {
        let commands = sector(CENTER, Twip(2_000), Twip::ZERO, 0, FULL_TURN / 3);
        let cubics: Vec<_> = commands
            .iter()
            .filter(|command| matches!(command, PathCommand::CubicTo { .. }))
            .collect();
        assert_eq!(cubics.len(), 2, "120 degrees is two segments of 60");
        let tolerance = 2_000.0 * MAX_RADIAL_ERROR_RATIO + 1.0;
        for (x, y) in flatten(&commands[..=2], 32) {
            let distance = (x - 5_000.0).hypot(y - 5_000.0);
            assert!(
                (distance - 2_000.0).abs() <= tolerance,
                "({x}, {y}) is {distance} from the centre, off the 2000-twip rim by more than {tolerance}"
            );
        }
    }

    #[test]
    fn a_degenerate_radius_paints_nothing() {
        assert!(sector(CENTER, Twip::ZERO, Twip::ZERO, 0, FULL_TURN / 4).is_empty());
        assert!(sector(CENTER, Twip(-5), Twip::ZERO, 0, FULL_TURN / 4).is_empty());
    }
}
