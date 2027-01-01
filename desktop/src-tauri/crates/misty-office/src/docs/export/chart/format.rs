// SPDX-License-Identifier: Apache-2.0

use std::io::Cursor;

use crate::docs::model::strip_xml_forbidden;
use crate::docs::model::v1::{ChartContainer, chart_child_rank};
use crate::docs::model::v1::{ChartFont, ChartGroupKind, ChartLine, Color, DashStyle};
use crate::docs::model::v1::{ErrorBarDirection, ErrorBarType, ErrorBars, ErrorValueType};
use crate::docs::model::v1::{Trendline, TrendlineKind};
use quick_xml::Writer;
use quick_xml::events::{BytesEnd, Event};

use super::{
    Carry, Drops, bool_val, raw, write_num_source, write_shape_properties, write_solid_fill,
    write_text_element, write_val,
};
use crate::docs::export::ExportError;
use crate::docs::export::semantic::{pkg, start};

pub(super) fn write_body_properties(
    w: &mut Writer<Cursor<Vec<u8>>>,
    vertical: bool,
) -> Result<(), ExportError> {
    let mut body = start("a:bodyPr");
    if vertical {
        body.push_attribute(("rot", "-5400000"));
        body.push_attribute(("vert", "horz"));
    }
    w.write_event(Event::Empty(body)).map_err(pkg)
}

pub(super) fn write_text_properties(
    w: &mut Writer<Cursor<Vec<u8>>>,
    carry: &Carry<'_>,
    font: Option<&ChartFont>,
    vertical: bool,
) -> Result<(), ExportError> {
    if let Some(fragment) = carry.shadow("txPr") {
        return raw(w, &fragment.xml);
    }
    let Some(font) = font.filter(|font| !font.is_empty()) else {
        return Ok(());
    };
    w.write_event(Event::Start(start("c:txPr"))).map_err(pkg)?;
    write_body_properties(w, vertical)?;
    w.write_event(Event::Empty(start("a:lstStyle")))
        .map_err(pkg)?;
    w.write_event(Event::Start(start("a:p"))).map_err(pkg)?;
    w.write_event(Event::Start(start("a:pPr"))).map_err(pkg)?;
    write_run_font(w, "a:defRPr", font)?;
    w.write_event(Event::End(BytesEnd::new("a:pPr")))
        .map_err(pkg)?;
    let mut end = start("a:endParaRPr");
    end.push_attribute(("lang", "en-US"));
    w.write_event(Event::Empty(end)).map_err(pkg)?;
    w.write_event(Event::End(BytesEnd::new("a:p")))
        .map_err(pkg)?;
    w.write_event(Event::End(BytesEnd::new("c:txPr")))
        .map_err(pkg)
}

pub(super) fn write_run_font(
    w: &mut Writer<Cursor<Vec<u8>>>,
    name: &str,
    font: &ChartFont,
) -> Result<(), ExportError> {
    let mut element = start(name);
    let size = font.size.map(|size| size.to_string());
    if let Some(size) = &size {
        element.push_attribute(("sz", size.as_str()));
    }
    if let Some(bold) = font.bold {
        element.push_attribute(("b", bool_val(bold)));
    }
    if let Some(italic) = font.italic {
        element.push_attribute(("i", bool_val(italic)));
    }
    let color = font
        .color
        .as_ref()
        .filter(|color| !matches!(color, Color::Auto));
    let typeface = font
        .typeface
        .as_deref()
        .map(strip_xml_forbidden)
        .filter(|face| !face.is_empty());
    if color.is_none() && typeface.is_none() {
        return w.write_event(Event::Empty(element)).map_err(pkg);
    }
    w.write_event(Event::Start(element)).map_err(pkg)?;
    if let Some(color) = color {
        write_solid_fill(w, color)?;
    }
    if let Some(typeface) = &typeface {
        let mut latin = start("a:latin");
        latin.push_attribute(("typeface", &**typeface));
        w.write_event(Event::Empty(latin)).map_err(pkg)?;
    }
    w.write_event(Event::End(BytesEnd::new(name))).map_err(pkg)
}

pub(super) type ElementWriter<T> =
    fn(&mut Writer<Cursor<Vec<u8>>>, &T, &mut Drops) -> Result<(), ExportError>;

pub(super) fn write_series_extras<T>(
    w: &mut Writer<Cursor<Vec<u8>>>,
    carry: &Carry<'_>,
    kind: ChartGroupKind,
    name: &'static str,
    items: &[T],
    dropped: &mut Drops,
    write: ElementWriter<T>,
) -> Result<(), ExportError> {
    if items.is_empty() {
        for fragment in carry.carried(name) {
            raw(w, &fragment.xml)?;
        }
        return Ok(());
    }
    dropped.fragments += carry.carried(name).count();
    if chart_child_rank(ChartContainer::Series(kind), name).is_none() {
        dropped.element(name);
        return Ok(());
    }
    let limit = if name == "errBars" {
        match kind {
            ChartGroupKind::Bar { .. } | ChartGroupKind::Line { .. } => 1,
            _ => 2,
        }
    } else {
        usize::MAX
    };
    for item in items.iter().take(limit) {
        write(w, item, dropped)?;
    }
    if items.len() > limit {
        dropped.element(name);
    }
    Ok(())
}

pub(super) fn write_trendline(
    w: &mut Writer<Cursor<Vec<u8>>>,
    trendline: &Trendline,
    dropped: &mut Drops,
) -> Result<(), ExportError> {
    w.write_event(Event::Start(start("c:trendline")))
        .map_err(pkg)?;
    let mut carry = Carry::new(
        ChartContainer::Trendline,
        &trendline.retained,
        &["spPr", "trendlineLbl"],
        &mut dropped.fragments,
    );
    carry.before(w, "name")?;
    if let Some(name) = &trendline.name {
        write_text_element(w, "c:name", name)?;
    }
    carry.before(w, "spPr")?;
    match carry.shadow("spPr") {
        Some(fragment) => raw(w, &fragment.xml)?,
        None => write_shape_properties(w, None, trendline.line.as_ref())?,
    }
    carry.before(w, "trendlineType")?;
    write_val(
        w,
        "c:trendlineType",
        match trendline.kind {
            TrendlineKind::Linear => "linear",
            TrendlineKind::Exponential => "exp",
            TrendlineKind::Logarithmic => "log",
            TrendlineKind::Polynomial => "poly",
            TrendlineKind::Power => "power",
            TrendlineKind::MovingAverage => "movingAvg",
        },
    )?;
    if let Some(order) = trendline.order {
        write_val(w, "c:order", &order.to_string())?;
    }
    if let Some(period) = trendline.period {
        write_val(w, "c:period", &period.to_string())?;
    }
    for (element, value) in [
        ("c:forward", &trendline.forward),
        ("c:backward", &trendline.backward),
        ("c:intercept", &trendline.intercept),
    ] {
        if let Some(value) = value {
            write_val(w, element, &strip_xml_forbidden(value))?;
        }
    }
    carry.before(w, "dispRSqr")?;
    write_val(w, "c:dispRSqr", bool_val(trendline.display_r_squared))?;
    write_val(w, "c:dispEq", bool_val(trendline.display_equation))?;
    carry.before(w, "trendlineLbl")?;
    if trendline.display_r_squared || trendline.display_equation {
        match carry.shadow("trendlineLbl") {
            Some(fragment) => raw(w, &fragment.xml)?,
            None => {
                w.write_event(Event::Start(start("c:trendlineLbl")))
                    .map_err(pkg)?;
                let mut format = start("c:numFmt");
                format.push_attribute(("formatCode", "General"));
                format.push_attribute(("sourceLinked", "0"));
                w.write_event(Event::Empty(format)).map_err(pkg)?;
                w.write_event(Event::End(BytesEnd::new("c:trendlineLbl")))
                    .map_err(pkg)?;
            }
        }
    }
    carry.rest(w)?;
    w.write_event(Event::End(BytesEnd::new("c:trendline")))
        .map_err(pkg)
}

pub(super) fn write_error_bars(
    w: &mut Writer<Cursor<Vec<u8>>>,
    bars: &ErrorBars,
    dropped: &mut Drops,
) -> Result<(), ExportError> {
    w.write_event(Event::Start(start("c:errBars")))
        .map_err(pkg)?;
    let mut carry = Carry::new(
        ChartContainer::ErrorBars,
        &bars.retained,
        &["spPr"],
        &mut dropped.fragments,
    );
    if let Some(direction) = bars.direction {
        write_val(
            w,
            "c:errDir",
            match direction {
                ErrorBarDirection::X => "x",
                ErrorBarDirection::Y => "y",
            },
        )?;
    }
    write_val(
        w,
        "c:errBarType",
        match bars.bar_type {
            ErrorBarType::Both => "both",
            ErrorBarType::Minus => "minus",
            ErrorBarType::Plus => "plus",
        },
    )?;
    write_val(
        w,
        "c:errValType",
        match bars.value_type {
            ErrorValueType::Custom => "cust",
            ErrorValueType::FixedValue => "fixedVal",
            ErrorValueType::Percentage => "percentage",
            ErrorValueType::StandardDeviation => "stdDev",
            ErrorValueType::StandardError => "stdErr",
        },
    )?;
    write_val(w, "c:noEndCap", bool_val(bars.no_end_cap))?;
    carry.before(w, "plus")?;
    if let Some(plus) = &bars.plus {
        write_num_source(w, "c:plus", plus)?;
    }
    carry.before(w, "minus")?;
    if let Some(minus) = &bars.minus {
        write_num_source(w, "c:minus", minus)?;
    }
    carry.before(w, "val")?;
    if let Some(value) = &bars.value {
        write_val(w, "c:val", &strip_xml_forbidden(value))?;
    }
    carry.before(w, "spPr")?;
    match carry.shadow("spPr") {
        Some(fragment) => raw(w, &fragment.xml)?,
        None => write_shape_properties(w, None, bars.line.as_ref())?,
    }
    carry.rest(w)?;
    w.write_event(Event::End(BytesEnd::new("c:errBars")))
        .map_err(pkg)
}

pub(super) fn write_line(
    w: &mut Writer<Cursor<Vec<u8>>>,
    line: &ChartLine,
) -> Result<(), ExportError> {
    let mut element = start("a:ln");
    let width = line.width_emu.map(|emu| emu.to_string());
    if let Some(width) = &width {
        element.push_attribute(("w", width.as_str()));
    }
    let color = line
        .color
        .as_ref()
        .filter(|color| !line.no_fill && !matches!(color, Color::Auto));
    if !line.no_fill && color.is_none() && line.dash.is_none() {
        return w.write_event(Event::Empty(element)).map_err(pkg);
    }
    w.write_event(Event::Start(element)).map_err(pkg)?;
    if line.no_fill {
        w.write_event(Event::Empty(start("a:noFill")))
            .map_err(pkg)?;
    } else if let Some(color) = color {
        write_solid_fill(w, color)?;
    }
    if let Some(dash) = line.dash {
        write_val(w, "a:prstDash", dash_token(dash))?;
    }
    w.write_event(Event::End(BytesEnd::new("a:ln")))
        .map_err(pkg)
}

const fn dash_token(dash: DashStyle) -> &'static str {
    match dash {
        DashStyle::Solid => "solid",
        DashStyle::Dot => "dot",
        DashStyle::Dash => "dash",
        DashStyle::LargeDash => "lgDash",
        DashStyle::DashDot => "dashDot",
        DashStyle::LargeDashDot => "lgDashDot",
        DashStyle::LargeDashDotDot => "lgDashDotDot",
        DashStyle::SystemDash => "sysDash",
        DashStyle::SystemDot => "sysDot",
        DashStyle::SystemDashDot => "sysDashDot",
        DashStyle::SystemDashDotDot => "sysDashDotDot",
    }
}
