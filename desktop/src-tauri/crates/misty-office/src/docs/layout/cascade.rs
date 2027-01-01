use crate::docs::model::v1::{
    CellMargins, CnfStyle, DocumentDefaults, FontRef, FontScheme, Indentation, ParagraphProperties,
    RgbColor, RunProperties, Spacing, Style, StyleId, StyleKind, TableBorders, TableLook,
    TableStyleRegion, ThemeFontRef,
};
use crate::docs::model::v1::{DefinitionMap, Definitions};

use crate::docs::layout::script::ScriptSlot;

const MAX_CHAIN_DEPTH: usize = 64;

#[derive(Clone, Copy, Debug)]
pub struct StyleCascade<'a> {
    styles: &'a DefinitionMap<StyleId, Style>,
    defaults: Option<&'a DocumentDefaults>,
    default_paragraph_style: Option<StyleId>,
    default_table_style: Option<StyleId>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct TableStyleLayer {
    pub paragraph: ParagraphProperties,
    pub run: RunProperties,
    pub table_borders: TableBorders,
    pub cell_borders: TableBorders,
    pub shading: Option<RgbColor>,
    pub cell_margins: CellMargins,
}

impl<'a> StyleCascade<'a> {
    #[must_use]
    pub fn new(definitions: &'a Definitions) -> Self {
        let default_paragraph_style = definitions
            .styles
            .iter()
            .find(|(_, style)| style.is_default && style.kind == StyleKind::Paragraph)
            .map(|(id, _)| *id);
        let default_table_style = definitions
            .styles
            .iter()
            .find(|(_, style)| style.is_default && style.kind == StyleKind::Table)
            .map(|(id, _)| *id);
        Self {
            styles: &definitions.styles,
            defaults: definitions.document_defaults.as_ref(),
            default_paragraph_style,
            default_table_style,
        }
    }

    #[must_use]
    pub fn table_style(&self, style_ref: Option<StyleId>) -> Option<StyleId> {
        style_ref.or(self.default_table_style)
    }

    #[must_use]
    pub fn resolve_table_properties(
        &self,
        direct: &crate::docs::model::v1::TableProperties,
    ) -> crate::docs::model::v1::TableProperties {
        let mut effective = direct.clone();
        let mut inherited = crate::docs::model::v1::TableProperties::default();
        for id in self.style_chain(self.table_style(direct.style_ref)) {
            let Some(table) = self.styles.get(&id).and_then(|style| style.table.as_ref()) else {
                continue;
            };
            overlay_cell_margins(&mut inherited.cell_margins, &table.cell_margins);
            inherited.indent_twips = table.indent_twips.or(inherited.indent_twips);
            inherited.cell_spacing_twips =
                table.cell_spacing_twips.or(inherited.cell_spacing_twips);
            inherited.alignment = table.alignment.or(inherited.alignment);
            inherited.layout = table.layout.or(inherited.layout);
            inherited.row_band_size = table.row_band_size.or(inherited.row_band_size);
            inherited.col_band_size = table.col_band_size.or(inherited.col_band_size);
        }
        let mut margins = inherited.cell_margins;
        overlay_cell_margins(&mut margins, &direct.cell_margins);
        effective.cell_margins = margins;
        effective.indent_twips = direct.indent_twips.or(inherited.indent_twips);
        effective.cell_spacing_twips = direct.cell_spacing_twips.or(inherited.cell_spacing_twips);
        effective.alignment = direct.alignment.or(inherited.alignment);
        effective.layout = direct.layout.or(inherited.layout);
        effective.row_band_size = direct.row_band_size.or(inherited.row_band_size);
        effective.col_band_size = direct.col_band_size.or(inherited.col_band_size);
        effective
    }

    #[must_use]
    pub fn paragraph_style(&self, direct: &ParagraphProperties) -> Option<StyleId> {
        direct.style_ref.or(self.default_paragraph_style)
    }

    fn style_chain(&self, start: Option<StyleId>) -> Vec<StyleId> {
        let mut chain: Vec<StyleId> = Vec::new();
        let mut current = start;
        while let Some(id) = current {
            if chain.contains(&id) || chain.len() >= MAX_CHAIN_DEPTH {
                break;
            }
            chain.push(id);
            current = self.styles.get(&id).and_then(|style| style.based_on);
        }
        chain.reverse();
        chain
    }

    #[must_use]
    pub fn resolve_paragraph(&self, direct: &ParagraphProperties) -> ParagraphProperties {
        self.resolve_paragraph_in_table(direct, None)
    }

    #[must_use]
    pub fn resolve_paragraph_in_table(
        &self,
        direct: &ParagraphProperties,
        table: Option<&TableStyleLayer>,
    ) -> ParagraphProperties {
        let mut effective = self
            .defaults
            .and_then(|d| d.paragraph.clone())
            .unwrap_or_default();
        if let Some(table) = table {
            overlay_paragraph(&mut effective, &table.paragraph);
        }
        for id in self.style_chain(self.paragraph_style(direct)) {
            if let Some(style) = self.styles.get(&id)
                && let Some(ppr) = &style.paragraph
            {
                overlay_paragraph(&mut effective, ppr);
            }
        }
        overlay_paragraph(&mut effective, direct);
        effective
    }

    #[must_use]
    pub fn resolve_run(
        &self,
        paragraph_style: Option<StyleId>,
        direct: &RunProperties,
    ) -> RunProperties {
        self.resolve_run_in_table(paragraph_style, direct, None)
    }

    #[must_use]
    pub fn resolve_run_in_table(
        &self,
        paragraph_style: Option<StyleId>,
        direct: &RunProperties,
        table: Option<&TableStyleLayer>,
    ) -> RunProperties {
        let mut effective = self
            .defaults
            .and_then(|d| d.run.clone())
            .unwrap_or_default();
        if let Some(table) = table {
            overlay_run(&mut effective, &table.run);
        }
        for id in self.style_chain(paragraph_style) {
            if let Some(style) = self.styles.get(&id)
                && let Some(rpr) = &style.run
            {
                overlay_run(&mut effective, rpr);
            }
        }
        for id in self.style_chain(direct.style_ref) {
            if let Some(style) = self.styles.get(&id)
                && let Some(rpr) = &style.run
            {
                overlay_run(&mut effective, rpr);
            }
        }
        overlay_run(&mut effective, direct);
        effective
    }

    #[must_use]
    pub fn table_style_layer(
        &self,
        style_ref: Option<StyleId>,
        look: TableLook,
        cnf: CnfStyle,
    ) -> TableStyleLayer {
        let regions = active_table_regions(look, cnf);
        let mut layer = TableStyleLayer::default();
        for id in self.style_chain(self.table_style(style_ref)) {
            let Some(style) = self.styles.get(&id) else {
                continue;
            };
            apply_style_properties(
                &mut layer,
                style.paragraph.as_ref(),
                style.run.as_ref(),
                style.table.as_ref(),
                style.table_cell.as_ref(),
            );
            for region in &regions {
                for over in style.conditional.iter().filter(|c| c.region == *region) {
                    apply_style_properties(
                        &mut layer,
                        over.paragraph.as_ref(),
                        over.run.as_ref(),
                        over.table.as_ref(),
                        over.table_cell.as_ref(),
                    );
                }
            }
        }
        layer
    }

    #[must_use]
    pub fn table_style_cell_shading(
        &self,
        style_ref: Option<StyleId>,
        look: TableLook,
        cnf: CnfStyle,
    ) -> Option<RgbColor> {
        self.table_style_layer(style_ref, look, cnf).shading
    }
}

fn apply_style_properties(
    layer: &mut TableStyleLayer,
    paragraph: Option<&ParagraphProperties>,
    run: Option<&RunProperties>,
    table: Option<&crate::docs::model::v1::TableProperties>,
    cell: Option<&crate::docs::model::v1::TableCellProperties>,
) {
    if let Some(paragraph) = paragraph {
        overlay_paragraph(&mut layer.paragraph, paragraph);
    }
    if let Some(run) = run {
        overlay_run(&mut layer.run, run);
    }
    if let Some(table) = table {
        overlay_table_borders(&mut layer.table_borders, &table.borders);
        if !table.shading.is_empty() {
            layer.shading = table.shading.fill;
        }
    }
    if let Some(cell) = cell {
        overlay_cell_margins(&mut layer.cell_margins, &cell.margins);
        overlay_table_borders(&mut layer.cell_borders, &cell.borders);
        if !cell.shading.is_empty() {
            layer.shading = cell.shading.fill;
        }
    }
}

pub(crate) fn overlay_cell_margins(base: &mut CellMargins, over: &CellMargins) {
    base.top_twips = over.top_twips.or(base.top_twips);
    base.start_twips = over.start_twips.or(base.start_twips);
    base.bottom_twips = over.bottom_twips.or(base.bottom_twips);
    base.end_twips = over.end_twips.or(base.end_twips);
}

pub(crate) fn overlay_table_borders(base: &mut TableBorders, over: &TableBorders) {
    macro_rules! edge {
        ($field:ident) => {
            if over.$field.is_some() {
                base.$field = over.$field.clone();
            }
        };
    }
    edge!(top);
    edge!(start);
    edge!(bottom);
    edge!(end);
    edge!(inside_h);
    edge!(inside_v);
}

#[must_use]
pub fn union_cnf(row: CnfStyle, cell: CnfStyle) -> CnfStyle {
    CnfStyle {
        first_row: row.first_row || cell.first_row,
        last_row: row.last_row || cell.last_row,
        first_column: row.first_column || cell.first_column,
        last_column: row.last_column || cell.last_column,
        odd_v_band: row.odd_v_band || cell.odd_v_band,
        even_v_band: row.even_v_band || cell.even_v_band,
        odd_h_band: row.odd_h_band || cell.odd_h_band,
        even_h_band: row.even_h_band || cell.even_h_band,
        first_row_first_column: row.first_row_first_column || cell.first_row_first_column,
        first_row_last_column: row.first_row_last_column || cell.first_row_last_column,
        last_row_first_column: row.last_row_first_column || cell.last_row_first_column,
        last_row_last_column: row.last_row_last_column || cell.last_row_last_column,
    }
}

fn active_table_regions(look: TableLook, cnf: CnfStyle) -> Vec<TableStyleRegion> {
    let mut regions = vec![TableStyleRegion::WholeTable];
    if !look.no_v_band {
        if cnf.even_v_band {
            regions.push(TableStyleRegion::Band2Vertical);
        }
        if cnf.odd_v_band {
            regions.push(TableStyleRegion::Band1Vertical);
        }
    }
    if !look.no_h_band {
        if cnf.even_h_band {
            regions.push(TableStyleRegion::Band2Horizontal);
        }
        if cnf.odd_h_band {
            regions.push(TableStyleRegion::Band1Horizontal);
        }
    }
    if look.last_column && cnf.last_column {
        regions.push(TableStyleRegion::LastColumn);
    }
    if look.first_column && cnf.first_column {
        regions.push(TableStyleRegion::FirstColumn);
    }
    if look.last_row && cnf.last_row {
        regions.push(TableStyleRegion::LastRow);
    }
    if look.first_row && cnf.first_row {
        regions.push(TableStyleRegion::FirstRow);
    }
    if look.first_row && look.first_column && cnf.first_row_first_column {
        regions.push(TableStyleRegion::NorthWestCell);
    }
    if look.first_row && look.last_column && cnf.first_row_last_column {
        regions.push(TableStyleRegion::NorthEastCell);
    }
    if look.last_row && look.first_column && cnf.last_row_first_column {
        regions.push(TableStyleRegion::SouthWestCell);
    }
    if look.last_row && look.last_column && cnf.last_row_last_column {
        regions.push(TableStyleRegion::SouthEastCell);
    }
    regions
}

#[must_use]
pub fn requested_font_family(
    properties: &RunProperties,
    scheme: Option<&FontScheme>,
) -> Option<String> {
    requested_font_family_for(properties, scheme, ScriptSlot::Default)
}

#[must_use]
pub fn requested_font_family_for(
    properties: &RunProperties,
    scheme: Option<&FontScheme>,
    slot: ScriptSlot,
) -> Option<String> {
    let default_ref = properties
        .font_ref
        .as_ref()
        .or(properties.font_ref_h_ansi.as_ref());
    let reference = match slot {
        ScriptSlot::Default => default_ref,
        ScriptSlot::EastAsia => properties.font_ref_east_asia.as_ref().or(default_ref),
        ScriptSlot::ComplexScript => properties.font_ref_cs.as_ref().or(default_ref),
    }?;
    match reference {
        FontRef::Named(name) => Some(name.name.clone()),
        FontRef::Theme(theme) => theme_font_family(theme.slot, scheme),
    }
}

enum ThemeAxis {
    Latin,
    EastAsia,
    ComplexScript,
}

fn theme_font_family(slot: ThemeFontRef, scheme: Option<&FontScheme>) -> Option<String> {
    let scheme = scheme?;
    let (collection, axis) = match slot {
        ThemeFontRef::MajorAscii | ThemeFontRef::MajorHAnsi => (&scheme.major, ThemeAxis::Latin),
        ThemeFontRef::MajorEastAsia => (&scheme.major, ThemeAxis::EastAsia),
        ThemeFontRef::MajorBidi => (&scheme.major, ThemeAxis::ComplexScript),
        ThemeFontRef::MinorAscii | ThemeFontRef::MinorHAnsi => (&scheme.minor, ThemeAxis::Latin),
        ThemeFontRef::MinorEastAsia => (&scheme.minor, ThemeAxis::EastAsia),
        ThemeFontRef::MinorBidi => (&scheme.minor, ThemeAxis::ComplexScript),
    };
    let entry = match axis {
        ThemeAxis::Latin => &collection.latin,
        ThemeAxis::EastAsia => &collection.ea,
        ThemeAxis::ComplexScript => &collection.cs,
    };
    let typeface = if entry.typeface.is_empty() {
        &collection.latin.typeface
    } else {
        &entry.typeface
    };
    (!typeface.is_empty()).then(|| typeface.clone())
}

fn overlay_run(base: &mut RunProperties, over: &RunProperties) {
    macro_rules! set {
        ($field:ident) => {
            if over.$field.is_some() {
                base.$field = over.$field.clone();
            }
        };
    }
    set!(style_ref);
    set!(bold);
    set!(bold_complex);
    set!(italic);
    set!(italic_complex);
    set!(underline);
    set!(underline_color);
    set!(underline_style);
    set!(strike);
    set!(color);
    set!(size_half_points);
    set!(size_complex_half_points);
    set!(font_ref);
    set!(font_ref_h_ansi);
    set!(font_ref_cs);
    set!(font_ref_east_asia);
    set!(font_hint);
    set!(all_caps);
    set!(small_caps);
    set!(hidden);
    set!(web_hidden);
    set!(no_proof);
    set!(double_strike);
    set!(vertical_alignment);
    set!(highlight);
    set!(emphasis);
    set!(character_spacing_twips);
    set!(character_scale_percent);
    set!(kerning_half_points);
    set!(ligatures);
    set!(position_half_points);
    set!(language);
    set!(outline);
    set!(shadow);
    set!(emboss);
    set!(imprint);
    set!(rtl);
    set!(snap_to_grid);
    set!(spec_vanish);
    set!(no_text_fill);
    set!(border);
    if !over.shading.is_empty() {
        base.shading = over.shading;
    }
}

fn overlay_paragraph(base: &mut ParagraphProperties, over: &ParagraphProperties) {
    if over.style_ref.is_some() {
        base.style_ref = over.style_ref;
    }
    if over.numbering_none {
        base.numbering = None;
        base.numbering_none = true;
    } else if over.numbering.is_some() {
        base.numbering = over.numbering;
        base.numbering_none = false;
    }
    if over.alignment.is_some() {
        base.alignment = over.alignment;
    }
    base.indentation = merge_indentation(base.indentation, over.indentation);
    base.spacing = merge_spacing(base.spacing, over.spacing);
    if over.drop_cap_frame.is_some() {
        base.drop_cap_frame = over.drop_cap_frame;
    }
    if over.keep_next.is_some() {
        base.keep_next = over.keep_next;
    }
    if over.keep_lines.is_some() {
        base.keep_lines = over.keep_lines;
    }
    if over.page_break_before.is_some() {
        base.page_break_before = over.page_break_before;
    }
    if over.widow_control.is_some() {
        base.widow_control = over.widow_control;
    }
    if over.contextual_spacing.is_some() {
        base.contextual_spacing = over.contextual_spacing;
    }
    if over.suppress_line_numbers.is_some() {
        base.suppress_line_numbers = over.suppress_line_numbers;
    }
    if over.outline_level.is_some() {
        base.outline_level = over.outline_level;
    }
    if !over.tabs.is_empty() {
        base.tabs = over.tabs.clone();
    }
    if !over.borders.is_empty() {
        base.borders = over.borders.clone();
    }
    if !over.shading.is_empty() {
        base.shading = over.shading;
    }
    if over.mark_run.is_some() {
        base.mark_run = over.mark_run.clone();
    }
    if over.bidi.is_some() {
        base.bidi = over.bidi;
    }
    if over.word_wrap.is_some() {
        base.word_wrap = over.word_wrap;
    }
    if over.kinsoku.is_some() {
        base.kinsoku = over.kinsoku;
    }
    if over.snap_to_grid.is_some() {
        base.snap_to_grid = over.snap_to_grid;
    }
    if over.mirror_indents.is_some() {
        base.mirror_indents = over.mirror_indents;
    }
    if over.adjust_right_ind.is_some() {
        base.adjust_right_ind = over.adjust_right_ind;
    }
    if over.suppress_auto_hyphens.is_some() {
        base.suppress_auto_hyphens = over.suppress_auto_hyphens;
    }
    if over.overflow_punct.is_some() {
        base.overflow_punct = over.overflow_punct;
    }
    if over.top_line_punct.is_some() {
        base.top_line_punct = over.top_line_punct;
    }
    if over.auto_space_de.is_some() {
        base.auto_space_de = over.auto_space_de;
    }
    if over.auto_space_dn.is_some() {
        base.auto_space_dn = over.auto_space_dn;
    }
    if over.text_alignment.is_some() {
        base.text_alignment = over.text_alignment;
    }
}

fn merge_indentation(base: Option<Indentation>, over: Option<Indentation>) -> Option<Indentation> {
    match (base, over) {
        (None, over) => over,
        (base, None) => base,
        (Some(mut base), Some(over)) => {
            if over.start_twips.is_some() {
                base.start_twips = over.start_twips;
            }
            if over.end_twips.is_some() {
                base.end_twips = over.end_twips;
            }
            if over.first_line_twips.is_some() {
                base.first_line_twips = over.first_line_twips;
            }
            if over.hanging_twips.is_some() {
                base.hanging_twips = over.hanging_twips;
            }
            Some(base)
        }
    }
}

fn merge_spacing(base: Option<Spacing>, over: Option<Spacing>) -> Option<Spacing> {
    match (base, over) {
        (None, over) => over,
        (base, None) => base,
        (Some(mut base), Some(over)) => {
            if over.before_twips.is_some() {
                base.before_twips = over.before_twips;
            }
            if over.after_twips.is_some() {
                base.after_twips = over.after_twips;
            }
            if over.before_auto.is_some() {
                base.before_auto = over.before_auto;
            }
            if over.after_auto.is_some() {
                base.after_auto = over.after_auto;
            }
            if over.line_percent.is_some() || over.line_rule.is_some() || over.line_twips.is_some()
            {
                base.line_percent = over.line_percent;
                base.line_rule = over.line_rule;
                base.line_twips = over.line_twips;
            }
            Some(base)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::docs::model::NodeId;
    use crate::docs::model::v1::{
        Alignment, BorderEdge, Color, Definitions, FontCollection, FontName, LineRule, RgbColor,
        Shading, TableCellProperties, TableProperties, TableStyleOverride, ThemeFont,
        ThemeFontEntry,
    };

    fn style_id(n: u64) -> StyleId {
        StyleId::new(NodeId::from_parts(n, 1).unwrap())
    }

    fn paragraph_style(_id: u64, based_on: Option<u64>, ppr: ParagraphProperties) -> Style {
        Style {
            kind: StyleKind::Paragraph,
            is_default: false,
            name: None,
            aliases: None,
            based_on: based_on.map(style_id),
            next: None,
            link: None,
            hidden: false,
            ui_priority: None,
            semi_hidden: false,
            unhide_when_used: false,
            q_format: false,
            locked: false,
            paragraph: Some(ppr),
            run: None,
            table: None,
            table_row: None,
            table_cell: None,
            conditional: Vec::new(),
            custom_style: false,
        }
    }

    fn table_style(
        based_on: Option<u64>,
        table_cell: Option<TableCellProperties>,
        conditional: Vec<TableStyleOverride>,
    ) -> Style {
        Style {
            kind: StyleKind::Table,
            is_default: false,
            name: None,
            aliases: None,
            based_on: based_on.map(style_id),
            next: None,
            link: None,
            hidden: false,
            ui_priority: None,
            semi_hidden: false,
            unhide_when_used: false,
            q_format: false,
            locked: false,
            paragraph: None,
            run: None,
            table: None,
            table_row: None,
            table_cell,
            conditional,
            custom_style: false,
        }
    }

    fn rgb(r: u8, g: u8, b: u8) -> RgbColor {
        RgbColor { r, g, b }
    }

    fn shaded_cell(fill: RgbColor) -> TableCellProperties {
        TableCellProperties {
            shading: Shading {
                fill: Some(fill),
                ..Shading::default()
            },
            ..TableCellProperties::default()
        }
    }

    fn border(style: &str, size: u32, color: RgbColor) -> BorderEdge {
        BorderEdge {
            style: style.to_owned(),
            size_eighth_points: Some(size),
            color: Some(color),
            space_points: None,
            theme_color: None,
        }
    }

    fn defs_with(styles: Vec<(u64, Style)>, defaults: Option<DocumentDefaults>) -> Definitions {
        let mut definitions = Definitions::default();
        for (id, style) in styles {
            definitions.styles.insert(style_id(id), style);
        }
        definitions.document_defaults = defaults;
        definitions
    }

    #[test]
    fn direct_overrides_style_overrides_docdefaults_for_size() {
        let defaults = DocumentDefaults {
            run: Some(RunProperties {
                size_half_points: Some(22),
                ..RunProperties::default()
            }),
            paragraph: None,
        };
        let heading = Style {
            run: Some(RunProperties {
                size_half_points: Some(48),
                bold: Some(true),
                ..RunProperties::default()
            }),
            ..paragraph_style(10, None, ParagraphProperties::default())
        };
        let definitions = defs_with(vec![(10, heading)], Some(defaults));
        let cascade = StyleCascade::new(&definitions);

        let para = ParagraphProperties {
            style_ref: Some(style_id(10)),
            ..ParagraphProperties::default()
        };
        let inherited =
            cascade.resolve_run(cascade.paragraph_style(&para), &RunProperties::default());
        assert_eq!(inherited.size_half_points, Some(48));
        assert_eq!(inherited.bold, Some(true));

        let direct = RunProperties {
            size_half_points: Some(20),
            ..RunProperties::default()
        };
        let overridden = cascade.resolve_run(cascade.paragraph_style(&para), &direct);
        assert_eq!(overridden.size_half_points, Some(20));
        assert_eq!(overridden.bold, Some(true), "bold still inherited");
    }

    #[test]
    fn requested_font_reports_authored_named_or_theme_family() {
        let named = RunProperties {
            font_ref: Some(FontRef::Named(FontName {
                name: "Document Sans".to_owned(),
            })),
            ..RunProperties::default()
        };
        assert_eq!(
            requested_font_family(&named, None).as_deref(),
            Some("Document Sans")
        );

        let themed = RunProperties {
            font_ref_h_ansi: Some(FontRef::Theme(ThemeFont {
                slot: ThemeFontRef::MinorHAnsi,
            })),
            ..RunProperties::default()
        };
        let scheme = FontScheme {
            minor: FontCollection {
                latin: ThemeFontEntry {
                    typeface: "Aptos".to_owned(),
                    ..ThemeFontEntry::default()
                },
                ..FontCollection::default()
            },
            ..FontScheme::default()
        };
        assert_eq!(
            requested_font_family(&themed, Some(&scheme)).as_deref(),
            Some("Aptos")
        );
    }

    #[test]
    fn based_on_chain_resolves_child_over_parent() {
        let base = paragraph_style(
            1,
            None,
            ParagraphProperties {
                alignment: Some(Alignment::Center),
                spacing: Some(Spacing {
                    before_twips: Some(100),
                    ..Spacing::default()
                }),
                ..ParagraphProperties::default()
            },
        );
        let child = paragraph_style(
            2,
            Some(1),
            ParagraphProperties {
                alignment: Some(Alignment::End),
                ..ParagraphProperties::default()
            },
        );
        let definitions = defs_with(vec![(1, base), (2, child)], None);
        let cascade = StyleCascade::new(&definitions);
        let para = ParagraphProperties {
            style_ref: Some(style_id(2)),
            ..ParagraphProperties::default()
        };
        let eff = cascade.resolve_paragraph(&para);
        assert_eq!(
            eff.alignment,
            Some(Alignment::End),
            "child overrides parent"
        );
        assert_eq!(
            eff.spacing.and_then(|s| s.before_twips),
            Some(100),
            "inherited from parent"
        );
    }

    #[test]
    fn spacing_deep_merges_direct_before_over_style_line_rule() {
        let styled = paragraph_style(
            5,
            None,
            ParagraphProperties {
                spacing: Some(Spacing {
                    line_rule: Some(LineRule::Exact),
                    line_twips: Some(260),
                    ..Spacing::default()
                }),
                ..ParagraphProperties::default()
            },
        );
        let definitions = defs_with(vec![(5, styled)], None);
        let cascade = StyleCascade::new(&definitions);
        let para = ParagraphProperties {
            style_ref: Some(style_id(5)),
            spacing: Some(Spacing {
                before_twips: Some(40),
                ..Spacing::default()
            }),
            ..ParagraphProperties::default()
        };
        let eff = cascade.resolve_paragraph(&para).spacing.unwrap();
        assert_eq!(eff.before_twips, Some(40), "direct before applied");
        assert_eq!(eff.line_rule, Some(LineRule::Exact), "style line rule kept");
        assert_eq!(eff.line_twips, Some(260));
    }

    #[test]
    fn based_on_cycle_is_broken_without_looping() {
        let a = paragraph_style(1, Some(2), ParagraphProperties::default());
        let b = paragraph_style(2, Some(1), ParagraphProperties::default());
        let definitions = defs_with(vec![(1, a), (2, b)], None);
        let cascade = StyleCascade::new(&definitions);
        assert!(cascade.style_chain(Some(style_id(1))).len() <= 2);
    }

    #[test]
    fn default_paragraph_style_applies_without_explicit_pstyle() {
        let mut normal = paragraph_style(
            1,
            None,
            ParagraphProperties {
                alignment: Some(Alignment::Justify),
                ..ParagraphProperties::default()
            },
        );
        normal.is_default = true;
        let definitions = defs_with(vec![(1, normal)], None);
        let cascade = StyleCascade::new(&definitions);
        let eff = cascade.resolve_paragraph(&ParagraphProperties::default());
        assert_eq!(eff.alignment, Some(Alignment::Justify));
    }

    #[test]
    fn table_style_base_cell_shading_applies_with_no_cnf() {
        let style = table_style(None, Some(shaded_cell(rgb(200, 200, 200))), Vec::new());
        let definitions = defs_with(vec![(1, style)], None);
        let cascade = StyleCascade::new(&definitions);
        let fill = cascade.table_style_cell_shading(
            Some(style_id(1)),
            TableLook::default(),
            CnfStyle::default(),
        );
        assert_eq!(fill, Some(rgb(200, 200, 200)));
    }

    #[test]
    fn first_row_conditional_region_overrides_the_base_when_tbl_look_enables_it() {
        let style = table_style(
            None,
            Some(shaded_cell(rgb(200, 200, 200))),
            vec![TableStyleOverride {
                region: TableStyleRegion::FirstRow,
                paragraph: None,
                run: None,
                table: None,
                table_row: None,
                table_cell: Some(shaded_cell(rgb(50, 90, 160))),
            }],
        );
        let definitions = defs_with(vec![(1, style)], None);
        let cascade = StyleCascade::new(&definitions);
        let cnf = CnfStyle {
            first_row: true,
            ..CnfStyle::default()
        };

        let look_disabled = TableLook::default();
        assert_eq!(
            cascade.table_style_cell_shading(Some(style_id(1)), look_disabled, cnf),
            Some(rgb(200, 200, 200)),
            "first-row region ignored when tblLook.first_row is unset"
        );

        let look_enabled = TableLook {
            first_row: true,
            ..TableLook::default()
        };
        assert_eq!(
            cascade.table_style_cell_shading(Some(style_id(1)), look_enabled, cnf),
            Some(rgb(50, 90, 160)),
            "first-row region overrides the base fill once tblLook enables it"
        );
    }

    #[test]
    fn banded_row_regions_alternate_by_odd_even_cnf_bit() {
        let style = table_style(
            None,
            None,
            vec![
                TableStyleOverride {
                    region: TableStyleRegion::Band1Horizontal,
                    paragraph: None,
                    run: None,
                    table: None,
                    table_row: None,
                    table_cell: Some(shaded_cell(rgb(255, 255, 255))),
                },
                TableStyleOverride {
                    region: TableStyleRegion::Band2Horizontal,
                    paragraph: None,
                    run: None,
                    table: None,
                    table_row: None,
                    table_cell: Some(shaded_cell(rgb(230, 230, 230))),
                },
            ],
        );
        let definitions = defs_with(vec![(1, style)], None);
        let cascade = StyleCascade::new(&definitions);
        let look = TableLook::default();

        let odd = CnfStyle {
            odd_h_band: true,
            ..CnfStyle::default()
        };
        let even = CnfStyle {
            even_h_band: true,
            ..CnfStyle::default()
        };
        assert_eq!(
            cascade.table_style_cell_shading(Some(style_id(1)), look, odd),
            Some(rgb(255, 255, 255))
        );
        assert_eq!(
            cascade.table_style_cell_shading(Some(style_id(1)), look, even),
            Some(rgb(230, 230, 230))
        );

        let no_band = TableLook {
            no_h_band: true,
            ..TableLook::default()
        };
        assert_eq!(
            cascade.table_style_cell_shading(Some(style_id(1)), no_band, odd),
            None
        );
    }

    #[test]
    fn corner_cell_region_wins_over_first_row_and_first_column() {
        let style = table_style(
            None,
            None,
            vec![
                TableStyleOverride {
                    region: TableStyleRegion::FirstRow,
                    paragraph: None,
                    run: None,
                    table: None,
                    table_row: None,
                    table_cell: Some(shaded_cell(rgb(50, 90, 160))),
                },
                TableStyleOverride {
                    region: TableStyleRegion::FirstColumn,
                    paragraph: None,
                    run: None,
                    table: None,
                    table_row: None,
                    table_cell: Some(shaded_cell(rgb(90, 50, 160))),
                },
                TableStyleOverride {
                    region: TableStyleRegion::NorthWestCell,
                    paragraph: None,
                    run: None,
                    table: None,
                    table_row: None,
                    table_cell: Some(shaded_cell(rgb(20, 20, 20))),
                },
            ],
        );
        let definitions = defs_with(vec![(1, style)], None);
        let cascade = StyleCascade::new(&definitions);
        let look = TableLook {
            first_row: true,
            first_column: true,
            ..TableLook::default()
        };
        let cnf = CnfStyle {
            first_row: true,
            first_column: true,
            first_row_first_column: true,
            ..CnfStyle::default()
        };
        assert_eq!(
            cascade.table_style_cell_shading(Some(style_id(1)), look, cnf),
            Some(rgb(20, 20, 20)),
            "the north-west corner region outranks first-row and first-column"
        );
    }

    #[test]
    fn table_style_shading_inherits_up_the_based_on_chain() {
        let base = table_style(None, Some(shaded_cell(rgb(10, 20, 30))), Vec::new());
        let child = table_style(Some(1), None, Vec::new());
        let definitions = defs_with(vec![(1, base), (2, child)], None);
        let cascade = StyleCascade::new(&definitions);
        let fill = cascade.table_style_cell_shading(
            Some(style_id(2)),
            TableLook::default(),
            CnfStyle::default(),
        );
        assert_eq!(
            fill,
            Some(rgb(10, 20, 30)),
            "child style inherits the ancestor's base fill"
        );
    }

    #[test]
    fn whole_table_and_first_row_text_resolve_below_paragraph_and_direct_styles() {
        let mut table = table_style(None, None, Vec::new());
        table.run = Some(RunProperties {
            size_half_points: Some(20),
            ..RunProperties::default()
        });
        table.conditional = vec![
            TableStyleOverride {
                region: TableStyleRegion::WholeTable,
                paragraph: Some(ParagraphProperties {
                    alignment: Some(Alignment::Center),
                    ..ParagraphProperties::default()
                }),
                run: Some(RunProperties {
                    bold: Some(true),
                    ..RunProperties::default()
                }),
                table: None,
                table_row: None,
                table_cell: None,
            },
            TableStyleOverride {
                region: TableStyleRegion::FirstRow,
                paragraph: None,
                run: Some(RunProperties {
                    color: Some(Color::Rgb(rgb(20, 40, 80))),
                    size_half_points: Some(40),
                    ..RunProperties::default()
                }),
                table: None,
                table_row: None,
                table_cell: None,
            },
        ];
        let paragraph = Style {
            run: Some(RunProperties {
                italic: Some(true),
                size_half_points: Some(30),
                ..RunProperties::default()
            }),
            ..paragraph_style(2, None, ParagraphProperties::default())
        };
        let definitions = defs_with(vec![(1, table), (2, paragraph)], None);
        let cascade = StyleCascade::new(&definitions);
        let layer = cascade.table_style_layer(
            Some(style_id(1)),
            TableLook {
                first_row: true,
                ..TableLook::default()
            },
            CnfStyle {
                first_row: true,
                ..CnfStyle::default()
            },
        );

        let ppr = ParagraphProperties {
            style_ref: Some(style_id(2)),
            ..ParagraphProperties::default()
        };
        let effective_p = cascade.resolve_paragraph_in_table(&ppr, Some(&layer));
        assert_eq!(effective_p.alignment, Some(Alignment::Center));

        let effective_r = cascade.resolve_run_in_table(
            Some(style_id(2)),
            &RunProperties {
                size_half_points: Some(24),
                ..RunProperties::default()
            },
            Some(&layer),
        );
        assert_eq!(effective_r.bold, Some(true), "wholeTable is unconditional");
        assert_eq!(
            effective_r.italic,
            Some(true),
            "paragraph style overlays table"
        );
        assert_eq!(effective_r.color, Some(Color::Rgb(rgb(20, 40, 80))));
        assert_eq!(
            effective_r.size_half_points,
            Some(24),
            "direct run formatting wins"
        );
    }

    #[test]
    fn conditional_table_and_cell_borders_merge_edge_by_edge_across_inheritance() {
        let red = rgb(180, 20, 20);
        let blue = rgb(20, 40, 180);
        let green = rgb(20, 140, 60);
        let mut base = table_style(None, None, Vec::new());
        base.table = Some(TableProperties {
            borders: TableBorders {
                top: Some(border("single", 8, red)),
                inside_h: Some(border("dashed", 12, blue)),
                ..TableBorders::default()
            },
            ..TableProperties::default()
        });
        let mut child = table_style(Some(1), None, Vec::new());
        child.conditional = vec![TableStyleOverride {
            region: TableStyleRegion::FirstRow,
            paragraph: None,
            run: None,
            table: Some(TableProperties {
                borders: TableBorders {
                    top: Some(border("double", 16, green)),
                    ..TableBorders::default()
                },
                ..TableProperties::default()
            }),
            table_row: None,
            table_cell: Some(TableCellProperties {
                borders: TableBorders {
                    bottom: Some(border("dotted", 10, blue)),
                    ..TableBorders::default()
                },
                ..TableCellProperties::default()
            }),
        }];
        let definitions = defs_with(vec![(1, base), (2, child)], None);
        let layer = StyleCascade::new(&definitions).table_style_layer(
            Some(style_id(2)),
            TableLook {
                first_row: true,
                ..TableLook::default()
            },
            CnfStyle {
                first_row: true,
                ..CnfStyle::default()
            },
        );

        assert_eq!(layer.table_borders.top, Some(border("double", 16, green)));
        assert_eq!(
            layer.table_borders.inside_h,
            Some(border("dashed", 12, blue)),
            "overriding top preserves the inherited inside edge"
        );
        assert_eq!(layer.cell_borders.bottom, Some(border("dotted", 10, blue)));
    }

    #[test]
    fn union_cnf_combines_row_and_cell_bits() {
        let row = CnfStyle {
            first_row: true,
            odd_h_band: true,
            ..CnfStyle::default()
        };
        let cell = CnfStyle {
            first_column: true,
            ..CnfStyle::default()
        };
        let combined = union_cnf(row, cell);
        assert!(combined.first_row);
        assert!(combined.odd_h_band);
        assert!(combined.first_column);
        assert!(!combined.last_row);
    }
}
