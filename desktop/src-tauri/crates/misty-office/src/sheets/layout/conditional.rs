use std::collections::HashMap;

use crate::sheets::model::{CellRef, CellValue, CfRule, ConditionalFormat, Sheet, Workbook};

#[derive(Debug, Clone, Default)]
pub struct RangeStats {
    min: f64,
    max: f64,
    mean: f64,
    cutoff: f64,
    counts: HashMap<String, u32>,
}

impl RangeStats {
    #[must_use]
    pub fn matches(&self, rule: &CfRule, value: &CellValue, text: &str) -> bool {
        match rule {
            CfRule::Top10 { bottom, .. } => {
                let CellValue::Number(n) = value else {
                    return false;
                };
                if *bottom {
                    *n <= self.cutoff
                } else {
                    *n >= self.cutoff
                }
            }
            CfRule::AboveAverage { below, equal } => {
                let CellValue::Number(n) = value else {
                    return false;
                };
                let d = n - self.mean;
                if d.abs() < 1e-9 {
                    return *equal;
                }
                if *below { d < 0.0 } else { d > 0.0 }
            }
            CfRule::DuplicateValues { unique } => {
                if text.is_empty() {
                    return false;
                }
                let n = self.counts.get(text).copied().unwrap_or(0);
                if *unique { n == 1 } else { n > 1 }
            }
            _ => false,
        }
    }
}

#[must_use]
pub fn range_stats(wb: &Workbook, sheet: &Sheet, cf: &ConditionalFormat) -> RangeStats {
    let mut stats = RangeStats {
        min: f64::INFINITY,
        max: f64::NEG_INFINITY,
        ..Default::default()
    };
    if !cf.rule.needs_range_stats() {
        return stats;
    }
    let wants_counts = matches!(cf.rule, CfRule::DuplicateValues { .. });
    let mut values: Vec<f64> = Vec::new();
    for r in cf.range.start.row..=cf.range.end.row {
        for c in cf.range.start.col..=cf.range.end.col {
            let Some(cell) = sheet.cells.get(CellRef::new(r, c)) else {
                continue;
            };
            if let CellValue::Number(n) = cell.value
                && n.is_finite()
            {
                stats.min = stats.min.min(n);
                stats.max = stats.max.max(n);
                values.push(n);
            }
            if wants_counts {
                let key = crate::sheets::layout::display_text(wb, cell);
                if !key.is_empty() {
                    *stats.counts.entry(key).or_insert(0) += 1;
                }
            }
        }
    }
    if !values.is_empty() {
        stats.mean = values.iter().sum::<f64>() / values.len() as f64;
    }
    if let CfRule::Top10 {
        rank,
        bottom,
        percent,
    } = &cf.rule
        && !values.is_empty()
    {
        values.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let n = values.len();
        let take = if *percent {
            (((*rank as f64 / 100.0) * n as f64).floor() as usize).clamp(1, n)
        } else {
            (*rank as usize).clamp(1, n)
        };
        stats.cutoff = if *bottom {
            values[take - 1]
        } else {
            values[n - take]
        };
    }
    stats
}

#[must_use]
pub fn scale_color(colors: &[String], t: f64) -> String {
    let parse = |hex: &str| -> (f64, f64, f64) {
        let v = u32::from_str_radix(hex, 16).unwrap_or(0);
        (
            f64::from((v >> 16) & 0xff),
            f64::from((v >> 8) & 0xff),
            f64::from(v & 0xff),
        )
    };
    if colors.is_empty() {
        return String::new();
    }
    let t = t.clamp(0.0, 1.0);
    let (a, b, local) = if colors.len() >= 3 {
        if t < 0.5 {
            (&colors[0], &colors[1], t * 2.0)
        } else {
            (&colors[1], &colors[2], (t - 0.5) * 2.0)
        }
    } else {
        (&colors[0], &colors[colors.len() - 1], t)
    };
    let (ar, ag, ab) = parse(a);
    let (br, bg, bb) = parse(b);
    let mix = |x: f64, y: f64| (x + (y - x) * local).round() as u32;
    format!("{:02X}{:02X}{:02X}", mix(ar, br), mix(ag, bg), mix(ab, bb))
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct CellEffect {
    pub fill: Option<String>,
    pub font_color: Option<String>,
    pub bold: bool,
    pub data_bar: Option<(f64, String)>,
}

impl CellEffect {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.fill.is_none() && self.font_color.is_none() && !self.bold && self.data_bar.is_none()
    }
}

pub trait CfExpressions {
    fn matches(&self, rule: usize, row: u32, col: u32) -> bool;
}

#[derive(Debug, Clone, Copy, Default)]
pub struct NoExpressions;

#[must_use]
pub fn priority_order(sheet: &Sheet) -> Vec<usize> {
    let mut order: Vec<usize> = (0..sheet.conditional_formats.len()).collect();
    order.sort_by_key(|&i| {
        let p = sheet.conditional_formats[i].priority;
        (if p == 0 { u32::MAX } else { p }, i)
    });
    order
}

#[allow(clippy::too_many_arguments)]
#[must_use]
pub fn effect_for(
    sheet: &Sheet,
    stats: &[RangeStats],
    order: &[usize],
    row: u32,
    col: u32,
    value: &CellValue,
    text: &str,
    exprs: &dyn CfExpressions,
) -> CellEffect {
    let mut effect = CellEffect::default();
    for &i in order {
        let Some(cf) = sheet.conditional_formats.get(i) else {
            continue;
        };
        if !cf.covers(row, col) {
            continue;
        }
        if cf.rule.has_own_presentation() {
            let CellValue::Number(n) = *value else {
                continue;
            };
            let (lo, hi) = (stats[i].min, stats[i].max);
            let t = if hi > lo { (n - lo) / (hi - lo) } else { 1.0 };
            match &cf.rule {
                CfRule::ColorScale(colors) => {
                    effect.fill.get_or_insert_with(|| scale_color(colors, t));
                }
                CfRule::DataBar(color) => {
                    effect
                        .data_bar
                        .get_or_insert((bar_length(t), color.clone()));
                }
                _ => {}
            }
            continue;
        }
        let hit = if cf.rule.formula().is_some() {
            exprs.matches(i, row, col)
        } else if cf.rule.needs_range_stats() {
            stats[i].matches(&cf.rule, value, text)
        } else {
            match value {
                CellValue::Number(n) => cf.rule.matches_number(*n),
                _ => cf.rule.matches_text(text),
            }
        };
        if !hit {
            continue;
        }
        if !cf.fill.is_empty() {
            effect.fill.get_or_insert_with(|| cf.fill.clone());
        }
        if let Some(fc) = &cf.font_color {
            effect.font_color.get_or_insert_with(|| fc.clone());
        }
        effect.bold |= cf.bold;
        if cf.stop_if_true {
            break;
        }
    }
    effect
}

const BAR_MIN_LENGTH: f64 = 0.10;
const BAR_MAX_LENGTH: f64 = 0.90;

fn bar_length(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    BAR_MIN_LENGTH + t * (BAR_MAX_LENGTH - BAR_MIN_LENGTH)
}

impl CfExpressions for NoExpressions {
    fn matches(&self, _rule: usize, _row: u32, _col: u32) -> bool {
        false
    }
}
