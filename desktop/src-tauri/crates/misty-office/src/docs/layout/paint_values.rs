use crate::docs::model::v1::{
    BorderEdge, Chart, Color, Document, GroupShape, GroupTextBox, HighlightColor, Indentation,
    NoteId, NoteKind, ParagraphProperties, Shading, Table, TableBorders, TableCell,
    TableCellProperties, TableProperties,
};

use crate::docs::layout::block::{CellContentMargins, ResolvedEdge};
use crate::docs::layout::cascade::{StyleCascade, TableStyleLayer};
use crate::docs::layout::chart::ChartLabel;
use crate::docs::layout::flow::{self, ResolvedPalette};
use crate::docs::layout::page::AnchorContent;
use crate::docs::layout::text::{ChartPrimitive, Decoration, FontId, GlyphRun};
use crate::docs::layout::units::{Point, Rect, Size, Twip};

#[derive(Clone, Copy, Debug)]
pub struct PaintPalette {
    palette: Option<ResolvedPalette>,
}

impl PaintPalette {
    #[must_use]
    pub fn new(document: &Document) -> Self {
        Self {
            palette: document
                .definitions()
                .color_scheme
                .as_ref()
                .map(flow::resolve_palette),
        }
    }

    #[must_use]
    pub fn run_color(&self, color: Option<Color>) -> [u8; 4] {
        flow::run_color(color, self.palette.as_ref())
    }

    #[must_use]
    pub fn shading(&self, shading: &Shading) -> Option<[u8; 4]> {
        if shading.fill_none {
            return None;
        }
        flow::shading_rgba(shading, self.palette.as_ref())
    }

    #[must_use]
    pub fn highlight(&self, highlight: HighlightColor) -> Option<[u8; 4]> {
        flow::highlight_rgba(highlight)
    }

    #[must_use]
    pub fn edge(&self, candidates: &[Option<&BorderEdge>]) -> Option<ResolvedEdge> {
        flow::resolve_edge(candidates, self.palette.as_ref())
    }

    #[must_use]
    pub fn cell_fill(
        &self,
        table: &Table,
        cell: &TableCell,
        layer: &TableStyleLayer,
    ) -> Option<[u8; 4]> {
        flow::cell_shading_rgba(table, cell, layer, self.palette.as_ref())
    }
}

#[must_use]
pub fn table_cell_layers(table: &Table, cascade: &StyleCascade<'_>) -> Vec<Vec<TableStyleLayer>> {
    flow::resolve_table_style_layers(table, cascade)
}

#[must_use]
pub fn table_cell_borders(
    table: &Table,
    layers: &[Vec<TableStyleLayer>],
) -> Vec<Vec<TableBorders>> {
    flow::resolve_table_border_candidates(table, layers)
}

#[must_use]
pub fn cell_margins(
    cell: &TableCellProperties,
    layer: &TableStyleLayer,
    table: &TableProperties,
) -> CellContentMargins {
    flow::cell_content_margins(cell, layer, table)
}

#[must_use]
pub fn resolved_table_properties(table: &Table, cascade: &StyleCascade<'_>) -> TableProperties {
    cascade.resolve_table_properties(&table.properties)
}

#[must_use]
pub fn list_indent(level: Indentation, paragraph: Option<Indentation>) -> Indentation {
    flow::merge_indent_over(level, paragraph)
}

#[must_use]
pub fn marker_glyphs(text: &str, family: Option<&str>) -> (String, bool) {
    flow::map_marker_glyphs(text, family)
}

#[must_use]
pub fn auto_paragraph_space_twips(paragraph: &ParagraphProperties) -> i32 {
    flow::auto_paragraph_space(paragraph).raw()
}

#[must_use]
pub fn note_labels(document: &Document) -> NoteLabels {
    NoteLabels(crate::docs::layout::note_numbering::resolve_note_labels(
        document, None,
    ))
}

#[derive(Clone, Debug, Default)]
pub struct NoteLabels(crate::docs::layout::note_numbering::NoteLabels);

impl NoteLabels {
    #[must_use]
    pub fn label(&self, kind: NoteKind, note: NoteId) -> Option<&str> {
        self.0.label(kind, note)
    }
}

#[must_use]
pub fn shape_content(document: &Document, shape: &GroupShape, rect: Rect) -> AnchorContent {
    let (fill, stroke) =
        crate::docs::layout::anchor::themed_appearance(shape, document.definitions());
    crate::docs::layout::anchor::geometry_content(
        crate::docs::layout::anchor::GeometryRef::of_shape(shape),
        rect,
        fill.as_ref(),
        stroke,
    )
}

#[must_use]
pub fn text_box_frame(text_box: &GroupTextBox, rect: Rect) -> AnchorContent {
    crate::docs::layout::anchor::geometry_content(
        crate::docs::layout::anchor::GeometryRef::of_text_box(text_box, text_box.extent),
        rect,
        text_box.fill.as_ref(),
        text_box.border,
    )
}

#[derive(Clone, Debug)]
pub struct ChartDrawing {
    pub primitives: Vec<ChartPrimitive>,
    pub labels: Vec<ChartDrawingLabel>,
}

#[derive(Clone, Debug)]
pub struct ChartDrawingLabel {
    pub text: String,
    pub style: crate::docs::layout::chart::ChartTextStyle,
}

#[must_use]
pub fn chart_drawing(document: &Document, chart: &Chart, size: Size) -> ChartDrawing {
    let palette = document
        .definitions()
        .color_scheme
        .as_ref()
        .map(flow::resolve_palette);
    let chart_palette = palette.as_ref().or(Some(&flow::OFFICE_PALETTE));
    let style = flow::chart_style(chart_palette);
    let colors = |color: Color| flow::run_color(Some(color), chart_palette);
    let mut labels: Vec<ChartDrawingLabel> = Vec::new();
    let primitives = {
        let mut shape = |text: &str,
                         text_style: &crate::docs::layout::chart::ChartTextStyle|
         -> Option<ChartLabel> {
            let index = u32::try_from(labels.len()).ok()?;
            labels.push(ChartDrawingLabel {
                text: text.to_owned(),
                style: text_style.clone(),
            });
            let label_size = Twip(
                i32::try_from(text_style.size / 5)
                    .unwrap_or(i32::MAX)
                    .max(1),
            );
            let advance = label_size.raw() * LABEL_ADVANCE_PER_MILLE / 1000;
            let width = Twip(advance.saturating_mul(text.chars().count() as i32));
            let ascent = Twip(label_size.raw() * 4 / 5);
            let descent = Twip(label_size.raw() / 5);
            Some(ChartLabel {
                runs: vec![GlyphRun {
                    font: FontId(index),
                    size: label_size,
                    ascent,
                    descent,
                    character_scale_percent: 100,
                    color: text_style.color,
                    origin: Point::new(Twip::ZERO, Twip::ZERO),
                    bidi_level: 0,
                    decoration: Decoration::default(),
                    highlight: None,
                    shading: None,
                    glyphs: Vec::new(),
                    is_marker: false,
                    node: None,
                    is_leader: false,
                }],
                width,
                ascent,
                descent,
            })
        };
        crate::docs::layout::chart::compose_chart(chart, size, &style, &colors, &mut shape)
    };
    ChartDrawing { primitives, labels }
}

const LABEL_ADVANCE_PER_MILLE: i32 = 550;
