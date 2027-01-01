use crate::slides::model::properties::{Lexical, trim_xml};

#[rustfmt::skip]
#[allow(clippy::all)]
pub mod c;
#[rustfmt::skip]
#[allow(clippy::all)]
pub mod c14;
#[rustfmt::skip]
#[allow(clippy::all)]
pub mod c15;
#[rustfmt::skip]
#[allow(clippy::all)]
pub mod c16;
#[rustfmt::skip]
#[allow(clippy::all)]
pub mod c16r3;
#[rustfmt::skip]
#[allow(clippy::all)]
pub mod cdr;
#[rustfmt::skip]
#[allow(clippy::all)]
pub mod cdr14;
#[rustfmt::skip]
#[allow(clippy::all)]
pub mod cs;
#[rustfmt::skip]
#[allow(clippy::all)]
pub mod cx;
#[rustfmt::skip]
#[allow(clippy::all)]
mod ext;

pub use ext::ExtItem;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Retained {
    pub uri: Option<String>,
    pub local: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Open<T> {
    Known(T),
    Other(String),
}

impl<T: Lexical> Lexical for Open<T> {
    fn parse_lexical(s: &str) -> Option<Self> {
        Some(match T::parse_lexical(s) {
            Some(value) => Self::Known(value),
            None => Self::Other(s.to_owned()),
        })
    }
    fn to_lexical(&self) -> String {
        match self {
            Self::Known(value) => value.to_lexical(),
            Self::Other(text) => text.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenList<T>(pub Vec<Open<T>>);

impl<T: Lexical> Lexical for OpenList<T> {
    fn parse_lexical(s: &str) -> Option<Self> {
        let items = trim_xml(s).split([' ', '\t', '\r', '\n']);
        Some(Self(
            items
                .filter(|item| !item.is_empty())
                .filter_map(Open::parse_lexical)
                .collect(),
        ))
    }
    fn to_lexical(&self) -> String {
        let items: Vec<String> = self.0.iter().map(Lexical::to_lexical).collect();
        items.join(" ")
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AxisId {
    pub val: Option<i64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AlternateStyle {
    pub requires: Option<String>,
    pub choice: Option<Box<c14::Style>>,
    pub fallback: Option<Box<c::Style>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AlternateContentPart {
    pub requires: Option<String>,
    pub choice: Option<Box<cdr14::ContentPart>>,
    pub fallback: Vec<Retained>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChartPart {
    Chart(Box<c::ChartSpace>),
    ChartEx(Box<cx::ChartSpace>),
    UserShapes(Box<cdr::Drawing>),
    Style(Box<cs::ChartStyle>),
    Colors(Box<cs::ColorStyle>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChartReference {
    pub extended: bool,
    pub rel_id: Option<String>,
}

impl c::ChartSpace {
    pub fn charts(&self) -> &[c::PlotAreaCharts] {
        self.chart
            .as_ref()
            .and_then(|c| c.plot_area.as_ref())
            .map_or(&[], |p| &p.charts)
    }
}

impl c::PlotAreaCharts {
    pub fn axis_ids(&self) -> &[AxisId] {
        match self {
            Self::AreaChart(x) => &x.ax_id,
            Self::Area3DChart(x) => &x.ax_id,
            Self::LineChart(x) => &x.ax_id,
            Self::Line3DChart(x) => &x.ax_id,
            Self::StockChart(x) => &x.ax_id,
            Self::RadarChart(x) => &x.ax_id,
            Self::ScatterChart(x) => &x.ax_id,
            Self::BarChart(x) => &x.ax_id,
            Self::Bar3DChart(x) => &x.ax_id,
            Self::SurfaceChart(x) => &x.ax_id,
            Self::Surface3DChart(x) => &x.ax_id,
            Self::BubbleChart(x) => &x.ax_id,
            Self::PieChart(_)
            | Self::Pie3DChart(_)
            | Self::DoughnutChart(_)
            | Self::OfPieChart(_) => &[],
        }
    }
}

impl c::PlotAreaAxes {
    pub fn ids(&self) -> (Option<&AxisId>, Option<&AxisId>) {
        match self {
            Self::ValAx(x) => (x.ax_id.as_ref(), x.cross_ax.as_ref()),
            Self::CatAx(x) => (x.ax_id.as_ref(), x.cross_ax.as_ref()),
            Self::DateAx(x) => (x.ax_id.as_ref(), x.cross_ax.as_ref()),
            Self::SerAx(x) => (x.ax_id.as_ref(), x.cross_ax.as_ref()),
        }
    }
}
