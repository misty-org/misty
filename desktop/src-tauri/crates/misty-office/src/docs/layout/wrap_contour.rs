// SPDX-License-Identifier: Apache-2.0

use crate::docs::model::v1::{DrawingAnchor, PointEmu, WrapMode};

use crate::docs::layout::text::InlineFloatSide;
use crate::docs::layout::units::{Rect, Twip};
use crate::docs::layout::wrap_side::{WrapSides, band_exclusion};

pub(crate) const WORD_POLYGON_SPAN: f64 = 21_600.0;

pub(crate) const MAX_CONTOUR_POINTS: usize = 1_024;

pub(crate) const GRID_BANDS: i64 = 32;

pub(crate) const MIN_BAND_HEIGHT: i64 = 20;

pub(crate) const MAX_CONTOUR_BANDS: usize = 64;

const MAX_POLYGON_COORDINATE: i64 = 100 * 21_600;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct ContourBand {
    pub(crate) top: Twip,
    pub(crate) bottom: Twip,
    pub(crate) start: Twip,
    pub(crate) end: Twip,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct BandExclusion {
    pub(crate) side: InlineFloatSide,
    pub(crate) width: Twip,
    pub(crate) top: Twip,
    pub(crate) bottom: Twip,
}

pub(crate) fn anchor_contour(anchor: &DrawingAnchor, object: Rect) -> Option<Vec<ContourBand>> {
    if !matches!(anchor.wrap, WrapMode::Tight | WrapMode::Through) {
        return None;
    }
    contour_bands(anchor.wrap_polygon.as_deref()?, object)
}

pub(crate) fn contour_bands(polygon: &[PointEmu], object: Rect) -> Option<Vec<ContourBand>> {
    if polygon.len() < 3
        || polygon.len() > MAX_CONTOUR_POINTS
        || object.size.width.raw() <= 0
        || object.size.height.raw() <= 0
    {
        return None;
    }
    let map = |value: i64, origin: Twip, size: Twip| -> i64 {
        let value = value.clamp(-MAX_POLYGON_COORDINATE, MAX_POLYGON_COORDINATE);
        i64::from(origin.raw())
            + (value as f64 * f64::from(size.raw()) / WORD_POLYGON_SPAN).round() as i64
    };
    let points: Vec<(i64, i64)> = polygon
        .iter()
        .map(|point| {
            (
                map(point.x_emu, object.origin.x, object.size.width),
                map(point.y_emu, object.origin.y, object.size.height),
            )
        })
        .collect();

    let mut cuts: Vec<i64> = points.iter().map(|&(_, y)| y).collect();
    cuts.sort_unstable();
    cuts.dedup();
    let (Some(&top), Some(&bottom)) = (cuts.first(), cuts.last()) else {
        return None;
    };
    if bottom <= top {
        return None;
    }
    let step = ((bottom - top) / GRID_BANDS).max(MIN_BAND_HEIGHT);
    cuts.extend(
        (1..GRID_BANDS)
            .map(|k| top + k * step)
            .take_while(|&y| y < bottom),
    );
    cuts.sort_unstable();
    cuts.dedup();
    if cuts.len() - 1 > MAX_CONTOUR_BANDS {
        let last = cuts.len() - 1;
        cuts = (0..=MAX_CONTOUR_BANDS)
            .map(|band| cuts[band * last / MAX_CONTOUR_BANDS])
            .collect();
    }

    let mut extents: Vec<Option<(i64, i64)>> = vec![None; cuts.len() - 1];
    let widen = |slot: &mut Option<(i64, i64)>, x: i64| {
        *slot = Some(match *slot {
            Some((start, end)) => (start.min(x), end.max(x)),
            None => (x, x),
        });
    };
    for (index, &(x0, y0)) in points.iter().enumerate() {
        let (x1, y1) = points[(index + 1) % points.len()];
        if y0 == y1 {
            continue;
        }
        let (low, high) = (y0.min(y1), y0.max(y1));
        let first = cuts.partition_point(|&cut| cut <= low).saturating_sub(1);
        let last = cuts.partition_point(|&cut| cut < high).min(extents.len());
        let x_at = |y: i64| -> i64 {
            let t = (y - y0) as f64 / (y1 - y0) as f64;
            x0 + ((x1 - x0) as f64 * t).round() as i64
        };
        for (band, extent) in extents.iter_mut().enumerate().take(last).skip(first) {
            let clip_top = low.max(cuts[band]);
            let clip_bottom = high.min(cuts[band + 1]);
            widen(extent, x_at(clip_top));
            widen(extent, x_at(clip_bottom));
        }
    }

    let twip = |value: i64| Twip(value.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32);
    let mut bands: Vec<ContourBand> = Vec::with_capacity(extents.len());
    for (band, extent) in extents.into_iter().enumerate() {
        let Some((start, end)) = extent else {
            continue;
        };
        let next = ContourBand {
            top: twip(cuts[band]),
            bottom: twip(cuts[band + 1]),
            start: twip(start),
            end: twip(end),
        };
        match bands.last_mut() {
            Some(previous)
                if previous.bottom == next.top
                    && previous.start == next.start
                    && previous.end == next.end =>
            {
                previous.bottom = next.bottom;
            }
            _ => bands.push(next),
        }
    }
    (!bands.is_empty()).then_some(bands)
}

fn contour_hull(bands: &[ContourBand], dist_start: Twip, dist_end: Twip) -> (Twip, Twip) {
    let start = bands
        .iter()
        .map(|band| band.start)
        .min()
        .unwrap_or(Twip::ZERO);
    let end = bands
        .iter()
        .map(|band| band.end)
        .max()
        .unwrap_or(Twip::ZERO);
    (start - dist_start, end + dist_end)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn contour_exclusions(
    bands: &[ContourBand],
    dist_start: Twip,
    dist_end: Twip,
    measure_start: Twip,
    measure_end: Twip,
    sides: WrapSides,
    origin_y: Twip,
) -> Vec<BandExclusion> {
    let (hull_start, hull_end) = contour_hull(bands, dist_start, dist_end);
    let Some(resolved) = band_exclusion(hull_start, hull_end, measure_start, measure_end, sides)
    else {
        return Vec::new();
    };
    let measure_width = measure_end.raw() - measure_start.raw();
    let mut out = Vec::with_capacity(bands.len());
    for band in bands {
        let bottom = band.bottom - origin_y;
        if bottom.raw() <= 0 {
            continue;
        }
        let raw_width = match resolved.side {
            InlineFloatSide::Left => (band.end + dist_end).raw() - measure_start.raw(),
            InlineFloatSide::Right => measure_end.raw() - (band.start - dist_start).raw(),
        };
        if raw_width <= 0 {
            continue;
        }
        out.push(BandExclusion {
            side: resolved.side,
            width: Twip(raw_width.clamp(1, (measure_width - 1).max(1))),
            top: (band.top - origin_y).max(Twip::ZERO),
            bottom,
        });
    }
    out
}

pub(crate) fn contour_span(bands: &[ContourBand]) -> Option<(Twip, Twip)> {
    Some((bands.first()?.top, bands.last()?.bottom))
}

#[cfg(test)]
mod tests {
    use super::{
        BandExclusion, ContourBand, MAX_CONTOUR_BANDS, MAX_CONTOUR_POINTS, contour_bands,
        contour_exclusions,
    };
    use crate::docs::layout::text::InlineFloatSide;
    use crate::docs::layout::units::{Point, Rect, Size, Twip};
    use crate::docs::layout::wrap_side::WrapSides;
    use crate::docs::model::v1::PointEmu;

    fn polygon(points: &[(i64, i64)]) -> Vec<PointEmu> {
        points
            .iter()
            .map(|&(x_emu, y_emu)| PointEmu { x_emu, y_emu })
            .collect()
    }

    fn object() -> Rect {
        Rect::new(
            Point::new(Twip(0), Twip(0)),
            Size::new(Twip(2_160), Twip(2_160)),
        )
    }

    fn band(top: i32, bottom: i32, start: i32, end: i32) -> ContourBand {
        ContourBand {
            top: Twip(top),
            bottom: Twip(bottom),
            start: Twip(start),
            end: Twip(end),
        }
    }

    #[test]
    fn a_full_box_contour_in_words_space_is_the_objects_own_box() {
        let full = polygon(&[(0, 0), (0, 21_600), (21_600, 21_600), (21_600, 0), (0, 0)]);
        assert_eq!(
            contour_bands(&full, object()),
            Some(vec![band(0, 2_160, 0, 2_160)])
        );
        let wide = Rect::new(
            Point::new(Twip(100), Twip(50)),
            Size::new(Twip(4_000), Twip(1_000)),
        );
        assert_eq!(
            contour_bands(&full, wide),
            Some(vec![band(50, 1_050, 100, 4_100)])
        );
    }

    fn cross_section(points: &[(i64, i64)], y: f64) -> Option<(f64, f64)> {
        let scale = 2_160.0 / 21_600.0;
        let mut extent: Option<(f64, f64)> = None;
        for (index, &(x0, y0)) in points.iter().enumerate() {
            let (x1, y1) = points[(index + 1) % points.len()];
            let (x0, y0, x1, y1) = (
                (x0 as f64 * scale).round(),
                (y0 as f64 * scale).round(),
                (x1 as f64 * scale).round(),
                (y1 as f64 * scale).round(),
            );
            if y0 == y1 || y < y0.min(y1) || y > y0.max(y1) {
                continue;
            }
            let x = x0 + (x1 - x0) * (y - y0) / (y1 - y0);
            extent = Some(extent.map_or((x, x), |(a, b)| (a.min(x), b.max(x))));
        }
        extent
    }

    fn assert_bands_are_exact(points: &[(i64, i64)], bands: &[ContourBand]) {
        for band in bands {
            let (top, bottom) = (f64::from(band.top.raw()), f64::from(band.bottom.raw()));
            let mut widest: Option<(f64, f64)> = None;
            for step in 0..=16 {
                let y = top + (bottom - top) * f64::from(step) / 16.0;
                let Some((a, b)) = cross_section(points, y) else {
                    continue;
                };
                assert!(
                    f64::from(band.start.raw()) <= a + 1.0 && f64::from(band.end.raw()) >= b - 1.0,
                    "{band:?} misses {a}..{b} at y={y}"
                );
                widest = Some(widest.map_or((a, b), |(lo, hi)| (lo.min(a), hi.max(b))));
            }
            let (lo, hi) = widest.expect("a band lies inside the contour");
            assert!(
                f64::from(band.start.raw()) >= lo - 1.0 && f64::from(band.end.raw()) <= hi + 1.0,
                "{band:?} reaches past {lo}..{hi}"
            );
        }
    }

    #[test]
    fn a_sloped_contour_narrows_the_bands_near_its_tip_and_each_extent_is_exact() {
        let points = [(10_800, 0), (21_600, 10_800), (10_800, 21_600), (0, 10_800)];
        let bands = contour_bands(&polygon(&points), object()).expect("bounds something");
        assert!(bands.len() > 2, "{bands:?}");
        let tip = bands[0];
        assert_eq!(tip.top, Twip(0));
        assert!(
            tip.start.raw() > 900 && tip.end.raw() < 1_260,
            "the tip band is {tip:?}"
        );
        let widths: Vec<i32> = bands
            .iter()
            .map(|band| (band.end - band.start).raw())
            .collect();
        let waist = widths
            .iter()
            .position(|&width| width == 2_160)
            .expect("full width at the waist");
        assert!(
            widths[..=waist].windows(2).all(|pair| pair[0] <= pair[1]),
            "{widths:?}"
        );
        assert!(
            widths[waist..].windows(2).all(|pair| pair[0] >= pair[1]),
            "{widths:?}"
        );
        assert_bands_are_exact(&points, &bands);
    }

    #[test]
    fn a_stepped_contour_keeps_each_steps_own_extent() {
        let ell = polygon(&[
            (0, 0),
            (21_600, 0),
            (21_600, 7_200),
            (7_200, 7_200),
            (7_200, 21_600),
            (0, 21_600),
        ]);
        assert_eq!(
            contour_bands(&ell, object()),
            Some(vec![band(0, 720, 0, 2_160), band(720, 2_160, 0, 720)])
        );
    }

    #[test]
    fn a_degenerate_or_unbounded_contour_falls_back_to_the_box() {
        assert_eq!(
            contour_bands(&polygon(&[(0, 0), (21_600, 0)]), object()),
            None
        );
        assert_eq!(
            contour_bands(&polygon(&[(0, 5), (10, 5), (20, 5)]), object()),
            None
        );
        let empty = Rect::new(Point::new(Twip(0), Twip(0)), Size::new(Twip(0), Twip(100)));
        let full = polygon(&[(0, 0), (0, 21_600), (21_600, 21_600)]);
        assert_eq!(contour_bands(&full, empty), None);
        let too_many: Vec<(i64, i64)> = (0..=MAX_CONTOUR_POINTS as i64).map(|i| (i, i)).collect();
        assert_eq!(contour_bands(&polygon(&too_many), object()), None);
    }

    #[test]
    fn a_dense_contour_is_cut_into_a_bounded_number_of_bands_that_still_cover_it() {
        let points: Vec<(i64, i64)> = (0..200)
            .map(|step| {
                let angle = f64::from(step) * std::f64::consts::TAU / 200.0;
                (
                    (10_800.0 + 10_800.0 * angle.cos()).round() as i64,
                    (10_800.0 + 10_800.0 * angle.sin()).round() as i64,
                )
            })
            .collect();
        let bands = contour_bands(&polygon(&points), object()).expect("bounds something");
        assert!(bands.len() <= MAX_CONTOUR_BANDS, "{} bands", bands.len());
        assert_eq!(bands.first().unwrap().top, Twip(0));
        assert_eq!(bands.last().unwrap().bottom, Twip(2_160));
        for pair in bands.windows(2) {
            assert_eq!(pair[0].bottom, pair[1].top);
        }
        assert_bands_are_exact(&points, &bands);
    }

    #[test]
    fn each_band_excludes_from_the_one_resolved_side_to_its_own_far_edge() {
        let bands = [band(0, 720, 0, 2_000), band(720, 1_440, 0, 500)];
        let excluded = contour_exclusions(
            &bands,
            Twip(0),
            Twip(100),
            Twip(0),
            Twip(9_000),
            WrapSides::BothSides,
            Twip(0),
        );
        assert_eq!(
            excluded,
            vec![
                BandExclusion {
                    side: InlineFloatSide::Left,
                    width: Twip(2_100),
                    top: Twip(0),
                    bottom: Twip(720),
                },
                BandExclusion {
                    side: InlineFloatSide::Left,
                    width: Twip(600),
                    top: Twip(720),
                    bottom: Twip(1_440),
                },
            ]
        );
    }

    #[test]
    fn bands_are_measured_from_the_paragraphs_top_and_spent_ones_drop_out() {
        let bands = [band(0, 720, 7_000, 9_000), band(720, 1_440, 8_500, 9_000)];
        let excluded = contour_exclusions(
            &bands,
            Twip(0),
            Twip(0),
            Twip(0),
            Twip(9_000),
            WrapSides::BothSides,
            Twip(1_000),
        );
        assert_eq!(
            excluded,
            vec![BandExclusion {
                side: InlineFloatSide::Right,
                width: Twip(500),
                top: Twip(0),
                bottom: Twip(440),
            }]
        );
    }
}
